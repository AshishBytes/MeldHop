//! Windows-specific desktop integration: system tray icon and HKCU Run startup preference.
use anyhow::{Result, bail, ensure};
use eframe::egui;
use std::{
    ffi::c_void,
    path::Path,
    ptr,
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
};

pub const STARTUP_RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const STARTUP_VALUE_NAME: &str = "MeldHop";

type Handle = *mut c_void;
type Hwnd = Handle;
type Hkey = Handle;
type Hicon = Handle;
type Hmenu = Handle;
type Dword = u32;
type Uint = u32;
type Bool = i32;
type Lresult = isize;

const HKEY_CURRENT_USER: Hkey = (-2_147_483_647i32) as isize as Hkey;
const HKEY_LOCAL_MACHINE: Hkey = (-2_147_483_646i32) as isize as Hkey;
const ERROR_MORE_DATA: i32 = 234;
const ERROR_NO_MORE_ITEMS: i32 = 259;
const FIREWALL_RULES_SUBKEY: &str =
    r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";
const KEY_QUERY_VALUE: Dword = 0x0001;
const KEY_SET_VALUE: Dword = 0x0002;
const KEY_READ: Dword = 0x0002_0019;
const KEY_WRITE: Dword = 0x0002_0006;
const REG_SZ: Dword = 1;
const ERROR_SUCCESS: i32 = 0;

const HWND_MESSAGE: Hwnd = (-3isize) as Hwnd;
const WM_DESTROY: Uint = 0x0002;
const WM_COMMAND: Uint = 0x0111;
const WM_LBUTTONDBLCLK: Uint = 0x0203;
const WM_RBUTTONUP: Uint = 0x0205;
const WM_USER: Uint = 0x0400;
const WM_APP: Uint = 0x8000;
const WM_TRAY_CALLBACK: Uint = WM_USER + 42;
const WM_TRAY_QUIT: Uint = WM_APP + 1;

const NIM_ADD: Dword = 0x0000_0000;
const NIM_DELETE: Dword = 0x0000_0002;
const NIF_MESSAGE: Uint = 0x0000_0001;
const NIF_ICON: Uint = 0x0000_0002;
const NIF_TIP: Uint = 0x0000_0004;
const MF_STRING: Uint = 0x0000_0000;
const TPM_RETURNCMD: Uint = 0x0100;
const TPM_NONOTIFY: Uint = 0x0080;
const IDI_APPLICATION: *const u16 = 32512usize as *const u16;

const CMD_SHOW: usize = 1001;
const CMD_PAUSE_SYNC: usize = 1002;
const CMD_QUIT: usize = 1003;

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Default)]
struct MonitorInfo {
    size: Dword,
    monitor: WinRect,
    work: WinRect,
    flags: Dword,
}

/// Win32 returns virtual-desktop pixels, including negative monitor origins.
/// The work rect excludes taskbars and other reserved desktop areas.
pub(crate) fn monitor_work_area(window: egui::Rect, scale: f32) -> Option<egui::Rect> {
    const NEAREST: Dword = 2;
    let px = |v: f32| (v * scale).round() as i32;
    let bounds = WinRect {
        left: px(window.left()),
        top: px(window.top()),
        right: px(window.right()),
        bottom: px(window.bottom()),
    };
    let mut info = MonitorInfo {
        size: std::mem::size_of::<MonitorInfo>() as Dword,
        ..Default::default()
    };
    // SAFETY: Both repr(C) structs stay valid for the calls. HMONITOR is borrowed.
    unsafe {
        let monitor = MonitorFromRect(&bounds, NEAREST);
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
    }
    let r = info.work;
    let pt = |x: i32, y: i32| egui::pos2(x as f32 / scale, y as f32 / scale);
    let area = egui::Rect::from_min_max(pt(r.left, r.top), pt(r.right, r.bottom));
    area.is_positive().then_some(area)
}

/// Native rounded-rectangle clipping region in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RoundRegion {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    /// Corner diameter in physical pixels (matches Win32 `CreateRoundRectRgn`).
    pub diameter: i32,
}

/// Clips the native Win32 window so transparent corners outside a pill, card,
/// or rounded strip let clicks pass cleanly to windows underneath.
/// Passing `None` restores the full rectangular frame.
pub(crate) fn set_round_region(frame: &eframe::Frame, region_spec: Option<RoundRegion>) -> bool {
    use wgpu::rwh::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = frame.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(window) = handle.as_raw() else {
        return false;
    };
    // SAFETY: The HWND comes from our live eframe window on the UI thread.
    // SetWindowRgn takes ownership of the HRGN only on success.
    unsafe {
        let region = match region_spec {
            Some(r) => {
                let region = CreateRoundRectRgn(
                    r.left,
                    r.top,
                    r.right + 1,
                    r.bottom + 1,
                    r.diameter,
                    r.diameter,
                );
                if region.is_null() {
                    return false;
                }
                region
            }
            None => ptr::null_mut(),
        };
        if SetWindowRgn(window.hwnd.get() as Hwnd, region, 1) != 0 {
            return true;
        }
        if !region.is_null() {
            DeleteObject(region as isize);
        }
        false
    }
}

/// Returns true when the native HWND currently has a non-empty window clipping region.
pub(crate) fn has_window_region(frame: &eframe::Frame) -> bool {
    window_region_bounds(frame).is_some()
}

/// Bounds of the visible native region in client pixels, excluding transparent padding.
pub(crate) fn window_region_bounds(frame: &eframe::Frame) -> Option<[i32; 4]> {
    use wgpu::rwh::{HasWindowHandle, RawWindowHandle};
    let handle = frame.window_handle().ok()?;
    let RawWindowHandle::Win32(window) = handle.as_raw() else {
        return None;
    };
    let mut bounds = WinRect::default();
    // SAFETY: Our live HWND and a valid repr(C) RECT.
    let kind = unsafe { GetWindowRgnBox(window.hwnd.get() as Hwnd, &raw mut bounds) };
    (kind > 1).then_some([bounds.left, bounds.top, bounds.right, bounds.bottom])
}

/// Applies Windows 11 native window styling via runtime `dwmapi.dll` lookup.
/// In full-window mode, enables native rounded corners and default border.
/// In mini-window mode, disables DWM rounding and border (`DWMWCP_DONOTROUND` +
/// `DWMWA_COLOR_NONE`) so Win32 `SetWindowRgn` clips the DX12 surface cleanly
/// with zero stray rectangular frame or padding box.
pub(crate) fn sync_window_chrome(frame: &eframe::Frame, dark: bool, mini_active: bool) {
    use std::sync::atomic::{AtomicU8, Ordering};
    use wgpu::rwh::{HasWindowHandle, RawWindowHandle};
    type DwmSetFn = unsafe extern "system" fn(Hwnd, Dword, *const c_void, Dword) -> i32;
    static LAST_STATE: AtomicU8 = AtomicU8::new(u8::MAX);
    static DWM_FN: std::sync::OnceLock<Option<DwmSetFn>> = std::sync::OnceLock::new();
    let state = u8::from(dark) | (u8::from(mini_active) << 1);
    if LAST_STATE.swap(state, Ordering::Relaxed) == state {
        return;
    }
    let Some(dwm_set) = *DWM_FN.get_or_init(|| unsafe {
        let lib = LoadLibraryW(to_wide("dwmapi.dll").as_ptr());
        if lib.is_null() {
            return None;
        }
        let sym = GetProcAddress(lib, c"DwmSetWindowAttribute".as_ptr().cast());
        if sym.is_null() {
            None
        } else {
            Some(std::mem::transmute::<*mut c_void, DwmSetFn>(sym))
        }
    }) else {
        return;
    };
    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(window) = handle.as_raw() else {
        return;
    };
    let hwnd = window.hwnd.get() as Hwnd;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: Dword = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: Dword = 33;
    const DWMWA_BORDER_COLOR: Dword = 34;
    const DWMWCP_DONOTROUND: Dword = 1;
    const DWMWCP_ROUND: Dword = 2;
    const DWMWA_COLOR_NONE: Dword = 0xFFFF_FFFE;
    const DWMWA_COLOR_DEFAULT: Dword = 0xFFFF_FFFF;
    let dark_val: Bool = if dark { 1 } else { 0 };
    let corner_val: Dword = if mini_active {
        DWMWCP_DONOTROUND
    } else {
        DWMWCP_ROUND
    };
    let border_val: Dword = if mini_active {
        DWMWA_COLOR_NONE
    } else {
        DWMWA_COLOR_DEFAULT
    };
    // SAFETY: Our live HWND; attributes are scalar values matching the byte sizes passed.
    unsafe {
        let _ = dwm_set(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark_val).cast(),
            std::mem::size_of::<Bool>() as Dword,
        );
        let _ = dwm_set(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner_val).cast(),
            std::mem::size_of::<Dword>() as Dword,
        );
        let _ = dwm_set(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&raw const border_val).cast(),
            std::mem::size_of::<Dword>() as Dword,
        );
    }
}

/// Installs a lightweight Win32 subclass once (loaded dynamically from `comctl32.dll`)
/// so a pinned mini window bounces back onto the screen after Show Desktop (Win+D)
/// without stealing focus, while still honoring explicit Minimize clicks.
pub(crate) fn set_mini_topmost_guard(frame: &eframe::Frame, on_top: bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use wgpu::rwh::{HasWindowHandle, RawWindowHandle};
    MINI_GUARD_TOP.store(on_top, Ordering::Relaxed);
    static SUBCLASSED: AtomicBool = AtomicBool::new(false);
    if SUBCLASSED.swap(true, Ordering::Relaxed) {
        return;
    }
    let Some((set_subclass, def_subclass)) = comctl_fns() else {
        return;
    };
    let _ = def_subclass;
    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(window) = handle.as_raw() else {
        return;
    };
    let hwnd = window.hwnd.get() as Hwnd;
    // SAFETY: Installed once on the live eframe window from the UI thread.
    unsafe {
        let _ = set_subclass(hwnd, Some(mini_guard_proc), 7, 0);
    }
}

type SubclassProc =
    Option<unsafe extern "system" fn(Hwnd, Uint, usize, isize, usize, usize) -> Lresult>;
type SetSubclassFn = unsafe extern "system" fn(Hwnd, SubclassProc, usize, usize) -> Bool;
type DefSubclassFn = unsafe extern "system" fn(Hwnd, Uint, usize, isize) -> Lresult;

fn comctl_fns() -> Option<(SetSubclassFn, DefSubclassFn)> {
    static FNS: std::sync::OnceLock<Option<(SetSubclassFn, DefSubclassFn)>> =
        std::sync::OnceLock::new();
    *FNS.get_or_init(|| unsafe {
        let lib = LoadLibraryW(to_wide("comctl32.dll").as_ptr());
        if lib.is_null() {
            return None;
        }
        let set_ptr = GetProcAddress(lib, c"SetWindowSubclass".as_ptr().cast());
        let def_ptr = GetProcAddress(lib, c"DefSubclassProc".as_ptr().cast());
        if set_ptr.is_null() || def_ptr.is_null() {
            return None;
        }
        Some((
            std::mem::transmute::<*mut c_void, SetSubclassFn>(set_ptr),
            std::mem::transmute::<*mut c_void, DefSubclassFn>(def_ptr),
        ))
    })
}

static MINI_GUARD_TOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

unsafe extern "system" fn mini_guard_proc(
    hwnd: Hwnd,
    msg: Uint,
    w_param: usize,
    l_param: isize,
    _id: usize,
    _data: usize,
) -> Lresult {
    use std::sync::atomic::{AtomicBool, Ordering};
    const WM_SYSCOMMAND: Uint = 0x0112;
    const SC_MINIMIZE: usize = 0xF020;
    const WM_SIZE: Uint = 0x0005;
    const SIZE_MINIMIZED: usize = 1;
    const WM_WINDOWPOSCHANGED: Uint = 0x0047;
    const WM_RESTORE_MINI: Uint = WM_APP + 17;
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOPMOST: isize = 0x0000_0008;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const SWP_NOSIZE: Uint = 0x0001;
    const SWP_NOMOVE: Uint = 0x0002;
    const SWP_NOACTIVATE: Uint = 0x0010;
    const HWND_TOPMOST: Hwnd = (-1isize) as Hwnd;
    static USER_MINIMIZED: AtomicBool = AtomicBool::new(false);
    static SAW_TOPMOST: AtomicBool = AtomicBool::new(false);

    let on_top = MINI_GUARD_TOP.load(Ordering::Relaxed);
    if !on_top {
        SAW_TOPMOST.store(false, Ordering::Relaxed);
    }
    if msg == WM_SYSCOMMAND && (w_param & 0xFFF0) == SC_MINIMIZE {
        USER_MINIMIZED.store(true, Ordering::Relaxed);
    } else if msg == WM_SIZE && w_param == SIZE_MINIMIZED {
        if !USER_MINIMIZED.swap(false, Ordering::Relaxed) && on_top {
            unsafe {
                let _ = PostMessageW(hwnd, WM_RESTORE_MINI, 0, 0);
            }
        }
    } else if msg == WM_SIZE {
        USER_MINIMIZED.store(false, Ordering::Relaxed);
    } else if msg == WM_WINDOWPOSCHANGED && on_top {
        let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        if (ex & WS_EX_TOPMOST) != 0 {
            SAW_TOPMOST.store(true, Ordering::Relaxed);
        } else if SAW_TOPMOST.load(Ordering::Relaxed) {
            unsafe {
                let _ = PostMessageW(hwnd, WM_RESTORE_MINI, 0, 0);
            }
        }
    } else if msg == WM_RESTORE_MINI {
        if on_top {
            unsafe {
                if IsIconic(hwnd) != 0 {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                if (ex & WS_EX_TOPMOST) == 0 {
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }
        return 0;
    }
    if let Some((_, def_subclass)) = comctl_fns() {
        unsafe { def_subclass(hwnd, msg, w_param, l_param) }
    } else {
        unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) }
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(lp_lib_file_name: *const u16) -> Handle;
    fn GetProcAddress(h_module: Handle, lp_proc_name: *const u8) -> *mut c_void;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetWindowLongPtrW(h_wnd: Hwnd, n_index: i32) -> isize;
    fn IsIconic(h_wnd: Hwnd) -> Bool;
    fn ShowWindow(h_wnd: Hwnd, n_cmd_show: i32) -> Bool;
    fn SetWindowPos(
        h_wnd: Hwnd,
        h_wnd_insert_after: Hwnd,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        u_flags: Uint,
    ) -> Bool;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateRoundRectRgn(
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        width: i32,
        height: i32,
    ) -> Handle;
    fn DeleteObject(object: isize) -> Bool;
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: Uint,
    w_param: usize,
    l_param: isize,
    time: Dword,
    pt: Point,
}

type WndProc = Option<unsafe extern "system" fn(Hwnd, Uint, usize, isize) -> Lresult>;

#[repr(C)]
struct WndClassW {
    style: Uint,
    lpfn_wnd_proc: WndProc,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Handle,
    h_icon: Hicon,
    h_cursor: Handle,
    h_br_background: Handle,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
}

#[repr(C)]
struct NotifyIconDataW {
    cb_size: Dword,
    h_wnd: Hwnd,
    u_id: Uint,
    u_flags: Uint,
    u_callback_message: Uint,
    h_icon: Hicon,
    sz_tip: [u16; 128],
    dw_state: Dword,
    dw_state_mask: Dword,
    sz_info: [u16; 256],
    u_timeout_or_version: Uint,
    sz_info_title: [u16; 64],
    dw_info_flags: Dword,
    guid_item: Guid,
    h_balloon_icon: Hicon,
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegCreateKeyExW(
        h_key: Hkey,
        lp_sub_key: *const u16,
        reserved: Dword,
        lp_class: *mut u16,
        dw_options: Dword,
        sam_desired: Dword,
        lp_security_attributes: *const c_void,
        phk_result: *mut Hkey,
        lpdw_disposition: *mut Dword,
    ) -> i32;
    fn RegOpenKeyExW(
        h_key: Hkey,
        lp_sub_key: *const u16,
        ul_options: Dword,
        sam_desired: Dword,
        phk_result: *mut Hkey,
    ) -> i32;
    fn RegSetValueExW(
        h_key: Hkey,
        lp_value_name: *const u16,
        reserved: Dword,
        dw_type: Dword,
        lp_data: *const u8,
        cb_data: Dword,
    ) -> i32;
    fn RegQueryValueExW(
        h_key: Hkey,
        lp_value_name: *const u16,
        lp_reserved: *mut Dword,
        lp_type: *mut Dword,
        lp_data: *mut u8,
        lpcb_data: *mut Dword,
    ) -> i32;
    fn RegDeleteValueW(h_key: Hkey, lp_value_name: *const u16) -> i32;
    fn RegEnumValueW(
        h_key: Hkey,
        dw_index: Dword,
        lp_value_name: *mut u16,
        lpcch_value_name: *mut Dword,
        lp_reserved: *mut Dword,
        lp_type: *mut Dword,
        lp_data: *mut u8,
        lpcb_data: *mut Dword,
    ) -> i32;
    fn RegCloseKey(h_key: Hkey) -> i32;
}

#[cfg(test)]
#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegDeleteKeyW(h_key: Hkey, lp_sub_key: *const u16) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> Handle;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MonitorFromRect(rect: *const WinRect, flags: Dword) -> Handle;
    fn GetMonitorInfoW(monitor: Handle, info: *mut MonitorInfo) -> Bool;
    fn SetWindowRgn(hwnd: Hwnd, region: Handle, redraw: Bool) -> i32;
    fn GetWindowRgnBox(hwnd: Hwnd, rect: *mut WinRect) -> i32;
    fn RegisterClassW(lp_wnd_class: *const WndClassW) -> u16;
    fn UnregisterClassW(lp_class_name: *const u16, h_instance: Handle) -> Bool;
    fn CreateWindowExW(
        dw_ex_style: Dword,
        lp_class_name: *const u16,
        lp_window_name: *const u16,
        dw_style: Dword,
        x: i32,
        y: i32,
        n_width: i32,
        n_height: i32,
        h_wnd_parent: Hwnd,
        h_menu: Hmenu,
        h_instance: Handle,
        lp_param: *mut c_void,
    ) -> Hwnd;
    fn DestroyWindow(h_wnd: Hwnd) -> Bool;
    fn DefWindowProcW(h_wnd: Hwnd, msg: Uint, w_param: usize, l_param: isize) -> Lresult;
    fn PostMessageW(h_wnd: Hwnd, msg: Uint, w_param: usize, l_param: isize) -> Bool;
    fn GetMessageW(lp_msg: *mut Msg, h_wnd: Hwnd, w_min: Uint, w_max: Uint) -> Bool;
    fn TranslateMessage(lp_msg: *const Msg) -> Bool;
    fn DispatchMessageW(lp_msg: *const Msg) -> Lresult;
    fn CreatePopupMenu() -> Hmenu;
    fn AppendMenuW(
        h_menu: Hmenu,
        u_flags: Uint,
        u_id_new_item: usize,
        lp_new_item: *const u16,
    ) -> Bool;
    fn TrackPopupMenuEx(
        h_menu: Hmenu,
        u_flags: Uint,
        x: i32,
        y: i32,
        hwnd: Hwnd,
        lptpm: *const c_void,
    ) -> i32;
    fn DestroyMenu(h_menu: Hmenu) -> Bool;
    fn SetForegroundWindow(h_wnd: Hwnd) -> Bool;
    fn GetCursorPos(lp_point: *mut Point) -> Bool;
    fn LoadIconW(h_instance: Handle, lp_icon_name: *const u16) -> Hicon;
    fn CreateIconFromResourceEx(
        presbits: *const u8,
        dw_res_size: Dword,
        f_icon: Bool,
        dw_ver: Dword,
        cx_desired: i32,
        cy_desired: i32,
        flags: Uint,
    ) -> Hicon;
    fn DestroyIcon(h_icon: Hicon) -> Bool;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn Shell_NotifyIconW(dw_message: Dword, lp_data: *mut NotifyIconDataW) -> Bool;
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct RegKeyGuard(Hkey);
impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

fn load_embedded_tray_icon() -> Option<Hicon> {
    const ICO: &[u8] = include_bytes!("../../../assets/meldhop.ico");
    if ICO.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([ICO[4], ICO[5]]) as usize;
    let mut best: Option<&[u8]> = None;
    let mut best_score = i32::MAX;
    for i in 0..count {
        let dir_off = 6 + i * 16;
        if dir_off + 16 > ICO.len() {
            break;
        }
        let width = match ICO[dir_off] {
            0 => 256i32,
            w => i32::from(w),
        };
        let bytes_len = u32::from_le_bytes([
            ICO[dir_off + 8],
            ICO[dir_off + 9],
            ICO[dir_off + 10],
            ICO[dir_off + 11],
        ]) as usize;
        let img_off = u32::from_le_bytes([
            ICO[dir_off + 12],
            ICO[dir_off + 13],
            ICO[dir_off + 14],
            ICO[dir_off + 15],
        ]) as usize;
        if img_off
            .checked_add(bytes_len)
            .is_some_and(|end| end <= ICO.len())
        {
            let score = (width - 32).abs();
            if score < best_score {
                best_score = score;
                best = Some(&ICO[img_off..img_off + bytes_len]);
            }
        }
    }
    let slice = best?;
    let icon = unsafe {
        CreateIconFromResourceEx(
            slice.as_ptr(),
            slice.len() as Dword,
            1,
            0x0003_0000,
            32,
            32,
            0,
        )
    };
    if icon.is_null() { None } else { Some(icon) }
}

pub fn is_startup_enabled() -> bool {
    is_startup_enabled_at(STARTUP_RUN_SUBKEY, STARTUP_VALUE_NAME)
}

pub fn set_startup_enabled(enabled: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    set_startup_enabled_at(STARTUP_RUN_SUBKEY, STARTUP_VALUE_NAME, &exe, enabled)?;
    Ok(())
}

/// Reads the Windows 11 Personalize setting (`AppsUseLightTheme`) to support Follow System theme.
pub fn system_prefers_dark() -> bool {
    const REG_DWORD: Dword = 4;
    let sub_w = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let val_w = to_wide("AppsUseLightTheme");
    let mut key: Hkey = ptr::null_mut();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            sub_w.as_ptr(),
            0,
            KEY_READ | KEY_QUERY_VALUE,
            &raw mut key,
        )
    };
    if status != ERROR_SUCCESS || key.is_null() {
        return false;
    }
    let _guard = RegKeyGuard(key);
    let mut ty: Dword = 0;
    let mut data = [0u8; 4];
    let mut len: Dword = 4;
    let q = unsafe {
        RegQueryValueExW(
            key,
            val_w.as_ptr(),
            ptr::null_mut(),
            &raw mut ty,
            data.as_mut_ptr(),
            &raw mut len,
        )
    };
    q == ERROR_SUCCESS && ty == REG_DWORD && len == 4 && u32::from_le_bytes(data) == 0
}

pub fn is_startup_enabled_at(subkey: &str, value_name: &str) -> bool {
    let sub_w = to_wide(subkey);
    let val_w = to_wide(value_name);
    let mut key: Hkey = ptr::null_mut();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            sub_w.as_ptr(),
            0,
            KEY_READ | KEY_QUERY_VALUE,
            &raw mut key,
        )
    };
    if status != ERROR_SUCCESS || key.is_null() {
        return false;
    }
    let _guard = RegKeyGuard(key);
    let mut ty: Dword = 0;
    let mut len: Dword = 0;
    let q = unsafe {
        RegQueryValueExW(
            key,
            val_w.as_ptr(),
            ptr::null_mut(),
            &raw mut ty,
            ptr::null_mut(),
            &raw mut len,
        )
    };
    q == ERROR_SUCCESS && ty == REG_SZ && len > 2
}

pub fn set_startup_enabled_at(
    subkey: &str,
    value_name: &str,
    exe_path: &Path,
    enabled: bool,
) -> Result<()> {
    let sub_w = to_wide(subkey);
    let val_w = to_wide(value_name);
    let mut key: Hkey = ptr::null_mut();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub_w.as_ptr(),
            0,
            ptr::null_mut(),
            0,
            KEY_WRITE | KEY_SET_VALUE,
            ptr::null(),
            &raw mut key,
            ptr::null_mut(),
        )
    };
    ensure!(
        status == ERROR_SUCCESS && !key.is_null(),
        "Registry key open failed ({status})"
    );
    let _guard = RegKeyGuard(key);
    if enabled {
        let cmd = format!("\"{}\"", exe_path.display());
        let cmd_w = to_wide(&cmd);
        let bytes_len = (cmd_w.len() * std::mem::size_of::<u16>()) as Dword;
        let set = unsafe {
            RegSetValueExW(
                key,
                val_w.as_ptr(),
                0,
                REG_SZ,
                cmd_w.as_ptr().cast(),
                bytes_len,
            )
        };
        ensure!(set == ERROR_SUCCESS, "Registry write failed ({set})");
    } else {
        let del = unsafe { RegDeleteValueW(key, val_w.as_ptr()) };
        if del != ERROR_SUCCESS && del != 2 {
            bail!("Registry delete failed ({del})");
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    ShowWindow,
    TogglePauseSync,
    Quit,
}

pub struct TrayController {
    rx: Receiver<TrayAction>,
    hwnd_tx: Sender<TrayAction>,
    hwnd: Hwnd,
    thread: Option<JoinHandle<()>>,
}

unsafe impl Send for TrayController {}

struct TrayState {
    tx: Sender<TrayAction>,
    ctx: egui::Context,
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: Hwnd,
    msg: Uint,
    w_param: usize,
    l_param: isize,
) -> Lresult {
    const GWLP_USERDATA: i32 = -21;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowLongPtrW(h_wnd: Hwnd, n_index: i32) -> isize;
        fn SetWindowLongPtrW(h_wnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
        fn PostQuitMessage(n_exit_code: i32);
    }

    if msg == WM_TRAY_QUIT {
        unsafe {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrayState;
            if !ptr.is_null() {
                drop(Box::from_raw(ptr));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            let _ = DestroyWindow(hwnd);
            PostQuitMessage(0);
        }
        return 0;
    }

    if msg == WM_TRAY_CALLBACK {
        let event = (l_param & 0xFFFF) as Uint;
        let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const TrayState };
        if !state_ptr.is_null() {
            let state = unsafe { &*state_ptr };
            if event == WM_LBUTTONDBLCLK {
                let _ = state.tx.send(TrayAction::ShowWindow);
                state.ctx.request_repaint();
            } else if event == WM_RBUTTONUP {
                unsafe {
                    let menu = CreatePopupMenu();
                    if !menu.is_null() {
                        let show_w = to_wide("Show MeldHop");
                        let pause_w = to_wide("Pause / Resume syncing");
                        let quit_w = to_wide("Quit MeldHop");
                        let _ = AppendMenuW(menu, MF_STRING, CMD_SHOW, show_w.as_ptr());
                        let _ = AppendMenuW(menu, MF_STRING, CMD_PAUSE_SYNC, pause_w.as_ptr());
                        let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT, quit_w.as_ptr());
                        let mut pt = Point { x: 0, y: 0 };
                        let _ = GetCursorPos(&raw mut pt);
                        let _ = SetForegroundWindow(hwnd);
                        let cmd = TrackPopupMenuEx(
                            menu,
                            TPM_RETURNCMD | TPM_NONOTIFY,
                            pt.x,
                            pt.y,
                            hwnd,
                            ptr::null(),
                        ) as usize;
                        let _ = DestroyMenu(menu);
                        match cmd {
                            CMD_SHOW => {
                                let _ = state.tx.send(TrayAction::ShowWindow);
                                state.ctx.request_repaint();
                            }
                            CMD_PAUSE_SYNC => {
                                let _ = state.tx.send(TrayAction::TogglePauseSync);
                                state.ctx.request_repaint();
                            }
                            CMD_QUIT => {
                                let _ = state.tx.send(TrayAction::Quit);
                                state.ctx.request_repaint();
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        return 0;
    }

    if msg == WM_COMMAND {
        return 0;
    }

    if msg == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
        return 0;
    }

    unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) }
}

impl TrayController {
    pub fn spawn(ctx: egui::Context) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Option<isize>>(1);
        let tx_clone = tx.clone();

        let thread = thread::spawn(move || unsafe {
            let h_instance = GetModuleHandleW(ptr::null());
            let class_name = to_wide("MeldHopTrayWindowClass");
            let wc = WndClassW {
                style: 0,
                lpfn_wnd_proc: Some(tray_wnd_proc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance,
                h_icon: ptr::null_mut(),
                h_cursor: ptr::null_mut(),
                h_br_background: ptr::null_mut(),
                lpsz_menu_name: ptr::null(),
                lpsz_class_name: class_name.as_ptr(),
            };
            let _ = RegisterClassW(&raw const wc);
            let title_w = to_wide("MeldHopTray");
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title_w.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                h_instance,
                ptr::null_mut(),
            );
            if hwnd.is_null() {
                let _ = ready_tx.send(None);
                return;
            }

            #[link(name = "user32")]
            unsafe extern "system" {
                fn SetWindowLongPtrW(h_wnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
            }
            let boxed = Box::new(TrayState { tx: tx_clone, ctx });
            SetWindowLongPtrW(hwnd, -21, Box::into_raw(boxed) as isize);

            let custom_icon = load_embedded_tray_icon();
            let mut nid = NotifyIconDataW {
                cb_size: std::mem::size_of::<NotifyIconDataW>() as Dword,
                h_wnd: hwnd,
                u_id: 1,
                u_flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                u_callback_message: WM_TRAY_CALLBACK,
                h_icon: custom_icon.unwrap_or_else(|| LoadIconW(ptr::null_mut(), IDI_APPLICATION)),
                sz_tip: [0; 128],
                dw_state: 0,
                dw_state_mask: 0,
                sz_info: [0; 256],
                u_timeout_or_version: 0,
                sz_info_title: [0; 64],
                dw_info_flags: 0,
                guid_item: Guid::default(),
                h_balloon_icon: ptr::null_mut(),
            };
            let tip = to_wide("MeldHop — Your devices. One workspace.");
            let copy_len = tip.len().min(nid.sz_tip.len());
            nid.sz_tip[..copy_len].copy_from_slice(&tip[..copy_len]);
            let _ = Shell_NotifyIconW(NIM_ADD, &raw mut nid);

            let _ = ready_tx.send(Some(hwnd as isize));

            let mut msg = Msg {
                hwnd: ptr::null_mut(),
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                pt: Point { x: 0, y: 0 },
            };
            while GetMessageW(&raw mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&raw const msg);
                DispatchMessageW(&raw const msg);
            }
            let _ = Shell_NotifyIconW(NIM_DELETE, &raw mut nid);
            if let Some(icon) = custom_icon {
                let _ = DestroyIcon(icon);
            }
            let _ = UnregisterClassW(class_name.as_ptr(), h_instance);
        });

        let hwnd_raw = ready_rx.recv().ok().flatten()?;
        Some(Self {
            rx,
            hwnd_tx: tx,
            hwnd: hwnd_raw as Hwnd,
            thread: Some(thread),
        })
    }

    pub fn poll(&self) -> Option<TrayAction> {
        let _ = &self.hwnd_tx;
        self.rx.try_recv().ok()
    }
}

impl Drop for TrayController {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                let _ = PostMessageW(self.hwnd, WM_TRAY_QUIT, 0, 0);
            }
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FirewallStatus {
    Blocked { profiles: String },
    PrivateOnly,
    Ok,
}

fn normalize_win_path(raw: &str) -> String {
    raw.trim()
        .trim_start_matches(r"\\?\")
        .replace('/', r"\")
        .to_lowercase()
}

pub fn evaluate_firewall_rules<'a>(
    exe_path: &Path,
    rules: impl IntoIterator<Item = &'a str>,
) -> FirewallStatus {
    let target = normalize_win_path(&exe_path.to_string_lossy());
    if target.is_empty() {
        return FirewallStatus::Ok;
    }
    let mut block_private = false;
    let mut block_public = false;
    let mut block_domain = false;
    let mut block_all = false;
    let mut saw_allow = false;
    let mut allow_private = false;
    let mut allow_public = false;
    let mut allow_all = false;

    for rule in rules {
        let mut active = false;
        let mut inbound = false;
        let mut action = "";
        let mut app = "";
        let mut protocol = "";
        let mut has_profile = false;
        let mut prof_private = false;
        let mut prof_public = false;
        let mut prof_domain = false;

        for field in rule.split('|') {
            let Some((k, v)) = field.split_once('=') else {
                continue;
            };
            if k.eq_ignore_ascii_case("Active") {
                active = v.eq_ignore_ascii_case("TRUE");
            } else if k.eq_ignore_ascii_case("Dir") {
                inbound = v.eq_ignore_ascii_case("In");
            } else if k.eq_ignore_ascii_case("Action") {
                action = v;
            } else if k.eq_ignore_ascii_case("App") {
                app = v;
            } else if k.eq_ignore_ascii_case("Protocol") {
                protocol = v;
            } else if k.eq_ignore_ascii_case("Profile") {
                has_profile = true;
                if v.eq_ignore_ascii_case("Private") {
                    prof_private = true;
                } else if v.eq_ignore_ascii_case("Public") {
                    prof_public = true;
                } else if v.eq_ignore_ascii_case("Domain") {
                    prof_domain = true;
                }
            }
        }

        if !active || !inbound || app.is_empty() {
            continue;
        }
        // Only UDP (17), Any (256), or unspecified rules affect QUIC pairing.
        if !protocol.is_empty() && protocol != "17" && protocol != "256" {
            continue;
        }
        if normalize_win_path(app) != target {
            continue;
        }

        if action.eq_ignore_ascii_case("Block") {
            if !has_profile {
                block_all = true;
            } else {
                block_private |= prof_private;
                block_public |= prof_public;
                block_domain |= prof_domain;
            }
        } else if action.eq_ignore_ascii_case("Allow") {
            saw_allow = true;
            if !has_profile {
                allow_all = true;
            } else {
                allow_private |= prof_private;
                allow_public |= prof_public;
            }
        }
    }

    if block_all || block_private || block_public || block_domain {
        let profiles = if block_all {
            "all networks".to_string()
        } else {
            let mut names = Vec::new();
            if block_private {
                names.push("Private");
            }
            if block_public {
                names.push("Public");
            }
            if block_domain {
                names.push("Domain");
            }
            names.join(", ")
        };
        return FirewallStatus::Blocked { profiles };
    }
    if saw_allow && !allow_all && allow_private && !allow_public {
        return FirewallStatus::PrivateOnly;
    }
    FirewallStatus::Ok
}

/// Read-only inspection of Windows Defender Firewall inbound rules for the current executable.
/// Needs no administrator privileges and spawns no external processes.
pub fn current_firewall_status() -> FirewallStatus {
    let Ok(exe_path) = std::env::current_exe() else {
        return FirewallStatus::Ok;
    };
    firewall_status_for_exe(&exe_path)
}

pub fn firewall_status_for_exe(exe_path: &Path) -> FirewallStatus {
    let sub_w = to_wide(FIREWALL_RULES_SUBKEY);
    let mut hkey: Hkey = ptr::null_mut();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            sub_w.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &raw mut hkey,
        )
    };
    if status != ERROR_SUCCESS || hkey.is_null() {
        return FirewallStatus::Ok;
    }
    let _guard = RegKeyGuard(hkey);
    let mut rules = Vec::new();
    let mut name_buf = vec![0u16; 512];
    let mut data_buf = vec![0u8; 8192];
    for idx in 0u32..50_000 {
        let mut name_len = name_buf.len() as Dword;
        let mut data_len = data_buf.len() as Dword;
        let mut val_type: Dword = 0;
        let res = unsafe {
            RegEnumValueW(
                hkey,
                idx,
                name_buf.as_mut_ptr(),
                &raw mut name_len,
                ptr::null_mut(),
                &raw mut val_type,
                data_buf.as_mut_ptr(),
                &raw mut data_len,
            )
        };
        if res == ERROR_NO_MORE_ITEMS {
            break;
        }
        if res == ERROR_MORE_DATA || res != ERROR_SUCCESS {
            continue;
        }
        if val_type != REG_SZ || data_len < 2 {
            continue;
        }
        let units = (data_len as usize) / 2;
        let wide: Vec<u16> = data_buf[..units * 2]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .take_while(|&u| u != 0)
            .collect();
        let val = String::from_utf16_lossy(&wide);
        if val.to_ascii_lowercase().contains("meldhop") {
            rules.push(val);
        }
    }
    evaluate_firewall_rules(exe_path, rules.iter().map(String::as_str))
}

pub fn open_firewall_settings() {
    let _ = std::process::Command::new("control.exe")
        .arg("firewall.cpl")
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firewall_rule_evaluation_detects_block_and_private_only() {
        let exe = Path::new(r"\\?\C:\Users\Test\target\release\meldhop-desktop.exe");
        let blocked = [
            r"v2.10|Action=Allow|Active=TRUE|Dir=In|Protocol=17|Profile=Private|Profile=Public|App=C:\users\test\target\release\meldhop-desktop.exe|",
            r"v2.10|Action=Block|Active=TRUE|Dir=In|Protocol=17|Profile=Private|Profile=Public|App=C:\users\test\target\release\meldhop-desktop.exe|",
        ];
        assert_eq!(
            evaluate_firewall_rules(exe, blocked),
            FirewallStatus::Blocked {
                profiles: "Private, Public".into()
            }
        );

        let private_only = [
            r"v2.10|Action=Allow|Active=TRUE|Dir=In|Protocol=17|Profile=Private|App=C:\Users\Test\target\release\meldhop-desktop.exe|",
        ];
        assert_eq!(
            evaluate_firewall_rules(exe, private_only),
            FirewallStatus::PrivateOnly
        );

        let tcp_only_and_other = [
            r"v2.10|Action=Block|Active=TRUE|Dir=In|Protocol=6|Profile=Private|Profile=Public|App=C:\Users\Test\target\release\meldhop-desktop.exe|",
            r"v2.10|Action=Block|Active=TRUE|Dir=In|Protocol=17|Profile=Public|App=C:\Users\Test\other\meldhop-desktop.exe|",
            r"v2.10|Action=Allow|Active=TRUE|Dir=In|Protocol=17|Profile=Private|Profile=Public|App=C:\Users\Test\target\release\meldhop-desktop.exe|",
        ];
        assert_eq!(
            evaluate_firewall_rules(exe, tcp_only_and_other),
            FirewallStatus::Ok
        );
    }

    #[test]
    fn startup_registry_roundtrip_in_isolated_key() -> Result<()> {
        let subkey = format!(r"Software\MeldHopTest_{}", std::process::id());
        let val_name = "MeldHopUnit";
        let exe = Path::new(r"C:\Program Files\MeldHop\meldhop-desktop.exe");

        assert!(!is_startup_enabled_at(&subkey, val_name));
        set_startup_enabled_at(&subkey, val_name, exe, true)?;
        assert!(is_startup_enabled_at(&subkey, val_name));
        set_startup_enabled_at(&subkey, val_name, exe, false)?;
        assert!(!is_startup_enabled_at(&subkey, val_name));

        let sub_w = to_wide(&subkey);
        unsafe {
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, sub_w.as_ptr());
        }
        Ok(())
    }
}
