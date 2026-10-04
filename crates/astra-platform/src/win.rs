//! Win32 implementation.
//!
//! The window-style and cursor helpers are adapted from Coucou's
//! `src-tauri/src/platform/windows.rs` (MIT, © 2026 Louis Raillé).

use std::sync::OnceLock;

use astra_core::bubble::Monitor;
use astra_core::geometry::{Point, Rect};
use windows::core::{BOOL, PWSTR};
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONULL,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::{
    DefSubclassProc, SHQueryUserNotificationState, SetWindowSubclass, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IsZoomed, SetWindowLongPtrW, SetWindowPos, ShowWindowAsync, SystemParametersInfoW, GWL_EXSTYLE,
    GWL_STYLE, MONITORINFOF_PRIMARY, SM_SWAPBUTTON, SPI_GETCLIENTAREAANIMATION, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_SETTINGCHANGE, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

use crate::RawWindow;

fn hwnd(w: RawWindow) -> HWND {
    HWND(w as *mut _)
}

fn wide_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn rect(r: RECT) -> Rect {
    Rect::new(
        r.left as f64,
        r.top as f64,
        (r.right - r.left) as f64,
        (r.bottom - r.top) as f64,
    )
}

// ── Monitors ─────────────────────────────────────────────────────────────────

/// `\\.\DISPLAYn` → `monitorDevicePath`, which survives reboots and renumbering.
fn device_paths() -> Vec<(String, String)> {
    let mut out = Vec::new();
    unsafe {
        let (mut paths, mut modes) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) != ERROR_SUCCESS {
            return out;
        }
        let mut path_info = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut mode_info = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            path_info.as_mut_ptr(),
            &mut modes,
            mode_info.as_mut_ptr(),
            None,
        ) != ERROR_SUCCESS
        {
            return out;
        }
        path_info.truncate(paths as usize);
        for p in &path_info {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            source.header.adapterId = p.sourceInfo.adapterId;
            source.header.id = p.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0 {
                continue;
            }
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            target.header.size = std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            target.header.adapterId = p.targetInfo.adapterId;
            target.header.id = p.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut target.header) != 0 {
                continue;
            }
            out.push((
                wide_to_string(&source.viewGdiDeviceName),
                wide_to_string(&target.monitorDevicePath),
            ));
        }
    }
    out
}

unsafe extern "system" fn collect_monitor(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
    list.push(m);
    true.into()
}

/// Every active monitor, in physical pixels (the app is per-monitor-v2 DPI aware).
pub fn monitors() -> Vec<Monitor> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect_monitor), LPARAM(&mut handles as *mut _ as isize));
    }
    let paths = device_paths();
    handles
        .into_iter()
        .filter_map(|h| unsafe {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if !GetMonitorInfoW(h, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool() {
                return None;
            }
            let (mut dx, mut dy) = (96u32, 96u32);
            let scale = if GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() {
                dx as f64 / 96.0
            } else {
                1.0
            };
            let gdi_name = wide_to_string(&info.szDevice);
            let device_path = paths
                .iter()
                .find(|(g, _)| g.eq_ignore_ascii_case(&gdi_name))
                .map(|(_, p)| p.clone());
            Some(Monitor {
                device_path,
                gdi_name,
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                bounds: rect(info.monitorInfo.rcMonitor),
                work: rect(info.monitorInfo.rcWork),
                scale,
            })
        })
        .collect()
}

// ── Input ────────────────────────────────────────────────────────────────────

/// Cursor position in physical screen pixels.
pub fn cursor() -> Option<Point> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p).ok()? };
    Some(Point::new(p.x as f64, p.y as f64))
}

/// True while the *primary* button is held. GetAsyncKeyState reads physical
/// buttons, so left-handed setups (swapped buttons) need the right one.
pub fn primary_button_down() -> bool {
    primary_button().0
}

/// The primary button: (held now, pressed at some point since the last call).
///
/// The second half catches clicks shorter than the polling period: Windows sets
/// the low bit of GetAsyncKeyState when the key went down since the previous
/// query made by this process. GetAsyncKeyState reads physical buttons, so
/// left-handed setups (swapped buttons) need the right one.
pub fn primary_button() -> (bool, bool) {
    unsafe {
        let vk = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        let state = GetAsyncKeyState(vk.0 as i32) as u16;
        (state & 0x8000 != 0, state & 0x0001 != 0)
    }
}

// ── Windows ──────────────────────────────────────────────────────────────────

/// Clicks never take focus away from the user's app (WS_EX_NOACTIVATE) and the
/// window stays out of Alt-Tab and the taskbar (WS_EX_TOOLWINDOW). The window is
/// also made layered once and for all, so toggling click-through below never
/// changes how it is composited.
pub fn make_non_activating(w: RawWindow) {
    unsafe {
        let h = hwnd(w);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let want = ex | WS_EX_NOACTIVATE.0 as isize | WS_EX_TOOLWINDOW.0 as isize | WS_EX_LAYERED.0 as isize;
        SetWindowLongPtrW(h, GWL_EXSTYLE, want);
    }
}

/// Lets the mouse pass through the window (`true`) or not, touching only
/// WS_EX_TRANSPARENT.
///
/// Tauri's `set_ignore_cursor_events` is deliberately not used: tao rebuilds the
/// whole extended style from its own flags, which drops WS_EX_NOACTIVATE and
/// WS_EX_TOOLWINDOW and toggles WS_EX_LAYERED on every call.
pub fn set_click_through(w: RawWindow, through: bool) {
    unsafe {
        let h = hwnd(w);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let base = ex | WS_EX_NOACTIVATE.0 as isize | WS_EX_TOOLWINDOW.0 as isize | WS_EX_LAYERED.0 as isize;
        let want = if through {
            base | WS_EX_TRANSPARENT.0 as isize
        } else {
            base & !(WS_EX_TRANSPARENT.0 as isize)
        };
        if want != ex {
            SetWindowLongPtrW(h, GWL_EXSTYLE, want);
        }
    }
}

/// Moves a window without resizing, activating or re-ordering it. Asynchronous,
/// so the caller (the Bubble's motion thread) never waits on the UI thread.
pub fn move_window(w: RawWindow, x: i32, y: i32) {
    unsafe {
        let _ = SetWindowPos(
            hwnd(w),
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// Shows a window without activating it (never steals focus, e.g. from a game
/// that just left full screen). Asynchronous: safe from any thread.
pub fn show_window(w: RawWindow) {
    unsafe {
        let _ = ShowWindowAsync(hwnd(w), SW_SHOWNOACTIVATE);
    }
}

pub fn hide_window(w: RawWindow) {
    unsafe {
        let _ = ShowWindowAsync(hwnd(w), SW_HIDE);
    }
}

/// Blocks until the next desktop composition (vsync). False when DWM is not
/// composing (display off, session locked): the caller then sleeps instead.
pub fn wait_for_vblank() -> bool {
    unsafe { DwmFlush().is_ok() }
}

// ── Context ──────────────────────────────────────────────────────────────────

const IGNORED_FOREGROUND_CLASSES: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

/// True when something full-screen is in front on `monitor`: an exclusive-mode
/// game, presentation mode, or a borderless window covering the whole monitor.
/// The desktop, the taskbar and our own windows never count.
pub fn fullscreen_on(monitor: Rect, own_window: RawWindow) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        let mut own_pid = 0u32;
        GetWindowThreadProcessId(hwnd(own_window), Some(&mut own_pid));
        if pid == own_pid {
            return false;
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(fg, &mut class);
        let class = String::from_utf16_lossy(&class[..len.max(0) as usize]);
        if IGNORED_FOREGROUND_CLASSES.contains(&class.as_str()) {
            return false;
        }
        let on_this_monitor = {
            let m = MonitorFromWindow(fg, MONITOR_DEFAULTTONULL);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            !m.is_invalid() && GetMonitorInfoW(m, &mut info).as_bool() && rect(info.rcMonitor) == monitor
        };
        if !on_this_monitor {
            return false;
        }
        // Exclusive-mode games and presentation mode, as the shell sees them.
        // (QUNS_BUSY is not used: the shell also reports it for ordinary
        // maximised windows when the taskbar auto-hides.)
        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE {
                return true;
            }
        }
        let mut r = RECT::default();
        if GetWindowRect(fg, &mut r).is_err() {
            return false;
        }
        let r = rect(r);
        let covers = r.left() <= monitor.left()
            && r.top() <= monitor.top()
            && r.right() >= monitor.right()
            && r.bottom() >= monitor.bottom();
        // With an auto-hiding taskbar a maximised window covers the whole monitor
        // too. A maximised window that still has a title bar is not full screen;
        // borderless games and F11 browsers drop the caption.
        let style = GetWindowLongPtrW(fg, GWL_STYLE) as u32;
        let maximised_with_caption = IsZoomed(fg).as_bool() && style & WS_CAPTION.0 == WS_CAPTION.0;
        covers && !maximised_with_caption
    }
}

/// Windows display languages in preference order (BCP 47, e.g. "es-ES").
pub fn ui_languages() -> Vec<String> {
    unsafe {
        let (mut count, mut len) = (0u32, 0u32);
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut len).is_err() || len == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(PWSTR(buf.as_mut_ptr())), &mut len).is_err() {
            return Vec::new();
        }
        buf.split(|c| *c == 0)
            .filter(|s| !s.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}

/// Windows' "Animation effects" switch (Settings → Accessibility → Visual effects).
pub fn animations_enabled() -> bool {
    let mut on = BOOL(1);
    unsafe {
        let ok = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut on as *mut BOOL as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        ok.is_err() || on.as_bool()
    }
}

// ── Display changes ──────────────────────────────────────────────────────────

static DISPLAY_CALLBACK: OnceLock<fn()> = OnceLock::new();

unsafe extern "system" fn display_subclass(
    h: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    // WM_DISPLAYCHANGE: resolution / monitor added or removed. WM_SETTINGCHANGE
    // covers work-area changes (taskbar moved or auto-hidden). WM_DPICHANGED: the
    // scale of the monitor under the window changed.
    if msg == WM_DISPLAYCHANGE || msg == WM_SETTINGCHANGE || msg == WM_DPICHANGED {
        if let Some(cb) = DISPLAY_CALLBACK.get() {
            cb();
        }
    }
    unsafe { DefSubclassProc(h, msg, wparam, lparam) }
}

/// Calls `on_change` whenever the display layout may have changed.
///
/// Must run on the thread that owns `w`. A real top-level window is required:
/// broadcast messages such as WM_DISPLAYCHANGE never reach message-only windows.
pub fn watch_display_changes(w: RawWindow, on_change: fn()) {
    let _ = DISPLAY_CALLBACK.set(on_change);
    unsafe {
        if !SetWindowSubclass(hwnd(w), Some(display_subclass), 0xA57A, 0).as_bool() {
            tracing::warn!(target: "windows", "could not watch display changes");
        }
    }
}
