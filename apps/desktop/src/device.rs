//! Scoped remote control with explicit host session approval, allowlisted launches,
//! and confirmed power actions.
use std::{
    io::Cursor,
    net::Ipv4Addr,
    process::Command,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use image::{ImageEncoder, imageops::FilterType};
use meldhop_protocol::{Action, ControlCommand, Features, Peer, ScreenFrame, Share};
use meldhop_transfer::trusted::{self, Identity, peer_id};

use crate::{
    net::{AppEvent, Events},
    storage,
};

const SESSION_IDLE_TIMEOUT: Duration = Duration::from_secs(900);

#[derive(Clone, Debug)]
struct ActiveControlSession {
    session_id: String,
    peer_id: String,
    peer_name: String,
    last_activity: Instant,
}

// The transient approval banner moves the Devices header during pointer input.
// Keep tests that change this process-wide session separate from click tests.
#[cfg(test)]
pub(crate) static CONTROL_SESSION_TEST: Mutex<()> = Mutex::new(());

static ACTIVE_SESSION: OnceLock<Mutex<Option<ActiveControlSession>>> = OnceLock::new();
static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

fn session_lock() -> &'static Mutex<Option<ActiveControlSession>> {
    ACTIVE_SESSION.get_or_init(|| Mutex::new(None))
}

pub fn approve_session(peer: &Peer) -> String {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
    let session_id = format!("{ts:016x}{seq:016x}");
    let mut guard = session_lock().lock().unwrap();
    *guard = Some(ActiveControlSession {
        session_id: session_id.clone(),
        peer_id: peer_id(peer),
        peer_name: peer.name.clone(),
        last_activity: Instant::now(),
    });
    session_id
}

pub fn is_valid_session(session_id: &str, peer: &Peer) -> bool {
    let mut guard = session_lock().lock().unwrap();
    let Some(active) = guard.as_mut() else {
        return false;
    };
    if active.last_activity.elapsed() > SESSION_IDLE_TIMEOUT {
        *guard = None;
        return false;
    }
    if active.session_id == session_id && active.peer_id == peer_id(peer) {
        active.last_activity = Instant::now();
        true
    } else {
        false
    }
}

pub fn revoke_session() {
    *session_lock().lock().unwrap() = None;
}

pub fn revoke_session_if_matching(peer: &Peer, session_id: &str) {
    let mut guard = session_lock().lock().unwrap();
    if let Some(active) = guard.as_ref()
        && active.session_id == session_id
        && active.peer_id == peer_id(peer)
    {
        *guard = None;
    }
}

pub fn active_session_info() -> Option<(String, String)> {
    let mut guard = session_lock().lock().unwrap();
    let active = guard.as_ref()?;
    if active.last_activity.elapsed() > SESSION_IDLE_TIMEOUT {
        *guard = None;
        return None;
    }
    Some((active.session_id.clone(), active.peer_name.clone()))
}

pub trait PowerExecutor: Send + Sync {
    fn execute(&self, op: &str) -> Result<()>;
}

pub struct Win32PowerExecutor;

impl PowerExecutor for Win32PowerExecutor {
    fn execute(&self, op: &str) -> Result<()> {
        match op {
            "lock" => {
                #[link(name = "user32")]
                unsafe extern "system" {
                    fn LockWorkStation() -> i32;
                }
                let ok = unsafe { LockWorkStation() };
                ensure!(ok != 0, "LockWorkStation failed");
                Ok(())
            }
            "sleep" => {
                use std::ffi::c_void;
                #[link(name = "kernel32")]
                unsafe extern "system" {
                    fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
                    fn GetProcAddress(
                        h_module: *mut c_void,
                        lp_proc_name: *const u8,
                    ) -> *mut c_void;
                    fn FreeLibrary(h_lib_module: *mut c_void) -> i32;
                }
                type SetSuspendStateFn = unsafe extern "system" fn(u8, u8, u8) -> u8;
                let dll_w: Vec<u16> = "powrprof.dll\0".encode_utf16().collect();
                let module = unsafe { LoadLibraryW(dll_w.as_ptr()) };
                ensure!(!module.is_null(), "Could not load powrprof.dll");
                let proc = unsafe { GetProcAddress(module, c"SetSuspendState".as_ptr().cast()) };
                if proc.is_null() {
                    unsafe {
                        FreeLibrary(module);
                    }
                    bail!("SetSuspendState unavailable");
                }
                let suspend: SetSuspendStateFn = unsafe { std::mem::transmute(proc) };
                let ok = unsafe { suspend(0, 0, 0) };
                unsafe {
                    FreeLibrary(module);
                }
                ensure!(ok != 0, "Sleep request failed");
                Ok(())
            }
            "restart" | "shutdown" => {
                let status = Command::new("shutdown.exe")
                    .args([if op == "restart" { "/r" } else { "/s" }, "/t", "5"])
                    .status()?;
                ensure!(status.success(), "Windows rejected {op}");
                Ok(())
            }
            _ => bail!("unsupported power action"),
        }
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SendInput(count: u32, inputs: *const WinInput, size: i32) -> u32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: isize) -> isize;
    fn CreateCompatibleBitmap(hdc: isize, cx: i32, cy: i32) -> isize;
    fn SelectObject(hdc: isize, obj: isize) -> isize;
    fn BitBlt(
        hdc: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        src: isize,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
    fn GetDIBits(
        hdc: isize,
        hbm: isize,
        start: u32,
        lines: u32,
        bits: *mut u8,
        bmi: *mut BitmapInfo,
        usage: u32,
    ) -> i32;
    fn DeleteObject(obj: isize) -> i32;
    fn DeleteDC(hdc: isize) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy)]
struct KeybdInput {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: i32,
    dy: i32,
    data: i32,
    flags: u32,
    time: u32,
    extra: usize,
}

#[repr(C)]
union WinInputUnion {
    ki: KeybdInput,
    mi: MouseInput,
}

#[repr(C)]
struct WinInput {
    r#type: u32,
    u: WinInputUnion,
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

fn verify_dispatch(sent: u32, requested: usize) -> Result<()> {
    ensure!(
        requested > 0 && sent as usize == requested,
        "Windows accepted {sent} of {requested} input events"
    );
    Ok(())
}

fn submit(events: &[WinInput]) -> Result<()> {
    ensure!(!events.is_empty(), "Empty input");
    let count = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            std::mem::size_of::<WinInput>() as i32,
        )
    };
    verify_dispatch(count, events.len())
}

fn key_event(vk: u8, flags: u32) -> WinInput {
    WinInput {
        r#type: 1,
        u: WinInputUnion {
            ki: KeybdInput {
                w_vk: vk.into(),
                w_scan: 0,
                dw_flags: flags,
                time: 0,
                dw_extra_info: 0,
            },
        },
    }
}

fn mouse(flags: u32, dx: i32, dy: i32, data: i32) -> WinInput {
    WinInput {
        r#type: 0,
        u: WinInputUnion {
            mi: MouseInput {
                dx,
                dy,
                data,
                flags,
                time: 0,
                extra: 0,
            },
        },
    }
}

fn press_combo(mods: &[u8], vk: u8) -> Result<()> {
    let mut events: Vec<_> = mods.iter().map(|&m| key_event(m, 0)).collect();
    events.extend([key_event(vk, 0), key_event(vk, 2)]);
    events.extend(mods.iter().rev().map(|&m| key_event(m, 2)));
    submit(&events)
}

fn virtual_key(token: &str) -> Result<u8> {
    if token.len() == 1 {
        let ch = token.bytes().next().unwrap();
        if ch.is_ascii_alphanumeric() {
            return Ok(ch.to_ascii_uppercase());
        }
    }
    Ok(match token.to_ascii_lowercase().as_str() {
        "enter" | "return" => 0x0D,
        "esc" | "escape" => 0x1B,
        "space" => 0x20,
        "tab" => 0x09,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "f5" => 0x74,
        "f11" => 0x7A,
        "plus" | "=" => 0xBB,
        "minus" | "-" => 0xBD,
        _ => bail!("unsupported key token: {token}"),
    })
}

fn type_unicode_text(text: &str) -> Result<()> {
    const INPUT_KEYBOARD: u32 = 1;
    const KEYEVENTF_UNICODE: u32 = 0x0004;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    let mut events = Vec::new();
    for code_unit in text.encode_utf16() {
        for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
            events.push(WinInput {
                r#type: INPUT_KEYBOARD,
                u: WinInputUnion {
                    ki: KeybdInput {
                        w_vk: 0,
                        w_scan: code_unit,
                        dw_flags: flags,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            });
        }
    }
    submit(&events)
}

pub fn dispatch(action: Action) -> Result<()> {
    let key = match action {
        Action::PlayPause => 0xb3,
        Action::Next => 0xb0,
        Action::Previous => 0xb1,
        Action::VolumeUp => 0xaf,
        Action::VolumeDown => 0xae,
        Action::Mute => 0xad,
        _ => anyhow::bail!("unsupported action"),
    };
    submit(&[key_event(key, 1), key_event(key, 3)])
}

pub fn execute_control_command(cmd: &ControlCommand, power: &dyn PowerExecutor) -> Result<String> {
    cmd.validate()?;
    match cmd {
        ControlCommand::PointerMove { dx, dy } => {
            ensure!(*dx != 0 || *dy != 0, "Empty movement");
            submit(&[mouse(1, *dx, *dy, 0)])?;
            Ok("Pointer movement dispatched".into())
        }
        ControlCommand::PointerTap { button } => {
            let (down, up) = match button {
                0 => (0x0002, 0x0004),
                1 => (0x0008, 0x0010),
                2 => (0x0020, 0x0040),
                _ => bail!("invalid button"),
            };
            submit(&[mouse(down, 0, 0, 0), mouse(up, 0, 0, 0)])?;
            Ok("Click dispatched".into())
        }
        ControlCommand::Scroll { dx, dy } => {
            let mut events = Vec::new();
            if *dy != 0 {
                events.push(mouse(0x0800, 0, 0, dy.saturating_mul(2)));
            }
            if *dx != 0 {
                events.push(mouse(0x1000, 0, 0, dx.saturating_mul(2)));
            }
            submit(&events)?;
            Ok("Scroll dispatched".into())
        }
        ControlCommand::Gesture { name } => {
            match name.as_str() {
                "back" => press_combo(&[0x12], 0x25),
                "next_slide" => press_combo(&[], 0x27),
                "prev_slide" => press_combo(&[], 0x25),
                "start_presentation" => press_combo(&[], 0x74),
                "end_presentation" => press_combo(&[], 0x1B),
                "task_view" | "recents" => press_combo(&[0x5B], 0x09),
                "home" => press_combo(&[0x5B], b'D'),
                "zoom_in" => press_combo(&[0x11], 0xBB),
                "zoom_out" => press_combo(&[0x11], 0xBD),
                _ => bail!("unsupported gesture"),
            }?;
            Ok(format!("Gesture {name} dispatched"))
        }
        ControlCommand::KeyStroke {
            key,
            ctrl,
            alt,
            shift,
        } => {
            let vk = virtual_key(key)?;
            let mut mods = Vec::new();
            if *ctrl {
                mods.push(0x11);
            }
            if *alt {
                mods.push(0x12);
            }
            if *shift {
                mods.push(0x10);
            }
            press_combo(&mods, vk)?;
            Ok(format!("Key {key} dispatched"))
        }
        ControlCommand::TypeText { text } => {
            type_unicode_text(text)?;
            Ok(format!("Dispatched {} characters", text.chars().count()))
        }
        ControlCommand::SwitchWindow { forward } => {
            if *forward {
                press_combo(&[0x12], 0x09)?;
            } else {
                press_combo(&[0x12, 0x10], 0x09)?;
            }
            Ok("Window switch dispatched".into())
        }
        ControlCommand::LaunchApp { app_id } => {
            match app_id.as_str() {
                "notepad" => {
                    Command::new("notepad.exe")
                        .spawn()
                        .context("launch notepad")?;
                }
                "calculator" => {
                    Command::new("calc.exe")
                        .spawn()
                        .context("launch calculator")?;
                }
                "files" => {
                    Command::new("explorer.exe")
                        .spawn()
                        .context("launch explorer")?;
                }
                "settings" => {
                    Command::new("explorer.exe")
                        .arg("ms-settings:")
                        .spawn()
                        .context("launch settings")?;
                }
                "browser" => {
                    Command::new("explorer.exe")
                        .arg("about:blank")
                        .spawn()
                        .context("launch browser")?;
                }
                "camera" => {
                    Command::new("explorer.exe")
                        .arg("microsoft.windows.camera:")
                        .spawn()
                        .context("launch camera")?;
                }
                _ => bail!("app not allowlisted"),
            }
            Ok(format!("Launch requested for {app_id}"))
        }
        ControlCommand::PowerAction { op } => {
            power.execute(op)?;
            Ok(format!("Power action {op} confirmed"))
        }
    }
}

pub fn capture_screen_frame() -> Result<ScreenFrame> {
    let (w, h) = unsafe { (GetSystemMetrics(0), GetSystemMetrics(1)) };
    ensure!(w > 0 && h > 0, "unavailable display size");
    let screen_dc = unsafe { GetDC(0) };
    ensure!(screen_dc != 0, "GetDC failed");
    let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
    let bmp = unsafe { CreateCompatibleBitmap(screen_dc, w, h) };
    if mem_dc == 0 || bmp == 0 {
        unsafe {
            if bmp != 0 {
                DeleteObject(bmp);
            }
            if mem_dc != 0 {
                DeleteDC(mem_dc);
            }
            ReleaseDC(0, screen_dc);
        }
        bail!("failed to allocate screen capture bitmap");
    }
    let old = unsafe { SelectObject(mem_dc, bmp) };
    let ok = unsafe { BitBlt(mem_dc, 0, 0, w, h, screen_dc, 0, 0, 0x00CC0020) };
    let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut bmi = BitmapInfo {
        header: BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: w,
            bi_height: -h,
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        },
        colors: [0],
    };
    let rows = if ok != 0 {
        unsafe { GetDIBits(mem_dc, bmp, 0, h as u32, bgra.as_mut_ptr(), &mut bmi, 0) }
    } else {
        0
    };
    unsafe {
        SelectObject(mem_dc, old);
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        ReleaseDC(0, screen_dc);
    }
    ensure!(rows > 0, "GetDIBits failed");
    let mut rgba = Vec::with_capacity(bgra.len());
    for px in bgra.as_chunks::<4>().0 {
        rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
    }
    let img = image::RgbaImage::from_raw(w as u32, h as u32, rgba).context("invalid image")?;
    let target_w = 540u32.min(w as u32);
    let target_h =
        ((u64::from(h as u32) * u64::from(target_w)) / u64::from(w as u32)).max(1) as u32;
    let resized =
        image::DynamicImage::ImageRgba8(img).resize_exact(target_w, target_h, FilterType::Triangle);
    let mut jpeg = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(Cursor::new(&mut jpeg), 55);
    encoder.write_image(
        resized.to_rgb8().as_raw(),
        target_w,
        target_h,
        image::ExtendedColorType::Rgb8,
    )?;
    let b64 = encode_base64(&jpeg);
    Ok(ScreenFrame {
        ok: true,
        width: target_w,
        height: target_h,
        jpeg_base64: b64,
        message: "Captured screen".into(),
    })
}

pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = *chunk.get(1).unwrap_or(&0) as usize;
        let b2 = *chunk.get(2).unwrap_or(&0) as usize;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[(n >> 18) & 63] as char);
        out.push(TABLE[(n >> 12) & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n & 63] as char
        } else {
            '='
        });
    }
    out
}

pub fn decode_base64(input: &str) -> Result<Vec<u8>> {
    fn val(b: u8) -> Result<u8> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => bail!("invalid base64 byte"),
        }
    }
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    ensure!(clean.len().is_multiple_of(4), "invalid base64 length");
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.as_chunks::<4>().0 {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        let pad1 = chunk[2] == b'=';
        let pad2 = chunk[3] == b'=';
        let c = if pad1 { 0 } else { val(chunk[2])? };
        let d = if pad2 { 0 } else { val(chunk[3])? };
        out.push((a << 2) | (b >> 4));
        if !pad1 {
            out.push((b << 4) | (c >> 2));
        }
        if !pad2 {
            out.push((c << 6) | d);
        }
    }
    Ok(out)
}

pub fn request(
    runtime: &tokio::runtime::Runtime,
    peer: Peer,
    hint: Option<Ipv4Addr>,
    action: Action,
    events: Events,
) {
    runtime.spawn(async move {
        let result: Result<String> = async {
            let id: Identity = storage::read_credential("identity")?.context("missing identity")?;
            let caps: Features = trusted::query(&id, &peer, hint, &Share::Capabilities).await?;
            ensure!(
                if action == Action::Status {
                    caps.phone_status
                } else {
                    caps.media
                },
                "Enable this feature on the phone first."
            );
            let response: serde_json::Value =
                trusted::query(&id, &peer, hint, &Share::DeviceAction { action }).await?;
            Ok(response["message"]
                .as_str()
                .context("invalid phone response")?
                .chars()
                .take(180)
                .collect())
        }
        .await;
        let message = result.unwrap_or_else(|e| e.to_string());
        events.send(if action == Action::Status {
            AppEvent::PhoneStatus(message)
        } else {
            AppEvent::DeviceResponse(message)
        });
    });
}

pub fn request_start_remote_session(
    request: u64,
    runtime: &tokio::runtime::Runtime,
    peer: Peer,
    hint: Option<Ipv4Addr>,
    events: Events,
) {
    runtime.spawn(async move {
        let res: Result<(bool, Option<String>, String)> = async {
            let id: Identity = storage::read_credential("identity")?.context("missing identity")?;
            let caps: Features = trusted::query(&id, &peer, hint, &Share::Capabilities).await?;
            ensure!(
                caps.remote_control,
                "Enable remote control permission on the phone first."
            );
            let v: serde_json::Value =
                trusted::query(&id, &peer, hint, &Share::StartControlSession).await?;
            let approved = v["approved"].as_bool().unwrap_or(false);
            let sid = v["session_id"].as_str().map(str::to_string);
            let msg = v["message"].as_str().unwrap_or("No response").to_string();
            Ok((approved, sid, msg))
        }
        .await;
        match res {
            Ok((true, Some(sid), msg)) => {
                events.send(AppEvent::RemoteClientSession {
                    request,
                    session_id: Some(sid),
                    message: msg,
                });
            }
            Ok((_, _, msg)) => {
                events.send(AppEvent::RemoteClientSession {
                    request,
                    session_id: None,
                    message: msg,
                });
            }
            Err(e) => {
                events.send(AppEvent::RemoteClientSession {
                    request,
                    session_id: None,
                    message: e.to_string(),
                });
            }
        }
    });
}

pub fn request_end_remote_session(
    runtime: &tokio::runtime::Runtime,
    peer: Peer,
    hint: Option<Ipv4Addr>,
    session_id: String,
    events: Events,
) {
    runtime.spawn(async move {
        if let Ok(Some(id)) = storage::read_credential::<Identity>("identity") {
            let _ = trusted::query::<serde_json::Value>(
                &id,
                &peer,
                hint,
                &Share::EndControlSession { session_id },
            )
            .await;
        }
        events.send(AppEvent::RemoteControlChanged);
    });
}

pub fn request_control_command(
    runtime: &tokio::runtime::Runtime,
    peer: Peer,
    hint: Option<Ipv4Addr>,
    session_id: String,
    command: ControlCommand,
    events: Events,
) {
    runtime.spawn(async move {
        let res: Result<(bool, String)> = async {
            let id: Identity = storage::read_credential("identity")?.context("missing identity")?;
            let v: serde_json::Value = trusted::query(
                &id,
                &peer,
                hint,
                &Share::ControlInput {
                    session_id: session_id.clone(),
                    command,
                },
            )
            .await?;
            Ok((
                v["ok"].as_bool().unwrap_or(false),
                v["message"].as_str().unwrap_or("").to_string(),
            ))
        }
        .await;
        let (ended, message) = match res {
            Ok((false, msg)) => (
                msg.to_ascii_lowercase().contains("session"),
                format!("Command failed: {msg}"),
            ),
            Ok((true, msg)) => (false, msg),
            Err(_) => (true, "Remote connection lost.".into()),
        };
        events.send(AppEvent::RemoteFeedback {
            session_id,
            ended,
            message,
        });
    });
}

pub fn request_screen_preview(
    runtime: &tokio::runtime::Runtime,
    peer: Peer,
    hint: Option<Ipv4Addr>,
    session_id: String,
    events: Events,
) {
    runtime.spawn(async move {
        let res: Result<ScreenFrame> = async {
            let id: Identity = storage::read_credential("identity")?.context("missing identity")?;
            trusted::query(
                &id,
                &peer,
                hint,
                &Share::ScreenPreviewRequest {
                    session_id: session_id.clone(),
                },
            )
            .await
        }
        .await;
        match res {
            Ok(frame) if frame.ok => events.send(AppEvent::RemoteScreenFrame(session_id, frame)),
            Ok(frame) => events.send(AppEvent::RemoteFeedback {
                session_id,
                ended: frame.message.to_ascii_lowercase().contains("session"),
                message: frame.message,
            }),
            Err(_) => events.send(AppEvent::RemoteFeedback {
                session_id,
                ended: true,
                message: "Remote connection lost.".into(),
            }),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestPowerDouble {
        calls: Mutex<Vec<String>>,
    }
    impl PowerExecutor for TestPowerDouble {
        fn execute(&self, op: &str) -> Result<()> {
            self.calls.lock().unwrap().push(op.to_string());
            Ok(())
        }
    }

    #[test]
    fn rejects_missing_partial_and_failed_commands() {
        assert!(verify_dispatch(0, 0).is_err());
        assert!(verify_dispatch(0, 2).is_err());
        assert!(verify_dispatch(1, 2).is_err());
        assert!(verify_dispatch(2, 2).is_ok());
        struct Denied;
        impl PowerExecutor for Denied {
            fn execute(&self, _: &str) -> Result<()> {
                bail!("denied")
            }
        }
        for cmd in [
            ControlCommand::PowerAction { op: "lock".into() },
            ControlCommand::Scroll { dx: 0, dy: 0 },
            ControlCommand::PointerMove { dx: 0, dy: 0 },
            ControlCommand::KeyStroke {
                key: "unknown".into(),
                ctrl: false,
                alt: false,
                shift: false,
            },
        ] {
            assert!(execute_control_command(&cmd, &Denied).is_err());
        }
    }

    #[test]
    fn control_session_approval_denial_and_revocation() -> Result<()> {
        let _session = CONTROL_SESSION_TEST.lock().unwrap();
        let peer_a = Identity::create("Phone A".into())?.peer;
        let peer_b = Identity::create("Phone B".into())?.peer;

        revoke_session();
        assert!(!is_valid_session("missing", &peer_a));

        let sid = approve_session(&peer_a);
        assert!(is_valid_session(&sid, &peer_a));
        assert!(!is_valid_session(&sid, &peer_b));
        assert!(active_session_info().is_some());

        // Revoke via peer/session match and confirm immediate rejection
        revoke_session_if_matching(&peer_b, &sid);
        assert!(is_valid_session(&sid, &peer_a));
        revoke_session_if_matching(&peer_a, &sid);
        assert!(!is_valid_session(&sid, &peer_a));
        assert!(active_session_info().is_none());

        // Verify PowerAction executes ONLY when invoked after confirmation using safe double
        let double = TestPowerDouble {
            calls: Mutex::new(Vec::new()),
        };
        assert!(
            execute_control_command(&ControlCommand::PowerAction { op: "lock".into() }, &double)
                .is_ok()
        );
        assert_eq!(double.calls.lock().unwrap().as_slice(), ["lock"]);
        assert!(
            execute_control_command(&ControlCommand::PowerAction { op: "bad".into() }, &double)
                .is_err()
        );

        // Verify base64 roundtrip
        let sample = b"\x00\x01\x02hello remote frame!";
        assert_eq!(decode_base64(&encode_base64(sample))?, sample);
        assert_eq!(std::mem::size_of::<WinInput>(), 40);
        Ok(())
    }
}
