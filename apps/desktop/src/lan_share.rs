//! Temporary, opt-in LocalSend-style Wi-Fi browser file sharing server.
//! Binds strictly to the user-selected LAN IPv4 address while a share is active.
//! Supports optional PIN/password protection, brute-force lockout, one-time download,
//! expiry timer, and per-request host approval vs allow-everyone mode.
use anyhow::{Context, Result, bail, ensure};
use meldhop_protocol::sanitize_local_filename;
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    runtime::Runtime,
    sync::watch,
    time::timeout,
};

const MAX_HEADER_BYTES: usize = 8 * 1024;
const MAX_BODY_BYTES: usize = 1024;
const CHUNK_SIZE: usize = 64 * 1024;
const MAX_AUTH_FAILURES: u32 = 5;
const LOCKOUT_SECS: u64 = 60;
const MAX_PENDING_REQUESTS: usize = 32;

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
}

#[derive(Clone, Debug)]
pub struct ShareSnapshot {
    pub url: String,
    pub file_name: String,
    pub file_size: u64,
    pub approval_mode: ApprovalMode,
    pub password_enabled: bool,
    pub one_time: bool,
    pub expires_in_secs: Option<u64>,
    pub downloads_completed: u32,
    pub active: bool,
    pub status_note: String,
    pub requests: Vec<ShareRequestEntry>,
}

struct ShareConfig {
    file_path: PathBuf,
    display_name: String,
    ascii_download_name: String,
    file_size: u64,
    token: String,
    approval_mode: ApprovalMode,
    password_hash: Option<(String, String)>, // (salt_hex, sha256_hex)
    one_time: bool,
    expires_at: Option<Instant>,
    url: String,
}

struct ShareRuntimeState {
    active: bool,
    downloads_completed: u32,
    status_note: String,
    requests: Vec<ShareRequestEntry>,
    auth_sessions: Vec<String>,
    failed_auth: HashMap<IpAddr, (u32, Option<Instant>)>,
}

pub struct LanShareSession {
    cfg: Arc<ShareConfig>,
    state: Arc<Mutex<ShareRuntimeState>>,
    stop_tx: watch::Sender<bool>,
    pub qr: Option<qrcode::QrCode>,
}

impl LanShareSession {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        runtime: &Runtime,
        bind_ip: Ipv4Addr,
        file_path: PathBuf,
        password: Option<&str>,
        approval_mode: ApprovalMode,
        one_time: bool,
        ttl: Option<Duration>,
    ) -> Result<Self> {
        ensure!(
            !bind_ip.is_loopback() && !bind_ip.is_unspecified(),
            "Choose a Wi-Fi or local network IPv4 address."
        );
        Self::start_internal(
            runtime,
            bind_ip,
            file_path,
            password,
            approval_mode,
            one_time,
            ttl,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn start_internal(
        runtime: &Runtime,
        bind_ip: Ipv4Addr,
        file_path: PathBuf,
        password: Option<&str>,
        approval_mode: ApprovalMode,
        one_time: bool,
        ttl: Option<Duration>,
    ) -> Result<Self> {
        ensure!(file_path.is_file(), "Selected file does not exist.");
        let file_size = std::fs::metadata(&file_path)?.len();
        let raw_name = file_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("shared-file");
        let display_name = sanitize_local_filename(raw_name);
        let ascii_download_name = safe_header_filename(&display_name);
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

        let std_listener = std::net::TcpListener::bind(SocketAddrV4::new(bind_ip, 0))
            .with_context(|| format!("Bind temporary LAN share server on {bind_ip}"))?;
        std_listener.set_nonblocking(true)?;
        let port = std_listener.local_addr()?.port();
        let url = format!("http://{bind_ip}:{port}/s/{token}");
        let qr = qrcode::QrCode::new(&url).ok();

        let cfg = Arc::new(ShareConfig {
            file_path,
            display_name,
            ascii_download_name,
            file_size,
            token,
            approval_mode,
            password_hash,
            one_time,
            expires_at: ttl.map(|d| Instant::now() + d),
            url,
        });
        let state = Arc::new(Mutex::new(ShareRuntimeState {
            active: true,
            downloads_completed: 0,
            status_note: "Waiting for devices on your local network.".into(),
            requests: Vec::new(),
            auth_sessions: Vec::new(),
            failed_auth: HashMap::new(),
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
                            let _ = handle_client(stream, addr, c, st, stopper).await;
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
        let guard = self.state.lock().ok();
        let (active, downloads_completed, status_note, requests) = match guard {
            Some(s) => (
                s.active,
                s.downloads_completed,
                s.status_note.clone(),
                s.requests.clone(),
            ),
            None => (false, 0, "Share unavailable.".into(), Vec::new()),
        };
        let expires_in_secs = self
            .cfg
            .expires_at
            .map(|exp| exp.saturating_duration_since(Instant::now()).as_secs());
        ShareSnapshot {
            url: self.cfg.url.clone(),
            file_name: self.cfg.display_name.clone(),
            file_size: self.cfg.file_size,
            approval_mode: self.cfg.approval_mode,
            password_enabled: self.cfg.password_hash.is_some(),
            one_time: self.cfg.one_time,
            expires_in_secs,
            downloads_completed,
            active,
            status_note,
            requests,
        }
    }

    pub fn set_decision(&self, req_id: &str, decision: RequestDecision) {
        if let Ok(mut s) = self.state.lock()
            && let Some(req) = s.requests.iter_mut().find(|r| r.id == req_id)
        {
            req.decision = decision;
        }
    }

    pub fn stop(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.active = false;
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

fn form_decode(raw: &str) -> String {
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

fn page_shell(title: &str, body_html: &str) -> String {
    let safe_title = html_escape(title);
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<title>{safe_title}</title>\
<style>body{{margin:0;background:#0f172a;color:#e2e8f0;font-family:system-ui,-apple-system,sans-serif;\
display:flex;align-items:center;justify-content:center;min-height:100vh;padding:16px}}\
.card{{max-width:420px;width:100%;background:#1e293b;border:1px solid #334155;border-radius:16px;padding:24px;\
box-sizing:border-box}}h1{{font-size:18px;margin:0 0 8px}}p{{color:#94a3b8;font-size:14px;line-height:1.5}}\
.file{{background:#0f172a;border-radius:10px;padding:12px;margin:14px 0;word-break:break-word;font-weight:600}}\
.btn{{display:inline-block;width:100%;text-align:center;box-sizing:border-box;background:#2563eb;color:#fff;\
border:0;border-radius:10px;padding:12px 16px;font-size:15px;font-weight:600;text-decoration:none;cursor:pointer}}\
input{{width:100%;box-sizing:border-box;padding:10px 12px;border-radius:8px;border:1px solid #475569;\
background:#0f172a;color:#fff;font-size:15px;margin:10px 0}}.err{{color:#f87171;font-size:13px}}</style>\
</head><body><div class=\"card\">{body_html}</div></body></html>"
    )
}

async fn write_http_response(
    stream: &mut TcpStream,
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

async fn read_http_request(
    stream: &mut TcpStream,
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
    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    ensure!(content_len <= MAX_BODY_BYTES, "Request body too large");
    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_len {
        let n = timeout(Duration::from_secs(5), stream.read(&mut chunk))
            .await
            .context("Body timeout")??;
        ensure!(n > 0, "Truncated body");
        let need = (content_len - body.len()).min(n);
        body.extend_from_slice(&chunk[..need]);
    }
    body.truncate(content_len);
    Ok((method, target, headers, body))
}

async fn handle_client(
    mut stream: TcpStream,
    peer_addr: SocketAddr,
    cfg: Arc<ShareConfig>,
    state: Arc<Mutex<ShareRuntimeState>>,
    stop_tx: watch::Sender<bool>,
) -> Result<()> {
    let (method, target, headers, body) = match read_http_request(&mut stream).await {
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
    let active = state.lock().map(|s| s.active).unwrap_or(false)
        && cfg.expires_at.is_none_or(|exp| Instant::now() < exp);
    if !active {
        let html = page_shell(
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
    let base = format!("/s/{}", cfg.token);
    if !path.starts_with(&base) {
        return write_http_response(
            &mut stream,
            "404 Not Found",
            "text/plain; charset=utf-8",
            &[],
            b"Not found",
        )
        .await;
    }
    let subpath = &path[base.len()..];
    // Constant-time token verification to prevent timing leaks.
    let provided_tok = path
        .strip_prefix("/s/")
        .and_then(|s| s.split('/').next())
        .unwrap_or("");
    if !meldhop_transfer::constant_time_eq_bytes(provided_tok.as_bytes(), cfg.token.as_bytes()) {
        return write_http_response(
            &mut stream,
            "404 Not Found",
            "text/plain; charset=utf-8",
            &[],
            b"Not found",
        )
        .await;
    }

    let peer_ip = peer_addr.ip();
    let authed = if cfg.password_hash.is_some() {
        headers
            .get("cookie")
            .and_then(|c| extract_cookie(c, "meldhop_share"))
            .is_some_and(|tok| {
                state
                    .lock()
                    .map(|s| {
                        s.auth_sessions.iter().any(|ok| {
                            meldhop_transfer::constant_time_eq_bytes(ok.as_bytes(), tok.as_bytes())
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
                &[format!("Location: {base}")],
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
            let html = page_shell(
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
            }
            let cookie =
                format!("Set-Cookie: meldhop_share={sess}; Path={base}; HttpOnly; SameSite=Strict");
            return write_http_response(
                &mut stream,
                "303 See Other",
                "text/plain; charset=utf-8",
                &[cookie, format!("Location: {base}")],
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
        let html = page_shell(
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
        let html = page_shell(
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

    let safe_name = html_escape(&cfg.display_name);
    let size_text = crate::storage::format_bytes(cfg.file_size);

    if subpath.is_empty() || subpath == "/" {
        let action_html = match cfg.approval_mode {
            ApprovalMode::AllowEveryone => {
                format!("<a class=\"btn\" href=\"{base}/file\">Download file</a>")
            }
            ApprovalMode::ManualApprove => {
                format!(
                    "<form method=\"post\" action=\"{base}/request\">\
<button class=\"btn\" type=\"submit\">Request download</button></form>\
<p>The host must approve your request before downloading starts.</p>"
                )
            }
        };
        let html = page_shell(
            &cfg.display_name,
            &format!(
                "<h1>MeldHop local share</h1>\
<div class=\"file\">{safe_name}<br><span style=\"color:#94a3b8;font-weight:400\">{size_text}</span></div>\
{action_html}"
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

    if subpath == "/request" && method == "POST" && cfg.approval_mode == ApprovalMode::ManualApprove
    {
        let ua = headers.get("user-agent").map(String::as_str).unwrap_or("");
        let req_id = meldhop_transfer::random_token_hex(8)?;
        let queued = state
            .lock()
            .map(|mut s| {
                if s.requests.len() >= MAX_PENDING_REQUESTS {
                    return false;
                }
                s.requests.push(ShareRequestEntry {
                    id: req_id.clone(),
                    peer_ip,
                    client_hint: summarize_client(ua),
                    decision: RequestDecision::Pending,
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
        return write_http_response(
            &mut stream,
            "303 See Other",
            "text/plain; charset=utf-8",
            &[format!("Location: {base}/wait?req={req_id}")],
            b"",
        )
        .await;
    }

    if subpath == "/wait" && cfg.approval_mode == ApprovalMode::ManualApprove {
        let req_id = query_param(query, "req").unwrap_or("");
        let decision = state.lock().ok().and_then(|s| {
            s.requests
                .iter()
                .find(|r| r.id == req_id && r.peer_ip == peer_ip)
                .map(|r| r.decision)
        });
        let (refresh_hdr, html) = match decision {
            Some(RequestDecision::Pending) => (
                vec![format!("Refresh: 2; url={base}/wait?req={req_id}")],
                page_shell(
                    "Waiting for approval",
                    &format!(
                        "<h1>Waiting for host approval…</h1>\
<div class=\"file\">{safe_name}</div>\
<p>Approve this device on the host MeldHop window. This page updates automatically.</p>"
                    ),
                ),
            ),
            Some(RequestDecision::Approved) => (
                Vec::new(),
                page_shell(
                    "Approved",
                    &format!(
                        "<h1>Approved</h1><div class=\"file\">{safe_name} ({size_text})</div>\
<a class=\"btn\" href=\"{base}/file?req={req_id}\">Download file</a>"
                    ),
                ),
            ),
            _ => (
                Vec::new(),
                page_shell(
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

    if subpath == "/file" && method == "GET" {
        if cfg.approval_mode == ApprovalMode::ManualApprove {
            let req_id = query_param(query, "req").unwrap_or("");
            let allowed = state
                .lock()
                .map(|s| {
                    s.requests.iter().any(|r| {
                        r.id == req_id
                            && r.peer_ip == peer_ip
                            && r.decision == RequestDecision::Approved
                    })
                })
                .unwrap_or(false);
            if !allowed {
                return write_http_response(
                    &mut stream,
                    "403 Forbidden",
                    "text/plain; charset=utf-8",
                    &[],
                    b"Host approval required",
                )
                .await;
            }
        }
        let mut file = File::open(&cfg.file_path).await?;
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\
Content-Disposition: attachment; filename=\"{}\"\r\n\
X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\n\
Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
            cfg.file_size, cfg.ascii_download_name
        );
        stream.write_all(head.as_bytes()).await?;
        let mut buf = vec![0u8; CHUNK_SIZE];
        loop {
            let n = file.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            stream.write_all(&buf[..n]).await?;
        }
        stream.flush().await?;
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

    async fn raw_http(addr: SocketAddr, req: &str) -> String {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        stream.read_to_end(&mut out).await.unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }

    fn addr_from_url(url: &str) -> (SocketAddr, String) {
        let rest = url.strip_prefix("http://").unwrap();
        let (hp, path) = rest.split_once('/').unwrap();
        (hp.parse().unwrap(), format!("/{path}"))
    }

    #[test]
    fn html_escape_prevents_xss() {
        assert_eq!(
            html_escape("<script>alert('x')</script>"),
            "&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;"
        );
        assert_eq!(safe_header_filename("a\"b\r\nc.txt"), "a_b__c.txt");
    }

    #[test]
    fn wrong_token_password_lockout_and_manual_approval() {
        let rt = Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("hello.txt");
        let payload = "meldhop-browser-share-bytes";
        std::fs::write(&file, payload).unwrap();

        // 1. Password + lockout + unlock + AllowEveryone
        let session = LanShareSession::start_internal(
            &rt,
            Ipv4Addr::LOCALHOST,
            file.clone(),
            Some("4321"),
            ApprovalMode::AllowEveryone,
            false,
            Some(Duration::from_secs(60)),
        )
        .unwrap();
        let (addr, base) = addr_from_url(&session.cfg.url);

        rt.block_on(async {
            let bad = raw_http(addr, "GET /s/wrong HTTP/1.1\r\nHost: x\r\n\r\n").await;
            assert!(bad.starts_with("HTTP/1.1 404"));

            let prompt = raw_http(addr, &format!("GET {base} HTTP/1.1\r\nHost: x\r\n\r\n")).await;
            assert!(prompt.contains("Enter the password"));

            let blocked = raw_http(
                addr,
                &format!("GET {base}/file HTTP/1.1\r\nHost: x\r\n\r\n"),
            )
            .await;
            assert!(!blocked.contains(payload));

            for i in 0..MAX_AUTH_FAILURES {
                let body = "password=0000";
                let req = format!(
                    "POST {base}/unlock HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                let resp = raw_http(addr, &req).await;
                if i + 1 < MAX_AUTH_FAILURES {
                    assert!(resp.starts_with("HTTP/1.1 401"));
                } else {
                    assert!(resp.starts_with("HTTP/1.1 429"));
                }
            }
        });
        session.stop();

        // 1b. Correct password sets scoped cookie and downloads exact bytes
        let s_pw = LanShareSession::start_internal(
            &rt,
            Ipv4Addr::LOCALHOST,
            file.clone(),
            Some("4321"),
            ApprovalMode::AllowEveryone,
            false,
            Some(Duration::from_secs(60)),
        )
        .unwrap();
        let (addr_pw, base_pw) = addr_from_url(&s_pw.cfg.url);
        rt.block_on(async {
            let body = "password=4321";
            let resp = raw_http(
                addr_pw,
                &format!(
                    "POST {base_pw}/unlock HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                ),
            )
            .await;
            assert!(resp.starts_with("HTTP/1.1 303"));
            let cookie = resp
                .lines()
                .find_map(|l| l.strip_prefix("Set-Cookie: "))
                .and_then(|v| v.split(';').next())
                .unwrap();
            let dl = raw_http(
                addr_pw,
                &format!("GET {base_pw}/file HTTP/1.1\r\nHost: x\r\nCookie: {cookie}\r\n\r\n"),
            )
            .await;
            assert!(dl.starts_with("HTTP/1.1 200 OK"));
            assert!(dl.ends_with(payload));
        });
        s_pw.stop();

        // 2. ManualApprove + one-time download
        let s2 = LanShareSession::start_internal(
            &rt,
            Ipv4Addr::LOCALHOST,
            file,
            None,
            ApprovalMode::ManualApprove,
            true,
            Some(Duration::from_secs(60)),
        )
        .unwrap();
        let (addr2, base2) = addr_from_url(&s2.cfg.url);
        rt.block_on(async {
            let unapproved = raw_http(
                addr2,
                &format!("GET {base2}/file HTTP/1.1\r\nHost: x\r\n\r\n"),
            )
            .await;
            assert!(unapproved.starts_with("HTTP/1.1 403"));

            let req_resp = raw_http(
                addr2,
                &format!("POST {base2}/request HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n\r\n"),
            )
            .await;
            assert!(req_resp.starts_with("HTTP/1.1 303"));
            let req_id = s2.snapshot().requests[0].id.clone();

            let still_blocked = raw_http(
                addr2,
                &format!("GET {base2}/file?req={req_id} HTTP/1.1\r\nHost: x\r\n\r\n"),
            )
            .await;
            assert!(still_blocked.starts_with("HTTP/1.1 403"));

            s2.set_decision(&req_id, RequestDecision::Approved);
            let dl = raw_http(
                addr2,
                &format!("GET {base2}/file?req={req_id} HTTP/1.1\r\nHost: x\r\n\r\n"),
            )
            .await;
            assert!(dl.starts_with("HTTP/1.1 200 OK"));
            assert!(dl.ends_with(payload));

            assert!(!s2.snapshot().active);
            match TcpStream::connect(addr2).await {
                Ok(mut sock) => {
                    sock.write_all(
                        format!("GET {base2}/file?req={req_id} HTTP/1.1\r\nHost: x\r\n\r\n")
                            .as_bytes(),
                    )
                    .await
                    .unwrap();
                    let mut out = Vec::new();
                    let _ = sock.read_to_end(&mut out).await;
                    let gone = String::from_utf8_lossy(&out);
                    assert!(gone.is_empty() || gone.starts_with("HTTP/1.1 410 Gone"));
                }
                Err(_) => {
                    // One-time listener already closed immediately after download.
                }
            }
        });
    }
}
