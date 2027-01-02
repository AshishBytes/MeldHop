//! Opt-in Windows in-app updater backed by GitHub Releases.
//! Zero background network activity: checks run only on explicit user action.
use anyhow::{Context, Result, bail, ensure};
use meldhop_protocol::sanitize_local_filename;
use serde::Deserialize;
use std::{
    ffi::c_void,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

pub const RELEASES_LATEST_URL: &str =
    "https://api.github.com/repos/AshishBytes/MeldHop/releases/latest";
pub const MAX_RELEASE_JSON_BYTES: u64 = 512 * 1024;
pub const MAX_CHECKSUMS_BYTES: u64 = 64 * 1024;
pub const MAX_PAYLOAD_BYTES: u64 = 128 * 1024 * 1024;
const MAX_REDIRECTS: usize = 3;
const CHUNK_SIZE: usize = 64 * 1024;
const MAX_NOTES_CHARS: usize = 2000;

type Hinternet = *mut c_void;
type Dword = u32;
type Word = u16;
type Bool = i32;

#[cfg(test)]
const WINHTTP_ACCESS_TYPE_NO_PROXY: Dword = 1;
const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: Dword = 4;
const WINHTTP_FLAG_SECURE: Dword = 0x0080_0000;
const WINHTTP_OPTION_DISABLE_FEATURE: Dword = 63;
const WINHTTP_DISABLE_REDIRECTS: Dword = 0x0000_0002;
const WINHTTP_ADDREQ_FLAG_ADD: Dword = 0x2000_0000;
const WINHTTP_ADDREQ_FLAG_REPLACE: Dword = 0x8000_0000;
const WINHTTP_QUERY_CONTENT_LENGTH: Dword = 5;
const WINHTTP_QUERY_STATUS_CODE: Dword = 19;
const WINHTTP_QUERY_CONTENT_ENCODING: Dword = 29;
const WINHTTP_QUERY_LOCATION: Dword = 33;
const WINHTTP_QUERY_FLAG_NUMBER: Dword = 0x2000_0000;

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(
        psz_agent_w: *const u16,
        dw_access_type: Dword,
        psz_proxy_w: *const u16,
        psz_proxy_bypass_w: *const u16,
        dw_flags: Dword,
    ) -> Hinternet;
    fn WinHttpSetTimeouts(
        h_internet: Hinternet,
        n_resolve_timeout: i32,
        n_connect_timeout: i32,
        n_send_timeout: i32,
        n_receive_timeout: i32,
    ) -> Bool;
    fn WinHttpConnect(
        h_session: Hinternet,
        pswz_server_name: *const u16,
        n_server_port: Word,
        dw_reserved: Dword,
    ) -> Hinternet;
    fn WinHttpOpenRequest(
        h_connect: Hinternet,
        pwsz_verb: *const u16,
        pwsz_object_name: *const u16,
        pwsz_version: *const u16,
        pwsz_referrer: *const u16,
        ppwsz_accept_types: *const *const u16,
        dw_flags: Dword,
    ) -> Hinternet;
    fn WinHttpSetOption(
        h_internet: Hinternet,
        dw_option: Dword,
        lp_buffer: *const c_void,
        dw_buffer_length: Dword,
    ) -> Bool;
    fn WinHttpAddRequestHeaders(
        h_request: Hinternet,
        lpsz_headers: *const u16,
        dw_headers_length: Dword,
        dw_modifiers: Dword,
    ) -> Bool;
    fn WinHttpSendRequest(
        h_request: Hinternet,
        lpsz_headers: *const u16,
        dw_headers_length: Dword,
        lp_optional: *mut c_void,
        dw_optional_length: Dword,
        dw_total_length: Dword,
        dw_context: usize,
    ) -> Bool;
    fn WinHttpReceiveResponse(h_request: Hinternet, lp_reserved: *mut c_void) -> Bool;
    fn WinHttpQueryHeaders(
        h_request: Hinternet,
        dw_info_level: Dword,
        pwsz_name: *const u16,
        lp_buffer: *mut c_void,
        lpdw_buffer_length: *mut Dword,
        lpdw_index: *mut Dword,
    ) -> Bool;
    fn WinHttpReadData(
        h_request: Hinternet,
        lp_buffer: *mut c_void,
        dw_number_of_bytes_to_read: Dword,
        lpdw_number_of_bytes_read: *mut Dword,
    ) -> Bool;
    fn WinHttpCloseHandle(h_internet: Hinternet) -> Bool;
}

pub(crate) fn format_winhttp_error(code: u32) -> String {
    match code {
        12002 => "Request timed out. Check your internet connection and try again. (WinHTTP 12002)".into(),
        12007 => "Could not resolve server address. Check your internet connection or DNS. (WinHTTP 12007)".into(),
        12017 => "Request was canceled. (WinHTTP 12017)".into(),
        12029 => "Could not connect to server. Check your internet connection, firewall, or proxy. (WinHTTP 12029)".into(),
        12030 => "Connection to server was terminated unexpectedly. (WinHTTP 12030)".into(),
        12044 => "Client authentication certificate is required. (WinHTTP 12044)".into(),
        12045 => "Server certificate authority is invalid or untrusted. (WinHTTP 12045)".into(),
        12152 => "Server returned an invalid or unrecognized response. (WinHTTP 12152)".into(),
        12157 => "Secure TLS connection failed. (WinHTTP 12157)".into(),
        12175 => "A TLS/security error occurred. (WinHTTP 12175)".into(),
        12178 => "Proxy auto-discovery service failed. Check Windows proxy settings. (WinHTTP 12178)".into(),
        12180 => "Proxy auto-configuration URL was not found. Check Windows proxy settings. (WinHTTP 12180)".into(),
        12000..=12199 => format!("WinHTTP error {code}"),
        _ => std::io::Error::from_raw_os_error(code as i32).to_string(),
    }
}

pub(crate) fn last_winhttp_error() -> String {
    let err = std::io::Error::last_os_error();
    match err.raw_os_error().and_then(|c| u32::try_from(c).ok()) {
        Some(code) => format_winhttp_error(code),
        None => err.to_string(),
    }
}

struct WinHttpHandle(Hinternet);

impl WinHttpHandle {
    fn new(handle: Hinternet, ctx: &str) -> Result<Self> {
        if handle.is_null() {
            bail!("{ctx}: {}", last_winhttp_error());
        }
        Ok(Self(handle))
    }
}

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn query_header_u32(request: Hinternet, level: Dword) -> Result<u32> {
    let mut val: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as Dword;
    let ok = unsafe {
        WinHttpQueryHeaders(
            request,
            level | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&raw mut val).cast(),
            &mut size,
            ptr::null_mut(),
        )
    };
    ensure!(
        ok != 0,
        "WinHttpQueryHeaders failed: {}",
        last_winhttp_error()
    );
    Ok(val)
}

fn query_header_string(request: Hinternet, level: Dword) -> Option<String> {
    let mut bytes_len: Dword = 0;
    unsafe {
        WinHttpQueryHeaders(
            request,
            level,
            ptr::null(),
            ptr::null_mut(),
            &mut bytes_len,
            ptr::null_mut(),
        );
    }
    if !(2..=16_384).contains(&bytes_len) {
        return None;
    }
    let mut buf = vec![0u16; (bytes_len as usize).div_ceil(2) + 1];
    let mut actual = (buf.len() * 2) as Dword;
    let ok = unsafe {
        WinHttpQueryHeaders(
            request,
            level,
            ptr::null(),
            buf.as_mut_ptr().cast(),
            &mut actual,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }
    let units = (actual as usize) / 2;
    let slice = &buf[..units.min(buf.len())];
    let trimmed = slice.split(|c| *c == 0).next().unwrap_or(slice);
    String::from_utf16(trimmed)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    pub tag: String,
    pub version: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: Option<u64>,
    pub checksums_url: String,
    pub release_notes: String,
    pub html_url: String,
    pub portable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedUpdate {
    pub tag: String,
    pub version: String,
    pub asset_name: String,
    pub path: PathBuf,
    pub sha256_hex: String,
    pub bytes: u64,
    pub portable: bool,
}

#[derive(Clone, Copy, Debug)]
enum HostPolicy {
    Metadata,
    Asset,
    #[cfg(test)]
    LoopbackTest,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ParsedUrl {
    https: bool,
    host: String,
    port: u16,
    path_and_query: String,
}

#[derive(Deserialize)]
struct ReleaseResponse {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: Option<u64>,
}

pub fn is_portable_install() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("portable.txt").is_file()))
        .unwrap_or(false)
}

pub fn current_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    }
}

pub fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let mut parts = stripped.split('.');
    let major = parse_numeric_part(parts.next()?)?;
    let minor = parse_numeric_part(parts.next()?)?;
    let patch = parse_numeric_part(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn parse_numeric_part(part: &str) -> Option<u64> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse::<u64>().ok()
}

pub fn is_newer(remote: &str, current: &str) -> bool {
    matches!(
        (parse_version(remote), parse_version(current)),
        (Some(r), Some(c)) if r > c
    )
}

fn is_valid_dns_name(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 || host.starts_with('.') || host.ends_with('.') {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

pub fn is_allowed_update_host(host: &str, metadata_only: bool) -> bool {
    let lower = host.to_ascii_lowercase();
    if !is_valid_dns_name(&lower) {
        return false;
    }
    if metadata_only {
        return lower == "api.github.com";
    }
    lower == "github.com"
        || lower.ends_with(".github.com")
        || lower.ends_with(".githubusercontent.com")
}

fn parse_url_with_policy(raw: &str, policy: HostPolicy) -> Result<ParsedUrl> {
    let url = raw.trim();
    ensure!(
        !url.is_empty()
            && url.len() <= 2048
            && !url.chars().any(|c| c.is_control() || c.is_whitespace()),
        "Invalid update URL"
    );
    let allow_http = {
        #[cfg(test)]
        {
            matches!(policy, HostPolicy::LoopbackTest)
        }
        #[cfg(not(test))]
        {
            false
        }
    };
    let (https, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if allow_http && let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        bail!("Update URL must use HTTPS");
    };
    ensure!(!rest.contains('\\'), "Invalid URL separator");
    let rest = rest.split('#').next().unwrap_or_default();
    let (authority, path_q) = match rest.find(['/', '?']) {
        Some(idx) if rest.as_bytes()[idx] == b'?' => (&rest[..idx], format!("/{}", &rest[idx..])),
        Some(idx) => (&rest[..idx], rest[idx..].to_string()),
        None => (rest, "/".to_string()),
    };
    ensure!(
        !authority.is_empty() && !authority.contains('@'),
        "Invalid authority in update URL"
    );
    let (host_raw, port) = if let Some((h, p)) = authority.rsplit_once(':') {
        let port_num: u16 = p.parse().context("Invalid port in update URL")?;
        (h, port_num)
    } else {
        (authority, if https { 443 } else { 80 })
    };
    let host = host_raw.to_ascii_lowercase();
    match policy {
        HostPolicy::Metadata => {
            ensure!(port == 443, "Update metadata URL must use port 443");
            ensure!(
                is_allowed_update_host(&host, true),
                "Blocked update metadata host: {host}"
            );
        }
        HostPolicy::Asset => {
            ensure!(port == 443, "Update download URL must use port 443");
            ensure!(
                is_allowed_update_host(&host, false),
                "Blocked update download host: {host}"
            );
        }
        #[cfg(test)]
        HostPolicy::LoopbackTest => {
            ensure!(
                !https && (host == "127.0.0.1" || host == "localhost") && port > 0,
                "Test policy only allows loopback HTTP"
            );
        }
    }
    Ok(ParsedUrl {
        https,
        host,
        port,
        path_and_query: path_q,
    })
}

pub fn expected_asset_name(tag: &str, arch: &str, portable: bool) -> Result<String> {
    let trimmed = tag.trim();
    ensure!(
        trimmed.starts_with('v') && parse_version(trimmed).is_some(),
        "Invalid release tag: {tag}"
    );
    ensure!(
        arch == "x64" || arch == "arm64",
        "Unsupported Windows architecture: {arch}"
    );
    let suffix = if portable { ".zip" } else { "-setup.exe" };
    Ok(format!("meldhop-windows-{arch}-{trimmed}{suffix}"))
}

pub fn parse_sha256sums(text: &str, target_name: &str) -> Result<String> {
    ensure!(
        !target_name.is_empty()
            && !target_name.contains('/')
            && !target_name.contains('\\')
            && sanitize_local_filename(target_name) == target_name,
        "Invalid target filename"
    );
    let mut matched: Option<String> = None;
    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let (digest_raw, name_raw) = line
            .split_once("  ")
            .context("Malformed SHA256SUMS.txt line")?;
        ensure!(
            digest_raw.len() == 64 && digest_raw.bytes().all(|b| b.is_ascii_hexdigit()),
            "Malformed SHA-256 digest in SHA256SUMS.txt"
        );
        ensure!(
            !name_raw.is_empty()
                && !name_raw.contains('/')
                && !name_raw.contains('\\')
                && !name_raw
                    .chars()
                    .any(|c| c.is_control() || c.is_whitespace()),
            "Malformed filename in SHA256SUMS.txt"
        );
        if name_raw == target_name {
            ensure!(
                matched.is_none(),
                "Duplicate checksum entry for {target_name}"
            );
            matched = Some(digest_raw.to_ascii_lowercase());
        }
    }
    matched.with_context(|| format!("Missing checksum entry for {target_name}"))
}

fn truncate_notes(raw: Option<String>) -> String {
    let text = raw.unwrap_or_default();
    let trimmed = text.trim();
    if trimmed.chars().count() <= MAX_NOTES_CHARS {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(MAX_NOTES_CHARS).collect();
    out.push('…');
    out
}

pub fn parse_latest_release(
    json: &[u8],
    current_version: &str,
    arch: &str,
    portable: bool,
) -> Result<Option<UpdateInfo>> {
    ensure!(
        json.len() as u64 <= MAX_RELEASE_JSON_BYTES,
        "Release metadata exceeded size limit"
    );
    let release: ReleaseResponse =
        serde_json::from_slice(json).context("Invalid GitHub release JSON")?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let tag = release.tag_name.trim().to_string();
    let Some((maj, min, pat)) = parse_version(&tag) else {
        bail!("Release tag is not a valid semver version: {tag}");
    };
    ensure!(
        tag == format!("v{maj}.{min}.{pat}"),
        "Invalid stable release tag"
    );
    if !is_newer(&tag, current_version) {
        return Ok(None);
    }
    let asset_name = expected_asset_name(&tag, arch, portable)?;
    let mut asset_matches = release.assets.iter().filter(|a| a.name == asset_name);
    let asset = asset_matches
        .next()
        .with_context(|| format!("Release {tag} is missing asset {asset_name}"))?;
    ensure!(
        asset_matches.next().is_none(),
        "Release {tag} contains duplicate asset {asset_name}"
    );
    let mut sums_matches = release.assets.iter().filter(|a| a.name == "SHA256SUMS.txt");
    let sums = sums_matches
        .next()
        .with_context(|| format!("Release {tag} is missing SHA256SUMS.txt"))?;
    ensure!(
        sums_matches.next().is_none(),
        "Release {tag} contains duplicate SHA256SUMS.txt"
    );
    let release_url = format!("https://github.com/AshishBytes/MeldHop/releases/download/{tag}");
    ensure!(
        asset.browser_download_url == format!("{release_url}/{asset_name}")
            && sums.browser_download_url == format!("{release_url}/SHA256SUMS.txt"),
        "Update files must belong to this MeldHop release"
    );
    if let Some(sz) = asset.size {
        ensure!(
            sz > 0 && sz <= MAX_PAYLOAD_BYTES,
            "Release asset size is out of allowed bounds"
        );
    }
    parse_url_with_policy(&asset.browser_download_url, HostPolicy::Asset)?;
    parse_url_with_policy(&sums.browser_download_url, HostPolicy::Asset)?;
    let html_url = match release.html_url {
        Some(url)
            if url == format!("https://github.com/AshishBytes/MeldHop/releases/tag/{tag}") =>
        {
            url
        }
        _ => format!("https://github.com/AshishBytes/MeldHop/releases/tag/{tag}"),
    };
    Ok(Some(UpdateInfo {
        tag,
        version: format!("{maj}.{min}.{pat}"),
        asset_name,
        asset_url: asset.browser_download_url.clone(),
        asset_size: asset.size,
        checksums_url: sums.browser_download_url.clone(),
        release_notes: truncate_notes(release.body),
        html_url,
        portable,
    }))
}

fn fetch_with_redirects(
    initial_url: &str,
    policy: HostPolicy,
    accept: Option<&str>,
    max_bytes: u64,
    cancel: &AtomicBool,
    sink: &mut dyn Write,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<u64> {
    let mut current_url = initial_url.to_string();
    let agent_w = to_wide(&format!("MeldHop/{}", env!("CARGO_PKG_VERSION")));
    let access_type = {
        #[cfg(test)]
        {
            if matches!(policy, HostPolicy::LoopbackTest) {
                WINHTTP_ACCESS_TYPE_NO_PROXY
            } else {
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
            }
        }
        #[cfg(not(test))]
        {
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
        }
    };
    let session = WinHttpHandle::new(
        unsafe { WinHttpOpen(agent_w.as_ptr(), access_type, ptr::null(), ptr::null(), 0) },
        "WinHttpOpen",
    )?;
    unsafe {
        let _ = WinHttpSetTimeouts(session.0, 15_000, 15_000, 20_000, 45_000);
    }

    for hop in 0..=MAX_REDIRECTS {
        ensure!(!cancel.load(Ordering::Relaxed), "Update canceled");
        let parsed = parse_url_with_policy(&current_url, policy)?;
        let host_w = to_wide(&parsed.host);
        let conn = WinHttpHandle::new(
            unsafe { WinHttpConnect(session.0, host_w.as_ptr(), parsed.port, 0) },
            "WinHttpConnect",
        )?;
        let verb_w = to_wide("GET");
        let path_w = to_wide(&parsed.path_and_query);
        let flags = if parsed.https { WINHTTP_FLAG_SECURE } else { 0 };
        let request = WinHttpHandle::new(
            unsafe {
                WinHttpOpenRequest(
                    conn.0,
                    verb_w.as_ptr(),
                    path_w.as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    ptr::null(),
                    flags,
                )
            },
            "WinHttpOpenRequest",
        )?;

        let disable_redirects = WINHTTP_DISABLE_REDIRECTS;
        let disabled = unsafe {
            WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&raw const disable_redirects).cast(),
                std::mem::size_of::<Dword>() as Dword,
            )
        };
        ensure!(disabled != 0, "Could not disable WinHTTP auto-redirects");

        let mut headers = String::from("Accept-Encoding: identity\r\n");
        if let Some(a) = accept {
            headers.push_str(&format!("Accept: {a}\r\n"));
        }
        let headers_w = to_wide(&headers);
        let added = unsafe {
            WinHttpAddRequestHeaders(
                request.0,
                headers_w.as_ptr(),
                Dword::MAX,
                WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
            )
        };
        ensure!(added != 0, "WinHttpAddRequestHeaders failed");

        let sent =
            unsafe { WinHttpSendRequest(request.0, ptr::null(), 0, ptr::null_mut(), 0, 0, 0) };
        ensure!(
            sent != 0,
            "Network request failed: {}",
            last_winhttp_error()
        );
        let received = unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) };
        ensure!(
            received != 0,
            "No response from update server: {}",
            last_winhttp_error()
        );

        let status = query_header_u32(request.0, WINHTTP_QUERY_STATUS_CODE)?;
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            ensure!(hop < MAX_REDIRECTS, "Too many update redirects");
            let location = query_header_string(request.0, WINHTTP_QUERY_LOCATION)
                .context("Redirect missing Location header")?;
            parse_url_with_policy(&location, policy)?;
            current_url = location;
            continue;
        }
        ensure!(status == 200, "Update server returned HTTP {status}");
        if let Some(enc) = query_header_string(request.0, WINHTTP_QUERY_CONTENT_ENCODING)
            && !enc.eq_ignore_ascii_case("identity")
        {
            bail!("Unsupported compressed response encoding ({enc})");
        }
        let total = query_header_string(request.0, WINHTTP_QUERY_CONTENT_LENGTH)
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        if total > 0 {
            ensure!(
                total <= max_bytes,
                "Update response exceeded allowed size limit"
            );
        }

        let mut written: u64 = 0;
        let mut buf = vec![0u8; CHUNK_SIZE];
        loop {
            ensure!(!cancel.load(Ordering::Relaxed), "Update canceled");
            let mut read: Dword = 0;
            let ok = unsafe {
                WinHttpReadData(
                    request.0,
                    buf.as_mut_ptr().cast(),
                    buf.len() as Dword,
                    &mut read,
                )
            };
            ensure!(
                ok != 0,
                "Reading update response failed: {}",
                last_winhttp_error()
            );
            if read == 0 {
                break;
            }
            let n = read as usize;
            let next = written
                .checked_add(n as u64)
                .context("Update size overflow")?;
            ensure!(
                next <= max_bytes,
                "Update download exceeded allowed size limit"
            );
            sink.write_all(&buf[..n])?;
            written = next;
            progress(written, total);
        }
        sink.flush()?;
        return Ok(written);
    }
    bail!("Too many update redirects")
}

pub fn check_for_updates() -> Result<Option<UpdateInfo>> {
    let cancel = AtomicBool::new(false);
    let mut body = Vec::new();
    let mut noop = |_, _| {};
    fetch_with_redirects(
        RELEASES_LATEST_URL,
        HostPolicy::Metadata,
        Some("application/vnd.github+json"),
        MAX_RELEASE_JSON_BYTES,
        &cancel,
        &mut body,
        &mut noop,
    )?;
    parse_latest_release(
        &body,
        env!("CARGO_PKG_VERSION"),
        current_arch(),
        is_portable_install(),
    )
}

pub fn download_and_verify(
    info: &UpdateInfo,
    root: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<VerifiedUpdate> {
    let expected_name = expected_asset_name(&info.tag, current_arch(), info.portable)?;
    ensure!(info.asset_name == expected_name, "Unexpected asset name");
    let safe_name = sanitize_local_filename(&info.asset_name);
    ensure!(safe_name == info.asset_name, "Unsafe update asset filename");
    parse_url_with_policy(&info.asset_url, HostPolicy::Asset)?;
    parse_url_with_policy(&info.checksums_url, HostPolicy::Asset)?;
    download_and_verify_with_policy(
        &info.tag,
        &info.version,
        &safe_name,
        &info.asset_url,
        &info.checksums_url,
        info.portable,
        HostPolicy::Asset,
        root,
        cancel,
        progress,
    )
}

#[allow(clippy::too_many_arguments)]
fn download_and_verify_with_policy(
    tag: &str,
    version: &str,
    safe_name: &str,
    asset_url: &str,
    checksums_url: &str,
    portable: bool,
    policy: HostPolicy,
    root: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<VerifiedUpdate> {
    let mut sums_bytes = Vec::new();
    let mut noop = |_, _| {};
    fetch_with_redirects(
        checksums_url,
        policy,
        None,
        MAX_CHECKSUMS_BYTES,
        cancel,
        &mut sums_bytes,
        &mut noop,
    )?;
    let sums_text = String::from_utf8(sums_bytes).context("SHA256SUMS.txt is not valid UTF-8")?;
    let expected_sha = parse_sha256sums(&sums_text, safe_name)?;

    let updates_dir = root.join("updates");
    fs::create_dir_all(&updates_dir)?;
    let part_path = updates_dir.join(format!("{safe_name}.part"));
    let final_path = updates_dir.join(safe_name);
    let _ = fs::remove_file(&part_path);

    let outcome = (|| -> Result<u64> {
        let mut file = File::create(&part_path).context("Create temporary update file")?;
        let written = fetch_with_redirects(
            asset_url,
            policy,
            None,
            MAX_PAYLOAD_BYTES,
            cancel,
            &mut file,
            progress,
        )?;
        file.sync_all()?;
        drop(file);
        ensure!(written > 0, "Downloaded update file was empty");
        let actual_sha = meldhop_transfer::sha256_file_hex(&part_path)?;
        ensure!(
            actual_sha == expected_sha,
            "SHA-256 verification failed; downloaded file deleted"
        );
        if final_path.exists() {
            fs::remove_file(&final_path).context("Replace previous staged update file")?;
        }
        fs::rename(&part_path, &final_path).context("Finalize verified update file")?;
        Ok(written)
    })();

    match outcome {
        Ok(bytes) => Ok(VerifiedUpdate {
            tag: tag.to_string(),
            version: version.to_string(),
            asset_name: safe_name.to_string(),
            path: final_path,
            sha256_hex: expected_sha,
            bytes,
            portable,
        }),
        Err(err) => {
            let _ = fs::remove_file(&part_path);
            Err(err)
        }
    }
}

pub fn launch_installer(update: &VerifiedUpdate) -> Result<()> {
    ensure!(
        !update.portable,
        "Portable updates must be extracted manually to preserve ./data"
    );
    ensure!(
        update.path.is_file(),
        "Verified installer file is no longer present"
    );
    let actual_sha = meldhop_transfer::sha256_file_hex(&update.path)?;
    ensure!(
        actual_sha == update.sha256_hex,
        "Installer changed after verification; refusing to run"
    );
    Command::new(&update.path)
        .spawn()
        .context("Launch verified installer")?;
    Ok(())
}

pub fn reveal_portable_zip(update: &VerifiedUpdate) -> Result<()> {
    ensure!(
        update.path.is_file(),
        "Verified update archive is no longer present"
    );
    crate::storage::reveal_local_file(&update.path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;

    #[test]
    fn winhttp_errors_format_readably() {
        let timeout = format_winhttp_error(12002);
        assert!(timeout.contains("timed out") && timeout.contains("12002"));
        assert!(!timeout.contains("FormatMessageW"));

        let dns = format_winhttp_error(12007);
        assert!(dns.contains("resolve") && dns.contains("12007"));

        let connect = format_winhttp_error(12029);
        assert!(connect.contains("connect") && connect.contains("12029"));

        let tls = format_winhttp_error(12175);
        assert!(tls.contains("TLS") && tls.contains("12175"));

        let other_winhttp = format_winhttp_error(12199);
        assert_eq!(other_winhttp, "WinHTTP error 12199");
    }

    #[test]
    fn version_parsing_and_comparison() {
        assert_eq!(parse_version("v0.3.2"), Some((0, 3, 2)));
        assert_eq!(parse_version("1.10.0"), Some((1, 10, 0)));
        assert_eq!(parse_version("V2.0.1"), Some((2, 0, 1)));
        assert!(parse_version("0.3.2-rc.1").is_none());
        assert!(parse_version("v0.3").is_none());
        assert!(parse_version("v0.3.2+build").is_none());
        assert!(parse_version("").is_none());

        assert!(is_newer("v0.3.3", "0.3.2"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("v1.0.0", "0.99.99"));
        assert!(!is_newer("v0.3.2", "0.3.2"));
        assert!(!is_newer("v0.3.1", "0.3.2"));
        assert!(!is_newer("v0.4.0-beta.1", "0.3.2"));
    }

    #[test]
    fn host_allowlist_and_urls() {
        assert!(is_allowed_update_host("api.github.com", true));
        assert!(!is_allowed_update_host("github.com", true));
        assert!(!is_allowed_update_host("api.github.com.evil.test", true));

        assert!(is_allowed_update_host("github.com", false));
        assert!(is_allowed_update_host(
            "objects.githubusercontent.com",
            false
        ));
        assert!(is_allowed_update_host(
            "release-assets.githubusercontent.com",
            false
        ));
        assert!(!is_allowed_update_host("githubusercontent.com", false));
        assert!(!is_allowed_update_host("evilgithub.com", false));
        assert!(!is_allowed_update_host("github.com.evil.test", false));
        assert!(!is_allowed_update_host("bad..github.com", false));

        assert!(parse_url_with_policy(RELEASES_LATEST_URL, HostPolicy::Metadata).is_ok());
        assert!(
            parse_url_with_policy(
                "http://api.github.com/repos/AshishBytes/MeldHop/releases/latest",
                HostPolicy::Metadata
            )
            .is_err()
        );
        assert!(
            parse_url_with_policy(
                "https://api.github.com:8443/repos/AshishBytes/MeldHop/releases/latest",
                HostPolicy::Metadata
            )
            .is_err()
        );
        assert!(
            parse_url_with_policy(
                "https://user@github.com/AshishBytes/MeldHop/releases/download/v0.3.3/a.exe",
                HostPolicy::Asset
            )
            .is_err()
        );
    }

    #[test]
    fn asset_selection_covers_arch_and_portable() {
        assert_eq!(
            expected_asset_name("v0.3.3", "x64", false).unwrap(),
            "meldhop-windows-x64-v0.3.3-setup.exe"
        );
        assert_eq!(
            expected_asset_name("v0.3.3", "arm64", false).unwrap(),
            "meldhop-windows-arm64-v0.3.3-setup.exe"
        );
        assert_eq!(
            expected_asset_name("v0.3.3", "x64", true).unwrap(),
            "meldhop-windows-x64-v0.3.3.zip"
        );
        assert_eq!(
            expected_asset_name("v0.3.3", "arm64", true).unwrap(),
            "meldhop-windows-arm64-v0.3.3.zip"
        );
        assert!(expected_asset_name("0.3.3", "x64", false).is_err());
        assert!(expected_asset_name("v0.3.3", "x86", false).is_err());
    }

    #[test]
    fn sha256sums_parsing_and_rejections() {
        let digest = "a".repeat(64);
        let other = "b".repeat(64);
        let text = format!(
            "{digest}  meldhop-windows-x64-v0.3.3-setup.exe\n{other}  meldhop-android-v0.3.3.apk\n"
        );
        assert_eq!(
            parse_sha256sums(&text, "meldhop-windows-x64-v0.3.3-setup.exe").unwrap(),
            digest
        );
        assert!(parse_sha256sums(&text, "missing.exe").is_err());
        let dup = format!("{text}{other}  meldhop-windows-x64-v0.3.3-setup.exe\n");
        assert!(parse_sha256sums(&dup, "meldhop-windows-x64-v0.3.3-setup.exe").is_err());
        assert!(parse_sha256sums("not-a-hash  a.exe\n", "a.exe").is_err());
        assert!(parse_sha256sums(&format!("{digest}  ../a.exe\n"), "a.exe").is_err());
    }

    #[test]
    fn release_json_skips_draft_prerelease_and_older() {
        let make_json = |tag: &str, draft: bool, pre: bool| {
            serde_json::json!({
                "tag_name": tag,
                "draft": draft,
                "prerelease": pre,
                "body": "Notes line",
                "html_url": format!("https://github.com/AshishBytes/MeldHop/releases/tag/{tag}"),
                "assets": [
                    {
                        "name": format!("meldhop-windows-x64-{tag}-setup.exe"),
                        "browser_download_url": format!("https://github.com/AshishBytes/MeldHop/releases/download/{tag}/meldhop-windows-x64-{tag}-setup.exe"),
                        "size": 1024
                    },
                    {
                        "name": "SHA256SUMS.txt",
                        "browser_download_url": format!("https://github.com/AshishBytes/MeldHop/releases/download/{tag}/SHA256SUMS.txt"),
                        "size": 128
                    }
                ]
            })
            .to_string()
        };

        assert!(
            parse_latest_release(
                make_json("v0.3.3", true, false).as_bytes(),
                "0.3.2",
                "x64",
                false
            )
            .unwrap()
            .is_none()
        );
        assert!(
            parse_latest_release(
                make_json("v0.3.3", false, true).as_bytes(),
                "0.3.2",
                "x64",
                false
            )
            .unwrap()
            .is_none()
        );
        assert!(
            parse_latest_release(
                make_json("v0.3.2", false, false).as_bytes(),
                "0.3.2",
                "x64",
                false
            )
            .unwrap()
            .is_none()
        );
        let found = parse_latest_release(
            make_json("v0.3.3", false, false).as_bytes(),
            "0.3.2",
            "x64",
            false,
        )
        .unwrap()
        .unwrap();
        let wrong_tag =
            make_json("v0.3.3", false, false).replace("/download/v0.3.3/", "/download/v0.3.2/");
        assert!(parse_latest_release(wrong_tag.as_bytes(), "0.3.2", "x64", false).is_err());
        assert_eq!(found.version, "0.3.3");
        assert_eq!(found.asset_name, "meldhop-windows-x64-v0.3.3-setup.exe");

        let bad_host = serde_json::json!({
            "tag_name": "v0.3.3",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "meldhop-windows-x64-v0.3.3-setup.exe",
                    "browser_download_url": "https://evil.example/a.exe"
                },
                {
                    "name": "SHA256SUMS.txt",
                    "browser_download_url": "https://github.com/AshishBytes/MeldHop/releases/download/v0.3.3/SHA256SUMS.txt"
                }
            ]
        })
        .to_string();
        assert!(parse_latest_release(bad_host.as_bytes(), "0.3.2", "x64", false).is_err());
    }

    type MockResponse = (&'static str, Vec<(&'static str, String)>, Vec<u8>);

    fn spawn_http_server(responses: Vec<MockResponse>) -> (u16, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            for (status, headers, body) in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = [0u8; 4096];
                let _ = stream.read(&mut req_buf);
                let mut raw = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
                    body.len()
                );
                for (k, v) in headers {
                    raw.push_str(&format!("{k}: {v}\r\n"));
                }
                raw.push_str("\r\n");
                let _ = stream.write_all(raw.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        (port, handle)
    }

    #[test]
    fn loopback_redirect_and_tampered_temp_cleanup() {
        let payload = b"meldhop-installer-bytes".to_vec();
        let good_sha = meldhop_transfer::sha256_hex(&payload);
        let name = "meldhop-windows-x64-v0.3.3-setup.exe";

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let target_url = format!("http://127.0.0.1:{port}/asset");
        let sums_body = format!("{good_sha}  {name}\n").into_bytes();
        let payload_copy = payload.clone();
        let handle = std::thread::spawn(move || {
            for i in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = [0u8; 4096];
                let _ = stream.read(&mut req_buf);
                let resp = match i {
                    0 => format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        sums_body.len()
                    )
                    .into_bytes(),
                    1 => format!(
                        "HTTP/1.1 302 Found\r\nLocation: {target_url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .into_bytes(),
                    _ => format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload_copy.len()
                    )
                    .into_bytes(),
                };
                let _ = stream.write_all(&resp);
                if i == 0 {
                    let _ = stream.write_all(&sums_body);
                } else if i == 2 {
                    let _ = stream.write_all(&payload_copy);
                }
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(false);
        let mut last = 0;
        let verified = download_and_verify_with_policy(
            "v0.3.3",
            "0.3.3",
            name,
            &format!("http://127.0.0.1:{port}/redirect"),
            &format!("http://127.0.0.1:{port}/sums"),
            false,
            HostPolicy::LoopbackTest,
            dir.path(),
            &cancel,
            &mut |done, _| last = done,
        )
        .unwrap();
        handle.join().unwrap();
        assert_eq!(verified.sha256_hex, good_sha);
        assert_eq!(last, payload.len() as u64);
        assert!(verified.path.is_file());
        assert!(
            !dir.path()
                .join("updates")
                .join(format!("{name}.part"))
                .exists()
        );

        // Mismatched checksum must reject and delete the temp file.
        let bad_sha = "0".repeat(64);
        let bad_sums = format!("{bad_sha}  {name}\n").into_bytes();
        let (bad_port, bad_server) = spawn_http_server(vec![
            ("200 OK", vec![], bad_sums),
            ("200 OK", vec![], b"tampered".to_vec()),
        ]);
        let bad_dir = tempfile::tempdir().unwrap();
        let err = download_and_verify_with_policy(
            "v0.3.3",
            "0.3.3",
            name,
            &format!("http://127.0.0.1:{bad_port}/asset"),
            &format!("http://127.0.0.1:{bad_port}/sums"),
            false,
            HostPolicy::LoopbackTest,
            bad_dir.path(),
            &cancel,
            &mut |_, _| {},
        )
        .unwrap_err();
        bad_server.join().unwrap();
        assert!(err.to_string().contains("SHA-256"));
        assert!(
            !bad_dir
                .path()
                .join("updates")
                .join(format!("{name}.part"))
                .exists()
        );
        assert!(!bad_dir.path().join("updates").join(name).exists());
    }
}
