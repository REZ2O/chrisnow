//! Windows probes (user32 / dwmapi / shcore).
//!
//! The filtering rules are copied 1:1 from the reference implementation
//! (`doc/Frostline/src/native/windows-win.js`), so the set of windows that
//! collects snow matches the original.

use std::ffi::c_void;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetClassNameW, GetCursorPos, GetTopWindow, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
};

use super::{MonitorInfo, PhysRect, Snapshot, TaskbarInfo, WinEntry};

const GW_HWNDNEXT: u32 = 2;
const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;

const WS_CHILD: i32 = 0x4000_0000;
const WS_EX_TOPMOST: i32 = 0x0000_0008;
const WS_EX_TRANSPARENT: i32 = 0x0000_0020;
const WS_EX_TOOLWINDOW: i32 = 0x0000_0080;
const WS_EX_APPWINDOW: i32 = 0x0004_0000;
const WS_EX_NOACTIVATE: i32 = 0x0800_0000;

const DWMWA_NCRENDERING_POLICY: u32 = 2;
const DWMWA_TRANSITIONS_FORCEDISABLED: u32 = 3;
const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
const DWMWA_EXCLUDED_FROM_PEEK: u32 = 12;
const DWMWA_CLOAKED: u32 = 14;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_BORDER_COLOR: u32 = 34;

const DWMNCRP_DISABLED: i32 = 1;
const DWMWCP_DONOTROUND: i32 = 1;
const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

const IGNORED_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "Xaml_WindowedPopupClass",
    "ForegroundStaging",
    "MultitaskingViewFrame",
    "TaskListThumbnailWnd",
];

const TASKBAR_CLASSES: &[&str] = &["Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

pub fn init_process_dpi() {
    unsafe {
        // -4 = DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2.
        // Fails if Tauri already set it; that is fine.
        SetProcessDpiAwarenessContext(-4isize as *mut c_void);
    }
}

pub fn hwnd_of(window: &winit::window::Window) -> isize {
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

fn dwm_u32(hwnd: HWND, attr: u32) -> Option<u32> {
    let mut value: u32 = 0;
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            attr,
            &mut value as *mut u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32,
        )
    };
    (hr == 0).then_some(value)
}

fn dwm_rect(hwnd: HWND, attr: u32) -> Option<RECT> {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            attr,
            &mut rect as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
    };
    (hr == 0).then_some(rect)
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..n as usize])
    }
}

fn rect_of(rect: RECT) -> PhysRect {
    PhysRect {
        x: rect.left,
        y: rect.top,
        w: rect.right - rect.left,
        h: rect.bottom - rect.top,
    }
}

fn excluded_pid() -> u32 {
    std::process::id()
}

fn list_windows() -> Vec<WinEntry> {
    let mut out = Vec::with_capacity(64);
    let self_pid = excluded_pid();
    let mut hwnd: HWND = unsafe { GetTopWindow(std::ptr::null_mut()) };
    let mut guard = 0;
    let mut z = 0u32;
    while !hwnd.is_null() && guard < 4000 {
        guard += 1;
        let h = hwnd;
        hwnd = unsafe { GetWindow(h, GW_HWNDNEXT) };
        let raw = h as isize;

        if unsafe { IsWindowVisible(h) } == 0 || unsafe { IsIconic(h) } != 0 {
            continue;
        }
        let style = unsafe { GetWindowLongW(h, GWL_STYLE) };
        if style & WS_CHILD != 0 {
            continue;
        }
        let ex = unsafe { GetWindowLongW(h, GWL_EXSTYLE) };
        if ex & WS_EX_TOOLWINDOW != 0 && ex & WS_EX_APPWINDOW == 0 {
            continue;
        }
        if ex & WS_EX_TRANSPARENT != 0 {
            continue;
        }
        if ex & WS_EX_NOACTIVATE != 0 && ex & WS_EX_APPWINDOW == 0 {
            continue;
        }
        if dwm_u32(h, DWMWA_CLOAKED).is_some_and(|v| v != 0) {
            continue;
        }
        if unsafe { GetWindowTextLengthW(h) } <= 0 {
            continue;
        }
        let mut pid: u32 = 0;
        unsafe { GetWindowThreadProcessId(h, &mut pid) };
        if pid == self_pid {
            continue;
        }
        let cls = class_name(h);
        if IGNORED_CLASSES.iter().any(|c| *c == cls) {
            continue;
        }
        let rect = match dwm_rect(h, DWMWA_EXTENDED_FRAME_BOUNDS) {
            Some(r) => r,
            None => {
                let mut r = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                if unsafe { GetWindowRect(h, &mut r) } == 0 {
                    continue;
                }
                r
            }
        };
        let phys = rect_of(rect);
        if phys.w < 120 || phys.h < 60 {
            continue;
        }
        out.push(WinEntry {
            hwnd: raw,
            rect: phys,
            z,
        });
        z += 1;
    }
    out
}

fn list_taskbars() -> Vec<TaskbarInfo> {
    let mut out = Vec::new();
    for cls in TASKBAR_CLASSES {
        let wide: Vec<u16> = cls.encode_utf16().chain(std::iter::once(0)).collect();
        let mut after: HWND = std::ptr::null_mut();
        for _ in 0..16 {
            let h = unsafe {
                FindWindowExW(
                    std::ptr::null_mut(),
                    after,
                    wide.as_ptr(),
                    std::ptr::null(),
                )
            };
            if h.is_null() {
                break;
            }
            after = h;
            if unsafe { IsWindowVisible(h) } == 0 {
                continue;
            }
            if dwm_u32(h, DWMWA_CLOAKED).is_some_and(|v| v != 0) {
                continue;
            }
            let mut r = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if unsafe { GetWindowRect(h, &mut r) } == 0 {
                continue;
            }
            let rect = rect_of(r);
            if rect.w <= 0 || rect.h <= 0 {
                continue;
            }
            let ex = unsafe { GetWindowLongW(h, GWL_EXSTYLE) };
            out.push(TaskbarInfo {
                rect,
                topmost: ex & WS_EX_TOPMOST != 0,
            });
        }
    }
    out
}

unsafe extern "system" fn monitor_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let out = unsafe { &mut *(data as *mut Vec<MonitorInfo>) };
    let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(hmon, &mut info as *mut MONITORINFOEXW as *mut _) } == 0 {
        return 1;
    }
    let mut dpi_x: u32 = 96;
    let mut dpi_y: u32 = 96;
    let hr = unsafe { GetDpiForMonitor(hmon, 0, &mut dpi_x, &mut dpi_y) };
    let scale = if hr == 0 && dpi_x > 0 {
        dpi_x as f32 / 96.0
    } else {
        1.0
    };
    let name_len = info
        .szDevice
        .iter()
        .position(|c| *c == 0)
        .unwrap_or(info.szDevice.len());
    let name = String::from_utf16_lossy(&info.szDevice[..name_len]);
    let mut id = 1469598103934665603u64;
    for b in name.as_bytes() {
        id ^= *b as u64;
        id = id.wrapping_mul(1099511628211);
    }
    out.push(MonitorInfo {
        id,
        name,
        rect: rect_of(info.monitorInfo.rcMonitor),
        work: rect_of(info.monitorInfo.rcWork),
        scale,
        primary: info.monitorInfo.dwFlags & 1 != 0,
    });
    1
}

fn list_monitors() -> Vec<MonitorInfo> {
    let mut out: Vec<MonitorInfo> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(monitor_proc),
            &mut out as *mut Vec<MonitorInfo> as LPARAM,
        );
    }
    if out.is_empty() {
        // Extremely defensive fallback: one screen, from the primary metric.
        out.push(MonitorInfo {
            id: 1,
            name: "primary".into(),
            rect: PhysRect {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080,
            },
            work: PhysRect {
                x: 0,
                y: 0,
                w: 1920,
                h: 1040,
            },
            scale: 1.0,
            primary: true,
        });
    }
    out.sort_by_key(|m| (!m.primary, m.rect.x, m.rect.y));
    out
}

fn cursor_pos() -> (i32, i32) {
    let mut pt = POINT { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut pt) } != 0 {
        (pt.x, pt.y)
    } else {
        (0, 0)
    }
}

fn idle_seconds() -> f32 {
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return 0.0;
    }
    let now = unsafe { GetTickCount() };
    let delta = now.wrapping_sub(info.dwTime) as f32 / 1000.0;
    delta.max(0.0)
}

pub fn snapshot() -> Snapshot {
    Snapshot {
        windows: list_windows(),
        monitors: list_monitors(),
        taskbars: list_taskbars(),
        cursor: cursor_pos(),
        idle_seconds: idle_seconds(),
        frame: 0,
    }
}

/// Post-creation window tweaks that winit does not expose: kill the DWM border,
/// rounding, NC rendering and transitions, and (if needed) strip `WS_EX_LAYERED`
/// which is incompatible with DirectComposition compositing.
pub fn tune_overlay_window(hwnd: isize, clear_layered: bool) {
    let h = hwnd as HWND;
    if h.is_null() {
        return;
    }
    unsafe {
        let nc: i32 = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_NCRENDERING_POLICY,
            &nc as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let corner: i32 = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let border: u32 = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_BORDER_COLOR,
            &border as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
        let disable: i32 = 1;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            &disable as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_EXCLUDED_FROM_PEEK,
            &disable as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );

        // -1 margins: let DWM composite using the framebuffer alpha.
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(h, &margins);

        let mut ex = GetWindowLongW(h, GWL_EXSTYLE);
        let mut changed = false;
        if clear_layered {
            const WS_EX_LAYERED: i32 = 0x0008_0000;
            if ex & WS_EX_LAYERED != 0 {
                ex &= !WS_EX_LAYERED;
                changed = true;
            }
        }
        for flag in [WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE] {
            if ex & flag == 0 {
                ex |= flag;
                changed = true;
            }
        }
        if changed {
            SetWindowLongW(h, GWL_EXSTYLE, ex);
        }
    }
}

/// DPI scale of an existing window (used to cross-check winit's scale factor).
pub fn window_scale(hwnd: isize) -> f32 {
    if hwnd == 0 {
        return 1.0;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd as HWND) };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

// `SetWindowLongW` is not re-exported by every windows-sys release with the same
// spelling, so bind it directly. It lives in user32 and takes (HWND, i32, i32).
#[link(name = "user32")]
unsafe extern "system" {
    #[link_name = "SetWindowLongW"]
    fn SetWindowLongW(hwnd: HWND, nindex: i32, dwnewlong: i32) -> i32;
}
