//! Temporary, opt-in LocalSend-style Wi-Fi browser file sharing server.
//! Binds strictly to the user-selected LAN IPv4 address while a share is active.
//! Supports single or multiple files (individual download or stored .zip),
//! optional PIN/password protection, brute-force lockout, one-time download,
//! expiry timer, and live-toggleable per-request host approval vs allow-everyone mode.
#[path = "lan_share/portal.rs"]
mod portal;
use portal::{BrowserFolder, MediaLease};

use anyhow::{Context, Result, bail, ensure};
use meldhop_protocol::sanitize_local_filename;
use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4},
    path::PathBuf,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context as TaskContext, Poll},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    fs::File,
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    runtime::Runtime,
    sync::watch,
    time::timeout,
};

pub const DEFAULT_TTL: Duration = Duration::from_secs(15 * 60);
pub const PLAIN_HTTP_WARNING: &str =
    "Unencrypted local HTTP — use only on trusted Wi-Fi or hotspot.";
pub const SELF_SIGNED_HTTPS_NOTE: &str = "Your browser will warn about the local self-signed certificate — compare the SHA-256 fingerprint shown below.";

const MAX_HEADER_BYTES: usize = 8 * 1024;
const MAX_BODY_BYTES: usize = 1024;
const CHUNK_SIZE: usize = 64 * 1024;
const MAX_AUTH_FAILURES: u32 = 5;
const LOCKOUT_SECS: u64 = 60;
const MAX_PENDING_REQUESTS: usize = 32;
const MAX_PORTAL_SESSIONS: usize = 64;
const MAX_ZIP_TOTAL_BYTES: u64 = 3_500_000_000;
const PORTAL_BASE: &str = "/p";
const SESSION_COOKIE_NAME: &str = "meldhop_session";
const SHARE_COOKIE_NAME: &str = "meldhop_share";
const BROWSER_COOKIE_NAME: &str = "meldhop_browser";

enum ClientStream {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::server::TlsStream<TcpStream>>),
}

impl AsyncRead for ClientStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match &mut *self {
            Self::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for ClientStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match &mut *self {
            Self::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<std::io::Result<()>> {
        match &mut *self {
            Self::Plain(s) => Pin::new(s).poll_flush(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
    ) -> Poll<std::io::Result<()>> {
        match &mut *self {
            Self::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }
}

#[derive(Clone, Debug)]
pub struct BrowserSessionEntry {
    pub id: String,
    pub label: String,
    pub peer_ip: IpAddr,
    pub client_hint: String,
    pub connected_at_secs: u64,
    pub approved_at_secs: Option<u64>,
    pub request_id: Option<String>,
    pub revoked: bool,
}

struct PortalSession {
    entry: BrowserSessionEntry,
    cookie_token: String,
    pw_authed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalMode {
    ManualApprove,
    AllowEveryone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestDecision {
    Pending,
    Approved,
    Denied,
}

#[derive(Clone, Debug)]
pub struct ShareRequestEntry {
    pub id: String,
    pub peer_ip: IpAddr,
    pub client_hint: String,
    pub decision: RequestDecision,
    pub media: Option<RequestDecision>,
}

#[derive(Clone, Debug)]
pub struct WebReceivedItem {
    pub title: String,
    pub sender: String,
    pub path: Option<PathBuf>,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub struct ShareSnapshot {
    pub url: String,
    pub file_name: String,
    pub file_count: usize,
    pub folder_name: Option<String>,
    pub offer_media: bool,
    pub file_size: u64,
    pub approval_mode: ApprovalMode,
    pub password_enabled: bool,
    pub one_time: bool,
    pub allow_upload: bool,
    pub use_https: bool,
    pub cert_fingerprint: Option<String>,
    #[cfg_attr(not(test), allow(dead_code))]
    pub cert_fingerprint_hex: Option<String>,
    pub bootstrap_consumed: bool,
    pub expires_in_secs: Option<u64>,
    pub downloads_completed: u32,
    pub uploads_completed: u32,
    pub active: bool,
    pub status_note: String,
    pub requests: Vec<ShareRequestEntry>,
    pub sessions: Vec<BrowserSessionEntry>,
}

#[derive(Clone)]
struct SharedFileItem {
    path: PathBuf,
    display_name: String,
    ascii_download_name: String,
    size: u64,
}

struct ShareConfig {
    folder: Option<BrowserFolder>,
    offer_media: bool,
    dispatch: fn(meldhop_protocol::Action) -> Result<()>,
    host_note: String,
    files: Vec<SharedFileItem>,
    summary_name: String,
    total_size: u64,
    token: String,
    password_hash: Option<(String, String)>, // (salt_hex, sha256_hex)
    one_time: bool,
    allow_upload: bool,
    receive_dir: Option<PathBuf>,
    expires_at: Option<Instant>,
    url: String,
    qr_url: String,
    use_https: bool,
    cert_fingerprint: Option<String>,
    cert_fingerprint_hex: Option<String>,
    tls_acceptor: Option<tokio_rustls::TlsAcceptor>,
}

struct ShareRuntimeState {
    browser_cookies: HashMap<String, String>,
    media: Option<MediaLease>,
    active: bool,
    approval_mode: ApprovalMode,
    downloads_completed: u32,
    uploads_completed: u32,
    status_note: String,
    requests: Vec<ShareRequestEntry>,
    auth_sessions: Vec<String>,
    failed_auth: HashMap<IpAddr, (u32, Option<Instant>)>,
    received_queue: Vec<WebReceivedItem>,
    bootstrap_consumed: bool,
    next_session_num: u32,
    portal_sessions: Vec<PortalSession>,
}

#[derive(Clone, Debug, Default)]
pub struct ShareOptions {
    pub folder: Option<PathBuf>,
    pub offer_media: bool,
    #[cfg(test)]
    pub dispatch: Option<fn(meldhop_protocol::Action) -> Result<()>>,
    pub host_note: String,
    pub allow_upload: bool,
    pub receive_dir: Option<PathBuf>,
}

pub struct LanShareSession {
    cfg: Arc<ShareConfig>,
    state: Arc<Mutex<ShareRuntimeState>>,
    stop_tx: watch::Sender<bool>,
    pub qr: Option<qrcode::QrCode>,
}

impl LanShareSession {
    /// Starts a two-way LocalSend-style browser portal (downloads, uploads, and text notes).
    /// Allows an empty `file_paths` list when `opts.allow_upload` is enabled (no-APK receive mode).
    #[allow(clippy::too_many_arguments)]
    pub fn start_with_options(
        runtime: &Runtime,
        bind_ip: Ipv4Addr,
        file_paths: Vec<PathBuf>,
        password: Option<&str>,
        approval_mode: ApprovalMode,
        one_time: bool,
        ttl: Option<Duration>,
        opts: ShareOptions,
    ) -> Result<Self> {
        ensure!(
            !bind_ip.is_loopback() && !bind_ip.is_unspecified(),
            "Choose a Wi-Fi or local network IPv4 address."
        );
        Self::start_internal(
            runtime,
            bind_ip,
            file_paths,
            password,
            approval_mode,
            one_time,
            ttl,
            opts,
        )
    }

    /// Starts a two-way LocalSend-style browser portal with optional local self-signed HTTPS.
    #[allow(clippy::too_many_arguments)]
    pub fn start_with_security(
        runtime: &Runtime,
        bind_ip: Ipv4Addr,
        file_paths: Vec<PathBuf>,
        password: Option<&str>,
        approval_mode: ApprovalMode,
        one_time: bool,
        ttl: Option<Duration>,
        opts: ShareOptions,
        use_https: bool,
    ) -> Result<Self> {
        ensure!(
            !bind_ip.is_loopback() && !bind_ip.is_unspecified(),
            "Choose a Wi-Fi or local network IPv4 address."
        );
        Self::start_internal_with_security(
            runtime,
            bind_ip,
            file_paths,
            password,
            approval_mode,
            one_time,
            ttl,
            opts,
            use_https,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn start_internal(
        runtime: &Runtime,
        bind_ip: Ipv4Addr,
        file_paths: Vec<PathBuf>,
        password: Option<&str>,
        approval_mode: ApprovalMode,
        one_time: bool,
        ttl: Option<Duration>,
        opts: ShareOptions,
    ) -> Result<Self> {
        Self::start_internal_with_security(
            runtime,
            bind_ip,
            file_paths,
            password,
            approval_mode,
            one_time,
            ttl,
            opts,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn start_internal_with_security(
        runtime: &Runtime,
        bind_ip: Ipv4Addr,
        file_paths: Vec<PathBuf>,
        password: Option<&str>,
        approval_mode: ApprovalMode,
        one_time: bool,
        ttl: Option<Duration>,
        opts: ShareOptions,
        use_https: bool,
    ) -> Result<Self> {
        let folder = opts.folder.as_deref().map(BrowserFolder::new).transpose()?;
        if folder.is_some() || opts.offer_media {
            ensure!(
                approval_mode == ApprovalMode::ManualApprove && !one_time,
                "Folder sharing and the media remote require Ask me first and a reusable link."
            );
            ensure!(
                !use_https,
                "HTTPS mode currently supports file downloads, Web drop uploads, and notes. Turn off folder sharing or media remote to enable HTTPS."
            );
        }
        let host_note = opts.host_note.trim().to_owned();
        ensure!(
            host_note.chars().count() <= 3000,
            "Shorten the message to 3,000 characters."
        );
        ensure!(
            !file_paths.is_empty()
                || opts.allow_upload
                || !host_note.is_empty()
                || folder.is_some()
                || opts.offer_media,
            "Select at least one file to share or enable browser uploads."
        );
        let mut files = Vec::with_capacity(file_paths.len());
        let mut used_names = HashSet::new();
        let mut total_size = 0u64;
        for path in file_paths {
            ensure!(
                path.is_file(),
                "Selected file does not exist: {}",
                path.display()
            );
            let size = std::fs::metadata(&path)?.len();
            total_size = total_size.saturating_add(size);
            let raw_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("shared-file");
            let display_name = sanitize_local_filename(raw_name);
            let ascii_download_name = make_unique_ascii_name(&display_name, &mut used_names);
            files.push(SharedFileItem {
                path,
                display_name,
                ascii_download_name,
                size,
            });
        }
        let summary_name = if files.is_empty() && !host_note.is_empty() {
            "Message or link".to_owned()
        } else if files.is_empty() && folder.is_some() {
            "Shared PC folder".to_owned()
        } else if files.is_empty() && opts.offer_media && !opts.allow_upload {
            "PC media remote".to_owned()
        } else if files.is_empty() {
            "Web drop (receive files & notes)".to_string()
        } else if files.len() == 1 {
            files[0].display_name.clone()
        } else {
            format!("{} files", files.len())
        };
        let token = meldhop_transfer::random_token_hex(16)?;
        let password_hash = match password.map(str::trim).filter(|s| !s.is_empty()) {
            Some(pw) => {
                ensure!(
                    pw.len() <= 128 && !pw.chars().any(|c| c.is_control()),
                    "Password must be 1–128 printable characters."
                );
                let salt = meldhop_transfer::random_token_hex(16)?;
                let hash = hash_password(&salt, pw);
                Some((salt, hash))
            }
            None => None,
        };

        let (cert_fingerprint, cert_fingerprint_hex, tls_acceptor) = if use_https {
            let (fp_hex, acceptor) = build_tls_listener(bind_ip)?;
            let fp_fmt = format_fingerprint(&fp_hex);
            (Some(fp_fmt), Some(fp_hex), Some(acceptor))
        } else {
            (None, None, None)
        };
        let std_listener = std::net::TcpListener::bind(SocketAddrV4::new(bind_ip, 0))
            .with_context(|| format!("Bind temporary LAN share server on {bind_ip}"))?;
        std_listener.set_nonblocking(true)?;
        let port = std_listener.local_addr()?.port();
        let scheme = if use_https { "https" } else { "http" };
        let url = format!("{scheme}://{bind_ip}:{port}/s/{token}");
        let qr_url = match &cert_fingerprint_hex {
            Some(fp) => format!("{url}#fp={fp}"),
            None => url.clone(),
        };
        let qr = qrcode::QrCode::new(&qr_url).ok();

        let cfg = Arc::new(ShareConfig {
            folder,
            offer_media: opts.offer_media,
            #[cfg(test)]
            dispatch: opts.dispatch.unwrap_or(crate::device::dispatch),
            #[cfg(not(test))]
            dispatch: crate::device::dispatch,
            host_note,
            files,
            summary_name,
            total_size,
            token,
            password_hash,
            one_time,
            allow_upload: opts.allow_upload,
            receive_dir: opts.receive_dir,
            expires_at: ttl.map(|d| Instant::now() + d),
            url,
            qr_url,
            use_https,
            cert_fingerprint,
            cert_fingerprint_hex,
            tls_acceptor,
        });
        let state = Arc::new(Mutex::new(ShareRuntimeState {
            active: true,
            browser_cookies: HashMap::new(),
            media: None,
            approval_mode,
            downloads_completed: 0,
            uploads_completed: 0,
            status_note: "Waiting for devices on your local network.".into(),
            requests: Vec::new(),
            auth_sessions: Vec::new(),
            failed_auth: HashMap::new(),
            received_queue: Vec::new(),
            bootstrap_consumed: false,
            next_session_num: 1,
            portal_sessions: Vec::new(),
        }));
        let (stop_tx, mut stop_rx) = watch::channel(false);

        let cfg_loop = cfg.clone();
        let state_loop = state.clone();
        let stop_tx_loop = stop_tx.clone();
        runtime.spawn(async move {
            let Ok(listener) = TcpListener::from_std(std_listener) else {
                if let Ok(mut s) = state_loop.lock() {
                    s.active = false;
                    s.status_note = "Could not start local share listener.".into();
                }
                return;
            };
            loop {
                if let Some(exp) = cfg_loop.expires_at
                    && Instant::now() >= exp
                {
                    if let Ok(mut s) = state_loop.lock() {
                        s.active = false;
                        s.status_note = "Share link expired.".into();
                    }
                    break;
                }
                let sleep_for = cfg_loop
                    .expires_at
                    .map(|exp| exp.saturating_duration_since(Instant::now()))
                    .unwrap_or(Duration::from_secs(1))
                    .min(Duration::from_secs(1));
                tokio::select! {
                    _ = stop_rx.changed() => {
                        if *stop_rx.borrow() {
                            if let Ok(mut s) = state_loop.lock()
                                && s.active
                            {
                                s.active = false;
                                s.status_note = "Share stopped.".into();
                            }
                            break;
                        }
                    }
                    _ = tokio::time::sleep(sleep_for) => continue,
                    accepted = listener.accept() => {
                        let Ok((stream, addr)) = accepted else {
                            continue;
                        };
                        let c = cfg_loop.clone();
                        let st = state_loop.clone();
                        let stopper = stop_tx_loop.clone();
                        tokio::spawn(async move {
                            let client_stream = match &c.tls_acceptor {
                                Some(acceptor) => {
                                    match timeout(Duration::from_secs(8), acceptor.accept(stream))
                                        .await
                                    {
                                        Ok(Ok(tls)) => ClientStream::Tls(Box::new(tls)),
                                        _ => return,
                                    }
                                }
                                None => ClientStream::Plain(stream),
                            };
                            let _ = handle_client(client_stream, addr, c, st, stopper).await;
                        });
                    }
                }
            }
        });

        Ok(Self {
            cfg,
            state,
            stop_tx,
            qr,
        })
    }

    pub fn snapshot(&self) -> ShareSnapshot {
        let mut guard = self.state.lock().ok();
        if let Some(s) = guard.as_mut() {
            s.expire_media();
        }
        let (
            active,
            approval_mode,
            downloads_completed,
            uploads_completed,
            status_note,
            requests,
            bootstrap_consumed,
            sessions,
        ) = match guard {
            Some(s) => (
                s.active,
                s.approval_mode,
                s.downloads_completed,
                s.uploads_completed,
                s.status_note.clone(),
                s.requests.clone(),
                s.bootstrap_consumed,
                s.portal_sessions
                    .iter()
                    .map(|ps| ps.entry.clone())
                    .collect(),
            ),
            None => (
                false,
                ApprovalMode::ManualApprove,
                0,
                0,
                "Share unavailable.".into(),
                Vec::new(),
                false,
                Vec::new(),
            ),
        };
        let expires_in_secs = self
            .cfg
            .expires_at
            .map(|exp| exp.saturating_duration_since(Instant::now()).as_secs());
        ShareSnapshot {
            url: self.cfg.qr_url.clone(),
            file_name: self.cfg.summary_name.clone(),
            file_count: self.cfg.files.len(),
            folder_name: self.cfg.folder.as_ref().map(|f| f.name.clone()),
            offer_media: self.cfg.offer_media,
            file_size: self.cfg.total_size,
            approval_mode,
            password_enabled: self.cfg.password_hash.is_some(),
            one_time: self.cfg.one_time,
            allow_upload: self.cfg.allow_upload,
            use_https: self.cfg.use_https,
            cert_fingerprint: self.cfg.cert_fingerprint.clone(),
            cert_fingerprint_hex: self.cfg.cert_fingerprint_hex.clone(),
            bootstrap_consumed,
            expires_in_secs,
            downloads_completed,
            uploads_completed,
            active,
            status_note,
            requests,
            sessions,
        }
    }

    pub fn drain_received(&self) -> Vec<WebReceivedItem> {
        self.state
            .lock()
            .map(|mut s| std::mem::take(&mut s.received_queue))
            .unwrap_or_default()
    }

    pub fn set_approval_mode(&self, mode: ApprovalMode) {
        if self.cfg.extended() {
            return;
        }
        if let Ok(mut s) = self.state.lock() {
            if mode != s.approval_mode {
                s.requests.retain(|r| !r.id.starts_with("ls-"));
            }
            s.approval_mode = mode;
        }
    }

    pub fn set_decision(&self, req_id: &str, decision: RequestDecision) {
        if let Ok(mut s) = self.state.lock()
            && let Some(req) = s.requests.iter_mut().find(|r| r.id == req_id)
        {
            req.decision = decision;
            let now = now_unix_secs();
            for ps in &mut s.portal_sessions {
                if ps.entry.request_id.as_deref() == Some(req_id) {
                    if decision == RequestDecision::Approved {
                        ps.entry.approved_at_secs = Some(now);
                        ps.entry.revoked = false;
                    } else {
                        ps.entry.revoked = true;
                        ps.pw_authed = false;
                    }
                }
            }
            if decision != RequestDecision::Approved {
                s.end_media(req_id);
            }
        }
    }

    pub fn revoke_session(&self, session_id: &str) {
        if let Ok(mut s) = self.state.lock() {
            let mut linked_req = None;
            for ps in &mut s.portal_sessions {
                if ps.entry.id == session_id {
                    ps.entry.revoked = true;
                    ps.pw_authed = false;
                    linked_req = ps.entry.request_id.clone();
                }
            }
            if let Some(req_id) = linked_req {
                if let Some(req) = s.requests.iter_mut().find(|r| r.id == req_id) {
                    req.decision = RequestDecision::Denied;
                }
                s.browser_cookies.remove(&req_id);
                s.end_media(&req_id);
            }
        }
    }

    pub fn revoke_all_sessions(&self) {
        if let Ok(mut s) = self.state.lock() {
            for ps in &mut s.portal_sessions {
                ps.entry.revoked = true;
                ps.pw_authed = false;
            }
            s.auth_sessions.clear();
            s.browser_cookies.clear();
            for req in &mut s.requests {
                if req.decision != RequestDecision::Denied {
                    req.decision = RequestDecision::Denied;
                }
                if req.media.is_some() {
                    req.media = Some(RequestDecision::Denied);
                }
            }
            s.media = None;
            s.bootstrap_consumed = true;
        }
    }

    pub fn allow_additional_browser(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.bootstrap_consumed = false;
        }
    }

    pub fn stop(&self) {
        if let Ok(mut s) = self.state.lock()
            && s.active
        {
            s.active = false;
            s.media = None;
            s.status_note = "Share stopped.".into();
        }
        let _ = self.stop_tx.send(true);
    }
}

impl Drop for LanShareSession {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn approval_code(id: &str) -> String {
    meldhop_transfer::sha256_hex(id.as_bytes())[..6].to_ascii_uppercase()
}

pub fn format_fingerprint(raw_hex: &str) -> String {
    let clean: String = raw_hex
        .chars()
        .filter(|c| !matches!(c, ':') && !c.is_whitespace())
        .collect();
    if clean.is_empty()
        || !clean.len().is_multiple_of(2)
        || !clean.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return String::new();
    }
    let upper = clean.to_ascii_uppercase();
    upper
        .as_bytes()
        .chunks(2)
        .map(|pair| std::str::from_utf8(pair).unwrap_or(""))
        .collect::<Vec<_>>()
        .join(":")
}

pub fn session_cookie_header(name: &str, value: &str, secure: bool) -> String {
    if secure {
        format!("Set-Cookie: {name}={value}; Path=/; HttpOnly; SameSite=Strict; Secure")
    } else {
        format!("Set-Cookie: {name}={value}; Path=/; HttpOnly; SameSite=Strict")
    }
}

fn clear_cookie_header(name: &str, secure: bool) -> String {
    if secure {
        format!("Set-Cookie: {name}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0; Secure")
    } else {
        format!("Set-Cookie: {name}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0")
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn is_prefetch_request(headers: &HashMap<String, String>) -> bool {
    for key in ["sec-purpose", "purpose"] {
        if let Some(val) = headers.get(key) {
            let lower = val.to_ascii_lowercase();
            if lower.contains("prefetch") || lower.contains("preview") {
                return true;
            }
        }
    }
    false
}

#[allow(deprecated)]
fn tls_provider() -> tokio_rustls::rustls::crypto::CryptoProvider {
    tokio_rustls::rustls::crypto::ring::default_provider()
}

// Separate, ephemeral self-signed certificate for optional LAN browser HTTPS.
// Never reuse MeldHop's paired identity or LocalSend's key material.
fn build_tls_listener(bind_ip: Ipv4Addr) -> Result<(String, tokio_rustls::TlsAcceptor)> {
    use tokio_rustls::rustls;
    let key =
        rcgen::generate_simple_self_signed(vec![bind_ip.to_string(), "meldhop.local".into()])?;
    let fingerprint_hex = meldhop_transfer::sha256_hex(key.cert.der());
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(tls_provider()))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(
            vec![key.cert.der().clone()],
            rustls::pki_types::PrivatePkcs8KeyDer::from(key.key_pair.serialize_der()).into(),
        )?;
    Ok((
        fingerprint_hex,
        tokio_rustls::TlsAcceptor::from(Arc::new(config)),
    ))
}

fn hash_password(salt: &str, pw: &str) -> String {
    meldhop_transfer::sha256_hex(format!("{salt}:{pw}").as_bytes())
}

fn html_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn safe_header_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "download.bin".to_string()
    } else {
        trimmed.chars().take(120).collect()
    }
}

fn make_unique_ascii_name(name: &str, used: &mut HashSet<String>) -> String {
    let base = safe_header_filename(name);
    let key = base.to_ascii_lowercase();
    if used.insert(key) {
        return base;
    }
    let (stem, ext) = match base.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (base.as_str(), String::new()),
    };
    for i in 1..10_000 {
        let candidate = format!("{stem} ({i}){ext}");
        if used.insert(candidate.to_ascii_lowercase()) {
            return candidate;
        }
    }
    format!("file-{}.bin", used.len())
}

fn summarize_client(ua: &str) -> String {
    let lower = ua.to_ascii_lowercase();
    let os = if lower.contains("android") {
        "Android"
    } else if lower.contains("iphone") || lower.contains("ipad") {
        "iPhone/iPad"
    } else if lower.contains("windows") {
        "Windows"
    } else if lower.contains("mac os") || lower.contains("macintosh") {
        "macOS"
    } else if lower.contains("linux") {
        "Linux"
    } else {
        "Device"
    };
    let browser = if lower.contains("edg/") {
        "Edge"
    } else if lower.contains("chrome/") || lower.contains("crios/") {
        "Chrome"
    } else if lower.contains("firefox/") {
        "Firefox"
    } else if lower.contains("safari/") {
        "Safari"
    } else {
        "Browser"
    };
    format!("{browser} on {os}")
}

pub(crate) fn form_decode(raw: &str) -> String {
    let mut bytes = Vec::with_capacity(raw.len());
    let src = raw.as_bytes();
    let mut i = 0;
    while i < src.len() {
        match src[i] {
            b'+' => {
                bytes.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < src.len() => {
                if let Ok(hex) = std::str::from_utf8(&src[i + 1..i + 3])
                    && let Ok(val) = u8::from_str_radix(hex, 16)
                {
                    bytes.push(val);
                    i += 3;
                    continue;
                }
                bytes.push(src[i]);
                i += 1;
            }
            b => {
                bytes.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn parse_form_field(body: &str, key: &str) -> Option<String> {
    body.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (form_decode(k) == key).then(|| form_decode(v))
    })
}

fn extract_cookie<'a>(cookie_header: &'a str, name: &str) -> Option<&'a str> {
    cookie_header.split(';').find_map(|part| {
        let (k, v) = part.trim().split_once('=')?;
        (k.trim() == name).then_some(v.trim())
    })
}

fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if (crc & 1) != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    crc
}

async fn file_crc32(path: &PathBuf, authorized: &impl Fn() -> bool) -> Result<u32> {
    let mut f = File::open(path).await?;
    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut crc = !0u32;
    loop {
        let n = f.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        ensure!(authorized(), "Access ended");
        crc = crc32_update(crc, &buf[..n]);
    }
    Ok(!crc)
}

fn stored_zip_total_len(files: &[SharedFileItem]) -> Option<u64> {
    let mut offset = 0u64;
    let mut cd_size = 0u64;
    for f in files {
        let nlen = f.ascii_download_name.len() as u64;
        offset = offset.checked_add(30 + nlen)?.checked_add(f.size)?;
        cd_size = cd_size.checked_add(46 + nlen)?;
    }
    let total = offset.checked_add(cd_size)?.checked_add(22)?;
    (total <= MAX_ZIP_TOTAL_BYTES).then_some(total)
}

async fn stream_stored_zip<S: AsyncWrite + Unpin>(
    stream: &mut S,
    files: &[SharedFileItem],
    authorized: &impl Fn() -> bool,
) -> Result<()> {
    let mut crcs = Vec::with_capacity(files.len());
    for f in files {
        crcs.push(file_crc32(&f.path, authorized).await?);
    }
    let mut offset = 0u32;
    let mut central = Vec::new();
    let mut buf = vec![0u8; CHUNK_SIZE];
    for (f, crc) in files.iter().zip(crcs.iter().copied()) {
        let name_bytes = f.ascii_download_name.as_bytes();
        let name_len = u16::try_from(name_bytes.len()).context("Filename too long")?;
        let size_u32 = u32::try_from(f.size).context("File too large for ZIP32")?;

        let mut lfh = Vec::with_capacity(30 + name_bytes.len());
        lfh.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        lfh.extend_from_slice(&20u16.to_le_bytes()); // version needed
        lfh.extend_from_slice(&0u16.to_le_bytes()); // flags
        lfh.extend_from_slice(&0u16.to_le_bytes()); // method = store
        lfh.extend_from_slice(&0u16.to_le_bytes()); // mod time
        lfh.extend_from_slice(&0u16.to_le_bytes()); // mod date
        lfh.extend_from_slice(&crc.to_le_bytes());
        lfh.extend_from_slice(&size_u32.to_le_bytes());
        lfh.extend_from_slice(&size_u32.to_le_bytes());
        lfh.extend_from_slice(&name_len.to_le_bytes());
        lfh.extend_from_slice(&0u16.to_le_bytes()); // extra len
        lfh.extend_from_slice(name_bytes);
        stream.write_all(&lfh).await?;

        let mut file = File::open(&f.path).await?;
        loop {
            let n = file.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            ensure!(authorized(), "Access ended");
            stream.write_all(&buf[..n]).await?;
        }

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes()); // flags
        central.extend_from_slice(&0u16.to_le_bytes()); // method = store
        central.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0u16.to_le_bytes()); // mod date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size_u32.to_le_bytes());
        central.extend_from_slice(&size_u32.to_le_bytes());
        central.extend_from_slice(&name_len.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);

        offset = offset
            .checked_add(lfh.len() as u32)
            .and_then(|v| v.checked_add(size_u32))
            .context("ZIP32 offset overflow")?;
    }

    let count = u16::try_from(files.len()).context("Too many files for ZIP32")?;
    let cd_len = u32::try_from(central.len()).context("Central directory too large")?;
    stream.write_all(&central).await?;
    let mut eocd = Vec::with_capacity(22);
    eocd.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes());
    eocd.extend_from_slice(&count.to_le_bytes());
    eocd.extend_from_slice(&count.to_le_bytes());
    eocd.extend_from_slice(&cd_len.to_le_bytes());
    eocd.extend_from_slice(&offset.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes());
    stream.write_all(&eocd).await?;
    stream.flush().await?;
    Ok(())
}

fn render_file_list_html(files: &[SharedFileItem], base: &str, req_suffix: &str) -> String {
    let mut html = String::new();
    for (idx, f) in files.iter().enumerate() {
        let name = html_escape(&f.display_name);
        let sz = crate::storage::format_bytes(f.size);
        let sep = if req_suffix.is_empty() { "" } else { "&" };
        let href = format!("{base}/file?i={idx}{sep}{req_suffix}");
        html.push_str(&format!(
            "<div class=\"file\"><div style=\"display:flex;justify-content:space-between;gap:10px;align-items:center\">\
<div style=\"min-width:0\"><div>{name}</div><div style=\"color:#94a3b8;font-weight:400;font-size:12px\">{sz}</div></div>\
<a class=\"btn-sm\" href=\"{href}\">Download</a></div></div>"
        ));
    }
    if files.len() > 1 {
        let q = if req_suffix.is_empty() {
            String::new()
        } else {
            format!("?{req_suffix}")
        };
        html.push_str(&format!(
            "<a class=\"btn\" href=\"{base}/all.zip{q}\">Download all (.zip)</a>"
        ));
    }
    html
}

fn share_contents(cfg: &ShareConfig, base: &str, suffix: &str) -> String {
    let mut html = String::from("<h1>Shared with you</h1>");
    if !cfg.host_note.is_empty() {
        html.push_str(&format!(
            "<div class=\"file host-text\">{}</div>",
            html_escape(&cfg.host_note)
        ));
    }
    if !cfg.files.is_empty() {
        html.push_str(&render_file_list_html(&cfg.files, base, suffix));
    }
    if cfg.allow_upload {
        let prefix = if suffix.is_empty() {
            String::new()
        } else {
            format!("?{suffix}")
        };
        let sep = if suffix.is_empty() { '?' } else { '&' };
        html.push_str(
            &include_str!("../../web/portal/upload.html")
                .replace("{{note}}", &format!("{base}/note{prefix}"))
                .replace("{{upload}}", &format!("{base}/upload{prefix}{sep}name=")),
        );
    }
    if cfg.extended() {
        let visible = cfg.allow_upload || !cfg.files.is_empty() || !cfg.host_note.is_empty();
        let hidden = if visible { "" } else { "hidden" };
        return format!(
            r#"<section id="exchange" {hidden}>{html}</section>{}"#,
            portal::controls(cfg, base, suffix)
        );
    }
    html
}

fn page_shell_for_scheme(
    title: &str,
    body_html: &str,
    use_https: bool,
    cert_fingerprint: Option<&str>,
) -> String {
    let (before, after) = include_str!("../../web/portal/shell.html")
        .split_once("{{body}}")
        .unwrap();
    let style_extra = "<style>\
.mh-warn,.mh-tls{border-radius:12px;padding:10px 14px;margin-bottom:14px;font-size:13px;line-height:1.4;overflow-wrap:anywhere}\
.mh-warn{background:#fff3cd;color:#5c3d00;border:1px solid #e6c665}\
.mh-tls{background:#e7f0ff;color:#15366b;border:1px solid #9ab9ee}\
@media(prefers-color-scheme:dark){\
.mh-warn{background:#3d2f0a;color:#fde68a;border-color:#926f1d}\
.mh-tls{background:#172947;color:#bfdbfe;border-color:#355996}}\
.mh-fp{font-family:ui-monospace,Consolas,monospace;font-size:12px;word-break:break-all}\
</style>";
    let head = before
        .replace("{{version}}", env!("CARGO_PKG_VERSION"))
        .replace("{{title}}", &html_escape(title))
        .replace("</head>", &format!("{style_extra}</head>"));
    let banner = if use_https {
        let fp = html_escape(cert_fingerprint.unwrap_or(""));
        format!(
            "<div class=\"mh-tls\" role=\"status\"><strong>Encrypted local HTTPS</strong> \
(self-signed certificate). Compare SHA-256 fingerprint with host: \
<code class=\"mh-fp\">{fp}</code></div>"
        )
    } else {
        "<div class=\"mh-warn\" role=\"alert\"><strong>Unencrypted local HTTP</strong> — \
use only on trusted Wi-Fi or hotspot.</div>"
            .to_owned()
    };
    let footer_text = if use_https {
        "Direct over local Wi-Fi · Encrypted local HTTPS (self-signed certificate). Compare SHA-256 fingerprint with host."
    } else {
        "Direct over local Wi-Fi · Unencrypted local HTTP — use only on trusted Wi-Fi or hotspot."
    };
    let tail = after
        .replace(
            "Direct over local Wi-Fi · Unencrypted HTTP. Use only on a network you trust.",
            footer_text,
        )
        .replace(
            "</body>",
            "<script>try{if(location.pathname.startsWith('/s/')){history.replaceState(null,'','/p/');}else if(location.hash){history.replaceState(null,'',location.pathname+location.search);}}catch{}</script></body>",
        );
    format!("{head}{banner}{body_html}{tail}")
}

async fn write_http_response<S: AsyncWrite + Unpin>(
    stream: &mut S,
    status: &str,
    content_type: &str,
    extra_headers: &[String],
    body: &[u8],
) -> Result<()> {
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n\
Referrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nConnection: close\r\n",
        body.len()
    );
    for h in extra_headers {
        head.push_str(h);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await?;
    Ok(())
}

async fn read_http_request_head<S: AsyncRead + Unpin>(
    stream: &mut S,
) -> Result<(String, String, HashMap<String, String>, Vec<u8>)> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        let n = timeout(Duration::from_secs(5), stream.read(&mut chunk))
            .await
            .context("Request timeout")??;
        ensure!(n > 0, "Connection closed");
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        ensure!(buf.len() <= MAX_HEADER_BYTES, "Headers too large");
    };
    let head_str = std::str::from_utf8(&buf[..header_end]).context("Invalid headers")?;
    let mut lines = head_str.lines();
    let req_line = lines.next().context("Missing request line")?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next().context("Missing method")?.to_string();
    let target = parts.next().context("Missing target")?.to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let leftover = buf[header_end + 4..].to_vec();
    Ok((method, target, headers, leftover))
}

async fn read_bounded_body<S: AsyncRead + Unpin>(
    stream: &mut S,
    mut body: Vec<u8>,
    content_len: usize,
    limit: usize,
) -> Result<Vec<u8>> {
    ensure!(content_len <= limit, "Request body too large");
    let mut chunk = [0u8; 2048];
    while body.len() < content_len {
        let n = timeout(Duration::from_secs(5), stream.read(&mut chunk))
            .await
            .context("Body timeout")??;
        ensure!(n > 0, "Truncated body");
        let need = (content_len - body.len()).min(n);
        body.extend_from_slice(&chunk[..need]);
    }
    body.truncate(content_len);
    Ok(body)
}

// Use the capability in the temporary Wi-Fi URL as the v2 PIN. Keep password
// challenges in the browser, and bind each API grant to one share and IP.
async fn prepare_download(
    cfg: &ShareConfig,
    state: &Mutex<ShareRuntimeState>,
    peer: IpAddr,
    query: &str,
) -> std::result::Result<Vec<u8>, &'static str> {
    let denied = "403 Forbidden";
    let existing = query_param(query, "sessionId");
    let id = if let Some(id) = existing {
        id.to_owned()
    } else {
        let pin = query_param(query, "pin").unwrap_or_default();
        if !meldhop_transfer::constant_time_eq_bytes(pin.as_bytes(), cfg.token.as_bytes()) {
            return Err("401 Unauthorized");
        }
        let id = format!(
            "ls-{}",
            meldhop_transfer::random_token_hex(16).map_err(|_| denied)?
        );
        let mut s = state.lock().map_err(|_| denied)?;
        if s.requests.len() >= MAX_PENDING_REQUESTS {
            return Err("429 Too Many Requests");
        }
        let decision = if s.approval_mode == ApprovalMode::AllowEveryone {
            RequestDecision::Approved
        } else {
            RequestDecision::Pending
        };
        s.requests.push(ShareRequestEntry {
            id: id.clone(),
            peer_ip: peer,
            client_hint: "LocalSend download".into(),
            decision,
            media: None,
        });
        id
    };
    let start = Instant::now();
    loop {
        let decision = download_decision(cfg, state, peer, &id);
        match decision {
            RequestDecision::Approved => break,
            RequestDecision::Pending
                if existing.is_none() && start.elapsed() < Duration::from_secs(60) =>
            {
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
            _ => {
                if existing.is_none()
                    && let Ok(mut s) = state.lock()
                {
                    s.requests.retain(|r| r.id != id);
                }
                return Err(denied);
            }
        }
    }
    let files: serde_json::Map<_, _> = cfg
        .files
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let key = i.to_string();
            (
                key.clone(),
                serde_json::json!({"id": key, "fileName": f.display_name,
        "size": f.size, "fileType": "application/octet-stream"}),
            )
        })
        .collect();
    let fingerprint = meldhop_transfer::sha256_hex(cfg.token.as_bytes());
    serde_json::to_vec(&serde_json::json!({
        "info": {"alias":"MeldHop", "version": "2.1", "deviceType":"desktop", "fingerprint":fingerprint, "download":true},
        "sessionId": id, "files": files,
    })).map_err(|_| denied)
}

fn download_decision(
    cfg: &ShareConfig,
    state: &Mutex<ShareRuntimeState>,
    peer: IpAddr,
    id: &str,
) -> RequestDecision {
    if id.starts_with("ls-")
        && cfg.expires_at.is_none_or(|at| at > Instant::now())
        && let Ok(s) = state.lock()
        && s.active
        && let Some(r) = s.requests.iter().find(|r| r.id == id && r.peer_ip == peer)
    {
        return r.decision;
    }
    RequestDecision::Denied
}

async fn handle_client(
    mut stream: ClientStream,
    peer_addr: SocketAddr,
    cfg: Arc<ShareConfig>,
    state: Arc<Mutex<ShareRuntimeState>>,
    stop_tx: watch::Sender<bool>,
) -> Result<()> {
    let result = handle_client_inner(&mut stream, peer_addr, cfg, state, stop_tx).await;
    let _ = timeout(Duration::from_secs(3), stream.shutdown()).await;
    result
}

async fn handle_client_inner(
    mut stream: &mut ClientStream,
    peer_addr: SocketAddr,
    cfg: Arc<ShareConfig>,
    state: Arc<Mutex<ShareRuntimeState>>,
    stop_tx: watch::Sender<bool>,
) -> Result<()> {
    let shell = |title: &str, body_html: &str| {
        page_shell_for_scheme(
            title,
            body_html,
            cfg.use_https,
            cfg.cert_fingerprint.as_deref(),
        )
    };
    let (method, target, headers, leftover) = match read_http_request_head(&mut stream).await {
        Ok(req) => req,
        Err(_) => {
            return write_http_response(
                &mut stream,
                "400 Bad Request",
                "text/plain; charset=utf-8",
                &[],
                b"Bad request",
            )
            .await;
        }
    };
    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let is_upload_route = method == "POST" && target.contains("/upload");
    let is_note_route = method == "POST" && target.contains("/note");
    let body = if is_upload_route {
        Vec::new()
    } else {
        let limit = if is_note_route {
            32 * 1024
        } else {
            MAX_BODY_BYTES
        };
        match read_bounded_body(&mut stream, leftover.clone(), content_len as usize, limit).await {
            Ok(b) => b,
            Err(_) => {
                return write_http_response(
                    &mut stream,
                    "413 Payload Too Large",
                    "text/plain; charset=utf-8",
                    &[],
                    b"Payload too large",
                )
                .await;
            }
        }
    };
    if !matches!(method.as_str(), "GET" | "POST") {
        return write_http_response(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain; charset=utf-8",
            &[],
            b"Method not allowed",
        )
        .await;
    }
    let (active, approval_mode) = state
        .lock()
        .map(|s| (s.active, s.approval_mode))
        .unwrap_or((false, ApprovalMode::ManualApprove));
    if !active || cfg.expires_at.is_some_and(|exp| Instant::now() >= exp) {
        let html = shell(
            "Link unavailable",
            "<h1>Share ended</h1><p>This link has expired or been stopped by the host.</p>",
        );
        return write_http_response(
            &mut stream,
            "410 Gone",
            "text/html; charset=utf-8",
            &[],
            html.as_bytes(),
        )
        .await;
    }

    let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
    let token_base = format!("/s/{}", cfg.token);
    let api = cfg.password_hash.is_none() && !cfg.files.is_empty();
    if api && method == "POST" && path == "/api/localsend/v2/prepare-download" {
        let (code, data) = match prepare_download(&cfg, &state, peer_addr.ip(), query).await {
            Ok(data) => ("200 OK", data),
            Err(code) => (code, Vec::new()),
        };
        return write_http_response(&mut stream, code, "application/json", &[], &data).await;
    }
    // Reuse the browser's streaming path, including one-time and expiry rules.
    let mapped;
    let (path, query) = if api && method == "GET" && path == "/api/localsend/v2/download" {
        let id = query_param(query, "sessionId").unwrap_or_default();
        let idx = query_param(query, "fileId").and_then(|s| s.parse::<usize>().ok());
        if download_decision(&cfg, &state, peer_addr.ip(), id) != RequestDecision::Approved {
            return write_http_response(&mut stream, "403 Forbidden", "text/plain", &[], b"").await;
        }
        let Some(idx) = idx else {
            return write_http_response(&mut stream, "404 Not Found", "text/plain", &[], b"").await;
        };
        mapped = (format!("{token_base}/file"), format!("req={id}&i={idx}"));
        (mapped.0.as_str(), mapped.1.as_str())
    } else {
        (path, query)
    };

    let peer_ip = peer_addr.ip();
    let incoming_session_tok = headers
        .get("cookie")
        .and_then(|c| extract_cookie(c, SESSION_COOKIE_NAME));

    // One-time bootstrap exchange: trade /s/<token> for an HttpOnly; SameSite=Strict
    // session cookie on Path=/ and redirect to /p/ so the secret leaves the URL bar,
    // browser history, screenshots, and Referer headers immediately.
    if method == "GET" && (path == token_base || path == format!("{token_base}/")) {
        if is_prefetch_request(&headers) {
            return write_http_response(&mut stream, "204 No Content", "text/plain", &[], b"")
                .await;
        }
        let ua = headers.get("user-agent").map(String::as_str).unwrap_or("");
        enum BootstrapOutcome {
            Reuse,
            Revoked,
            Consumed,
            Full,
            Issued(String),
        }
        let outcome = {
            let mut s = state
                .lock()
                .map_err(|_| anyhow::anyhow!("Share unavailable"))?;
            let existing = incoming_session_tok.and_then(|tok| {
                s.portal_sessions
                    .iter()
                    .find(|ps| {
                        ps.entry.peer_ip == peer_ip
                            && meldhop_transfer::constant_time_eq_bytes(
                                ps.cookie_token.as_bytes(),
                                tok.as_bytes(),
                            )
                    })
                    .map(|ps| ps.entry.revoked)
            });
            match existing {
                Some(false) => BootstrapOutcome::Reuse,
                Some(true) => BootstrapOutcome::Revoked,
                None if s.bootstrap_consumed
                    && (s.approval_mode == ApprovalMode::ManualApprove || cfg.one_time) =>
                {
                    BootstrapOutcome::Consumed
                }
                None if s.portal_sessions.len() >= MAX_PORTAL_SESSIONS => BootstrapOutcome::Full,
                None => {
                    let cookie_tok = meldhop_transfer::random_token_hex(24)?;
                    let sess_id = meldhop_transfer::random_token_hex(8)?;
                    let now = now_unix_secs();
                    let label = format!("Browser #{}", s.next_session_num);
                    s.next_session_num += 1;
                    s.bootstrap_consumed = true;
                    let approved_at_secs =
                        (s.approval_mode == ApprovalMode::AllowEveryone).then_some(now);
                    s.portal_sessions.push(PortalSession {
                        entry: BrowserSessionEntry {
                            id: sess_id,
                            label,
                            peer_ip,
                            client_hint: summarize_client(ua),
                            connected_at_secs: now,
                            approved_at_secs,
                            request_id: None,
                            revoked: false,
                        },
                        cookie_token: cookie_tok.clone(),
                        pw_authed: cfg.password_hash.is_none(),
                    });
                    BootstrapOutcome::Issued(cookie_tok)
                }
            }
        };
        return match outcome {
            BootstrapOutcome::Reuse => {
                write_http_response(
                    &mut stream,
                    "303 See Other",
                    "text/plain; charset=utf-8",
                    &[format!("Location: {PORTAL_BASE}/")],
                    b"",
                )
                .await
            }
            BootstrapOutcome::Issued(tok) => {
                write_http_response(
                    &mut stream,
                    "303 See Other",
                    "text/plain; charset=utf-8",
                    &[
                        session_cookie_header(SESSION_COOKIE_NAME, &tok, cfg.use_https),
                        format!("Location: {PORTAL_BASE}/"),
                    ],
                    b"",
                )
                .await
            }
            BootstrapOutcome::Revoked => {
                write_http_response(
                    &mut stream,
                    "403 Forbidden",
                    "text/html; charset=utf-8",
                    &[clear_cookie_header(SESSION_COOKIE_NAME, cfg.use_https)],
                    shell(
                        "Access revoked",
                        "<h1>Access revoked</h1><p>The host ended this browser session.</p>",
                    )
                    .as_bytes(),
                )
                .await
            }
            BootstrapOutcome::Consumed => {
                write_http_response(
                    &mut stream,
                    "410 Gone",
                    "text/html; charset=utf-8",
                    &[],
                    shell(
                        "Link already used",
                        "<h1>Link already used</h1><p>This one-time link has already started a browser session. Ask the host to allow another browser or create a new link.</p>",
                    )
                    .as_bytes(),
                )
                .await
            }
            BootstrapOutcome::Full => {
                write_http_response(
                    &mut stream,
                    "429 Too Many Requests",
                    "text/plain; charset=utf-8",
                    &[],
                    b"Too many browser sessions",
                )
                .await
            }
        };
    }

    let is_portal = path == PORTAL_BASE || path.starts_with("/p/");
    let (base, subpath, active_session_id, session_pw_authed) = if is_portal {
        let Some(tok) = incoming_session_tok else {
            return write_http_response(
                &mut stream,
                "403 Forbidden",
                "text/html; charset=utf-8",
                &[],
                shell(
                    "Session required",
                    "<h1>Open link from host</h1><p>Scan the QR code or open the link from the host device to start a session.</p>",
                )
                .as_bytes(),
            )
            .await;
        };
        let lookup = state.lock().ok().and_then(|s| {
            s.portal_sessions
                .iter()
                .find(|ps| {
                    ps.entry.peer_ip == peer_ip
                        && meldhop_transfer::constant_time_eq_bytes(
                            ps.cookie_token.as_bytes(),
                            tok.as_bytes(),
                        )
                })
                .map(|ps| (ps.entry.id.clone(), ps.entry.revoked, ps.pw_authed))
        });
        let Some((sid, revoked, pw_ok)) = lookup else {
            return write_http_response(
                &mut stream,
                "403 Forbidden",
                "text/plain; charset=utf-8",
                &[clear_cookie_header(SESSION_COOKIE_NAME, cfg.use_https)],
                b"Invalid session",
            )
            .await;
        };
        if revoked {
            return write_http_response(
                &mut stream,
                "403 Forbidden",
                "text/html; charset=utf-8",
                &[clear_cookie_header(SESSION_COOKIE_NAME, cfg.use_https)],
                shell(
                    "Access revoked",
                    "<h1>Access revoked</h1><p>The host ended this browser session.</p>",
                )
                .as_bytes(),
            )
            .await;
        }
        (
            PORTAL_BASE.to_owned(),
            &path[PORTAL_BASE.len()..],
            Some(sid),
            pw_ok,
        )
    } else {
        if !path.starts_with(&token_base) {
            return write_http_response(
                &mut stream,
                "404 Not Found",
                "text/plain; charset=utf-8",
                &[],
                b"Not found",
            )
            .await;
        }
        let provided_tok = path
            .strip_prefix("/s/")
            .and_then(|s| s.split('/').next())
            .unwrap_or("");
        if !meldhop_transfer::constant_time_eq_bytes(provided_tok.as_bytes(), cfg.token.as_bytes())
        {
            return write_http_response(
                &mut stream,
                "404 Not Found",
                "text/plain; charset=utf-8",
                &[],
                b"Not found",
            )
            .await;
        }
        let sid_revoked = incoming_session_tok.and_then(|tok| {
            state.lock().ok().and_then(|s| {
                s.portal_sessions
                    .iter()
                    .find(|ps| {
                        ps.entry.peer_ip == peer_ip
                            && meldhop_transfer::constant_time_eq_bytes(
                                ps.cookie_token.as_bytes(),
                                tok.as_bytes(),
                            )
                    })
                    .map(|ps| (ps.entry.id.clone(), ps.entry.revoked, ps.pw_authed))
            })
        });
        if matches!(sid_revoked, Some((_, true, _))) {
            return write_http_response(
                &mut stream,
                "403 Forbidden",
                "text/plain; charset=utf-8",
                &[clear_cookie_header(SESSION_COOKIE_NAME, cfg.use_https)],
                b"Access revoked",
            )
            .await;
        }
        let (sid, pw_ok) = match sid_revoked {
            Some((id, _, ok)) => (Some(id), ok),
            None => (None, false),
        };
        (token_base.clone(), &path[token_base.len()..], sid, pw_ok)
    };

    let authed = if cfg.password_hash.is_some() {
        session_pw_authed
            || headers
                .get("cookie")
                .and_then(|c| extract_cookie(c, SHARE_COOKIE_NAME))
                .is_some_and(|tok| {
                    state
                        .lock()
                        .map(|s| {
                            s.auth_sessions.iter().any(|ok| {
                                meldhop_transfer::constant_time_eq_bytes(
                                    ok.as_bytes(),
                                    tok.as_bytes(),
                                )
                            })
                        })
                        .unwrap_or(false)
                })
    } else {
        true
    };

    if subpath == "/unlock" && method == "POST" {
        let Some((salt, expected_hash)) = &cfg.password_hash else {
            return write_http_response(
                &mut stream,
                "303 See Other",
                "text/plain; charset=utf-8",
                &[format!("Location: {base}/")],
                b"",
            )
            .await;
        };
        let locked = state.lock().ok().and_then(|s| {
            s.failed_auth
                .get(&peer_ip)
                .and_then(|(_, until)| *until)
                .filter(|u| Instant::now() < *u)
        });
        if locked.is_some() {
            let html = shell(
                "Too many attempts",
                "<h1>Temporarily locked</h1><p>Too many wrong passwords. Wait a minute and retry.</p>",
            );
            return write_http_response(
                &mut stream,
                "429 Too Many Requests",
                "text/html; charset=utf-8",
                &[],
                html.as_bytes(),
            )
            .await;
        }
        let body_str = String::from_utf8_lossy(&body);
        let supplied = parse_form_field(&body_str, "password").unwrap_or_default();
        let actual = hash_password(salt, &supplied);
        if meldhop_transfer::constant_time_eq_bytes(actual.as_bytes(), expected_hash.as_bytes()) {
            let sess = meldhop_transfer::random_token_hex(16)?;
            if let Ok(mut s) = state.lock() {
                s.failed_auth.remove(&peer_ip);
                s.auth_sessions.push(sess.clone());
                if let Some(sid) = active_session_id.as_deref()
                    && let Some(ps) = s.portal_sessions.iter_mut().find(|ps| ps.entry.id == sid)
                {
                    ps.pw_authed = true;
                }
            }
            let cookie = session_cookie_header(SHARE_COOKIE_NAME, &sess, cfg.use_https);
            return write_http_response(
                &mut stream,
                "303 See Other",
                "text/plain; charset=utf-8",
                &[cookie, format!("Location: {base}/")],
                b"",
            )
            .await;
        }
        let locked_now = state
            .lock()
            .map(|mut s| {
                let entry = s.failed_auth.entry(peer_ip).or_insert((0, None));
                entry.0 += 1;
                if entry.0 >= MAX_AUTH_FAILURES {
                    entry.1 = Some(Instant::now() + Duration::from_secs(LOCKOUT_SECS));
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
        let (status, msg) = if locked_now {
            (
                "429 Too Many Requests",
                "Too many wrong passwords. Locked for 60 seconds.",
            )
        } else {
            ("401 Unauthorized", "Wrong password. Please try again.")
        };
        let html = shell(
            "Password required",
            &format!(
                "<h1>Protected share</h1><p class=\"err\">{msg}</p>\
<form method=\"post\" action=\"{base}/unlock\">\
<input type=\"password\" name=\"password\" placeholder=\"Enter password or PIN\" required>\
<button class=\"btn\" type=\"submit\">Unlock</button></form>"
            ),
        );
        return write_http_response(
            &mut stream,
            status,
            "text/html; charset=utf-8",
            &[],
            html.as_bytes(),
        )
        .await;
    }

    if !authed {
        let html = shell(
            "Password required",
            &format!(
                "<h1>MeldHop Share</h1><p>Enter the password or PIN from the host device.</p>\
<form method=\"post\" action=\"{base}/unlock\">\
<input type=\"password\" name=\"password\" placeholder=\"Password or PIN\" required autofocus>\
<button class=\"btn\" type=\"submit\">Unlock</button></form>"
            ),
        );
        return write_http_response(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            &[],
            html.as_bytes(),
        )
        .await;
    }

    let request_id = query_param(query, "req").unwrap_or("");
    let has_browser_cookie = |s: &ShareRuntimeState| {
        !cfg.extended()
            || s.browser_cookies.get(request_id).is_some_and(|expected| {
                headers
                    .get("cookie")
                    .and_then(|h| extract_cookie(h, BROWSER_COOKIE_NAME))
                    .is_some_and(|got| {
                        meldhop_transfer::constant_time_eq_bytes(
                            expected.as_bytes(),
                            got.as_bytes(),
                        )
                    })
            })
    };
    if cfg.extended()
        && !matches!(subpath, "" | "/" | "/request")
        && !request_id.starts_with("ls-")
        && !state.lock().is_ok_and(|s| has_browser_cookie(&s))
    {
        return write_http_response(
            &mut stream,
            "403 Forbidden",
            "text/plain",
            &[],
            b"Request access on this browser.",
        )
        .await;
    }

    if subpath.is_empty() || subpath == "/" {
        let body_html = match approval_mode {
            ApprovalMode::AllowEveryone => share_contents(&cfg, &base, ""),
            ApprovalMode::ManualApprove => format!(
                "<h1>MeldHop local portal</h1>\
<div class=\"file\">Request access to this temporary share.</div>\
<form method=\"post\" action=\"{base}/request\">\
<button class=\"btn\" type=\"submit\">Request access</button></form>\
<p>The host must approve your request before downloading or uploading starts.</p>"
            ),
        };
        let html = shell("Local share", &body_html);
        return write_http_response(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            &[],
            html.as_bytes(),
        )
        .await;
    }

    if subpath == "/request" && method == "POST" {
        if approval_mode == ApprovalMode::AllowEveryone {
            return write_http_response(
                &mut stream,
                "303 See Other",
                "text/plain; charset=utf-8",
                &[format!("Location: {base}/")],
                b"",
            )
            .await;
        }
        let ua = headers.get("user-agent").map(String::as_str).unwrap_or("");
        let req_id = meldhop_transfer::random_token_hex(16)?;
        let browser_cookie = meldhop_transfer::random_token_hex(24)?;
        let queued = state
            .lock()
            .map(|mut s| {
                if s.requests.len() >= MAX_PENDING_REQUESTS {
                    return false;
                }
                if cfg.extended() {
                    s.browser_cookies
                        .insert(req_id.clone(), browser_cookie.clone());
                }
                if let Some(sid) = active_session_id.as_deref()
                    && let Some(ps) = s.portal_sessions.iter_mut().find(|ps| ps.entry.id == sid)
                {
                    ps.entry.request_id = Some(req_id.clone());
                    ps.entry.client_hint = summarize_client(ua);
                }
                s.requests.push(ShareRequestEntry {
                    id: req_id.clone(),
                    peer_ip,
                    client_hint: summarize_client(ua),
                    decision: RequestDecision::Pending,
                    media: None,
                });
                true
            })
            .unwrap_or(false);
        if !queued {
            return write_http_response(
                &mut stream,
                "429 Too Many Requests",
                "text/plain; charset=utf-8",
                &[],
                b"Too many pending requests",
            )
            .await;
        }
        // Keep meldhop_browser as the first Set-Cookie header for compatibility with portal_tests.rs.
        return write_http_response(
            &mut stream,
            "303 See Other",
            "text/plain; charset=utf-8",
            &[
                session_cookie_header(BROWSER_COOKIE_NAME, &browser_cookie, cfg.use_https),
                format!("Location: {base}/wait?req={req_id}"),
            ],
            b"",
        )
        .await;
    }

    // A reverse-download grant never unlocks a browser session or its extra capabilities.
    if request_id.starts_with("ls-")
        && !(path == format!("{token_base}/file")
            && target.starts_with("/api/localsend/v2/download?"))
    {
        return write_http_response(
            &mut stream,
            "403 Forbidden",
            "text/plain",
            &[],
            b"Browser access required",
        )
        .await;
    }
    if matches!(subpath, "/folder" | "/item" | "/media") {
        return match &mut stream {
            ClientStream::Plain(tcp) => {
                portal::route(
                    tcp,
                    &cfg,
                    &state,
                    portal::Request {
                        method: &method,
                        subpath,
                        query,
                        headers: &headers,
                        body: &body,
                        ip: peer_ip,
                        id: request_id,
                    },
                )
                .await
            }
            ClientStream::Tls(_) => {
                write_http_response(
                    &mut stream,
                    "501 Not Implemented",
                    "text/plain; charset=utf-8",
                    &[],
                    b"Folder browsing and media remote are not available over HTTPS yet.",
                )
                .await
            }
        };
    }
    if subpath == "/wait" {
        let req_id = query_param(query, "req").unwrap_or("");
        let decision = if approval_mode == ApprovalMode::AllowEveryone {
            Some(RequestDecision::Approved)
        } else {
            state.lock().ok().and_then(|s| {
                s.requests
                    .iter()
                    .find(|r| r.id == req_id && r.peer_ip == peer_ip)
                    .map(|r| r.decision)
            })
        };
        let (refresh_hdr, html) = match decision {
            Some(RequestDecision::Pending) => (
                vec![format!("Refresh: 2; url={base}/wait?req={req_id}")],
                shell(
                    "Waiting for approval",
                    &format!(
                        "<h1>Waiting for approval</h1><div class=\"file\">Match this code on the PC <strong>{}</strong></div><p>Approve this browser in MeldHop. This page updates automatically.</p>",
                        approval_code(req_id)
                    ),
                ),
            ),
            Some(RequestDecision::Approved) => {
                let req_suffix = if approval_mode == ApprovalMode::ManualApprove {
                    format!("req={req_id}")
                } else {
                    String::new()
                };
                let h = share_contents(&cfg, &base, &req_suffix);
                (Vec::new(), shell("Approved", &h))
            }
            _ => (
                Vec::new(),
                shell(
                    "Denied",
                    "<h1>Request denied</h1><p>The host did not approve this download.</p>",
                ),
            ),
        };
        return write_http_response(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            &refresh_hdr,
            html.as_bytes(),
        )
        .await;
    }

    // Re-evaluate live grants during transfers. An approval is never a blanket
    // permission to continue streaming after the user revokes the browser.
    let permitted = |s: &ShareRuntimeState| {
        let session_revoked = active_session_id.as_deref().is_some_and(|sid| {
            s.portal_sessions
                .iter()
                .find(|ps| ps.entry.id == sid)
                .is_none_or(|ps| ps.entry.revoked)
        });
        s.active
            && !session_revoked
            && cfg.expires_at.is_none_or(|at| Instant::now() < at)
            && if s.approval_mode == ApprovalMode::AllowEveryone && !request_id.starts_with("ls-") {
                true
            } else {
                s.requests.iter().any(|r| {
                    r.id == request_id
                        && r.peer_ip == peer_ip
                        && r.decision == RequestDecision::Approved
                })
            }
    };
    let authorized = || state.lock().is_ok_and(|s| permitted(&s));
    if !authorized() {
        return write_http_response(
            &mut stream,
            "403 Forbidden",
            "text/plain",
            &[],
            b"Host approval required",
        )
        .await;
    }
    if subpath == "/note" && method == "POST" {
        if !cfg.allow_upload {
            return write_http_response(
                &mut stream,
                "403 Forbidden",
                "text/plain; charset=utf-8",
                &[],
                b"Uploads are disabled",
            )
            .await;
        }
        let body_str = String::from_utf8_lossy(&body);
        let text = parse_form_field(&body_str, "text")
            .unwrap_or_default()
            .trim()
            .to_string();
        if text.is_empty() {
            return write_http_response(
                &mut stream,
                "400 Bad Request",
                "text/plain; charset=utf-8",
                &[],
                b"Empty message",
            )
            .await;
        }
        let ua = headers.get("user-agent").map(String::as_str).unwrap_or("");
        {
            let mut s = state
                .lock()
                .map_err(|_| anyhow::anyhow!("Share unavailable"))?;
            ensure!(permitted(&s), "Access ended");
            s.uploads_completed += 1;
            s.received_queue.push(WebReceivedItem {
                title: text.clone(),
                sender: format!("Web · {}", summarize_client(ua)),
                path: None,
                size: text.len() as u64,
            });
        }
        let req_q = query_param(query, "req")
            .filter(|r| r.len() == 32 && r.bytes().all(|c| c.is_ascii_hexdigit()))
            .map(|r| format!("/wait?req={r}"))
            .unwrap_or_default();
        let html = shell(
            "Sent",
            &format!(
                "<h1>Message sent</h1><div class=\"file\">{}</div>\
<a class=\"btn\" href=\"{base}{req_q}\">Back to portal</a>",
                html_escape(&text)
            ),
        );
        return write_http_response(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            &["X-MeldHop-Accepted: note".into()],
            html.as_bytes(),
        )
        .await;
    }

    if subpath == "/upload" && method == "POST" {
        if !cfg.allow_upload {
            return write_http_response(
                &mut stream,
                "403 Forbidden",
                "text/plain; charset=utf-8",
                &[],
                b"Uploads are disabled",
            )
            .await;
        }
        if headers
            .get("content-length")
            .and_then(|v| v.parse::<u64>().ok())
            .is_none()
            || content_len > meldhop_protocol::STREAM_LIMIT
        {
            return write_http_response(
                &mut stream,
                "413 Payload Too Large",
                "text/plain; charset=utf-8",
                &[],
                b"File exceeds transfer limit",
            )
            .await;
        }
        let raw_name = query_param(query, "name")
            .map(form_decode)
            .unwrap_or_else(|| "web-upload.bin".into());
        let safe_name = sanitize_local_filename(&raw_name);
        let base_dir = cfg
            .receive_dir
            .clone()
            .or_else(|| crate::storage::app_root().ok().map(|r| r.join("files")))
            .context("No receive folder configured")?;
        let (dir, dest) = crate::storage::unique_file_destination(&base_dir, &safe_name)?;
        let mut out_file = File::create(&dest).await?;
        let mut written = 0u64;
        if !leftover.is_empty() {
            let take = (leftover.len() as u64).min(content_len) as usize;
            out_file.write_all(&leftover[..take]).await?;
            written += take as u64;
        }
        let mut buf = vec![0u8; CHUNK_SIZE];
        while written < content_len {
            let want = ((content_len - written) as usize).min(CHUNK_SIZE);
            let n = timeout(Duration::from_secs(60), stream.read(&mut buf[..want])).await??;
            if n == 0 {
                drop(out_file);
                let _ = std::fs::remove_file(&dest);
                return write_http_response(
                    &mut stream,
                    "400 Bad Request",
                    "text/plain; charset=utf-8",
                    &[],
                    b"Incomplete upload",
                )
                .await;
            }
            ensure!(authorized(), "Upload access ended");
            out_file.write_all(&buf[..n]).await?;
            written += n as u64;
        }
        out_file.flush().await?;
        out_file.sync_data().await?;
        drop(out_file);
        let ua = headers.get("user-agent").map(String::as_str).unwrap_or("");
        {
            let mut s = state
                .lock()
                .map_err(|_| anyhow::anyhow!("Share unavailable"))?;
            ensure!(permitted(&s), "Share ended before upload completed");
            let _ = dir.keep();
            s.uploads_completed += 1;
            s.received_queue.push(WebReceivedItem {
                title: safe_name,
                sender: format!("Web · {}", summarize_client(ua)),
                path: Some(dest),
                size: written,
            });
        }
        return write_http_response(
            &mut stream,
            "200 OK",
            "text/plain; charset=utf-8",
            &[],
            b"OK",
        )
        .await;
    }

    if (subpath == "/file" || subpath == "/all.zip") && method == "GET" {
        if subpath == "/all.zip" {
            let Some(zip_len) = stored_zip_total_len(&cfg.files) else {
                return write_http_response(
                    &mut stream,
                    "413 Payload Too Large",
                    "text/plain; charset=utf-8",
                    &[],
                    b"Combined files exceed ZIP32 size limit. Download files individually.",
                )
                .await;
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {zip_len}\r\n\
Content-Disposition: attachment; filename=\"meldhop-share.zip\"\r\n\
X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n\
Referrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(head.as_bytes()).await?;
            stream_stored_zip(&mut stream, &cfg.files, &authorized).await?;
        } else {
            let idx = query_param(query, "i")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
            let Some(item) = cfg.files.get(idx) else {
                return write_http_response(
                    &mut stream,
                    "404 Not Found",
                    "text/plain; charset=utf-8",
                    &[],
                    b"File not found",
                )
                .await;
            };
            let mut file = File::open(&item.path).await?;
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\
Content-Disposition: attachment; filename=\"{}\"\r\n\
X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n\
Referrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nConnection: close\r\n\r\n",
                item.size, item.ascii_download_name
            );
            stream.write_all(head.as_bytes()).await?;
            let mut buf = vec![0u8; CHUNK_SIZE];
            loop {
                let n = file.read(&mut buf).await?;
                if n == 0 {
                    break;
                }
                ensure!(authorized(), "Access ended");
                stream.write_all(&buf[..n]).await?;
            }
            stream.flush().await?;
        }
        if let Ok(mut s) = state.lock() {
            s.downloads_completed += 1;
            if cfg.one_time {
                s.active = false;
                s.status_note = "One-time download completed. Share stopped.".into();
                let _ = stop_tx.send(true);
            }
        }
        return Ok(());
    }

    bail!("Unhandled share route");
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key).then_some(v)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    mod portal_tests {
        include!("lan_share/portal_tests.rs");
    }

    async fn raw_http_bytes(addr: SocketAddr, req: &str) -> Vec<u8> {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        stream.read_to_end(&mut out).await.unwrap();
        out
    }

    async fn raw_http(addr: SocketAddr, req: &str) -> String {
        String::from_utf8_lossy(&raw_http_bytes(addr, req).await).into_owned()
    }

    fn addr_from_url(url: &str) -> (SocketAddr, String) {
        let rest = url.strip_prefix("http://").unwrap();
        let (hp, path) = rest.split_once('/').unwrap();
        (hp.parse().unwrap(), format!("/{path}"))
    }

    #[test]
    fn html_escape_and_unique_names() {
        assert_eq!(
            html_escape("<script>alert('x')</script>"),
            "&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;"
        );
        assert_eq!(safe_header_filename("a\"b\r\nc.txt"), "a_b__c.txt");
        let mut used = HashSet::new();
        assert_eq!(make_unique_ascii_name("photo.jpg", &mut used), "photo.jpg");
        assert_eq!(
            make_unique_ascii_name("photo.jpg", &mut used),
            "photo (1).jpg"
        );
    }

    #[test]
    fn reverse_api_requires_link_then_approval_and_scopes_files() {
        let rt = Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("only.txt");
        std::fs::write(&file, "verified").unwrap();
        let share = LanShareSession::start_internal(
            &rt,
            Ipv4Addr::LOCALHOST,
            vec![file],
            None,
            ApprovalMode::ManualApprove,
            false,
            Some(Duration::from_secs(90)),
            ShareOptions::default(),
        )
        .unwrap();
        let (addr, _) = addr_from_url(&share.cfg.url);
        rt.block_on(async {
            let prepare = |params: &str| format!("POST /api/localsend/v2/prepare-download?{params} HTTP/1.1\r\nHost: x\r\n\r\n");
            let fetch = |id: &str, file: &str| format!("GET /api/localsend/v2/download?sessionId={id}&fileId={file} HTTP/1.1\r\nHost: x\r\n\r\n");
            assert!(raw_http(addr, &prepare("pin=bad")).await.starts_with("HTTP/1.1 401"));
            let request = prepare(&format!("pin={}",share.cfg.token));
            let task = tokio::spawn(async move {raw_http(addr, &request).await});
            let id = timeout(Duration::from_secs(3), async {
                loop {
                    if let Some(r) = share.snapshot().requests.first() { break r.id.clone(); }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }).await.unwrap();
            assert!(raw_http(addr,&fetch(&id,"0")).await.starts_with("HTTP/1.1 403"));
            share.set_decision(&id, RequestDecision::Approved);
            assert!(task.await.unwrap().contains("only.txt"));
            assert!(raw_http(addr, &prepare(&format!("sessionId={id}"))).await.contains("only.txt"));
            assert!(raw_http(addr,&fetch(&id,"../file")).await.starts_with("HTTP/1.1 404"));
            assert!(raw_http(addr,&fetch(&id,"0")).await.ends_with("verified"));
            share.set_decision(&id, RequestDecision::Denied);
            assert!(raw_http(addr,&fetch(&id,"0")).await.starts_with("HTTP/1.1 403"));
        });
    }

    #[test]
    fn wrong_token_password_lockout_multi_zip_and_live_mode_toggle() {
        let rt = Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let f1 = dir.path().join("hello.txt");
        let f2 = dir.path().join("second.txt");
        std::fs::write(&f1, "meldhop-browser-share-bytes").unwrap();
        std::fs::write(&f2, "second-payload").unwrap();

        // 1. Password lockout
        let s1 = LanShareSession::start_internal(
            &rt,
            Ipv4Addr::LOCALHOST,
            vec![f1.clone()],
            Some("4321"),
            ApprovalMode::AllowEveryone,
            false,
            Some(Duration::from_secs(60)),
            ShareOptions::default(),
        )
        .unwrap();
        let (addr, base) = addr_from_url(&s1.cfg.url);
        rt.block_on(async {
            let bad = raw_http(addr, "GET /s/wrong HTTP/1.1\r\nHost: x\r\n\r\n").await;
            assert!(bad.starts_with("HTTP/1.1 404"));
            for i in 0..MAX_AUTH_FAILURES {
                let body = "password=0000";
                let resp = raw_http(
                    addr,
                    &format!(
                        "POST {base}/unlock HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    ),
                )
                .await;
                if i + 1 < MAX_AUTH_FAILURES {
                    assert!(resp.starts_with("HTTP/1.1 401"));
                } else {
                    assert!(resp.starts_with("HTTP/1.1 429"));
                }
            }
        });
        s1.stop();

        // 2. Multi-file, ZIP magic bytes, live ManualApprove -> AllowEveryone toggle, and one-time shutdown
        let s2 = LanShareSession::start_internal(
            &rt,
            Ipv4Addr::LOCALHOST,
            vec![f1, f2],
            None,
            ApprovalMode::ManualApprove,
            false,
            Some(Duration::from_secs(60)),
            ShareOptions::default(),
        )
        .unwrap();
        let (addr2, base2) = addr_from_url(&s2.cfg.url);
        rt.block_on(async {
            let blocked = raw_http(
                addr2,
                &format!("GET {base2}/file?i=0 HTTP/1.1\r\nHost: x\r\n\r\n"),
            )
            .await;
            assert!(blocked.starts_with("HTTP/1.1 403"));

            // Live flip to AllowEveryone without restarting the server
            s2.set_approval_mode(ApprovalMode::AllowEveryone);
            let boot = raw_http(addr2, &format!("GET {base2} HTTP/1.1\r\nHost: x\r\n\r\n")).await;
            assert!(boot.starts_with("HTTP/1.1 303"));
            assert!(boot.contains("Location: /p/"));
            assert!(boot.contains("Referrer-Policy: no-referrer"));
            assert!(boot.contains("Cache-Control: no-store"));
            let cookie = boot
                .split("Set-Cookie: ")
                .nth(1)
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .to_owned();
            assert!(boot.contains("HttpOnly; SameSite=Strict"));
            let page = raw_http(
                addr2,
                &format!("GET /p/ HTTP/1.1\r\nHost: x\r\nCookie: {cookie}\r\n\r\n"),
            )
            .await;
            assert!(page.contains("Download all (.zip)"));
            assert!(page.contains("Unencrypted local HTTP"));
            assert!(page.contains("history.replaceState"));
            let dl2 = raw_http(
                addr2,
                &format!("GET /p/file?i=1 HTTP/1.1\r\nHost: x\r\nCookie: {cookie}\r\n\r\n"),
            )
            .await;
            assert!(dl2.starts_with("HTTP/1.1 200 OK"));
            assert!(dl2.ends_with("second-payload"));

            let zip_raw = raw_http_bytes(
                addr2,
                &format!("GET /p/all.zip HTTP/1.1\r\nHost: x\r\nCookie: {cookie}\r\n\r\n"),
            )
            .await;
            let split = zip_raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            let zip_body = &zip_raw[split + 4..];
            assert!(zip_body.starts_with(&[0x50, 0x4b, 0x03, 0x04]));
            assert!(zip_body.windows(9).any(|w| w == b"hello.txt"));
            assert!(zip_body.windows(10).any(|w| w == b"second.txt"));
            assert!(zip_body.windows(4).any(|w| w == [0x50, 0x4b, 0x05, 0x06]));
        });
        s2.stop();
    }

    #[test]
    fn browser_note_and_upload_require_host_approval_and_return_receipts() {
        let rt = Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let share = LanShareSession::start_internal(
            &rt,
            Ipv4Addr::LOCALHOST,
            vec![],
            None,
            ApprovalMode::ManualApprove,
            false,
            None,
            ShareOptions {
                host_note: "https://example.org/?a=<private>&b=1".into(),
                allow_upload: true,
                receive_dir: Some(dir.path().to_owned()),
                ..Default::default()
            },
        )
        .unwrap();
        let (addr, base) = addr_from_url(&share.cfg.url);
        rt.block_on(async {
            let boot = raw_http(
                addr,
                &format!("GET {base} HTTP/1.1\r\nHost: test\r\n\r\n"),
            )
            .await;
            assert!(boot.starts_with("HTTP/1.1 303"));
            assert!(boot.contains("Location: /p/"));
            assert!(boot.contains("Path=/; HttpOnly; SameSite=Strict"));
            assert!(boot.contains("Referrer-Policy: no-referrer"));
            assert!(boot.contains("Cache-Control: no-store"));
            let cookie = boot
                .split("Set-Cookie: ")
                .nth(1)
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .to_owned();
            // Second uncookied visit is blocked by single-use bootstrap consumption.
            let second = raw_http(
                addr,
                &format!("GET {base} HTTP/1.1\r\nHost: test\r\n\r\n"),
            )
            .await;
            assert!(second.starts_with("HTTP/1.1 410"));

            let page = raw_http(
                addr,
                &format!("GET /p/ HTTP/1.1\r\nHost: test\r\nCookie: {cookie}\r\n\r\n"),
            )
            .await;
            assert!(!page.contains("example.org"));
            let request = raw_http(
                addr,
                &format!("POST /p/request HTTP/1.1\r\nHost: test\r\nCookie: {cookie}\r\nContent-Length: 0\r\n\r\n"),
            )
            .await;
            let id = request.split("/wait?req=").nth(1).unwrap().lines().next().unwrap();
            let note = "text=https%3A%2F%2Fexample.org";
            let send = format!(
                "POST /p/note?req={id} HTTP/1.1\r\nHost: test\r\nCookie: {cookie}\r\nContent-Length: {}\r\n\r\n{note}",
                note.len()
            );
            assert!(raw_http(addr, &send).await.starts_with("HTTP/1.1 403"));
            share.set_decision(id, RequestDecision::Approved);
            let page = raw_http(
                addr,
                &format!("GET /p/wait?req={id} HTTP/1.1\r\nHost: test\r\nCookie: {cookie}\r\n\r\n"),
            )
            .await;
            assert!(page.contains("example.org/?a=&lt;private&gt;&amp;b=1"));
            assert!(page.contains(&format!("/upload?req={id}&name=")));
            assert!(raw_http(addr, &send).await.contains("X-MeldHop-Accepted: note"));
            let upload = format!(
                "POST /p/upload?req={id}&name=test.txt HTTP/1.1\r\nHost: test\r\nCookie: {cookie}\r\nContent-Length: 5\r\n\r\nhello"
            );
            assert!(raw_http(addr, &upload).await.ends_with("\r\n\r\nOK"));
            let received = share.drain_received();
            assert_eq!(received.len(), 2);
            assert_eq!(received[0].title, "https://example.org");
            assert_eq!(
                std::fs::read(received[1].path.as_ref().unwrap()).unwrap(),
                b"hello"
            );
            share.set_decision(id, RequestDecision::Denied);
            assert!(raw_http(addr, &upload).await.starts_with("HTTP/1.1 403"));
        });
    }

    #[test]
    fn fingerprint_formatting_and_default_ttl() {
        assert_eq!(DEFAULT_TTL, Duration::from_secs(15 * 60));
        assert_eq!(format_fingerprint("a1b2c3"), "A1:B2:C3");
        assert_eq!(format_fingerprint("aa:bb cc"), "AA:BB:CC");
        assert_eq!(format_fingerprint("xyz"), "");
        assert_eq!(format_fingerprint("abc"), "");
        assert_eq!(
            session_cookie_header("meldhop_session", "tok", false),
            "Set-Cookie: meldhop_session=tok; Path=/; HttpOnly; SameSite=Strict"
        );
        assert_eq!(
            session_cookie_header("meldhop_session", "tok", true),
            "Set-Cookie: meldhop_session=tok; Path=/; HttpOnly; SameSite=Strict; Secure"
        );
    }

    #[test]
    fn bootstrap_token_single_use_access_log_and_revoke_all() {
        let rt = Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("doc.txt");
        std::fs::write(&f, "secret").unwrap();
        let share = LanShareSession::start_internal(
            &rt,
            Ipv4Addr::LOCALHOST,
            vec![f],
            None,
            ApprovalMode::ManualApprove,
            false,
            Some(DEFAULT_TTL),
            ShareOptions::default(),
        )
        .unwrap();
        let (addr, base) = addr_from_url(&share.cfg.url);
        rt.block_on(async {
            // Prefetch does not consume the bootstrap token.
            let prefetch = raw_http(
                addr,
                &format!("GET {base} HTTP/1.1\r\nHost: x\r\nSec-Purpose: prefetch\r\n\r\n"),
            )
            .await;
            assert!(prefetch.starts_with("HTTP/1.1 204"));
            assert!(!share.snapshot().bootstrap_consumed);

            // First real browser exchanges token for cookie and consumes token.
            let first = raw_http(
                addr,
                &format!("GET {base} HTTP/1.1\r\nHost: x\r\nUser-Agent: Mozilla/5.0 Android Chrome/130.0\r\n\r\n"),
            )
            .await;
            assert!(first.starts_with("HTTP/1.1 303"));
            assert!(share.snapshot().bootstrap_consumed);
            let cookie1 = first
                .split("Set-Cookie: ")
                .nth(1)
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .to_owned();

            // Uncookied replay fails with 410 Gone.
            let replay = raw_http(addr, &format!("GET {base} HTTP/1.1\r\nHost: x\r\n\r\n")).await;
            assert!(replay.starts_with("HTTP/1.1 410"));

            // Original browser can reload /p/ and /s/<token> cleanly.
            let reload = raw_http(
                addr,
                &format!("GET /p/ HTTP/1.1\r\nHost: x\r\nCookie: {cookie1}\r\n\r\n"),
            )
            .await;
            assert!(reload.starts_with("HTTP/1.1 200 OK"));
            assert!(reload.contains("Unencrypted local HTTP"));
            assert!(reload.contains("history.replaceState"));
            let missing_cookie =
                raw_http(addr, "GET /p/ HTTP/1.1\r\nHost: x\r\n\r\n").await;
            assert!(missing_cookie.starts_with("HTTP/1.1 403"));

            // Host can intentionally allow a second browser, then revoke individually or all.
            share.allow_additional_browser();
            let second = raw_http(addr, &format!("GET {base} HTTP/1.1\r\nHost: x\r\n\r\n")).await;
            assert!(second.starts_with("HTTP/1.1 303"));
            let cookie2 = second
                .split("Set-Cookie: ")
                .nth(1)
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .to_owned();

            let sessions = share.snapshot().sessions;
            assert_eq!(sessions.len(), 2);
            assert_eq!(sessions[0].label, "Browser #1");
            assert_eq!(sessions[0].client_hint, "Chrome on Android");

            share.revoke_session(&sessions[0].id);
            let revoked1 = raw_http(
                addr,
                &format!("GET /p/ HTTP/1.1\r\nHost: x\r\nCookie: {cookie1}\r\n\r\n"),
            )
            .await;
            assert!(revoked1.starts_with("HTTP/1.1 403"));
            let still_ok = raw_http(
                addr,
                &format!("GET /p/ HTTP/1.1\r\nHost: x\r\nCookie: {cookie2}\r\n\r\n"),
            )
            .await;
            assert!(still_ok.starts_with("HTTP/1.1 200 OK"));

            share.revoke_all_sessions();
            let revoked2 = raw_http(
                addr,
                &format!("GET /p/ HTTP/1.1\r\nHost: x\r\nCookie: {cookie2}\r\n\r\n"),
            )
            .await;
            assert!(revoked2.starts_with("HTTP/1.1 403"));
            assert!(share.snapshot().sessions.iter().all(|s| s.revoked));
        });
    }

    #[test]
    fn https_mode_serves_tls_sets_secure_cookie_and_matches_fingerprint() {
        use tokio_rustls::{
            TlsConnector,
            rustls::{
                self,
                client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
                pki_types::{CertificateDer, ServerName, UnixTime},
            },
        };

        #[derive(Debug)]
        struct PinVerifier(String);
        impl ServerCertVerifier for PinVerifier {
            fn verify_server_cert(
                &self,
                leaf: &CertificateDer<'_>,
                _: &[CertificateDer<'_>],
                _: &ServerName<'_>,
                _: &[u8],
                _: UnixTime,
            ) -> std::result::Result<ServerCertVerified, rustls::Error> {
                if meldhop_transfer::sha256_hex(leaf.as_ref()).eq_ignore_ascii_case(&self.0) {
                    Ok(ServerCertVerified::assertion())
                } else {
                    Err(rustls::Error::General("fingerprint mismatch".into()))
                }
            }
            fn verify_tls12_signature(
                &self,
                msg: &[u8],
                cert: &CertificateDer<'_>,
                sig: &rustls::DigitallySignedStruct,
            ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
                rustls::crypto::verify_tls12_signature(
                    msg,
                    cert,
                    sig,
                    &tls_provider().signature_verification_algorithms,
                )
            }
            fn verify_tls13_signature(
                &self,
                msg: &[u8],
                cert: &CertificateDer<'_>,
                sig: &rustls::DigitallySignedStruct,
            ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
                rustls::crypto::verify_tls13_signature(
                    msg,
                    cert,
                    sig,
                    &tls_provider().signature_verification_algorithms,
                )
            }
            fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
                tls_provider()
                    .signature_verification_algorithms
                    .supported_schemes()
            }
        }

        let rt = Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("tls.txt");
        std::fs::write(&f, "encrypted-bytes").unwrap();

        // Extended folder mode honestly refuses HTTPS until portal.rs accepts generic streams.
        assert!(
            LanShareSession::start_internal_with_security(
                &rt,
                Ipv4Addr::LOCALHOST,
                vec![],
                None,
                ApprovalMode::ManualApprove,
                false,
                Some(DEFAULT_TTL),
                ShareOptions {
                    folder: Some(dir.path().to_path_buf()),
                    ..Default::default()
                },
                true,
            )
            .is_err()
        );

        let share = LanShareSession::start_internal_with_security(
            &rt,
            Ipv4Addr::LOCALHOST,
            vec![f],
            None,
            ApprovalMode::AllowEveryone,
            false,
            Some(DEFAULT_TTL),
            ShareOptions::default(),
            true,
        )
        .unwrap();
        let snap = share.snapshot();
        assert!(snap.use_https);
        let fp_hex = snap.cert_fingerprint_hex.clone().unwrap();
        let fp_fmt = snap.cert_fingerprint.clone().unwrap();
        assert_eq!(fp_hex.len(), 64);
        assert_eq!(fp_fmt, format_fingerprint(&fp_hex));
        assert!(snap.url.starts_with("https://"));
        assert!(snap.url.ends_with(&format!("#fp={fp_hex}")));

        let rest = share.cfg.url.strip_prefix("https://").unwrap();
        let (hp, path) = rest.split_once('/').unwrap();
        let addr: SocketAddr = hp.parse().unwrap();
        let base = format!("/{path}");
        let tls_cfg = rustls::ClientConfig::builder_with_provider(Arc::new(tls_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(PinVerifier(fp_hex)))
            .with_no_client_auth();
        let connector = TlsConnector::from(Arc::new(tls_cfg));

        rt.block_on(async {
            let fetch = |req: String| {
                let c = connector.clone();
                async move {
                    let tcp = TcpStream::connect(addr).await.unwrap();
                    let mut tls = c
                        .connect(ServerName::from(IpAddr::V4(Ipv4Addr::LOCALHOST)), tcp)
                        .await
                        .unwrap();
                    tls.write_all(req.as_bytes()).await.unwrap();
                    let mut buf = String::new();
                    tls.read_to_string(&mut buf).await.unwrap();
                    buf
                }
            };
            let boot = fetch(format!("GET {base} HTTP/1.1\r\nHost: x\r\n\r\n")).await;
            assert!(boot.starts_with("HTTP/1.1 303"));
            assert!(boot.contains("HttpOnly; SameSite=Strict; Secure"));
            assert!(boot.contains("Referrer-Policy: no-referrer"));
            assert!(boot.contains("Cache-Control: no-store"));
            let cookie = boot
                .split("Set-Cookie: ")
                .nth(1)
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .to_owned();
            let page = fetch(format!(
                "GET /p/ HTTP/1.1\r\nHost: x\r\nCookie: {cookie}\r\n\r\n"
            ))
            .await;
            assert!(page.contains("Encrypted local HTTPS"));
            assert!(page.contains(&fp_fmt));
            assert!(!page.contains("Unencrypted local HTTP"));
            let dl = fetch(format!(
                "GET /p/file?i=0 HTTP/1.1\r\nHost: x\r\nCookie: {cookie}\r\n\r\n"
            ))
            .await;
            assert!(dl.starts_with("HTTP/1.1 200 OK"));
            assert!(dl.ends_with("encrypted-bytes"));
        });
    }
}
