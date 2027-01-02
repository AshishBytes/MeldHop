use std::{
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

use anyhow::{Context, Result};
use eframe::egui;
use meldhop_protocol::{FolderListing, Peer, RemoteRoot, SHARE_PORT, Share};
use meldhop_transfer::{
    ProgressCallback,
    trusted::{self, Identity, IncomingShare, Pairing},
};
use tokio::{runtime::Runtime, sync::oneshot, time::timeout};

use crate::storage;

static NEXT_TRANSFER_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportKind {
    Hotspot,
    LocalWifi,
    LocalNetwork,
}

impl TransportKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Hotspot => "Hotspot",
            Self::LocalWifi => "Local Wi-Fi",
            Self::LocalNetwork => "Local network",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LocalInterface {
    pub name: String,
    pub ip: Ipv4Addr,
    pub likely_hotspot: bool,
}

pub fn is_virtual_interface_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "vethernet",
        "wsl",
        "hyper-v",
        "docker",
        "vmware",
        "vmnet",
        "virtualbox",
        "vbox",
        "virtual switch",
        "npcap",
        "loopback",
        "teredo",
        "isatap",
        "tailscale",
        "zerotier",
        "wireguard",
        "wintun",
        "tap-",
        "tun",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

impl LocalInterface {
    pub fn is_virtual(&self) -> bool {
        is_virtual_interface_name(&self.name)
    }

    pub fn kind_label(&self) -> &'static str {
        if self.is_virtual() {
            "Virtual"
        } else if self.likely_hotspot {
            "Hotspot"
        } else {
            "Wi-Fi/LAN"
        }
    }
}

pub fn rank_interfaces(ifaces: &mut [LocalInterface]) {
    ifaces.sort_by(|a, b| {
        let score = |i: &LocalInterface| -> u8 {
            if i.is_virtual() {
                2
            } else {
                let lower = i.name.to_ascii_lowercase();
                if i.likely_hotspot
                    || lower.contains("wi-fi")
                    || lower.contains("wlan")
                    || lower.contains("wireless")
                {
                    0
                } else {
                    1
                }
            }
        };
        score(a)
            .cmp(&score(b))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.ip.cmp(&b.ip))
    });
}

pub fn preferred_pair_ip(ifaces: &[LocalInterface]) -> Option<Ipv4Addr> {
    ifaces
        .iter()
        .find(|i| !i.is_virtual())
        .or_else(|| ifaces.first())
        .map(|i| i.ip)
}

pub fn local_interfaces() -> Vec<LocalInterface> {
    let mut out = Vec::new();
    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        for iface in ifaces {
            if let if_addrs::IfAddr::V4(v4) = iface.addr {
                let ip = v4.ip;
                if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() {
                    continue;
                }
                let oct = ip.octets();
                let name_lower = iface.name.to_ascii_lowercase();
                let likely_hotspot = !is_virtual_interface_name(&iface.name)
                    && ((oct[0] == 192 && oct[1] == 168 && (oct[2] == 43 || oct[2] == 137))
                        || name_lower.contains("local area connection*")
                        || name_lower.contains("wi-fi direct")
                        || name_lower.contains("hotspot"));
                out.push(LocalInterface {
                    name: iface.name,
                    ip,
                    likely_hotspot,
                });
            }
        }
    }
    rank_interfaces(&mut out);
    out
}

pub fn classify_transport(peer_ip: Ipv4Addr) -> TransportKind {
    let oct = peer_ip.octets();
    let ifaces = local_interfaces();
    for iface in &ifaces {
        let local_oct = iface.ip.octets();
        if local_oct[0] == oct[0] && local_oct[1] == oct[1] && local_oct[2] == oct[2] {
            if iface.likely_hotspot
                || (oct[0] == 192 && oct[1] == 168 && (oct[2] == 43 || oct[2] == 137))
                || (oct[0] == 172 && oct[1] == 20 && oct[2] == 10)
            {
                return TransportKind::Hotspot;
            }
            let name_lower = iface.name.to_ascii_lowercase();
            if (name_lower.contains("wi-fi") || name_lower.contains("wlan"))
                && oct[3] == 1
                && oct[0] == 192
                && oct[1] == 168
                && oct[2] != 0
                && oct[2] != 1
            {
                return TransportKind::Hotspot;
            }
            if name_lower.contains("wi-fi")
                || name_lower.contains("wlan")
                || name_lower.contains("wireless")
            {
                return TransportKind::LocalWifi;
            }
        }
    }
    if oct[0] == 192 && oct[1] == 168 && (oct[2] == 43 || oct[2] == 137) {
        TransportKind::Hotspot
    } else {
        TransportKind::LocalNetwork
    }
}

pub enum AppEvent {
    Qr(qrcode::QrCode),
    Approval(String, oneshot::Sender<bool>),
    Paired {
        peer: Peer,
        remote_ip: Option<Ipv4Addr>,
    },
    Listening,
    Backup(String, bool),
    Control(meldhop_protocol::Action, oneshot::Sender<bool>),
    ControlSessionRequest(String, oneshot::Sender<bool>),
    ControlPowerConfirm(String, oneshot::Sender<bool>),
    RemoteFeedback {
        session_id: String,
        message: String,
        ended: bool,
    },
    RemoteClientSession {
        request: u64,
        session_id: Option<String>,
        message: String,
    },
    RemoteScreenFrame(String, meldhop_protocol::ScreenFrame),
    RemoteControlChanged,
    DeviceResponse(String),
    PhoneStatus(String),
    PeerReachable {
        ip: Ipv4Addr,
        rtt_ms: Option<u64>,
        transport: TransportKind,
    },
    PeerFeatures(meldhop_protocol::Features),
    PeerUnreachable(String),
    InboxUpdated,
    ClipboardArrived(String),
    ClipboardImageArrived {
        path: PathBuf,
    },
    ClipboardUpdated,
    DownloadsUpdated,
    ManagedDownloadFinished {
        id: i64,
        error: Option<String>,
    },
    TransferProgress {
        id: u64,
        inbox_id: Option<i64>,
        label: String,
        transferred: u64,
        total: u64,
    },
    TransferItemUpdated {
        inbox_id: i64,
        receipt: String,
        detail: Option<String>,
    },
    TransferFinished {
        id: u64,
        ok: bool,
        detail: String,
    },
    PhoneRoots(Vec<RemoteRoot>),
    PhoneFolder(FolderListing),
    PhoneBrowseError(String),
    FileOpStatus {
        ok: bool,
        message: String,
        refresh_root: Option<(String, Option<String>)>,
    },
    PhoneSummary(meldhop_protocol::PhoneSummaryPayload),
    SensitivePreviewResult {
        item_id: String,
        ok: bool,
        preview: String,
    },
    UpdateCheckResult(Result<Option<crate::updater::UpdateInfo>, String>),
    UpdateProgress {
        transferred: u64,
        total: u64,
    },
    UpdateDownloadFinished(Result<crate::updater::VerifiedUpdate, String>),
    Error(String),
    ShareError(String),
}

#[derive(Clone)]
pub struct Events(pub mpsc::Sender<AppEvent>, pub egui::Context);

impl Events {
    pub fn send(&self, event: AppEvent) {
        let _ = self.0.send(event);
        self.1.request_repaint();
    }
}

pub fn spawn_pairing(
    runtime: &Runtime,
    address: Ipv4Addr,
    events: Events,
) -> tokio::task::JoinHandle<()> {
    runtime.spawn(async move {
        let result = async {
            let identity: Identity =
                storage::read_credential("identity")?.context("missing PC identity")?;
            let pairing = Pairing::bind(&identity, address)?;
            let payload = format!(
                "meldhop-pair:{}",
                serde_json::to_string(&pairing.invitation)?
            );
            events.send(AppEvent::Qr(qrcode::QrCode::new(payload)?));
            let (peer, reply) = pairing.request().await?;
            let remote_ip = match reply.peer_address() {
                SocketAddr::V4(v4) => Some(*v4.ip()),
                SocketAddr::V6(_) => None,
            };
            let (approve, decision) = oneshot::channel();
            events.send(AppEvent::Approval(peer.name.clone(), approve));
            let approved = timeout(Duration::from_secs(60), decision).await??;
            anyhow::ensure!(approved, "Pairing declined.");
            storage::enroll(&peer)?;
            if let Some(ip) = remote_ip {
                storage::remember_ip(&peer, ip);
            }
            let receipt = reply.approve(&identity.peer.name).await;
            events.send(AppEvent::Paired { peer, remote_ip });
            receipt
        }
        .await;
        if let Err(error) = result {
            events.send(AppEvent::Error(format!("{error:#}")));
        }
    })
}

pub fn spawn_listener(
    runtime: &Runtime,
    peer: Peer,
    root: PathBuf,
    events: Events,
) -> tokio::task::JoinHandle<()> {
    runtime.spawn(async move {
        let result = async {
            let identity: Identity =
                storage::read_credential("identity")?.context("missing PC identity")?;
            let address = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, SHARE_PORT);
            let peers = Arc::new(storage::profiles()?);
            let mut attempts = 0;
            let listener = loop {
                match trusted::trusted_group(&identity, &peers, address) {
                    Ok(listener) => break listener,
                    Err(error) if error.chain().any(|cause| cause.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::AddrInUse)) => {
                        attempts += 1;
                        if attempts == 6 {
                            anyhow::bail!("Cannot receive on UDP {SHARE_PORT}. Close any other MeldHop instance, then reconnect.");
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                    }
                    Err(error) => return Err(error),
                }
            };
            let _discovery = trusted::advertise(&identity.peer, SHARE_PORT).ok();
            events.send(AppEvent::Listening);
            let mut workers = tokio::task::JoinSet::new();
            while let Some(connection) = listener.accept().await {
                while workers.try_join_next().is_some() {}
                if workers.len() >= 16 {
                    connection.refuse();
                    continue;
                }
                let peers = peers.clone();
                let active = peer.certificate.clone();
                let root_c = root.clone();
                let events_c = events.clone();
                workers.spawn(async move {
                    if let Ok((share, peer_c)) =
                        IncomingShare::accept_group(connection, &peers).await
                    {
                        if peer_c.certificate != active {
                            // Keep inactive chats isolated from the active UI and system clipboard.
                            if let Ok(base) = storage::app_root()
                                && let Ok(path) = storage::profile_dir(&base, &peer_c)
                            {
                                let (tx, _) = mpsc::channel();
                                let _ = handle_share(
                                    share,
                                    &peer_c,
                                    &path,
                                    &Events(tx, events_c.1.clone()),
                                )
                                .await;
                            }
                            return;
                        }
                        if let SocketAddr::V4(v4) = share.remote_address() {
                            let ip = *v4.ip();
                            storage::remember_ip(&peer_c, ip);
                            events_c.send(AppEvent::PeerReachable {
                                ip,
                                rtt_ms: None,
                                transport: classify_transport(ip),
                            });
                        }
                        if let Err(error) = handle_share(share, &peer_c, &root_c, &events_c).await {
                            events_c
                                .send(AppEvent::ShareError(format!("Receive failed. {error:#}")));
                        }
                    }
                });
            }
            Ok::<_, anyhow::Error>(())
        }
        .await;
        if let Err(error) = result {
            events.send(AppEvent::Error(format!("{error:#}")));
        }
    })
}

fn command_response(result: Result<String>) -> serde_json::Value {
    serde_json::json!({"ok":result.is_ok(),"message":result.unwrap_or_else(|e|e.to_string())})
}

#[test]
fn command_failure_is_not_a_receipt() {
    assert_eq!(
        command_response(Err(anyhow::anyhow!("denied")))["ok"],
        false
    );
    assert_eq!(command_response(Ok("sent".into()))["ok"], true);
}

async fn handle_share(
    share: IncomingShare,
    peer: &Peer,
    root: &Path,
    events: &Events,
) -> Result<()> {
    match &share.item {
        Share::Capabilities => {
            let db = storage::open_db(root)?;
            let perms = storage::read_peer_permissions(&db)?;
            share
                .receive(None)
                .await?
                .send_json(&meldhop_protocol::Features {
                    resume_v1: true,
                    browse: perms.allow_browse,
                    browse_write: perms.allow_browse && perms.allow_browse_write,
                    media: perms.allow_media_controls,
                    remote_control: perms.allow_remote_control,
                    backfill_v1: true,
                    clipboard_image: true,
                    sync_v2: true,
                    download_partial:true,
                    ..Default::default()
                })
                .await
        }
        Share::DeviceAction{action}=>{
            let action=*action;
            let reply=share.receive(None).await?;
            let db = storage::open_db(root)?;
            let perms = storage::read_peer_permissions(&db)?;
            if !perms.allow_media_controls {
                return reply.send_json(&serde_json::json!({"ok":false,"message":"Denied: controls disabled for this device"})).await;
            }
            let (tx,rx)=oneshot::channel();
            events.send(AppEvent::Control(action,tx));
            let approved=matches!(timeout(Duration::from_secs(12),rx).await,Ok(Ok(true)));
            let result=if approved && reply.connected() && storage::read_peer_permissions(&db)?.allow_media_controls {
                crate::device::dispatch(action).map(|_|"Dispatched on PC".to_string())
            } else {Err(anyhow::anyhow!("Denied or expired"))};
            reply.send_json(&command_response(result)).await
        }
        Share::StartControlSession => {
            let reply = share.receive(None).await?;
            let db = storage::open_db(root)?;
            let perms = storage::read_peer_permissions(&db)?;
            if !perms.allow_remote_control {
                return reply
                    .send_json(&serde_json::json!({
                        "approved": false,
                        "session_id": serde_json::Value::Null,
                        "message": "Enable 'Allow interactive remote control sessions' on this PC first."
                    }))
                    .await;
            }
            let (tx, rx) = oneshot::channel();
            events.send(AppEvent::ControlSessionRequest(peer.name.clone(), tx));
            let approved = matches!(timeout(Duration::from_secs(15), rx).await, Ok(Ok(true)));
            if approved && reply.connected() {
                let sid = crate::device::approve_session(peer);
                events.send(AppEvent::RemoteControlChanged);
                reply
                    .send_json(&serde_json::json!({
                        "approved": true,
                        "session_id": sid,
                        "message": "Remote session approved on PC."
                    }))
                    .await
            } else {
                reply
                    .send_json(&serde_json::json!({
                        "approved": false,
                        "session_id": serde_json::Value::Null,
                        "message": "Remote session request denied or expired."
                    }))
                    .await
            }
        }
        Share::EndControlSession { session_id } => {
            let sid = session_id.clone();
            let reply = share.receive(None).await?;
            crate::device::revoke_session_if_matching(peer, &sid);
            events.send(AppEvent::RemoteControlChanged);
            reply
                .send_json(&serde_json::json!({"ok": true, "message": "Ended"}))
                .await
        }
        Share::ControlInput { session_id, command } => {
            let sid = session_id.clone();
            let cmd = command.clone();
            let reply = share.receive(None).await?;
            let db = storage::open_db(root)?;
            let perms = storage::read_peer_permissions(&db)?;
            if !perms.allow_remote_control || !crate::device::is_valid_session(&sid, peer) {
                crate::device::revoke_session_if_matching(peer, &sid);
                events.send(AppEvent::RemoteControlChanged);
                return reply
                    .send_json(&serde_json::json!({"ok": false, "message": "Session inactive or revoked"}))
                    .await;
            }
            if let meldhop_protocol::ControlCommand::PowerAction { op } = &cmd {
                let (tx, rx) = oneshot::channel();
                events.send(AppEvent::ControlPowerConfirm(op.clone(), tx));
                let confirmed = matches!(timeout(Duration::from_secs(15), rx).await, Ok(Ok(true)));
                if !confirmed || !reply.connected() || !crate::device::is_valid_session(&sid, peer) {
                    return reply
                        .send_json(&serde_json::json!({"ok": false, "message": "Power action denied or expired"}))
                        .await;
                }
            }
            if !reply.connected() || !storage::read_peer_permissions(&db)?.allow_remote_control || !crate::device::is_valid_session(&sid,peer) {
                return reply.send_json(&serde_json::json!({"ok":false,"message":"Session revoked"})).await;
            }
            let result = crate::device::execute_control_command(&cmd,&crate::device::Win32PowerExecutor);
            reply.send_json(&command_response(result)).await
        }
        Share::ScreenPreviewRequest { session_id } => {
            let sid = session_id.clone();
            let reply = share.receive(None).await?;
            let db = storage::open_db(root)?;
            let perms = storage::read_peer_permissions(&db)?;
            if !perms.allow_remote_control || !crate::device::is_valid_session(&sid, peer) {
                return reply
                    .send_json(&meldhop_protocol::ScreenFrame {
                        ok: false,
                        width: 0,
                        height: 0,
                        jpeg_base64: String::new(),
                        message: "Session inactive or revoked".into(),
                    })
                    .await;
            }
            let frame = tokio::task::spawn_blocking(crate::device::capture_screen_frame).await??;
            anyhow::ensure!(
                reply.connected() && storage::read_peer_permissions(&db)?.allow_remote_control
                    && crate::device::is_valid_session(&sid, peer),
                "Session revoked"
            );
            reply.send_json(&frame).await
        }
        Share::Stream{manifest}=>{
            let manifest=manifest.clone();
            let published=share.receive_recoverable(&root.join("files").join("streams"),None).await?;
            let db=storage::open_db(root)?;
            {let tx=db.unchecked_transaction()?;
            if !tx.query_row("SELECT EXISTS(SELECT 1 FROM inbox WHERE file=?1 AND direction='received')",[published.path.to_string_lossy()],|r|r.get::<_,bool>(0))?{
                storage::insert_inbox_item(&tx,&manifest.name,&peer.name,Some(&published.path),"file","received",Some(manifest.size as i64),"delivered")?;
            }
            tx.commit()?;}
            events.send(AppEvent::InboxUpdated);
            published.reply.confirm().await
        }
        Share::Probe => share.receive(None).await?.confirm().await,
        Share::Text { text } => {
            let text = text.clone();
            let reply = share.receive(None).await?;
            let db = storage::open_db(root)?;
            storage::insert_inbox_item(
                &db,
                &text,
                &peer.name,
                None,
                "text",
                "received",
                Some(text.len() as i64),
                "delivered",
            )?;
            events.send(AppEvent::InboxUpdated);
            reply.confirm().await
        }
        Share::SyncText { msg_id, text } => {
            let msg_id = msg_id.clone();
            let text = text.clone();
            let reply = share.receive(None).await?;
            let db = storage::open_db(root)?;
            storage::insert_inbox_item_with_msg_id(
                &db,
                &text,
                &peer.name,
                None,
                "text",
                "received",
                Some(text.len() as i64),
                "delivered",
                Some(&msg_id),
            )?;
            events.send(AppEvent::InboxUpdated);
            reply.confirm().await
        }
        Share::BackfillMessages { limit } => {
            let limit = (*limit).min(200);
            let reply = share.receive(None).await?;
            let db = storage::open_db(root)?;
            let msgs = storage::list_backfill_messages(&db, limit)?;
            reply.send_json(&msgs).await
        }
        Share::Clipboard { text } => {
            let text = text.clone();
            let reply = share.receive(None).await?;
            let db = storage::open_db(root)?;
            storage::insert_clipboard(&db, "received", &text, &peer.name)?;
            storage::insert_inbox_item(
                &db,
                &text,
                &peer.name,
                None,
                "clipboard",
                "received",
                Some(text.len() as i64),
                "delivered",
            )?;
            events.send(AppEvent::ClipboardArrived(text));
            events.send(AppEvent::ClipboardUpdated);
            events.send(AppEvent::InboxUpdated);
            reply.confirm().await
        }
        Share::ClipboardImage { name, sha256_hex } => {
            let display_name = name.clone();
            let expected_hash = sha256_hex.clone();
            let (dir, dest) =
                storage::unique_file_destination(&root.join("files").join("clipboard"), &display_name)?;
            let reply = share.receive(Some(&dest)).await?;
            let actual_hash = meldhop_transfer::sha256_file_hex(&dest)?;
            if actual_hash != expected_hash {
                let _ = std::fs::remove_file(&dest);
                anyhow::bail!("clipboard image digest mismatch");
            }
            let size = std::fs::metadata(&dest).map(|m| m.len() as i64).ok();
            let db = storage::open_db(root)?;
            let label = format!("Image · {display_name}");
            storage::insert_clipboard_with_file(&db, "received", &label, &peer.name, Some(&dest))?;
            storage::insert_inbox_item(
                &db,
                &display_name,
                &peer.name,
                Some(&dest),
                "clipboard",
                "received",
                size,
                "delivered",
            )?;
            let _ = dir.keep();
            events.send(AppEvent::ClipboardImageArrived { path: dest });
            events.send(AppEvent::ClipboardUpdated);
            events.send(AppEvent::InboxUpdated);
            reply.confirm().await
        }
        Share::DownloadPartial {..} => {
            let offer=share.item.clone();
            let stage=tempfile::tempdir_in(root)?;
            let reply=share.receive(Some(&stage.path().join("content.part"))).await?;
            let root=root.to_path_buf();
            let name=peer.name.clone();
            tokio::task::spawn_blocking(move || crate::download_manager::import_partial(&root,&name,&offer,&stage)).await??;
            events.send(AppEvent::DownloadsUpdated);
            events.send(AppEvent::InboxUpdated);
            reply.confirm().await
        }
        Share::DownloadHandoff {
            url,
            filename,
            bytes_done,
            total_bytes,
            resumable,
        } => {
            let url = url.clone();
            let filename = filename.clone();
            let bytes_done = *bytes_done as i64;
            let total_bytes = total_bytes.map(|v| v as i64);
            let resumable = *resumable;
            let reply = share.receive(None).await?;
            let db = storage::open_db(root)?;
            storage::insert_download_handoff(
                &db,
                "received",
                &url,
                filename.as_deref(),
                bytes_done,
                total_bytes,
                resumable,
                "received_handoff",
            )?;
            let title = filename
                .as_deref()
                .map(|n| format!("Download: {n} ({url})"))
                .unwrap_or_else(|| url.clone());
            storage::insert_inbox_item(
                &db,
                &title,
                &peer.name,
                None,
                "download",
                "received",
                total_bytes,
                "delivered",
            )?;
            events.send(AppEvent::DownloadsUpdated);
            events.send(AppEvent::InboxUpdated);
            reply.confirm().await
        }
        Share::File { name } => {
            let display_name = name.clone();
            let (dir, dest) = storage::unique_file_destination(&root.join("files"), &display_name)?;
            let tid = NEXT_TRANSFER_ID.fetch_add(1, Ordering::Relaxed);
            let ev_prog = events.clone();
            let label = format!("Receiving {display_name}");
            let label_p = label.clone();
            let progress: ProgressCallback = Arc::new(move |done, total| {
                ev_prog.send(AppEvent::TransferProgress {
                    id: tid,
                    inbox_id: None,
                    label: label_p.clone(),
                    transferred: done,
                    total,
                });
            });
            let reply = share
                .receive_with_progress(Some(&dest), None, Some(progress))
                .await?;
            let size = std::fs::metadata(&dest).map(|m| m.len() as i64).ok();
            let db = storage::open_db(root)?;
            storage::insert_inbox_item(
                &db,
                &display_name,
                &peer.name,
                Some(&dest),
                "file",
                "received",
                size,
                "delivered",
            )?;
            let _ = dir.keep();
            events.send(AppEvent::InboxUpdated);
            events.send(AppEvent::TransferFinished {
                id: tid,
                ok: true,
                detail: format!("Saved {display_name}"),
            });
            reply.confirm().await
        }
        Share::ListRoots=>{
            let reply=share.receive(None).await?;
            let db=storage::open_db(root)?;
            anyhow::ensure!(storage::read_peer_permissions(&db)?.allow_browse, "Folder browsing is disabled for this device");
            let roots=crate::roots::roots(&db)?;
            reply.send_json(&roots).await
        }
        Share::ListFolder{root_id,folder_id}=>{
            let db=storage::open_db(root)?;
            anyhow::ensure!(storage::read_peer_permissions(&db)?.allow_browse, "Folder browsing is disabled for this device");
            let listing=crate::roots::list(&db,root_id,folder_id.as_deref())?;
            share.receive(None).await?.send_json(&listing).await
        }
        Share::FileDigest { root_id, file_id } => {
            let root_id = root_id.clone();
            let file_id = file_id.clone();
            let reply = share.receive(None).await?;
            let db = storage::open_db(root)?;
            anyhow::ensure!(
                storage::read_peer_permissions(&db)?.allow_browse,
                "Folder browsing is disabled for this device"
            );
            let path = crate::roots::resolve(&db, &root_id, Some(&file_id))?;
            anyhow::ensure!(path.is_file(), "Target is not a regular file");
            let digest = meldhop_transfer::sha256_file_hex(&path)?;
            reply.send_json(&digest).await
        }
        Share::PullFile{root_id,file_id}=>{
            let root_id=root_id.clone();
            let file_id=file_id.clone();
            let reply=share.receive(None).await?;
            let db=storage::open_db(root)?;
            anyhow::ensure!(storage::read_peer_permissions(&db)?.allow_browse, "Folder browsing is disabled for this device");
            let path=crate::roots::resolve(&db,&root_id,Some(&file_id))?;
            let cancel=Arc::new(AtomicBool::new(false));
            let mut sending=std::pin::pin!(reply.send_file_stream(&path,Some(&cancel),None));
            loop{
                tokio::select!{
                    result=&mut sending=>return result.map(|_|()),
                    _=tokio::time::sleep(Duration::from_millis(200))=>{
                        let allowed = storage::read_peer_permissions(&db).map(|p| p.allow_browse).unwrap_or(false);
                        if !allowed || crate::roots::resolve(&db,&root_id,Some(&file_id)).as_ref().ok()!=Some(&path){
                            cancel.store(true,Ordering::Relaxed);
                            anyhow::bail!("Folder access revoked");
                        }
                    }
                }
            }
        }
        Share::PullFileRange { root_id, file_id, offset } => {
            let root_id = root_id.clone();
            let file_id = file_id.clone();
            let offset = *offset;
            let reply = share.receive(None).await?;
            let db = storage::open_db(root)?;
            anyhow::ensure!(storage::read_peer_permissions(&db)?.allow_browse, "Folder browsing is disabled for this device");
            let path = crate::roots::resolve(&db, &root_id, Some(&file_id))?;
            let cancel = Arc::new(AtomicBool::new(false));
            let mut sending = std::pin::pin!(reply.send_file_range(&path, offset, Some(&cancel), None));
            loop {
                tokio::select! {
                    result = &mut sending => return result.map(|_| ()),
                    _ = tokio::time::sleep(Duration::from_millis(200)) => {
                        let allowed = storage::read_peer_permissions(&db).map(|p| p.allow_browse).unwrap_or(false);
                        if !allowed || crate::roots::resolve(&db, &root_id, Some(&file_id)).as_ref().ok() != Some(&path) {
                            cancel.store(true, Ordering::Relaxed);
                            anyhow::bail!("Folder access revoked");
                        }
                    }
                }
            }
        }
        Share::UploadFile { root_id, folder_id, name } => {
            let db = storage::open_db(root)?;
            anyhow::ensure!(storage::read_peer_permissions(&db)?.allow_browse, "Folder browsing is disabled for this device");
            let dest = crate::roots::prepare_upload_destination(&db, root_id, folder_id.as_deref(), name)?;
            let reply = share.receive(Some(&dest)).await?;
            reply.confirm().await
        }
        Share::CreateFolder { root_id, folder_id, name } => {
            let db = storage::open_db(root)?;
            anyhow::ensure!(storage::read_peer_permissions(&db)?.allow_browse, "Folder browsing is disabled for this device");
            let entry = crate::roots::create_folder(&db, root_id, folder_id.as_deref(), name)?;
            share.receive(None).await?.send_json(&entry).await
        }
        Share::RenameEntry { root_id, entry_id, new_name } => {
            let db = storage::open_db(root)?;
            anyhow::ensure!(storage::read_peer_permissions(&db)?.allow_browse, "Folder browsing is disabled for this device");
            let entry = crate::roots::rename_entry(&db, root_id, entry_id, new_name)?;
            share.receive(None).await?.send_json(&entry).await
        }
        Share::MoveEntry { root_id, entry_id, target_folder_id } => {
            let db = storage::open_db(root)?;
            anyhow::ensure!(storage::read_peer_permissions(&db)?.allow_browse, "Folder browsing is disabled for this device");
            let entry = crate::roots::move_entry(&db, root_id, entry_id, target_folder_id.as_deref())?;
            share.receive(None).await?.send_json(&entry).await
        }
        Share::DeleteEntry { root_id, entry_id } => {
            let db = storage::open_db(root)?;
            anyhow::ensure!(storage::read_peer_permissions(&db)?.allow_browse, "Folder browsing is disabled for this device");
            crate::roots::delete_entry(&db, root_id, entry_id)?;
            share.receive(None).await?.send_json(&serde_json::json!({"ok": true, "message": "Deleted"})).await
        }
        Share::PhoneIntegrationSync | Share::RequestSensitivePreview { .. } | Share::PhoneSetDnd { .. } | Share::PhoneSendSms { .. } => {
            share.receive(None).await?.send_json(&serde_json::json!({"ok": false, "message": "Phone integration host runs on Android."})).await
        }
    }
}

pub fn spawn_probe(runtime: &Runtime, peer: Peer, hint_ip: Option<Ipv4Addr>, events: Events) {
    runtime.spawn(async move {
        let res = async {
            let identity: Identity =
                storage::read_credential("identity")?.context("missing PC identity")?;
            trusted::probe_peer(&identity, &peer, hint_ip).await
        }
        .await;
        match res {
            Ok((addr, rtt_ms)) => {
                if let SocketAddr::V4(v4) = addr {
                    let ip = *v4.ip();
                    storage::remember_ip(&peer,ip);
                    events.send(AppEvent::PeerReachable {
                        ip,
                        rtt_ms: Some(rtt_ms),
                        transport: classify_transport(ip),
                    });
                    if let Ok(Some(identity)) = storage::read_credential::<Identity>("identity")
                        && let Ok(features) = trusted::query::<meldhop_protocol::Features>(
                            &identity,
                            &peer,
                            Some(ip),
                            &Share::Capabilities,
                        )
                        .await
                    {
                        let want_backfill = features.backfill_v1;
                        events.send(AppEvent::PeerFeatures(features));
                        if want_backfill
                            && let Ok(msgs) = trusted::query::<Vec<meldhop_protocol::SyncMessage>>(
                                &identity,
                                &peer,
                                Some(ip),
                                &Share::BackfillMessages { limit: 100 },
                            )
                            .await
                            && let Ok(base) = storage::app_root()
                            && let Ok(dir) = storage::profile_dir(&base, &peer)
                            && let Ok(db) = storage::open_db(&dir)
                            && matches!(storage::merge_backfill_messages(&db, &peer.name, &msgs), Ok(n) if n > 0)
                        {
                            events.send(AppEvent::InboxUpdated);
                        }
                    } else {
                        events.send(AppEvent::PeerFeatures(Default::default()));
                    }
                }
            }
            Err(err) => {
                crate::device::revoke_session();
                events.send(AppEvent::RemoteControlChanged);
                events.send(AppEvent::PeerUnreachable(format!("{err:#}")));
            }
        }
    });
}

pub fn spawn_send_files(
    runtime: &Runtime,
    peer: Peer,
    hint_ip: Option<Ipv4Addr>,
    files: Vec<(i64, String, PathBuf)>,
    root: PathBuf,
    events: Events,
) -> (u64, Arc<AtomicBool>) {
    let tid = NEXT_TRANSFER_ID.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_c = cancel.clone();
    runtime.spawn(async move {
        let mut delivered_count = 0usize;
        let res = async {
            let identity: Identity =
                storage::read_credential("identity")?.context("missing PC identity")?;
            let total_files = files.len();
            for (idx, (inbox_id, name, path)) in files.iter().enumerate() {
                let inbox_id = *inbox_id;
                let label = if total_files > 1 {
                    format!("Sending {name} ({}/{total_files})", idx + 1)
                } else {
                    format!("Sending {name}")
                };
                let ev_p = events.clone();
                let label_p = label.clone();
                let awaiting_sent = Arc::new(AtomicBool::new(false));
                let root_p = root.clone();
                let progress: ProgressCallback = Arc::new(move |done, total| {
                    ev_p.send(AppEvent::TransferProgress {
                        id: tid,
                        inbox_id: Some(inbox_id),
                        label: label_p.clone(),
                        transferred: done,
                        total,
                    });
                    if total > 0 && done >= total && !awaiting_sent.swap(true, Ordering::Relaxed) {
                        if let Ok(db) = storage::open_db(&root_p) {
                            let _ = storage::update_inbox_receipt(
                                &db,
                                inbox_id,
                                "awaiting_confirmation",
                                None,
                            );
                        }
                        ev_p.send(AppEvent::TransferItemUpdated {
                            inbox_id,
                            receipt: "awaiting_confirmation".into(),
                            detail: None,
                        });
                    }
                });
                let ticket = root.join("tickets").join(inbox_id.to_string());
                let remote = trusted::send_recoverable(
                    &identity,
                    &peer,
                    path,
                    name,
                    &ticket,
                    hint_ip,
                    Some(&cancel_c),
                    Some(progress),
                )
                .await?;
                if let SocketAddr::V4(v4) = remote {
                    let ip = *v4.ip();
                    storage::remember_ip(&peer, ip);
                    events.send(AppEvent::PeerReachable {
                        ip,
                        rtt_ms: None,
                        transport: classify_transport(ip),
                    });
                }
                let db = storage::open_db(&root)?;
                storage::update_inbox_receipt(&db, inbox_id, "delivered", None)?;
                let _ = std::fs::remove_file(&ticket);
                delivered_count += 1;
                events.send(AppEvent::TransferItemUpdated {
                    inbox_id,
                    receipt: "delivered".into(),
                    detail: None,
                });
                events.send(AppEvent::InboxUpdated);
            }
            Ok::<_, anyhow::Error>(())
        }
        .await;
        match res {
            Ok(()) => events.send(AppEvent::TransferFinished {
                id: tid,
                ok: true,
                detail: "Delivered".into(),
            }),
            Err(err) => {
                let detail = if cancel_c.load(Ordering::Relaxed) {
                    "Transfer cancelled.".to_string()
                } else {
                    format!("{err:#}")
                };
                if let Ok(db) = storage::open_db(&root) {
                    for (inbox_id, _, _) in &files[delivered_count..] {
                        let _ =
                            storage::update_inbox_receipt(&db, *inbox_id, "failed", Some(&detail));
                        events.send(AppEvent::TransferItemUpdated {
                            inbox_id: *inbox_id,
                            receipt: "failed".into(),
                            detail: Some(detail.clone()),
                        });
                    }
                }
                events.send(AppEvent::InboxUpdated);
                events.send(AppEvent::TransferFinished {
                    id: tid,
                    ok: false,
                    detail,
                });
            }
        }
    });
    (tid, cancel)
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_send_item_with_source(
    runtime: &Runtime,
    peer: Peer,
    hint_ip: Option<Ipv4Addr>,
    item: Share,
    source: Option<PathBuf>,
    inbox_id: Option<i64>,
    root: PathBuf,
    events: Events,
) -> (u64, Arc<AtomicBool>) {
    let tid = NEXT_TRANSFER_ID.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_c = cancel.clone();
    runtime.spawn(async move {
        let res = async {
            let identity: Identity =
                storage::read_credential("identity")?.context("missing PC identity")?;
            let remote = trusted::share_with_options(
                &identity,
                &peer,
                &item,
                source.as_deref(),
                hint_ip,
                Some(&cancel_c),
                None,
            )
            .await?;
            if let SocketAddr::V4(v4) = remote {
                let ip = *v4.ip();
                storage::remember_ip(&peer, ip);
                events.send(AppEvent::PeerReachable {
                    ip,
                    rtt_ms: None,
                    transport: classify_transport(ip),
                });
            }
            let db = storage::open_db(&root)?;
            match &item {
                Share::Text { .. } | Share::SyncText { .. } | Share::DownloadPartial { .. } => {
                    if let Some(id) = inbox_id {
                        storage::update_inbox_receipt(&db, id, "delivered", None)?;
                    }
                }
                Share::Clipboard { text } => {
                    storage::insert_clipboard(&db, "sent", text, &peer.name)?;
                    if let Some(id) = inbox_id {
                        storage::update_inbox_receipt(&db, id, "delivered", None)?;
                    }
                    events.send(AppEvent::ClipboardUpdated);
                }
                Share::ClipboardImage { name, .. } => {
                    storage::insert_clipboard_with_file(
                        &db,
                        "sent",
                        &format!("Image · {name}"),
                        &peer.name,
                        source.as_deref(),
                    )?;
                    if let Some(id) = inbox_id {
                        storage::update_inbox_receipt(&db, id, "delivered", None)?;
                    }
                    events.send(AppEvent::ClipboardUpdated);
                }
                Share::DownloadHandoff {
                    url,
                    filename,
                    bytes_done,
                    total_bytes,
                    resumable,
                } => {
                    storage::insert_download_handoff(
                        &db,
                        "sent",
                        url,
                        filename.as_deref(),
                        *bytes_done as i64,
                        total_bytes.map(|v| v as i64),
                        *resumable,
                        "handed_off",
                    )?;
                    if let Some(id) = inbox_id {
                        storage::update_inbox_receipt(&db, id, "delivered", None)?;
                    }
                    events.send(AppEvent::DownloadsUpdated);
                }
                _ => {}
            }
            if let Some(id) = inbox_id {
                events.send(AppEvent::TransferItemUpdated {
                    inbox_id: id,
                    receipt: "delivered".into(),
                    detail: None,
                });
                events.send(AppEvent::InboxUpdated);
            }
            Ok::<_, anyhow::Error>(())
        }
        .await;
        match res {
            Ok(()) => events.send(AppEvent::TransferFinished {
                id: tid,
                ok: true,
                detail: "Delivered".into(),
            }),
            Err(err) => {
                let detail = if cancel_c.load(Ordering::Relaxed) {
                    "Transfer cancelled.".to_string()
                } else {
                    format!("{err:#}")
                };
                if let Some(id) = inbox_id {
                    if let Ok(db) = storage::open_db(&root) {
                        let _ = storage::update_inbox_receipt(&db, id, "failed", Some(&detail));
                    }
                    events.send(AppEvent::TransferItemUpdated {
                        inbox_id: id,
                        receipt: "failed".into(),
                        detail: Some(detail.clone()),
                    });
                    events.send(AppEvent::InboxUpdated);
                }
                events.send(AppEvent::TransferFinished {
                    id: tid,
                    ok: false,
                    detail,
                });
            }
        }
    });
    (tid, cancel)
}

pub fn spawn_list_roots(runtime: &Runtime, peer: Peer, hint_ip: Option<Ipv4Addr>, events: Events) {
    runtime.spawn(async move {
        let res = async {
            let identity: Identity =
                storage::read_credential("identity")?.context("missing PC identity")?;
            trusted::list_roots(&identity, &peer, hint_ip).await
        }
        .await;
        match res {
            Ok((roots, remote)) => {
                if let SocketAddr::V4(v4) = remote {
                    let ip = *v4.ip();
                    storage::remember_ip(&peer, ip);
                    events.send(AppEvent::PeerReachable {
                        ip,
                        rtt_ms: None,
                        transport: classify_transport(ip),
                    });
                }
                events.send(AppEvent::PhoneRoots(roots));
            }
            Err(err) => events.send(AppEvent::PhoneBrowseError(format!("{err:#}"))),
        }
    });
}

pub fn spawn_list_folder(
    runtime: &Runtime,
    peer: Peer,
    hint_ip: Option<Ipv4Addr>,
    root_id: String,
    folder_id: Option<String>,
    events: Events,
) {
    runtime.spawn(async move {
        let res = async {
            let identity: Identity =
                storage::read_credential("identity")?.context("missing PC identity")?;
            trusted::list_folder(&identity, &peer, &root_id, folder_id.as_deref(), hint_ip).await
        }
        .await;
        match res {
            Ok((listing, _)) => events.send(AppEvent::PhoneFolder(listing)),
            Err(err) => events.send(AppEvent::PhoneBrowseError(format!("{err:#}"))),
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_pull_file(
    runtime: &Runtime,
    peer: Peer,
    hint_ip: Option<Ipv4Addr>,
    root_id: String,
    file_id: String,
    display_name: String,
    target_folder: Option<PathBuf>,
    root: PathBuf,
    events: Events,
) -> (u64, Arc<AtomicBool>) {
    let tid = NEXT_TRANSFER_ID.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_c = cancel.clone();
    runtime.spawn(async move {
        let label = format!("Copying {display_name}");
        let res = async {
            let identity: Identity =
                storage::read_credential("identity")?.context("missing PC identity")?;
            let (keep_dir, dest) = if let Some(folder) = target_folder {
                let safe = meldhop_protocol::sanitize_local_filename(&display_name);
                let mut candidate = folder.join(&safe);
                if candidate.exists() {
                    let (dir, uniq) = storage::unique_file_destination(&folder, &display_name)?;
                    candidate = uniq;
                    (Some(dir), candidate)
                } else {
                    (None, candidate)
                }
            } else {
                let (dir, uniq) =
                    storage::unique_file_destination(&root.join("files"), &display_name)?;
                (Some(dir), uniq)
            };
            let ev_p = events.clone();
            let label_p = label.clone();
            let key_digest =
                meldhop_transfer::sha256_hex(format!("{root_id}\0{file_id}").as_bytes());
            let part_path = dest
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(format!(".{}.part", &key_digest[..24]));
            let progress: ProgressCallback = Arc::new(move |done, total| {
                ev_p.send(AppEvent::TransferProgress {
                    id: tid,
                    inbox_id: None,
                    label: label_p.clone(),
                    transferred: done,
                    total,
                });
            });
            let (bytes, _) = trusted::pull_file_resumable(
                &identity,
                &peer,
                &root_id,
                &file_id,
                &part_path,
                &dest,
                hint_ip,
                Some(&cancel_c),
                Some(progress),
            )
            .await?;
            if let Some(dir) = keep_dir {
                let _ = dir.keep();
            }
            let db = storage::open_db(&root)?;
            storage::insert_inbox_item(
                &db,
                &display_name,
                &peer.name,
                Some(&dest),
                "file",
                "received",
                Some(bytes as i64),
                "delivered",
            )?;
            events.send(AppEvent::InboxUpdated);
            Ok::<_, anyhow::Error>(dest)
        }
        .await;
        match res {
            Ok(dest) => events.send(AppEvent::TransferFinished {
                id: tid,
                ok: true,
                detail: format!("Copied to {}", dest.display()),
            }),
            Err(err) => events.send(AppEvent::TransferFinished {
                id: tid,
                ok: false,
                detail: format!("{err:#}"),
            }),
        }
    });
    (tid, cancel)
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_upload_to_root(
    runtime: &Runtime,
    peer: Peer,
    hint_ip: Option<Ipv4Addr>,
    root_id: String,
    folder_id: Option<String>,
    files: Vec<(String, PathBuf)>,
    events: Events,
) -> (u64, Arc<AtomicBool>) {
    let tid = NEXT_TRANSFER_ID.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_c = cancel.clone();
    runtime.spawn(async move {
        let refresh = (root_id.clone(), folder_id.clone());
        let res = async {
            let identity: Identity =
                storage::read_credential("identity")?.context("missing PC identity")?;
            let total = files.len();
            for (idx, (name, path)) in files.iter().enumerate() {
                let label = format!("Uploading {name} ({}/{total})", idx + 1);
                let ev_p = events.clone();
                let progress: ProgressCallback = Arc::new(move |done, sz| {
                    ev_p.send(AppEvent::TransferProgress {
                        id: tid,
                        inbox_id: None,
                        label: label.clone(),
                        transferred: done,
                        total: sz,
                    });
                });
                trusted::upload_file_to_root(
                    &identity,
                    &peer,
                    &root_id,
                    folder_id.as_deref(),
                    name,
                    path,
                    hint_ip,
                    Some(&cancel_c),
                    Some(progress),
                )
                .await?;
            }
            Ok::<_, anyhow::Error>(())
        }
        .await;
        match res {
            Ok(()) => {
                events.send(AppEvent::FileOpStatus {
                    ok: true,
                    message: format!("Uploaded {} file(s)", files.len()),
                    refresh_root: Some(refresh),
                });
                events.send(AppEvent::TransferFinished {
                    id: tid,
                    ok: true,
                    detail: "Upload complete".into(),
                });
            }
            Err(err) => {
                events.send(AppEvent::FileOpStatus {
                    ok: false,
                    message: format!("{err:#}"),
                    refresh_root: None,
                });
                events.send(AppEvent::TransferFinished {
                    id: tid,
                    ok: false,
                    detail: format!("{err:#}"),
                });
            }
        }
    });
    (tid, cancel)
}

pub fn spawn_remote_file_op(
    runtime: &Runtime,
    peer: Peer,
    hint_ip: Option<Ipv4Addr>,
    op: Share,
    refresh_root: Option<(String, Option<String>)>,
    events: Events,
) {
    runtime.spawn(async move {
        let res = async {
            let identity: Identity =
                storage::read_credential("identity")?.context("missing PC identity")?;
            let v: serde_json::Value = trusted::query(&identity, &peer, hint_ip, &op).await?;
            Ok::<_, anyhow::Error>(v)
        }
        .await;
        match res {
            Ok(_) => events.send(AppEvent::FileOpStatus {
                ok: true,
                message: "Folder updated.".into(),
                refresh_root,
            }),
            Err(err) => events.send(AppEvent::FileOpStatus {
                ok: false,
                message: format!("{err:#}"),
                refresh_root: None,
            }),
        }
    });
}

pub fn spawn_phone_summary(
    runtime: &Runtime,
    peer: Peer,
    hint_ip: Option<Ipv4Addr>,
    events: Events,
) {
    runtime.spawn(async move {
        let res = async {
            let identity: Identity =
                storage::read_credential("identity")?.context("missing PC identity")?;
            trusted::query::<meldhop_protocol::PhoneSummaryPayload>(
                &identity,
                &peer,
                hint_ip,
                &Share::PhoneIntegrationSync,
            )
            .await
        }
        .await;
        match res {
            Ok(summary) => events.send(AppEvent::PhoneSummary(summary)),
            Err(err) => events.send(AppEvent::DeviceResponse(format!("{err:#}"))),
        }
    });
}

pub fn spawn_request_sensitive_preview(
    runtime: &Runtime,
    peer: Peer,
    hint_ip: Option<Ipv4Addr>,
    item_id: String,
    events: Events,
) {
    let id_c = item_id.clone();
    runtime.spawn(async move {
        let res = async {
            let identity: Identity =
                storage::read_credential("identity")?.context("missing PC identity")?;
            trusted::query::<serde_json::Value>(
                &identity,
                &peer,
                hint_ip,
                &Share::RequestSensitivePreview { item_id: id_c },
            )
            .await
        }
        .await;
        match res {
            Ok(v) => {
                let ok = v["ok"].as_bool().unwrap_or(false);
                let text = v[if ok { "preview" } else { "message" }]
                    .as_str()
                    .unwrap_or("Unavailable")
                    .to_string();
                events.send(AppEvent::SensitivePreviewResult {
                    item_id,
                    ok,
                    preview: text,
                });
            }
            Err(err) => events.send(AppEvent::SensitivePreviewResult {
                item_id,
                ok: false,
                preview: format!("{err:#}"),
            }),
        }
    });
}

pub fn spawn_phone_set_dnd(
    runtime: &Runtime,
    peer: Peer,
    hint_ip: Option<Ipv4Addr>,
    enabled: bool,
    events: Events,
) {
    runtime.spawn(async move {
        let res = async {
            let identity: Identity =
                storage::read_credential("identity")?.context("missing PC identity")?;
            trusted::query::<serde_json::Value>(
                &identity,
                &peer,
                hint_ip,
                &Share::PhoneSetDnd { enabled },
            )
            .await
        }
        .await;
        match res {
            Ok(v) => events.send(AppEvent::DeviceResponse(
                v["message"].as_str().unwrap_or("DND updated").to_string(),
            )),
            Err(err) => events.send(AppEvent::DeviceResponse(format!("{err:#}"))),
        }
    });
}

pub fn spawn_managed_download(
    runtime: &Runtime,
    handoff_id: i64,
    url: String,
    filename: Option<String>,
    restart: bool,
    root: PathBuf,
    events: Events,
) -> Arc<AtomicBool> {
    let pause = Arc::new(AtomicBool::new(false));
    let pause_c = pause.clone();
    runtime.spawn_blocking(move || {
        let dir = crate::download_manager::download_dir(&root, handoff_id);
        let mut last_tick = std::time::Instant::now() - std::time::Duration::from_secs(1);
        let outcome = crate::download_manager::run_https_download(
            &url,
            &dir,
            filename.as_deref(),
            restart,
            &pause_c,
            &mut |done, total| {
                if last_tick.elapsed() >= std::time::Duration::from_millis(350) || done >= total {
                    last_tick = std::time::Instant::now();
                    if let Ok(db) = storage::open_db(&root) {
                        let _ = storage::update_download_handoff(
                            &db,
                            handoff_id,
                            done as i64,
                            Some(total as i64),
                            true,
                            "Downloading",
                        );
                    }
                    events.send(AppEvent::DownloadsUpdated);
                }
            },
        );
        let err_msg = match outcome {
            Ok(crate::download_manager::DownloadOutcome::Completed { total, .. }) => {
                if let Ok(db) = storage::open_db(&root) {
                    let _ = storage::update_download_handoff(
                        &db,
                        handoff_id,
                        total as i64,
                        Some(total as i64),
                        true,
                        "Complete",
                    );
                }
                None
            }
            Ok(crate::download_manager::DownloadOutcome::Paused {
                bytes_done,
                total,
                resumable,
            }) => {
                if let Ok(db) = storage::open_db(&root) {
                    let _ = storage::update_download_handoff(
                        &db,
                        handoff_id,
                        bytes_done as i64,
                        total.map(|t| t as i64),
                        resumable,
                        "Paused",
                    );
                }
                None
            }
            Ok(crate::download_manager::DownloadOutcome::RestartRequired(msg)) => {
                let info = crate::download_manager::checkpoint_info(&dir);
                if let Ok(db) = storage::open_db(&root) {
                    let _ = storage::update_download_handoff(
                        &db,
                        handoff_id,
                        info.as_ref().map(|x| x.0 as i64).unwrap_or(0),
                        info.as_ref().and_then(|x| x.1.map(|v| v as i64)),
                        false,
                        "Restart required",
                    );
                }
                Some(msg)
            }
            Err(e) => {
                let info = crate::download_manager::checkpoint_info(&dir);
                if let Ok(db) = storage::open_db(&root) {
                    let _ = storage::update_download_handoff(
                        &db,
                        handoff_id,
                        info.as_ref().map(|x| x.0 as i64).unwrap_or(0),
                        info.as_ref().and_then(|x| x.1.map(|v| v as i64)),
                        info.as_ref().is_some_and(|x| x.3),
                        "Interrupted",
                    );
                }
                Some(format!("{e:#}"))
            }
        };
        events.send(AppEvent::DownloadsUpdated);
        events.send(AppEvent::ManagedDownloadFinished {
            id: handoff_id,
            error: err_msg,
        });
    });
    pause
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_adapters_rank_after_physical_and_hotspot() {
        let mut ifaces = vec![
            LocalInterface {
                name: "vEthernet (WSL (Hyper-V firewall))".into(),
                ip: Ipv4Addr::new(172, 26, 240, 1),
                likely_hotspot: false,
            },
            LocalInterface {
                name: "Ethernet 2".into(),
                ip: Ipv4Addr::new(10, 249, 110, 51),
                likely_hotspot: false,
            },
            LocalInterface {
                name: "Wi-Fi".into(),
                ip: Ipv4Addr::new(192, 168, 1, 20),
                likely_hotspot: false,
            },
        ];
        rank_interfaces(&mut ifaces);
        assert_eq!(ifaces[0].name, "Wi-Fi");
        assert_eq!(ifaces[1].name, "Ethernet 2");
        assert_eq!(ifaces[2].kind_label(), "Virtual");
        assert_eq!(
            preferred_pair_ip(&ifaces),
            Some(Ipv4Addr::new(192, 168, 1, 20))
        );

        let only_usb_and_wsl = vec![
            LocalInterface {
                name: "vEthernet (WSL (Hyper-V firewall))".into(),
                ip: Ipv4Addr::new(172, 26, 240, 1),
                likely_hotspot: false,
            },
            LocalInterface {
                name: "Ethernet 2".into(),
                ip: Ipv4Addr::new(10, 249, 110, 51),
                likely_hotspot: false,
            },
        ];
        let mut ranked = only_usb_and_wsl;
        rank_interfaces(&mut ranked);
        assert_eq!(
            preferred_pair_ip(&ranked),
            Some(Ipv4Addr::new(10, 249, 110, 51))
        );
    }
}
