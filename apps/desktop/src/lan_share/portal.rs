//! Extra permissions on an approved, short-lived PC-hosted Web drop.
//! The portal never uses the profile's paired folders or an OS command string.
use super::*;
use crate::roots;
use meldhop_protocol::Action;
use std::{
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};

pub(super) struct BrowserFolder {
    db: Mutex<rusqlite::Connection>,
    root: String,
    pub(super) name: String,
}

impl BrowserFolder {
    pub(super) fn new(path: &Path) -> Result<Self> {
        let db = crate::storage::initialize_db(rusqlite::Connection::open_in_memory()?)?;
        roots::grant(&db, path)?;
        let root = roots::roots(&db)?.pop().context("Folder unavailable")?;
        Ok(Self {
            db: Mutex::new(db),
            root: root.id,
            name: root.name,
        })
    }

    fn list(&self, node: Option<&str>) -> Result<Vec<u8>> {
        let db = self.db.lock().map_err(|_| anyhow::anyhow!("Folder busy"))?;
        let listing = roots::list(&db, &self.root, node)?;
        // Only the relative labels and opaque IDs are visible to a guest.
        Ok(serde_json::to_vec(&listing.entries)?)
    }

    fn file(&self, node: &str) -> Result<(std::fs::File, String, u64, u64)> {
        let db = self.db.lock().map_err(|_| anyhow::anyhow!("Folder busy"))?;
        let path = roots::resolve(&db, &self.root, Some(node))?;
        // Deny concurrent changes until this specific revision finishes streaming.
        let file = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)?;
        let meta = file.metadata()?;
        ensure!(
            meta.is_file() && handle_path(&file)? == path,
            "File changed"
        );
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .context("Invalid name")?;
        let modified = meta
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis() as u64;
        Ok((file, name.to_owned(), meta.len(), modified))
    }
}

// Verify the opened handle, including any junction swapped in during open.
fn handle_path(file: &std::fs::File) -> Result<PathBuf> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFinalPathNameByHandleW(
            file: *mut std::ffi::c_void,
            out: *mut u16,
            count: u32,
            flags: u32,
        ) -> u32;
    }
    let mut buffer = vec![0u16; 32768];
    // SAFETY: file owns the live handle, and count is the size in UTF-16 units.
    let n = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    } as usize;
    ensure!(n > 0 && n < buffer.len(), "Cannot verify file location");
    Ok(std::ffi::OsString::from_wide(&buffer[..n]).into())
}

impl ShareConfig {
    pub(super) fn extended(&self) -> bool {
        self.folder.is_some() || self.offer_media
    }
    fn live(&self) -> bool {
        self.expires_at.is_none_or(|at| Instant::now() < at)
    }
}

pub(super) struct MediaLease {
    id: String,
    pub(super) seen: Instant,
    last_action: Option<Instant>,
}

impl ShareRuntimeState {
    pub(super) fn expire_media(&mut self) {
        let expired = self
            .media
            .as_ref()
            .is_some_and(|lease| !self.active || lease.seen.elapsed() >= Duration::from_secs(15));
        if expired && let Some(lease) = self.media.take() {
            self.end_media(&lease.id);
        }
    }
    pub(super) fn end_media(&mut self, id: &str) {
        if self.media.as_ref().is_some_and(|m| m.id == id) {
            self.media = None;
        }
        if let Some(r) = self
            .requests
            .iter_mut()
            .find(|r| r.id == id && r.media.is_some())
        {
            r.media = Some(RequestDecision::Denied);
        }
    }
    fn allowed(&self, id: &str, ip: IpAddr) -> bool {
        self.active
            && self.browser_cookies.contains_key(id)
            && self
                .requests
                .iter()
                .any(|r| r.id == id && r.peer_ip == ip && r.decision == RequestDecision::Approved)
    }
}

impl LanShareSession {
    pub fn decide_media(&self, id: &str, allow: bool) {
        let Ok(mut s) = self.state.lock() else { return };
        s.expire_media();
        if !allow {
            s.end_media(id);
            return;
        }
        if !self.cfg.offer_media
            || !self.cfg.live()
            || !s.active
            || !s.media.as_ref().is_some_and(|m| m.id == id)
        {
            return;
        }
        if let Some(r) = s.requests.iter_mut().find(|r| {
            r.id == id
                && r.decision == RequestDecision::Approved
                && r.media == Some(RequestDecision::Pending)
        }) {
            r.media = Some(RequestDecision::Approved);
        }
    }
}

pub(super) fn controls(cfg: &ShareConfig, base: &str, suffix: &str) -> String {
    let mut page = include_str!("pc.html")
        .replace("{{storage}}", include_str!("../../../../site/temporary.js"))
        .replace("{{base}}", base)
        .replace("{{query}}", suffix)
        .replace(
            "{{folder}}",
            if cfg.folder.is_some() { "yes" } else { "no" },
        )
        .replace("{{media}}", if cfg.offer_media { "yes" } else { "no" });
    page = page.replace(
        "{{name}}",
        &cfg.folder
            .as_ref()
            .map(|f| html_escape(&f.name))
            .unwrap_or_default(),
    );
    page
}

pub(super) struct Request<'a> {
    pub method: &'a str,
    pub subpath: &'a str,
    pub query: &'a str,
    pub headers: &'a HashMap<String, String>,
    pub body: &'a [u8],
    pub ip: IpAddr,
    pub id: &'a str,
}

fn media_action(cmd: &[u8]) -> Option<Action> {
    Some(match cmd {
        b"play" => Action::PlayPause,
        b"next" => Action::Next,
        b"previous" => Action::Previous,
        b"louder" => Action::VolumeUp,
        b"quieter" => Action::VolumeDown,
        b"mute" => Action::Mute,
        _ => return None,
    })
}

fn media(
    cfg: &ShareConfig,
    state: &Mutex<ShareRuntimeState>,
    req: &Request<'_>,
) -> (&'static str, &'static str) {
    let denied = ("403 Forbidden", "denied");
    if !cfg.offer_media
        || req.method != "POST"
        || req.headers.get("x-meldhop-remote").map(String::as_str) != Some("media")
        || req.headers.get("origin").map(String::as_str)
            != cfg.url.split_once("/s/").map(|pair| pair.0)
    {
        return denied;
    }
    let Ok(mut s) = state.lock() else {
        return denied;
    };
    s.expire_media();
    if !s.allowed(req.id, req.ip) || !cfg.live() {
        return denied;
    }
    let Some(index) = s.requests.iter().position(|r| r.id == req.id) else {
        return denied;
    };
    if req.body == b"release" {
        s.end_media(req.id);
        return ("200 OK", "off");
    }
    if req.body == b"request" && s.media.is_none() {
        s.requests[index].media = Some(RequestDecision::Pending);
        s.media = Some(MediaLease {
            id: req.id.into(),
            seen: Instant::now(),
            last_action: None,
        });
    }
    let decision = s.requests[index].media;
    let Some(lease) = s.media.as_mut().filter(|m| m.id == req.id) else {
        return if req.body == b"request" {
            ("409 Conflict", "busy")
        } else {
            denied
        };
    };
    if req.body == b"status" || req.body == b"request" {
        lease.seen = Instant::now();
        return (
            "200 OK",
            if decision == Some(RequestDecision::Approved) {
                "active"
            } else {
                "pending"
            },
        );
    }
    if decision != Some(RequestDecision::Approved) {
        return denied;
    }
    let Some(action) = media_action(req.body) else {
        return ("400 Bad Request", "invalid");
    };
    if lease
        .last_action
        .is_some_and(|t| t.elapsed() < Duration::from_millis(160))
    {
        return ("429 Too Many Requests", "slow");
    }
    lease.last_action = Some(Instant::now());
    if (cfg.dispatch)(action).is_err() {
        return ("503 Service Unavailable", "unavailable");
    }
    ("200 OK", "sent")
}

pub(super) async fn route(
    stream: &mut TcpStream,
    cfg: &Arc<ShareConfig>,
    state: &Mutex<ShareRuntimeState>,
    req: Request<'_>,
) -> Result<()> {
    let allowed = || cfg.live() && state.lock().is_ok_and(|s| s.allowed(req.id, req.ip));
    if !allowed() {
        return write_http_response(stream, "403 Forbidden", "text/plain", &[], b"Access ended")
            .await;
    }
    if req.subpath == "/media" {
        let (code, msg) = media(cfg, state, &req);
        return write_http_response(stream, code, "text/plain", &[], msg.as_bytes()).await;
    }
    if cfg.folder.is_none() || req.method != "GET" {
        return write_http_response(
            stream,
            "403 Forbidden",
            "text/plain",
            &[],
            b"Folder unavailable",
        )
        .await;
    }
    let id = query_param(req.query, "node")
        .filter(|v| !v.is_empty())
        .map(String::from);
    let grant = cfg.clone();
    if req.subpath == "/folder" {
        let listing =
            tokio::task::spawn_blocking(move || grant.folder.as_ref().unwrap().list(id.as_deref()))
                .await?;
        return match listing {
            Ok(bytes) if allowed() => {
                write_http_response(stream, "200 OK", "application/json", &[], &bytes).await
            }
            _ => {
                write_http_response(
                    stream,
                    "404 Not Found",
                    "text/plain",
                    &[],
                    b"Folder unavailable",
                )
                .await
            }
        };
    }
    let opened = tokio::task::spawn_blocking(move || {
        grant
            .folder
            .as_ref()
            .unwrap()
            .file(id.as_deref().unwrap_or_default())
    })
    .await?;
    let Ok((file, name, len, stamp)) = opened else {
        return write_http_response(
            stream,
            "404 Not Found",
            "text/plain",
            &[],
            b"File unavailable",
        )
        .await;
    };
    if !allowed() {
        return write_http_response(stream, "403 Forbidden", "text/plain", &[], b"Access ended")
            .await;
    }
    let ascii = safe_header_filename(&name);
    let utf8 = name
        .bytes()
        .map(|b| format!("%{b:02X}"))
        .collect::<String>();
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {len}\r\nContent-Disposition: attachment; filename=\"{ascii}\"; filename*=UTF-8''{utf8}\r\nX-MeldHop-Modified: {stamp}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).await?;
    let mut file = File::from_std(file);
    let mut remaining = len;
    let mut buffer = vec![0u8; CHUNK_SIZE];
    while remaining > 0 {
        let limit = remaining.min(CHUNK_SIZE as u64) as usize;
        let n = file.read(&mut buffer[..limit]).await?;
        ensure!(n > 0 && allowed(), "Share ended or file changed");
        timeout(Duration::from_secs(30), stream.write_all(&buffer[..n])).await??;
        remaining -= n as u64;
    }
    stream.flush().await?;
    if let Ok(mut s) = state.lock() {
        s.downloads_completed += 1;
    }
    Ok(())
}
