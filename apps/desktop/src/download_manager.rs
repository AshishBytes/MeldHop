//! Windows resumable HTTPS download manager with Range/ETag/SHA-256 checkpoint verification.
use anyhow::{Context, Result, bail, ensure};
use meldhop_protocol::{Share, sanitize_local_filename, strong_etag};
use serde::{Deserialize, Serialize};
use std::{
    ffi::c_void,
    fs::{self, File, OpenOptions},
    io::{Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

const MAX_DOWNLOAD_BYTES: u64 = meldhop_protocol::STREAM_LIMIT;
const CHUNK_SIZE: usize = 64 * 1024;

type Hinternet = *mut c_void;
type Dword = u32;
type Word = u16;
type Bool = i32;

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
const WINHTTP_QUERY_CONTENT_RANGE: Dword = 53;
const WINHTTP_QUERY_ETAG: Dword = 54;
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

struct WinHttpHandle(Hinternet);

impl WinHttpHandle {
    fn new(handle: Hinternet, ctx: &str) -> Result<Self> {
        if handle.is_null() {
            bail!("{ctx}: {}", crate::updater::last_winhttp_error());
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
        crate::updater::last_winhttp_error()
    );
    Ok(val)
}

fn query_header_string(
    request: Hinternet,
    level: Dword,
    custom_name: Option<&str>,
) -> Option<String> {
    let custom_w = custom_name.map(to_wide);
    let name_ptr = custom_w.as_ref().map_or(ptr::null(), |v| v.as_ptr());
    let mut bytes_len: Dword = 0;
    unsafe {
        WinHttpQueryHeaders(
            request,
            level,
            name_ptr,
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
            name_ptr,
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

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CheckpointState {
    url: String,
    validator: String,
    total: u64,
    sha256_hex: String,
    filename: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadOutcome {
    Completed {
        file: PathBuf,
        sha256_hex: String,
        total: u64,
    },
    Paused {
        bytes_done: u64,
        total: Option<u64>,
        resumable: bool,
    },
    RestartRequired(String),
}

pub fn download_dir(root: &Path, handoff_id: i64) -> PathBuf {
    root.join("downloads").join(handoff_id.to_string())
}

pub fn checkpoint_info(dir: &Path) -> Option<(u64, Option<u64>, String, bool)> {
    let partial = dir.join("content.part");
    let state_path = dir.join("validator.json");
    let state: CheckpointState = serde_json::from_slice(&fs::read(&state_path).ok()?).ok()?;
    let bytes = fs::metadata(&partial).ok()?.len();
    let actual_sha = meldhop_transfer::sha256_file_hex(&partial).ok()?;
    let valid =
        actual_sha == state.sha256_hex && strong_etag(&state.validator) && bytes < state.total;
    Some((bytes, Some(state.total), state.sha256_hex, valid))
}

pub fn partial_offer(dir: &Path, url: &str) -> Result<(Share, PathBuf, u64)> {
    let path = dir.join("content.part");
    let bytes_done = fs::metadata(&path)?.len();
    let state: CheckpointState = serde_json::from_slice(&fs::read(dir.join("validator.json"))?)?;
    ensure!(state.url == url, "Checkpoint URL differs");
    let item = Share::DownloadPartial {
        url: state.url,
        filename: state.filename,
        bytes_done,
        total_bytes: state.total,
        validator: state.validator,
        sha256_hex: state.sha256_hex,
    };
    item.validate()?;
    Ok((item, path, bytes_done))
}

// Stage under the same volume, validate before touching the catalog and publish before acknowledging.
pub fn import_partial(
    root: &Path,
    peer: &str,
    item: &Share,
    stage: &tempfile::TempDir,
) -> Result<i64> {
    use crate::storage;
    item.validate()?;
    let Share::DownloadPartial {
        url,
        filename,
        bytes_done,
        total_bytes,
        validator,
        sha256_hex,
    } = item
    else {
        bail!("Missing partial metadata")
    };
    parse_download_url(url, false)?;
    let path = stage.path().join("content.part");
    ensure!(
        fs::metadata(&path)?.len() == *bytes_done
            && meldhop_transfer::sha256_file_hex(&path)? == *sha256_hex,
        "Invalid download prefix"
    );
    let state = CheckpointState {
        url: url.clone(),
        validator: validator.clone(),
        total: *total_bytes,
        sha256_hex: sha256_hex.clone(),
        filename: sanitize_local_filename(filename),
    };
    fs::write(
        stage.path().join("validator.json"),
        serde_json::to_vec(&state)?,
    )?;
    let mut db = storage::open_db(root)?;
    let tx = db.transaction()?;
    storage::insert_download_handoff(
        &tx,
        "received",
        url,
        Some(&state.filename),
        *bytes_done as i64,
        Some(*total_bytes as i64),
        true,
        "Paused",
    )?;
    let id = tx.last_insert_rowid();
    storage::insert_inbox_item(
        &tx,
        &format!("Download: {}", state.filename),
        peer,
        None,
        "download",
        "received",
        Some(*total_bytes as i64),
        "delivered",
    )?;
    let dest = download_dir(root, id);
    fs::create_dir_all(root.join("downloads"))?;
    ensure!(!dest.try_exists()?, "Destination occupied");
    fs::rename(stage.path(), &dest)?;
    if let Err(err) = tx.commit() {
        let _ = fs::rename(&dest, stage.path());
        return Err(err.into());
    }
    Ok(id)
}

pub fn completed_file(dir: &Path) -> Option<(PathBuf, String, u64)> {
    let meta_path = dir.join("completed.json");
    if let Ok(raw) = fs::read(&meta_path)
        && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&raw)
        && let (Some(name), Some(sha), Some(total)) = (
            val.get("filename").and_then(|v| v.as_str()),
            val.get("sha256_hex").and_then(|v| v.as_str()),
            val.get("total").and_then(|v| v.as_u64()),
        )
    {
        let path = dir.join(sanitize_local_filename(name));
        if path.is_file() {
            return Some((path, sha.to_string(), total));
        }
    }
    None
}

struct ParsedUrl {
    https: bool,
    host: String,
    port: u16,
    path_and_query: String,
    default_filename: String,
}

fn parse_download_url(raw: &str, allow_http_loopback: bool) -> Result<ParsedUrl> {
    let url = raw.trim();
    ensure!(
        !url.is_empty()
            && url.len() <= 2048
            && !url.chars().any(|c| c.is_control() || c.is_whitespace()),
        "Invalid download URL"
    );
    let (https, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if allow_http_loopback && let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        bail!("HTTPS link required");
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
        "Invalid authority or credentials in URL"
    );
    let (host, port) = if let Some((h, p)) = authority.rsplit_once(':') {
        let port_num: u16 = p.parse().context("Invalid port in URL")?;
        (h.to_string(), port_num)
    } else {
        (authority.to_string(), if https { 443 } else { 80 })
    };
    ensure!(!host.is_empty() && port > 0, "Invalid host or port");
    if !https {
        ensure!(
            host == "127.0.0.1" || host == "localhost",
            "Plain HTTP allowed only on local loopback tests"
        );
    }
    let path_only = path_q.split(['?', '#']).next().unwrap_or("/");
    let leaf = path_only
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("download.bin");
    let default_filename = sanitize_local_filename(leaf);
    Ok(ParsedUrl {
        https,
        host,
        port,
        path_and_query: path_q.split('#').next().unwrap_or("/").to_string(),
        default_filename,
    })
}

fn unique_dest_file(dir: &Path, raw_name: &str) -> PathBuf {
    let safe = sanitize_local_filename(raw_name);
    let candidate = dir.join(&safe);
    if !candidate.exists() {
        return candidate;
    }
    let stem = candidate.file_stem().unwrap_or_default().to_string_lossy();
    let ext = candidate
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for i in 1..10_000 {
        let alt = dir.join(sanitize_local_filename(&format!("{stem} ({i}){ext}")));
        if !alt.exists() {
            return alt;
        }
    }
    dir.join(format!("download-{}", std::process::id()))
}

fn matches_range(
    status: u32,
    offset: u64,
    total: u64,
    expected: &str,
    etag: &str,
    length: Option<u64>,
    range: Option<&str>,
) -> bool {
    offset > 0
        && offset < total
        && status == 206
        && strong_etag(expected)
        && expected == etag
        && length == Some(total - offset)
        && range == Some(format!("bytes {offset}-{}/{total}", total - 1).as_str())
}

pub fn run_https_download(
    url: &str,
    dir: &Path,
    filename_hint: Option<&str>,
    restart: bool,
    pause: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<DownloadOutcome> {
    run_download_internal(url, dir, filename_hint, restart, false, pause, progress)
}

pub(crate) fn run_download_internal(
    url: &str,
    dir: &Path,
    filename_hint: Option<&str>,
    restart: bool,
    allow_http_loopback: bool,
    pause: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<DownloadOutcome> {
    let parsed = parse_download_url(url, allow_http_loopback)?;
    fs::create_dir_all(dir)?;
    let partial = dir.join("content.part");
    let state_path = dir.join("validator.json");

    if restart {
        let _ = fs::remove_file(&partial);
        let _ = fs::remove_file(&state_path);
        let _ = fs::remove_file(dir.join("completed.json"));
    } else if let Some((existing, sha, total)) = completed_file(dir) {
        progress(total, total);
        return Ok(DownloadOutcome::Completed {
            file: existing,
            sha256_hex: sha,
            total,
        });
    }

    let mut offset = if restart {
        0
    } else {
        fs::metadata(&partial).map(|m| m.len()).unwrap_or(0)
    };
    let mut validator = String::new();
    let mut total: u64 = 0;
    let mut target_name = filename_hint
        .map(sanitize_local_filename)
        .unwrap_or_else(|| parsed.default_filename.clone());

    if offset > 0 {
        if !state_path.is_file() {
            return Ok(DownloadOutcome::RestartRequired(
                "Missing download checkpoint. Click Restart cleanly.".into(),
            ));
        }
        let state: CheckpointState = match fs::read(&state_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
        {
            Some(s) => s,
            None => {
                return Ok(DownloadOutcome::RestartRequired(
                    "Corrupt checkpoint metadata. Click Restart cleanly.".into(),
                ));
            }
        };
        let actual_sha = meldhop_transfer::sha256_file_hex(&partial)?;
        if state.url != url.trim()
            || !strong_etag(&state.validator)
            || offset >= state.total
            || state.total > MAX_DOWNLOAD_BYTES
            || actual_sha != state.sha256_hex
        {
            return Ok(DownloadOutcome::RestartRequired(
                "Local partial bytes or validator mismatch. Click Restart cleanly.".into(),
            ));
        }
        validator = state.validator;
        total = state.total;
        if !state.filename.is_empty() {
            target_name = sanitize_local_filename(&state.filename);
        }
    }

    let access_type = if allow_http_loopback {
        WINHTTP_ACCESS_TYPE_NO_PROXY
    } else {
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
    };
    let agent_w = to_wide(concat!("MeldHop/", env!("CARGO_PKG_VERSION")));
    let session = WinHttpHandle::new(
        unsafe { WinHttpOpen(agent_w.as_ptr(), access_type, ptr::null(), ptr::null(), 0) },
        "WinHttpOpen",
    )?;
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
    ensure!(disabled != 0, "Could not disable redirects");

    let mut req_headers = String::from("Accept-Encoding: identity\r\n");
    if offset > 0 {
        req_headers.push_str(&format!(
            "Range: bytes={offset}-\r\nIf-Range: {validator}\r\n"
        ));
    }
    let req_headers_w = to_wide(&req_headers);
    let added = unsafe {
        WinHttpAddRequestHeaders(
            request.0,
            req_headers_w.as_ptr(),
            Dword::MAX,
            WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
        )
    };
    ensure!(added != 0, "WinHttpAddRequestHeaders failed");

    let sent = unsafe { WinHttpSendRequest(request.0, ptr::null(), 0, ptr::null_mut(), 0, 0, 0) };
    ensure!(
        sent != 0,
        "WinHttpSendRequest failed: {}",
        crate::updater::last_winhttp_error()
    );
    let received = unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) };
    ensure!(
        received != 0,
        "WinHttpReceiveResponse failed: {}",
        crate::updater::last_winhttp_error()
    );

    let status = query_header_u32(request.0, WINHTTP_QUERY_STATUS_CODE)?;
    if let Some(enc) = query_header_string(request.0, WINHTTP_QUERY_CONTENT_ENCODING, None)
        && !enc.eq_ignore_ascii_case("identity")
    {
        bail!("Unsupported compressed response encoding ({enc})");
    }
    let length = query_header_string(request.0, WINHTTP_QUERY_CONTENT_LENGTH, None)
        .and_then(|s| s.parse::<u64>().ok());
    let etag = query_header_string(request.0, WINHTTP_QUERY_ETAG, None);
    let server_validator = etag.filter(|s| strong_etag(s)).unwrap_or_default();

    if offset > 0 {
        let content_range = query_header_string(request.0, WINHTTP_QUERY_CONTENT_RANGE, None);
        if !matches_range(
            status,
            offset,
            total,
            &validator,
            &server_validator,
            length,
            content_range.as_deref(),
        ) {
            return Ok(DownloadOutcome::RestartRequired(
                "Resource changed or server ignored Range. Click Restart cleanly.".into(),
            ));
        }
    } else {
        if status != 200 {
            bail!("Server returned HTTP {status}");
        }
        let Some(len) = length else {
            bail!("Server omitted Content-Length");
        };
        ensure!(len <= MAX_DOWNLOAD_BYTES, "Download exceeds 64 GiB limit");
        total = len;
        validator = server_validator;
    }

    let remaining = total.saturating_sub(offset);
    if let Some((free, _)) = crate::roots::disk_space(dir) {
        ensure!(free >= remaining, "Insufficient free disk space");
    }

    let mut out = if offset > 0 {
        let mut f = OpenOptions::new().write(true).open(&partial)?;
        f.seek(SeekFrom::End(0))?;
        f
    } else {
        File::create(&partial)?
    };

    let mut done = offset;
    progress(done, total);
    let mut buf = vec![0u8; CHUNK_SIZE];
    let mut stream_err: Option<anyhow::Error> = None;
    let mut paused_now = false;

    while done < total {
        if pause.load(Ordering::Relaxed) {
            paused_now = true;
            break;
        }
        let want = (total - done).min(buf.len() as u64) as Dword;
        let mut read_bytes: Dword = 0;
        let ok =
            unsafe { WinHttpReadData(request.0, buf.as_mut_ptr().cast(), want, &mut read_bytes) };
        if ok == 0 {
            stream_err = Some(anyhow::anyhow!(
                "Interrupted download: {}",
                crate::updater::last_winhttp_error()
            ));
            break;
        }
        if read_bytes == 0 {
            stream_err = Some(anyhow::anyhow!(
                "Interrupted download before EOF ({done}/{total} bytes)"
            ));
            break;
        }
        out.write_all(&buf[..read_bytes as usize])?;
        done += read_bytes as u64;
        progress(done, total);
    }

    if done == total {
        let mut trailing: Dword = 0;
        let mut extra = [0u8; 1];
        let ok = unsafe { WinHttpReadData(request.0, extra.as_mut_ptr().cast(), 1, &mut trailing) };
        if ok == 0 || trailing > 0 {
            stream_err = Some(anyhow::anyhow!("Unexpected extra response bytes"));
        }
    }

    out.flush()?;
    out.sync_all()?;
    drop(out);

    let partial_sha = meldhop_transfer::sha256_file_hex(&partial)?;
    if done < total {
        let state = CheckpointState {
            url: url.trim().to_string(),
            validator: validator.clone(),
            total,
            sha256_hex: partial_sha,
            filename: target_name,
        };
        fs::write(&state_path, serde_json::to_vec(&state)?)?;
        if let Some(err) = stream_err {
            return Err(err);
        }
        if paused_now {
            offset = done;
            return Ok(DownloadOutcome::Paused {
                bytes_done: offset,
                total: Some(total),
                resumable: !validator.is_empty(),
            });
        }
        bail!("Download incomplete");
    }

    if let Some(err) = stream_err {
        return Err(err);
    }

    let final_dest = unique_dest_file(dir, &target_name);
    fs::rename(&partial, &final_dest)?;
    let _ = fs::remove_file(&state_path);
    let final_name = final_dest
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("download.bin")
        .to_string();
    fs::write(
        dir.join("completed.json"),
        serde_json::to_vec(&serde_json::json!({
            "filename": final_name,
            "sha256_hex": partial_sha,
            "total": total,
        }))?,
    )?;
    Ok(DownloadOutcome::Completed {
        file: final_dest,
        sha256_hex: partial_sha,
        total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read as _;
    use std::net::TcpListener;

    #[test]
    fn range_response_must_match_exact_resource_and_interval() {
        let good = "\"abc\"";
        let valid = |status, tag: &str, len, range: &str| {
            matches_range(status, 3, 8, good, tag, Some(len), Some(range))
        };
        assert!(valid(206, good, 5, "bytes 3-7/8"));
        assert!(!valid(200, good, 5, "bytes 3-7/8"));
        assert!(!valid(206, "\"xyz\"", 5, "bytes 3-7/8"));
        assert!(!valid(206, good, 4, "bytes 3-7/8"));
        assert!(!valid(206, good, 5, "bytes 2-6/8"));
        assert!(!valid(206, good, 5, "bytes 3-7/9"));
        assert_eq!(
            parse_download_url("https://host?key=v", false)
                .unwrap()
                .path_and_query,
            "/?key=v"
        );
    }

    #[test]
    fn imported_prefix_is_bound_to_one_download() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let url = "https://example.invalid/file";
        let item = Share::DownloadPartial {
            url: url.into(),
            filename: "safe.bin".into(),
            bytes_done: 3,
            total_bytes: 8,
            validator: "\"v1\"".into(),
            sha256_hex: meldhop_transfer::sha256_hex(b"abc"),
        };
        let stage = tempfile::tempdir_in(root)?;
        let part = stage.path().join("content.part");
        fs::write(&part, b"bad")?;
        assert!(import_partial(root, "peer", &item, &stage).is_err());
        fs::write(&part, b"abc")?;
        let id = import_partial(root, "peer", &item, &stage)?;
        let dir = download_dir(root, id);
        let db = crate::storage::open_db(root)?;
        let rows = crate::storage::list_download_handoffs(&db)?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, id);
        assert!(checkpoint_info(&dir).unwrap().3);
        assert!(partial_offer(&dir, "https://example.invalid/other").is_err());
        assert_eq!(
            serde_json::to_string(&partial_offer(&dir, url)?.0)?,
            serde_json::to_string(&item)?
        );
        fs::write(dir.join("content.part"), b"bad")?;
        assert!(matches!(
            run_https_download(
                url,
                &dir,
                None,
                false,
                &AtomicBool::new(false),
                &mut |_, _| {}
            )?,
            DownloadOutcome::RestartRequired(_)
        ));
        Ok(())
    }

    #[test]
    fn rejects_insecure_non_loopback_http() {
        let dir = tempfile::tempdir().unwrap();
        let pause = AtomicBool::new(false);
        assert!(
            run_https_download(
                "http://example.com/file.bin",
                dir.path(),
                None,
                false,
                &pause,
                &mut |_, _| {}
            )
            .is_err()
        );
        assert!(
            run_https_download(
                "https://user@example.com/file.bin",
                dir.path(),
                None,
                false,
                &pause,
                &mut |_, _| {}
            )
            .is_err()
        );
    }

    #[test]
    fn resumes_range_detects_etag_change_and_ignored_range() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let payload_v1: Vec<u8> = (0..160_000).map(|i| (i % 251) as u8).collect();
        let payload_v2: Vec<u8> = (0..160_000).map(|i| ((i + 7) % 251) as u8).collect();
        let p1 = payload_v1.clone();
        let p2 = payload_v2.clone();

        // Mode sequence:
        // 1. Cut connection after 40_000 bytes (interrupt)
        // 2. Serve remaining 206 Partial Content matching ETag v1
        // 3. After corrupt/etag change on second download: interrupt at 40_000 bytes
        // 4. On resume: return new ETag "v2" (resource changed) -> RestartRequired
        // 5. On clean restart: return full payload_v2
        let server = std::thread::spawn(move || {
            let expected_agent = format!("MeldHop/{}", env!("CARGO_PKG_VERSION"));
            for req_idx in 0..7 {
                let Ok((mut sock, _)) = listener.accept() else {
                    break;
                };
                let mut raw = [0u8; 4096];
                let mut n = 0;
                while !raw[..n].ends_with(b"\r\n\r\n") {
                    let read = sock.read(&mut raw[n..]).unwrap();
                    assert!(read > 0, "incomplete request headers");
                    n += read;
                }
                let req = String::from_utf8_lossy(&raw[..n]);
                let user_agent = req.lines().find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("User-Agent")
                        .then_some(value.trim())
                });
                assert_eq!(user_agent, Some(expected_agent.as_str()));
                let range_offset = req
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                    .and_then(|l| l.split('=').nth(1))
                    .and_then(|r| r.split('-').next())
                    .and_then(|s| s.trim().parse::<usize>().ok());

                if req.contains("/ignore-range") {
                    // Always ignores Range (returns 200 OK instead of 206) when req_idx happens on it
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"ir\"\r\nConnection: close\r\n\r\n",
                        p1.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes());
                    if range_offset.is_some() {
                        let _ = sock.write_all(&p1);
                    } else {
                        let _ = sock.write_all(&p1[..32_000]);
                    }
                    let _ = sock.shutdown(std::net::Shutdown::Both);
                    continue;
                }

                if req.contains("/v1-then-v2") {
                    if let Some(off) = range_offset {
                        // Simulate resource change (new ETag "v2" while resuming)
                        let rem = p2.len() - off;
                        let hdr = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {rem}\r\nContent-Range: bytes {off}-{}/{}\r\nETag: \"v2\"\r\nConnection: close\r\n\r\n",
                            p2.len() - 1,
                            p2.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes());
                        let _ = sock.write_all(&p2[off..]);
                    } else if req.contains("restart=1") {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"v2\"\r\nConnection: close\r\n\r\n",
                            p2.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes());
                        let _ = sock.write_all(&p2);
                    } else {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
                            p1.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes());
                        let _ = sock.write_all(&p1[..30_000]);
                    }
                    let _ = sock.shutdown(std::net::Shutdown::Both);
                    continue;
                }

                match (req_idx, range_offset) {
                    (_, Some(off)) => {
                        let rem = p1.len() - off;
                        let hdr = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {rem}\r\nContent-Range: bytes {off}-{}/{}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
                            p1.len() - 1,
                            p1.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes());
                        let _ = sock.write_all(&p1[off..]);
                    }
                    _ => {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
                            p1.len()
                        );
                        let _ = sock.write_all(hdr.as_bytes());
                        let _ = sock.write_all(&p1[..40_000]);
                    }
                }
                let _ = sock.shutdown(std::net::Shutdown::Both);
            }
        });

        let base = tempfile::tempdir()?;
        let pause = AtomicBool::new(false);

        // Scenario A: Interrupted at 40_000 bytes, then verified Range resume -> byte equality!
        let d1 = base.path().join("d1");
        let u1 = format!("http://127.0.0.1:{port}/good.bin");
        let interrupted =
            run_download_internal(&u1, &d1, None, false, true, &pause, &mut |_, _| {})
                .expect_err("first download must be interrupted");
        let info = checkpoint_info(&d1)
            .unwrap_or_else(|| panic!("No partial checkpoint: {interrupted:#}"));
        assert_eq!(info.0, 40_000);
        assert!(info.3);
        match run_download_internal(&u1, &d1, None, false, true, &pause, &mut |_, _| {})? {
            DownloadOutcome::Completed {
                file,
                sha256_hex,
                total,
            } => {
                assert_eq!(total as usize, payload_v1.len());
                assert_eq!(fs::read(&file)?, payload_v1);
                assert_eq!(sha256_hex, meldhop_transfer::sha256_hex(&payload_v1));
            }
            other => panic!("Expected completed download, got {other:?}"),
        }

        // Scenario B: Server changed ETag between interrupt and resume -> RestartRequired, then clean restart!
        let d2 = base.path().join("d2");
        let u2 = format!("http://127.0.0.1:{port}/v1-then-v2");
        assert!(
            run_download_internal(&u2, &d2, None, false, true, &pause, &mut |_, _| {}).is_err()
        );
        assert!(matches!(
            run_download_internal(&u2, &d2, None, false, true, &pause, &mut |_, _| {})?,
            DownloadOutcome::RestartRequired(_)
        ));
        let u2_fresh = format!("http://127.0.0.1:{port}/v1-then-v2?restart=1");
        match run_download_internal(
            &u2_fresh,
            &d2,
            Some("v2.bin"),
            true,
            true,
            &pause,
            &mut |_, _| {},
        )? {
            DownloadOutcome::Completed { file, .. } => assert_eq!(fs::read(&file)?, payload_v2),
            other => panic!("Expected clean restart completion, got {other:?}"),
        }

        // Scenario C: Server ignores Range (returns 200 OK instead of 206) -> RestartRequired!
        let d3 = base.path().join("d3");
        let u3 = format!("http://127.0.0.1:{port}/ignore-range");
        assert!(
            run_download_internal(&u3, &d3, None, false, true, &pause, &mut |_, _| {}).is_err()
        );
        assert!(matches!(
            run_download_internal(&u3, &d3, None, false, true, &pause, &mut |_, _| {})?,
            DownloadOutcome::RestartRequired(_)
        ));

        server.join().expect("download test server panicked");
        Ok(())
    }
}
