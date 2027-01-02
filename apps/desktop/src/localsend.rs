//! Original MIT-compatible LocalSend v2 LAN discovery, HTTP(S) server, and sender client.
//! Speaks `/api/localsend/v2/{info,register,prepare-upload,upload,cancel}` plus UDP
//! multicast announcements (`224.0.0.167:53317`) and active `/24` HTTP scan fallback,
//! allowing MeldHop Desktop to discover and exchange files/messages with nearby
//! LocalSend devices while keeping MeldHop's QUIC mTLS pairing stack separate.

#[path = "localsend/transport.rs"]
mod transport;

use std::{
    collections::{HashMap, VecDeque},
    net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket as StdUdpSocket},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use meldhop_protocol::sanitize_local_filename;
use serde::{Deserialize, Serialize};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    runtime::Runtime,
    sync::{oneshot, watch},
    time::timeout,
};

use crate::{
    localsend_prefs::{LocalSendPrefs, QuickSaveMode},
    net, storage,
};

pub const PROTOCOL_VERSION: &str = "2.1";
const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_JSON_BYTES: usize = 256 * 1024;
const MAX_FILE_BYTES: u64 = meldhop_protocol::STREAM_LIMIT;
const CHUNK_SIZE: usize = 64 * 1024;
const MAX_LOG_ENTRIES: usize = 120;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSendDevice {
    pub alias: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_type: Option<String>,
    pub fingerprint: String,
    pub port: u16,
    #[serde(default = "default_http")]
    pub protocol: String,
    #[serde(default)]
    pub download: bool,
    #[serde(skip)]
    pub ip: Option<Ipv4Addr>,
    #[serde(skip)]
    pub last_seen: Option<Instant>,
}

fn default_http() -> String {
    "http".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MulticastAnnouncement {
    pub alias: String,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_type: Option<String>,
    pub fingerprint: String,
    pub port: u16,
    pub protocol: String,
    #[serde(default)]
    pub download: bool,
    #[serde(default)]
    pub announce: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InfoDto {
    pub alias: String,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_type: Option<String>,
    pub fingerprint: String,
    #[serde(default)]
    pub download: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileMetaDto {
    pub id: String,
    pub file_name: String,
    pub size: u64,
    pub file_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrepareUploadRequest {
    info: LocalSendDevice,
    files: HashMap<String, FileMetaDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrepareUploadResponse {
    session_id: String,
    files: HashMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct PendingLanOffer {
    pub sender_alias: String,
    pub sender_ip: Ipv4Addr,
    pub file_summary: String,
    pub file_count: usize,
    pub total_bytes: u64,
}

pub enum LocalSendEvent {
    DeviceDiscovered(LocalSendDevice),
    ApprovalNeeded {
        offer: PendingLanOffer,
        reply: oneshot::Sender<bool>,
    },
    ReceivedItem {
        sender: String,
        title: String,
        path: Option<PathBuf>,
        size: u64,
    },
    SendResult {
        target_alias: String,
        ok: bool,
        message: String,
    },
    Log(String),
    Status {
        http_listening: bool,
        multicast_active: bool,
        bound_port: u16,
        note: String,
    },
}

struct ActiveUploadSession {
    sender_alias: String,
    sender_ip: Ipv4Addr,
    files: HashMap<String, (FileMetaDto, String)>, // file_id -> (meta, token)
    expires_at: Instant,
}

struct SharedServerState {
    prefs: LocalSendPrefs,
    fingerprint: String,
    profile_root: PathBuf,
    sessions: HashMap<String, ActiveUploadSession>,
    logs: VecDeque<String>,
}

impl SharedServerState {
    fn push_log(&mut self, msg: impl Into<String>) {
        let line = msg.into();
        if self.logs.len() >= MAX_LOG_ENTRIES {
            self.logs.pop_front();
        }
        self.logs.push_back(line);
    }
}

pub struct LocalSendService {
    fingerprint: String,
    shared: Arc<Mutex<SharedServerState>>,
    stop_tx: watch::Sender<bool>,
    event_tx: std::sync::mpsc::Sender<LocalSendEvent>,
    ctx: eframe::egui::Context,
    pub bound_port: u16,
    pub http_listening: bool,
    pub multicast_active: bool,
    pub status_note: String,
}

impl LocalSendService {
    pub fn start(
        runtime: &Runtime,
        prefs: LocalSendPrefs,
        profile_root: PathBuf,
        event_tx: std::sync::mpsc::Sender<LocalSendEvent>,
        ctx: eframe::egui::Context,
    ) -> Self {
        let tls = prefs.receive_https.then(transport::listener).transpose();
        let failed = tls.is_err();
        let (fingerprint, acceptor) = match tls {
            Ok(Some((fp, acceptor))) => (fp, Some(acceptor)),
            _ => (
                meldhop_transfer::random_token_hex(16)
                    .unwrap_or_default()
                    .to_ascii_uppercase(),
                None,
            ),
        };
        let (stop_tx, stop_rx) = watch::channel(false);
        let shared = Arc::new(Mutex::new(SharedServerState {
            prefs: prefs.clone(),
            fingerprint: fingerprint.clone(),
            profile_root,
            sessions: HashMap::new(),
            logs: VecDeque::new(),
        }));

        let target_port = prefs.port;
        let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, target_port);
        let std_listener = (!failed)
            .then(|| std::net::TcpListener::bind(bind_addr).ok())
            .flatten();
        let (http_listening, bound_port, note) = match std_listener {
            Some(listener) => {
                let _ = listener.set_nonblocking(true);
                let port = listener
                    .local_addr()
                    .map(|a| a.port())
                    .unwrap_or(target_port);
                let shared_http = shared.clone();
                let mut rx_http = stop_rx.clone();
                let tx_ev = event_tx.clone();
                let ctx_ev = ctx.clone();
                runtime.spawn(async move {
                    let slots = Arc::new(tokio::sync::Semaphore::new(12));
                    let Ok(tcp) = TcpListener::from_std(listener) else {
                        return;
                    };
                    loop {
                        tokio::select! {
                            _ = rx_http.changed() => {
                                if *rx_http.borrow() { break; }
                            }
                            accepted = tcp.accept() => {
                                let Ok((stream, peer_addr)) = accepted else { continue; };
                                let Ok(permit) = slots.clone().try_acquire_owned() else {continue;};
                                let st = shared_http.clone();
                                let ev = tx_ev.clone();
                                let c = ctx_ev.clone();
                                let tls = acceptor.clone();
                                tokio::spawn(async move {
                                    let _permit = permit;
                                    let Ok(stream) = transport::accept(stream, tls).await else {return;};
                                    let _ = handle_v2_connection(stream, peer_addr, st, ev, c).await;
                                });
                            }
                        }
                    }
                });
                (
                    true,
                    port,
                    format!(
                        "Listening on TCP :{port} (LocalSend v2 {})",
                        prefs.protocol().to_ascii_uppercase()
                    ),
                )
            }
            None if failed => (
                false,
                target_port,
                "Could not enable HTTPS. LocalSend is stopped.".into(),
            ),
            None => (
                false,
                target_port,
                format!(
                    "TCP :{target_port} is busy (another LocalSend instance may be running). You can change port in Settings."
                ),
            ),
        };

        let multicast_active = if prefs.discovery_enabled && http_listening {
            let group = prefs.multicast_addr();
            let udp_std = StdUdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, target_port))
                .ok()
                .inspect(|sock| {
                    let _ = sock.set_multicast_loop_v4(true);
                    let ifaces = net::local_interfaces();
                    let mut joined = false;
                    for iface in ifaces {
                        if prefs.interface_allowed(&iface.name, iface.ip)
                            && sock.join_multicast_v4(&group, &iface.ip).is_ok()
                        {
                            joined = true;
                        }
                    }
                    if !joined {
                        let _ = sock.join_multicast_v4(&group, &Ipv4Addr::UNSPECIFIED);
                    }
                    let _ = sock.set_nonblocking(true);
                });
            if let Some(udp_std) = udp_std {
                let shared_m = shared.clone();
                let mut rx_m = stop_rx.clone();
                let tx_ev = event_tx.clone();
                let ctx_ev = ctx.clone();
                runtime.spawn(async move {
                    let Ok(udp) = UdpSocket::from_std(udp_std) else {
                        return;
                    };
                    let mut buf = vec![0u8; 4096];
                    // Send initial announce burst
                    send_multicast_announce(&udp, group, target_port, &shared_m, true).await;
                    let mut announce_timer = tokio::time::interval(Duration::from_secs(12));
                    announce_timer.tick().await;
                    loop {
                        tokio::select! {
                            _ = rx_m.changed() => {
                                if *rx_m.borrow() { break; }
                            }
                            _ = announce_timer.tick() => {
                                send_multicast_announce(&udp, group, target_port, &shared_m, false).await;
                            }
                            recvd = udp.recv_from(&mut buf) => {
                                let Ok((n, from)) = recvd else { continue; };
                                let IpAddr::V4(src_ip) = from.ip() else { continue; };
                                let Ok(ann) = serde_json::from_slice::<MulticastAnnouncement>(&buf[..n]) else {
                                    continue;
                                };
                                let own_fp = shared_m.lock().map(|s| s.fingerprint.clone()).unwrap_or_default();
                                if ann.fingerprint.is_empty() || ann.port == 0 || !matches!(ann.protocol.as_str(), "http" | "https")
                                    || ann.fingerprint.eq_ignore_ascii_case(&own_fp) {
                                    continue;
                                }
                                let dev = LocalSendDevice {
                                    alias: ann.alias.clone(),
                                    version: ann.version.clone(),
                                    device_model: ann.device_model.clone(),
                                    device_type: ann.device_type.clone(),
                                    fingerprint: ann.fingerprint.clone(),
                                    port: ann.port,
                                    protocol: ann.protocol.clone(),
                                    download: ann.download,
                                    ip: Some(src_ip),
                                    last_seen: Some(Instant::now()),
                                };
                                let _ = tx_ev.send(LocalSendEvent::DeviceDiscovered(dev.clone()));
                                let _ = tx_ev.send(LocalSendEvent::Log(format!(
                                    "UDP discovered {} ({src_ip}:{})",
                                    ann.alias, ann.port
                                )));
                                ctx_ev.request_repaint();
                                if ann.announce {
                                    let st_reply = shared_m.clone();
                                    let reply_addr = SocketAddrV4::new(src_ip, ann.port);
                                    tokio::spawn(async move {
                                        let _ = register_peer(reply_addr, &st_reply, &dev).await;
                                    });
                                }
                            }
                        }
                    }
                });
                true
            } else {
                false
            }
        } else {
            false
        };

        let _ = event_tx.send(LocalSendEvent::Status {
            http_listening,
            multicast_active,
            bound_port,
            note: note.clone(),
        });
        let _ = event_tx.send(LocalSendEvent::Log(note.clone()));
        if let Ok(mut s) = shared.lock() {
            s.push_log(note.clone());
        }

        Self {
            fingerprint,
            shared,
            stop_tx,
            event_tx,
            ctx,
            bound_port,
            http_listening,
            multicast_active,
            status_note: note,
        }
    }

    pub fn update_prefs(&self, prefs: LocalSendPrefs, profile_root: PathBuf) {
        if let Ok(mut s) = self.shared.lock() {
            // A settings change takes effect on the replacement listener.
            let receive_https = s.prefs.receive_https;
            s.prefs = LocalSendPrefs {
                receive_https,
                ..prefs
            };
            s.profile_root = profile_root;
        }
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn trigger_scan(&self, runtime: &Runtime) {
        if !self.http_listening {
            return;
        }
        let shared = self.shared.clone();
        let tx = self.event_tx.clone();
        let ctx = self.ctx.clone();
        runtime.spawn(async move {
            let (prefs, own_fp) = match shared.lock() {
                Ok(s) => (s.prefs.clone(), s.fingerprint.clone()),
                Err(_) => return,
            };
            // Send a fresh multicast announce burst when allowed.
            if prefs.discovery_enabled {
                let group = prefs.multicast_addr();
                if let Ok(sock) = StdUdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) {
                    let _ = sock.set_multicast_loop_v4(true);
                    let _ = sock.set_nonblocking(true);
                    if let Ok(udp) = UdpSocket::from_std(sock) {
                        send_multicast_announce(&udp, group, prefs.port, &shared, true).await;
                    }
                }
            }

            let ifaces: Vec<_> = net::local_interfaces()
                .into_iter()
                .filter(|i| prefs.interface_allowed(&i.name, i.ip))
                .collect();
            let _ = tx.send(LocalSendEvent::Log(format!(
                "Scanning {} interface(s) on port {}",
                ifaces.len(),
                prefs.port
            )));
            ctx.request_repaint();

            // Active bounded /24 HTTP probe fallback for networks that block multicast.
            for iface in ifaces {
                let oct = iface.ip.octets();
                let port = prefs.port;
                let sem = Arc::new(tokio::sync::Semaphore::new(28));
                for host in 1u8..=254 {
                    if host == oct[3] {
                        continue;
                    }
                    let ip = Ipv4Addr::new(oct[0], oct[1], oct[2], host);
                    let permit = match sem.clone().acquire_owned().await {
                        Ok(p) => p,
                        Err(_) => break,
                    };
                    let tx_c = tx.clone();
                    let ctx_c = ctx.clone();
                    let fp_c = own_fp.clone();
                    tokio::spawn(async move {
                        let _permit = permit;
                        if let Ok(Some(mut dev)) = probe_info(SocketAddrV4::new(ip, port)).await
                            && !dev.fingerprint.eq_ignore_ascii_case(&fp_c)
                        {
                            dev.ip = Some(ip);
                            dev.port = port;
                            dev.last_seen = Some(Instant::now());
                            let _ = tx_c.send(LocalSendEvent::Log(format!(
                                "HTTP scan found {} ({ip}:{port})",
                                dev.alias
                            )));
                            let _ = tx_c.send(LocalSendEvent::DeviceDiscovered(dev));
                            ctx_c.request_repaint();
                        }
                    });
                }
            }
        });
    }

    pub fn send_files_to_targets(
        &self,
        runtime: &Runtime,
        targets: Vec<LocalSendDevice>,
        paths: Vec<PathBuf>,
        text_note: Option<String>,
        pin: Option<(String, String)>,
    ) {
        let shared = self.shared.clone();
        let tx = self.event_tx.clone();
        let ctx = self.ctx.clone();
        runtime.spawn(async move {
            let (prefs, own_fp) = match shared.lock() {
                Ok(s) => (s.prefs.clone(), s.fingerprint.clone()),
                Err(_) => return,
            };
            let info = LocalSendDevice {
                alias: prefs.alias.clone(),
                version: PROTOCOL_VERSION.to_string(),
                device_model: Some("Windows".to_string()),
                device_type: Some("desktop".to_string()),
                fingerprint: own_fp,
                port: prefs.port,
                protocol: prefs.protocol().into(),
                download: false,
                ip: None,
                last_seen: None,
            };

            let mut files_meta: HashMap<String, FileMetaDto> = HashMap::new();
            let mut sources: HashMap<String, UploadSource> = HashMap::new();
            for (idx, p) in paths.into_iter().enumerate() {
                let Ok(meta) = std::fs::metadata(&p) else {
                    continue;
                };
                if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
                    continue;
                }
                let id = format!("f{idx}");
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("file.bin")
                    .to_string();
                let sha256 = if prefs.create_checksums {
                    meldhop_transfer::sha256_file_hex(&p).ok()
                } else {
                    None
                };
                files_meta.insert(
                    id.clone(),
                    FileMetaDto {
                        id: id.clone(),
                        file_name: name,
                        size: meta.len(),
                        file_type: mime_for_path(&p).to_string(),
                        sha256,
                        preview: None,
                    },
                );
                sources.insert(id, UploadSource::File(p));
            }
            if let Some(note) = text_note
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
            {
                let id = "note0".to_string();
                let bytes = note.into_bytes();
                let preview = String::from_utf8_lossy(&bytes).into_owned();
                files_meta.insert(
                    id.clone(),
                    FileMetaDto {
                        id: id.clone(),
                        file_name: "message.txt".to_string(),
                        size: bytes.len() as u64,
                        file_type: "text/plain".to_string(),
                        sha256: None,
                        preview: Some(preview),
                    },
                );
                sources.insert(id, UploadSource::Bytes(bytes));
            }
            if files_meta.is_empty() {
                return;
            }

            // 1:N fan-out supports both Single and Multiple send modes.
            for target in targets {
                let Some(ip) = target.ip else { continue };
                let addr = SocketAddrV4::new(ip, target.port);
                let pin = pin
                    .as_ref()
                    .filter(|(fp, _)| *fp == target.fingerprint)
                    .map(|(_, code)| code.as_str());
                let res = upload_to_peer(addr, &target, &info, &files_meta, &sources, pin).await;
                let (ok, message) = match res {
                    Ok(count) => (true, format!("Sent {count} item(s) to {}", target.alias)),
                    Err(e) => (false, format!("Send to {} failed: {e}", target.alias)),
                };
                let _ = tx.send(LocalSendEvent::Log(message.clone()));
                let _ = tx.send(LocalSendEvent::SendResult {
                    target_alias: target.alias,
                    ok,
                    message,
                });
                ctx.request_repaint();
            }
        });
    }

    pub fn stop(&self) -> watch::Sender<bool> {
        let _ = self.stop_tx.send(true);
        self.stop_tx.clone()
    }
}

impl Drop for LocalSendService {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(true);
    }
}

enum UploadSource {
    File(PathBuf),
    Bytes(Vec<u8>),
}

fn build_info_dto(shared: &Arc<Mutex<SharedServerState>>) -> InfoDto {
    let (alias, fp) = shared
        .lock()
        .map(|s| (s.prefs.alias.clone(), s.fingerprint.clone()))
        .unwrap_or_else(|_| ("MeldHop PC".into(), "MELDHOP".into()));
    InfoDto {
        alias,
        version: PROTOCOL_VERSION.to_string(),
        device_model: Some("Windows".to_string()),
        device_type: Some("desktop".to_string()),
        fingerprint: fp,
        download: false,
    }
}

async fn send_multicast_announce(
    udp: &UdpSocket,
    group: Ipv4Addr,
    port: u16,
    shared: &Arc<Mutex<SharedServerState>>,
    announce: bool,
) {
    let info = build_info_dto(shared);
    let Ok(protocol) = shared.lock().map(|s| s.prefs.protocol()) else {
        return;
    };
    let msg = MulticastAnnouncement {
        alias: info.alias,
        version: info.version,
        device_model: info.device_model,
        device_type: info.device_type,
        fingerprint: info.fingerprint,
        port,
        protocol: protocol.into(),
        download: false,
        announce,
    };
    if let Ok(bytes) = serde_json::to_vec(&msg) {
        let target = SocketAddrV4::new(group, port);
        for _ in 0..if announce { 2 } else { 1 } {
            let _ = udp.send_to(&bytes, target).await;
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
    }
}

async fn probe_info(addr: SocketAddrV4) -> Result<Option<LocalSendDevice>> {
    let Ok(Ok(mut stream)) = timeout(Duration::from_millis(280), TcpStream::connect(addr)).await
    else {
        return Ok(None);
    };
    let req =
        format!("GET /api/localsend/v2/info HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    if timeout(Duration::from_millis(350), stream.write_all(req.as_bytes()))
        .await
        .is_err()
    {
        return Ok(None);
    }
    let mut raw = Vec::with_capacity(2048);
    let _ = timeout(
        Duration::from_millis(450),
        stream.take(16 * 1024).read_to_end(&mut raw),
    )
    .await;
    let Some(pos) = find_header_end(&raw) else {
        return Ok(None);
    };
    let head = String::from_utf8_lossy(&raw[..pos]);
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        return Ok(None);
    }
    let body = &raw[pos + 4..];
    let Ok(info) = serde_json::from_slice::<InfoDto>(body) else {
        return Ok(None);
    };
    Ok(Some(LocalSendDevice {
        alias: info.alias,
        version: info.version,
        device_model: info.device_model,
        device_type: info.device_type,
        fingerprint: info.fingerprint,
        port: addr.port(),
        protocol: "http".to_string(),
        download: info.download,
        ip: Some(*addr.ip()),
        last_seen: Some(Instant::now()),
    }))
}

async fn register_peer(
    addr: SocketAddrV4,
    shared: &Arc<Mutex<SharedServerState>>,
    target: &LocalSendDevice,
) -> Result<()> {
    let info = build_info_dto(shared);
    let (port, protocol) = shared
        .lock()
        .map(|s| (s.prefs.port, s.prefs.protocol()))
        .map_err(|_| anyhow::anyhow!("LocalSend stopped"))?;
    let dto = LocalSendDevice {
        alias: info.alias,
        version: info.version,
        device_model: info.device_model,
        device_type: info.device_type,
        fingerprint: info.fingerprint,
        port,
        protocol: protocol.into(),
        download: false,
        ip: None,
        last_seen: None,
    };
    let body = serde_json::to_vec(&dto)?;
    let mut stream = transport::connect(addr, target).await?;
    let req = format!(
        "POST /api/localsend/v2/register HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(req.as_bytes()).await?;
    stream.write_all(&body).await?;
    stream.flush().await?;
    Ok(())
}

async fn upload_to_peer(
    addr: SocketAddrV4,
    target: &LocalSendDevice,
    info: &LocalSendDevice,
    files: &HashMap<String, FileMetaDto>,
    sources: &HashMap<String, UploadSource>,
    pin: Option<&str>,
) -> Result<usize> {
    let payload = serde_json::to_vec(&PrepareUploadRequest {
        info: info.clone(),
        files: files.clone(),
    })?;
    let mut stream = transport::connect(addr, target).await?;
    let suffix = pin
        .map(|code| format!("?pin={}", url_encode(code)))
        .unwrap_or_default();
    let req = format!(
        "POST /api/localsend/v2/prepare-upload{suffix} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    stream.write_all(req.as_bytes()).await?;
    stream.write_all(&payload).await?;
    stream.flush().await?;

    let raw = timeout(
        Duration::from_secs(90),
        transport::response(&mut *stream, true),
    )
    .await
    .context("Waiting for receiver approval timed out")??;
    if raw.is_empty() && files.len() == 1 && files.values().all(|f| f.preview.is_some()) {
        // A LocalSend receiver can accept a complete text preview with HTTP 204.
        return Ok(1);
    }
    let prep: PrepareUploadResponse = serde_json::from_slice(&raw)?;
    ensure!(
        !prep.files.is_empty(),
        "The receiver did not accept any files"
    );
    let mut sent = 0usize;
    for (file_id, token) in prep.files {
        let Some(src) = sources.get(&file_id) else {
            continue;
        };
        let Some(meta) = files.get(&file_id) else {
            continue;
        };
        let mut up = transport::connect(addr, target).await?;
        let path = format!(
            "/api/localsend/v2/upload?sessionId={}&fileId={}&token={}",
            url_encode(&prep.session_id),
            url_encode(&file_id),
            url_encode(&token)
        );
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            meta.size
        );
        up.write_all(head.as_bytes()).await?;
        match src {
            UploadSource::Bytes(bytes) => {
                up.write_all(bytes).await?;
            }
            UploadSource::File(p) => {
                let f = File::open(p).await?;
                ensure!(
                    f.metadata().await?.len() == meta.size,
                    "The selected file changed"
                );
                let sent = tokio::io::copy(&mut f.take(meta.size), &mut up).await?;
                ensure!(sent == meta.size, "Incomplete file");
            }
        }
        up.flush().await?;
        timeout(
            Duration::from_secs(30),
            transport::response(&mut *up, false),
        )
        .await??;
        sent += 1;
    }
    Ok(sent)
}

async fn handle_v2_connection(
    mut stream: impl transport::Stream,
    peer_addr: SocketAddr,
    shared: Arc<Mutex<SharedServerState>>,
    event_tx: std::sync::mpsc::Sender<LocalSendEvent>,
    ctx: eframe::egui::Context,
) -> Result<()> {
    let IpAddr::V4(src_ip) = peer_addr.ip() else {
        return Ok(());
    };
    let (method, target, headers, leftover) = read_request_head(&mut stream).await?;
    let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);

    match (method.as_str(), path) {
        ("GET", "/api/localsend/v2/info") => {
            let body = serde_json::to_vec(&build_info_dto(&shared))?;
            write_json(&mut stream, "200 OK", &body).await
        }
        ("POST", "/api/localsend/v2/register") => {
            let raw =
                read_exact_bounded(&mut stream, leftover, content_len, MAX_JSON_BYTES).await?;
            let mut dto: LocalSendDevice = serde_json::from_slice(&raw)?;
            let own_fp = shared
                .lock()
                .map(|s| s.fingerprint.clone())
                .unwrap_or_default();
            if !dto.fingerprint.eq_ignore_ascii_case(&own_fp) {
                dto.ip = Some(src_ip);
                dto.last_seen = Some(Instant::now());
                let _ = event_tx.send(LocalSendEvent::Log(format!(
                    "HTTP register from {} ({src_ip}:{})",
                    dto.alias, dto.port
                )));
                let _ = event_tx.send(LocalSendEvent::DeviceDiscovered(dto));
                ctx.request_repaint();
            }
            let body = serde_json::to_vec(&build_info_dto(&shared))?;
            write_json(&mut stream, "200 OK", &body).await
        }
        ("POST", "/api/localsend/v2/prepare-upload") => {
            let raw =
                read_exact_bounded(&mut stream, leftover, content_len, MAX_JSON_BYTES).await?;
            let req: PrepareUploadRequest = serde_json::from_slice(&raw)?;
            if req.files.is_empty()
                || req.files.len() > 100
                || req.files.values().any(|f| f.size > MAX_FILE_BYTES)
            {
                return write_text(&mut stream, "400 Bad Request", "Invalid file list").await;
            }
            let prefs = shared.lock().map(|s| s.prefs.clone()).unwrap_or_default();
            // Enforce optional receive PIN (query param `?pin=...`).
            if let Some(expected) = prefs.receive_pin.as_deref() {
                let provided =
                    crate::lan_share::form_decode(query_param(query, "pin").unwrap_or(""));
                if !meldhop_transfer::constant_time_eq_bytes(
                    provided.as_bytes(),
                    expected.as_bytes(),
                ) {
                    return write_text(&mut stream, "401 Unauthorized", "Invalid PIN").await;
                }
            }
            let total_bytes: u64 = req.files.values().map(|f| f.size).sum();
            let auto_accept = match prefs.quick_save {
                QuickSaveMode::Always => true,
                QuickSaveMode::PairedOnly => prefs.is_favorite(&req.info.fingerprint),
                QuickSaveMode::Off => false,
            };
            if !auto_accept {
                let summary = if req.files.len() == 1 {
                    req.files
                        .values()
                        .next()
                        .map(|f| f.file_name.clone())
                        .unwrap_or_else(|| "item".into())
                } else {
                    format!("{} items", req.files.len())
                };
                let (reply_tx, reply_rx) = oneshot::channel();
                let _ = event_tx.send(LocalSendEvent::ApprovalNeeded {
                    offer: PendingLanOffer {
                        sender_alias: req.info.alias.clone(),
                        sender_ip: src_ip,
                        file_summary: summary,
                        file_count: req.files.len(),
                        total_bytes,
                    },
                    reply: reply_tx,
                });
                ctx.request_repaint();
                let ok = timeout(Duration::from_secs(60), reply_rx)
                    .await
                    .ok()
                    .and_then(|r| r.ok())
                    .unwrap_or(false);
                if !ok {
                    return write_text(&mut stream, "403 Forbidden", "Declined").await;
                }
            }

            let session_id = meldhop_transfer::random_token_hex(12)?;
            let mut file_tokens = HashMap::new();
            let mut session_files = HashMap::new();
            for (fid, meta) in req.files {
                let tok = meldhop_transfer::random_token_hex(12)?;
                file_tokens.insert(fid.clone(), tok.clone());
                session_files.insert(fid, (meta, tok));
            }
            if let Ok(mut s) = shared.lock() {
                s.sessions.retain(|_, v| Instant::now() < v.expires_at);
                s.sessions.insert(
                    session_id.clone(),
                    ActiveUploadSession {
                        sender_alias: req.info.alias.clone(),
                        sender_ip: src_ip,
                        files: session_files,
                        expires_at: Instant::now() + Duration::from_secs(600),
                    },
                );
            }
            let body = serde_json::to_vec(&PrepareUploadResponse {
                session_id,
                files: file_tokens,
            })?;
            write_json(&mut stream, "200 OK", &body).await
        }
        ("POST", "/api/localsend/v2/upload") => {
            let session_id = query_param(query, "sessionId").unwrap_or("");
            let file_id = query_param(query, "fileId").unwrap_or("");
            let token = query_param(query, "token").unwrap_or("");
            let lookup: Result<(String, FileMetaDto, LocalSendPrefs, PathBuf), &'static str> = {
                let mut s = shared.lock().map_err(|_| anyhow::anyhow!("lock"))?;
                if let Some(sess) = s.sessions.get_mut(session_id) {
                    if sess.sender_ip != src_ip || Instant::now() >= sess.expires_at {
                        Err("Session expired")
                    } else if let Some((meta, expected_tok)) = sess.files.get(file_id) {
                        if meldhop_transfer::constant_time_eq_bytes(
                            token.as_bytes(),
                            expected_tok.as_bytes(),
                        ) {
                            let meta = meta.clone();
                            sess.files.remove(file_id);
                            Ok((
                                sess.sender_alias.clone(),
                                meta,
                                s.prefs.clone(),
                                s.profile_root.clone(),
                            ))
                        } else {
                            Err("Invalid token")
                        }
                    } else {
                        Err("Unknown file")
                    }
                } else {
                    Err("Invalid session")
                }
            };
            let (sender_alias, meta, prefs, root) = match lookup {
                Ok(v) => v,
                Err(msg) => return write_text(&mut stream, "403 Forbidden", msg).await,
            };
            if meta.size != content_len
                || headers
                    .get("content-length")
                    .and_then(|v| v.parse::<u64>().ok())
                    .is_none()
            {
                return write_text(&mut stream, "400 Bad Request", "Unexpected file size").await;
            }
            if content_len > MAX_FILE_BYTES {
                return write_text(&mut stream, "413 Payload Too Large", "File too large").await;
            }
            // Handle plain-text LocalSend messages cleanly.
            if meta.file_type == "text/plain"
                && content_len <= 128 * 1024
                && (meta.preview.is_some()
                    || matches!(meta.file_name.as_str(), "message.txt" | "note.txt"))
            {
                let bytes =
                    read_exact_bounded(&mut stream, leftover, content_len, 128 * 1024).await?;
                let text = String::from_utf8_lossy(&bytes).into_owned();
                if prefs.save_to_history
                    && let Ok(db) = storage::open_db(&root)
                {
                    let _ = storage::insert_inbox_item(
                        &db,
                        &text,
                        &sender_alias,
                        None,
                        "text",
                        "received",
                        Some(bytes.len() as i64),
                        "delivered",
                    );
                }
                let _ = event_tx.send(LocalSendEvent::ReceivedItem {
                    sender: sender_alias,
                    title: text,
                    path: None,
                    size: bytes.len() as u64,
                });
                ctx.request_repaint();
                return write_text(&mut stream, "200 OK", "").await;
            }

            let base_dir = prefs.effective_receive_dir(&root);
            let safe_name = sanitize_local_filename(&meta.file_name);
            let (temp_dir, dest) = storage::unique_file_destination(&base_dir, &safe_name)?;
            let mut file = File::create(&dest).await?;
            let mut written = 0u64;
            if !leftover.is_empty() {
                let take = (leftover.len() as u64).min(content_len) as usize;
                file.write_all(&leftover[..take]).await?;
                written += take as u64;
            }
            let mut buf = vec![0u8; CHUNK_SIZE];
            while written < content_len {
                let want = ((content_len - written) as usize).min(CHUNK_SIZE);
                let n = timeout(Duration::from_secs(60), stream.read(&mut buf[..want])).await??;
                if n == 0 {
                    drop(file);
                    let _ = std::fs::remove_file(&dest);
                    return write_text(&mut stream, "400 Bad Request", "Incomplete upload").await;
                }
                file.write_all(&buf[..n]).await?;
                written += n as u64;
            }
            file.flush().await?;
            drop(file);

            if prefs.verify_checksums
                && let Some(expected_sha) = meta.sha256.as_deref()
            {
                let actual = meldhop_transfer::sha256_file_hex(&dest)?;
                if !actual.eq_ignore_ascii_case(expected_sha) {
                    let _ = std::fs::remove_file(&dest);
                    return write_text(&mut stream, "400 Bad Request", "Checksum mismatch").await;
                }
            }
            if prefs.save_to_history
                && let Ok(db) = storage::open_db(&root)
            {
                let _ = storage::insert_inbox_item(
                    &db,
                    &safe_name,
                    &sender_alias,
                    Some(&dest),
                    "file",
                    "received",
                    Some(written as i64),
                    "delivered",
                );
            }
            let _ = temp_dir.keep();
            let _ = event_tx.send(LocalSendEvent::Log(format!(
                "Received {safe_name} from {sender_alias} ({})",
                storage::format_bytes(written)
            )));
            let _ = event_tx.send(LocalSendEvent::ReceivedItem {
                sender: sender_alias,
                title: safe_name,
                path: Some(dest),
                size: written,
            });
            ctx.request_repaint();
            write_text(&mut stream, "200 OK", "").await
        }
        ("POST", "/api/localsend/v2/cancel") => {
            let sid = query_param(query, "sessionId").unwrap_or("");
            if let Ok(mut s) = shared.lock()
                && s.sessions
                    .get(sid)
                    .is_some_and(|session| session.sender_ip == src_ip)
            {
                s.sessions.remove(sid);
            }
            write_text(&mut stream, "200 OK", "").await
        }
        _ => write_text(&mut stream, "404 Not Found", "Not found").await,
    }
}

fn mime_for_path(p: &Path) -> &'static str {
    match p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "pdf" => "application/pdf",
        "txt" | "md" | "rs" | "json" | "log" => "text/plain",
        "mp4" => "video/mp4",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn read_request_head(
    stream: &mut impl transport::Stream,
) -> Result<(String, String, HashMap<String, String>, Vec<u8>)> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let end = loop {
        let n = timeout(Duration::from_secs(10), stream.read(&mut chunk)).await??;
        ensure!(n > 0, "closed");
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        ensure!(buf.len() <= MAX_HEADER_BYTES, "header too large");
    };
    let head = std::str::from_utf8(&buf[..end])?;
    let mut lines = head.split("\r\n");
    let first = lines.next().context("empty request")?;
    let mut parts = first.split_whitespace();
    let method = parts.next().context("method")?.to_string();
    let target = parts.next().context("target")?.to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let leftover = buf[end + 4..].to_vec();
    Ok((method, target, headers, leftover))
}

async fn read_exact_bounded(
    stream: &mut impl transport::Stream,
    mut buf: Vec<u8>,
    content_len: u64,
    max_len: usize,
) -> Result<Vec<u8>> {
    ensure!(content_len as usize <= max_len, "body too large");
    let target = content_len as usize;
    let mut chunk = [0u8; 4096];
    while buf.len() < target {
        let want = (target - buf.len()).min(chunk.len());
        let n = timeout(Duration::from_secs(15), stream.read(&mut chunk[..want])).await??;
        ensure!(n > 0, "unexpected EOF");
        buf.extend_from_slice(&chunk[..n]);
    }
    buf.truncate(target);
    Ok(buf)
}

async fn write_json(stream: &mut impl transport::Stream, status: &str, body: &[u8]) -> Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await?;
    Ok(())
}

async fn write_text(stream: &mut impl transport::Stream, status: &str, body: &str) -> Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key).then_some(v)
    })
}

fn url_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_and_prepare_upload_dto_roundtrip() {
        let dto = LocalSendDevice {
            alias: "Quiet Beacon".into(),
            version: PROTOCOL_VERSION.into(),
            device_model: Some("Windows".into()),
            device_type: Some("desktop".into()),
            fingerprint: "AABB1122".into(),
            port: 53317,
            protocol: "http".into(),
            download: false,
            ip: None,
            last_seen: None,
        };
        let json = serde_json::to_string(&dto).unwrap();
        assert!(json.contains("\"deviceModel\":\"Windows\""));
        let back: LocalSendDevice = serde_json::from_str(&json).unwrap();
        assert_eq!(back.alias, "Quiet Beacon");
    }

    #[test]
    fn restart_releases_the_port_before_switching_protocol() {
        let rt = Runtime::new().unwrap();
        let profile = tempfile::tempdir().unwrap();
        let mut port = 0;
        for secure in [false, true, false] {
            let (tx, _rx) = std::sync::mpsc::channel();
            let service = LocalSendService::start(
                &rt,
                LocalSendPrefs {
                    discovery_enabled: false,
                    receive_https: secure,
                    port,
                    ..Default::default()
                },
                profile.path().into(),
                tx,
                Default::default(),
            );
            assert!(service.http_listening, "{}", service.status_note);
            port = service.bound_port;
            rt.block_on(async {
                let target = LocalSendDevice {
                    alias: "Test".into(),
                    version: PROTOCOL_VERSION.into(),
                    device_model: None,
                    device_type: None,
                    fingerprint: service.fingerprint().to_owned(),
                    port,
                    protocol: if secure { "https" } else { "http" }.into(),
                    download: false,
                    ip: None,
                    last_seen: None,
                };
                let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
                let mut stream = transport::connect(addr, &target).await.unwrap();
                stream
                    .write_all(b"GET /api/localsend/v2/info HTTP/1.1\r\nHost: localhost\r\n\r\n")
                    .await
                    .unwrap();
                stream.flush().await.unwrap();
                let response = transport::response(&mut *stream, true).await.unwrap();
                let info: InfoDto = serde_json::from_slice(&response).unwrap();
                assert_eq!(info.fingerprint, target.fingerprint);
                drop(stream);
                let stop = service.stop();
                timeout(Duration::from_secs(3), stop.closed())
                    .await
                    .unwrap();
            });
        }
    }

    #[test]
    fn local_api_rejects_bad_pin_then_accepts_a_link_and_file() {
        test_upload(false);
        test_upload(true);
    }

    fn test_upload(secure: bool) {
        Runtime::new().unwrap().block_on(async {
            let (fp, server_tls) = if secure {
                let (fp, tls) = transport::listener().unwrap();
                (fp, Some(tls))
            } else {
                ("test".into(), None)
            };
            let profile = tempfile::tempdir().unwrap();
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
            let SocketAddr::V4(addr) = listener.local_addr().unwrap() else {
                unreachable!()
            };
            let (tx, rx) = std::sync::mpsc::channel();
            let shared = Arc::new(Mutex::new(SharedServerState {
                prefs: LocalSendPrefs {
                    receive_https: secure,
                    receive_pin: Some("3412".into()),
                    quick_save: QuickSaveMode::Always,
                    save_to_history: false,
                    ..Default::default()
                },
                fingerprint: fp.clone(),
                profile_root: profile.path().into(),
                sessions: HashMap::new(),
                logs: VecDeque::new(),
            }));
            let server = tokio::spawn(async move {
                for _ in 0..4 {
                    let (socket, peer) = listener.accept().await.unwrap();
                    handle_v2_connection(
                        transport::accept(socket, server_tls.clone()).await.unwrap(),
                        peer,
                        shared.clone(),
                        tx.clone(),
                        Default::default(),
                    )
                    .await
                    .unwrap();
                }
            });
            let to = LocalSendDevice {
                alias: "Test".into(),
                version: "2.1".into(),
                device_model: None,
                device_type: None,
                fingerprint: fp,
                port: addr.port(),
                protocol: if secure { "https" } else { "http" }.into(),
                download: false,
                ip: None,
                last_seen: None,
            };
            let mut meta = HashMap::new();
            let mut data = HashMap::new();
            for (id, mime, bytes) in [
                ("link", "text/plain", b"https://example.org".to_vec()),
                ("file", "application/octet-stream", vec![55; 150000]),
            ] {
                meta.insert(
                    id.to_owned(),
                    FileMetaDto {
                        id: id.into(),
                        file_name: format!("{id}.bin"),
                        size: bytes.len() as u64,
                        file_type: mime.into(),
                        sha256: None,
                        preview: (id == "link").then(|| "https://example.org".to_owned()),
                    },
                );
                data.insert(id.to_owned(), UploadSource::Bytes(bytes));
            }
            assert!(
                upload_to_peer(addr, &to, &to, &meta, &data, Some("0000"))
                    .await
                    .unwrap_err()
                    .to_string()
                    .contains("PIN")
            );
            assert!(rx.try_recv().is_err());
            assert_eq!(
                upload_to_peer(addr, &to, &to, &meta, &data, Some("3412"))
                    .await
                    .unwrap(),
                2
            );
            server.await.unwrap();
            let mut seen = 0;
            for event in rx.try_iter() {
                if let LocalSendEvent::ReceivedItem { path, title, .. } = event {
                    if let Some(path) = path {
                        assert_eq!(std::fs::read(path).unwrap(), vec![55; 150000]);
                    } else {
                        assert_eq!(title, "https://example.org");
                    }
                    seen += 1;
                }
            }
            assert_eq!(seen, 2);
        });
    }
}
