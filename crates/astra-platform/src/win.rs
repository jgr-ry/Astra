//! Win32 implementation.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;

use astra_core::bubble::Monitor;
use astra_core::geometry::{Point, Rect};
use windows::core::{BOOL, PWSTR};
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::Win32::Graphics::Dwm::{DwmFlush, DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL,
};
use windows::Win32::System::Ole::RevokeDragDrop;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK, RIDEV_REMOVE,
    RID_INPUT, RIM_TYPEMOUSE,
};
use windows::Win32::UI::Shell::{
    DefSubclassProc, SHQueryUserNotificationState, SetWindowSubclass, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetClassNameW, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetTopWindow, GetWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
    SendMessageTimeoutW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindowAsync, SystemParametersInfoW,
    GWL_EXSTYLE, GWL_STYLE, GW_HWNDNEXT, HTCLIENT, HTCLOSE, HTHELP, HTMAXBUTTON, HTMINBUTTON, HWND_TOPMOST, MONITORINFOF_PRIMARY,
    RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_DOWN, SMTO_ABORTIFHUNG, SM_SWAPBUTTON, SPI_GETCLIENTAREAANIMATION,
    SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_INPUT, WM_NCHITTEST, WM_SETTINGCHANGE, WS_CAPTION,
    WS_EX_LAYERED, WS_EX_LAYOUTRTL, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_MAXIMIZEBOX,
    WS_MINIMIZEBOX, WS_SYSMENU,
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

/// `\\.\DISPLAYn` → `monitorDevicePath` (which survives reboots and
/// renumbering) and the monitor's friendly name.
fn device_paths() -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    unsafe {
        // A screen plugged in between the two calls makes the buffers too
        // small (a dock connecting its screens one by one): ask again.
        let mut path_info = Vec::new();
        let mut done = false;
        for _ in 0..4 {
            let (mut paths, mut modes) = (0u32, 0u32);
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) != ERROR_SUCCESS {
                return out;
            }
            path_info = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
            let mut mode_info = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
            let r = QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut paths,
                path_info.as_mut_ptr(),
                &mut modes,
                mode_info.as_mut_ptr(),
                None,
            );
            if r == ERROR_INSUFFICIENT_BUFFER {
                continue;
            }
            if r != ERROR_SUCCESS {
                return out;
            }
            path_info.truncate(paths as usize);
            done = true;
            break;
        }
        if !done {
            return out;
        }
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
                wide_to_string(&target.monitorFriendlyDeviceName),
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
            let known = paths.iter().find(|(g, _, _)| g.eq_ignore_ascii_case(&gdi_name));
            let device_path = known.map(|(_, p, _)| p.clone());
            let name = known.map(|(_, _, n)| n.trim().to_string()).filter(|n| !n.is_empty());
            Some(Monitor {
                device_path,
                gdi_name,
                name,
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

/// The window that last answered `edge_hit` (for the log).
static LAST_HIT_WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// What is under the point (physical screen pixels) at the top edge: whether it
/// is a caption button — minimise, maximise/restore, close or help — of the
/// window the user sees there, and whether that window's frame reaches the top
/// edge of its monitor (`monitor_top`, physical), as a maximised window, one
/// snapped to the top half or a borderless one does: its tabs and title bar
/// then start right at the edge, where the drop lives.
pub fn edge_hit(own_window: RawWindow, p: Point, monitor_top: f64) -> crate::EdgeHit {
    let pt = POINT {
        x: p.x.round() as i32,
        y: p.y.round() as i32,
    };
    let own = hwnd(own_window);
    // SAFETY: read-only queries on window handles; the hit-test is a message
    // with a short timeout, so a hung app cannot stall the drop.
    unsafe {
        let mut h = GetTopWindow(None).unwrap_or_default();
        // The first visible, not click-through window under the point, in
        // z-order (topmost first) — the one the user sees and would click.
        for _ in 0..1024 {
            if h.is_invalid() {
                return crate::EdgeHit::default();
            }
            if h != own && IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() {
                let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
                let click_through = ex & WS_EX_TRANSPARENT.0 as isize != 0 && ex & WS_EX_LAYERED.0 as isize != 0;
                let mut cloaked = 0u32;
                let _ = DwmGetWindowAttribute(
                    h,
                    DWMWA_CLOAKED,
                    &mut cloaked as *mut u32 as *mut _,
                    std::mem::size_of::<u32>() as u32,
                );
                let mut r = RECT::default();
                if !click_through
                    && cloaked == 0
                    && GetWindowRect(h, &mut r).is_ok()
                    && (r.left..r.right).contains(&pt.x)
                    && (r.top..r.bottom).contains(&pt.y)
                {
                    let lp = (pt.x as i16 as u16 as u32 | ((pt.y as i16 as u16 as u32) << 16)) as isize;
                    let mut hit = 0usize;
                    let ok = SendMessageTimeoutW(h, WM_NCHITTEST, WPARAM(0), LPARAM(lp), SMTO_ABORTIFHUNG, 40, Some(&mut hit));
                    let hit = if ok.0 == 0 {
                        // Busy or hung (a page loading, a frozen app): it cannot
                        // say, so its buttons are assumed where Windows puts them.
                        HTCLIENT as i32
                    } else {
                        hit as isize as i32
                    };
                    // HTTRANSPARENT (-1) and HTNOWHERE (0): this window lets the
                    // click through to the one below, so keep looking.
                    if hit == -1 || hit == 0 {
                        h = GetWindow(h, GW_HWNDNEXT).unwrap_or_default();
                        continue;
                    }
                    let mut class = [0u16; 64];
                    let len = GetClassNameW(h, &mut class).max(0) as usize;
                    let class = String::from_utf16_lossy(&class[..len]);
                    if LAST_HIT_WINDOW.swap(h.0 as isize, Ordering::Relaxed) != h.0 as isize {
                        tracing::debug!(target: "windows", class = %class, hit, "window under the top edge");
                    }
                    // The desktop itself reaches every edge but has nothing to
                    // click up there.
                    let desktop = class == "Progman" || class == "WorkerW";
                    let flush_top = !desktop && frame_top(h).unwrap_or(r.top) as f64 <= monitor_top + 1.0;
                    let caption_button = matches!(hit as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE | HTHELP)
                        // Windows that draw their own title bar (Mica, tabs, WebView
                        // apps) often answer "client" for their buttons, which DWM
                        // handles: assume them where Windows puts them.
                        || in_caption_buttons(h, pt);
                    return crate::EdgeHit {
                        caption_button,
                        flush_top,
                    };
                }
            }
            h = GetWindow(h, GW_HWNDNEXT).unwrap_or_default();
        }
        crate::EdgeHit::default()
    }
}

/// The top of a window's visible frame (DWM leaves an invisible resize border
/// around the one `GetWindowRect` reports), physical pixels.
unsafe fn frame_top(h: HWND) -> Option<i32> {
    let mut r = RECT::default();
    DwmGetWindowAttribute(
        h,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        &mut r as *mut RECT as *mut _,
        std::mem::size_of::<RECT>() as u32,
    )
    .ok()
    .map(|()| r.top)
}

/// Whether `pt` falls where a window with minimise / maximise / close buttons
/// shows them: the top-right corner of its visible frame, 46 × 32 logical
/// pixels per button, as Windows 11 draws them.
unsafe fn in_caption_buttons(h: HWND, pt: POINT) -> bool {
    let style = GetWindowLongPtrW(h, GWL_STYLE);
    if style & WS_SYSMENU.0 as isize == 0 {
        return false;
    }
    let buttons = if style & (WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0) as isize != 0 {
        3
    } else {
        1
    };
    let mut r = RECT::default();
    let visible = DwmGetWindowAttribute(
        h,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        &mut r as *mut RECT as *mut _,
        std::mem::size_of::<RECT>() as u32,
    );
    if visible.is_err() && GetWindowRect(h, &mut r).is_err() {
        return false;
    }
    // The monitor's scale, not the window's own DPI: an app that is not
    // DPI-aware is drawn at 96 and stretched by Windows, so on screen its
    // buttons are as big as everyone else's.
    let (mut dx, mut dy) = (96u32, 96u32);
    let monitor = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
    let dpi = if !monitor.is_invalid() && GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() {
        dx
    } else {
        GetDpiForWindow(h)
    };
    let scale = dpi.max(96) as f64 / 96.0;
    let width = (46.0 * buttons as f64 * scale).round() as i32;
    let height = (32.0 * scale).round() as i32;
    // A right-to-left window (Arabic, Hebrew) has them in the top-left corner.
    let rtl = GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_LAYOUTRTL.0 as isize != 0;
    let across = if rtl {
        r.left..r.left + width
    } else {
        r.right - width..r.right
    };
    across.contains(&pt.x) && (r.top..r.top + height).contains(&pt.y)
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

/// Whether the panel may take the keyboard (typing): asked by the UI thread
/// (`set_focusable`), written into the window's style by the drop's driver
/// (`set_click_through`), which is the *only* thread that writes that style.
///
/// Two threads each reading the style, changing their bits and writing it back
/// would lose each other's change — and a `SetWindowLongPtr` from another
/// thread blocks until the window's own thread handles `WM_STYLECHANGING`, so
/// a lock around both would deadlock the moment the UI thread waited for it
/// while the driver waited for the UI thread.
static WANT_FOCUSABLE: AtomicBool = AtomicBool::new(false);

/// The two bits that together let the mouse through a top-level window: it is
/// only click-through with WS_EX_TRANSPARENT *and* WS_EX_LAYERED, and a layered
/// window without layered attributes lets every click through, so both go on
/// and off together (as tao does).
const PASS: isize = WS_EX_TRANSPARENT.0 as isize | WS_EX_LAYERED.0 as isize;

/// The extended style the surface should have now: `ex` with the mouse let
/// through or not, the keyboard allowed or not, and always out of Alt-Tab and
/// the taskbar.
fn wanted_exstyle(ex: isize, through: bool, focusable: bool) -> isize {
    let mut want = ex | WS_EX_TOOLWINDOW.0 as isize;
    if focusable {
        want &= !(WS_EX_NOACTIVATE.0 as isize);
    } else {
        want |= WS_EX_NOACTIVATE.0 as isize;
    }
    if through {
        want | PASS
    } else {
        want & !PASS
    }
}

/// Clicks never take focus away from the user's app (WS_EX_NOACTIVATE) and the
/// window stays out of Alt-Tab and the taskbar (WS_EX_TOOLWINDOW). Before the
/// window is first shown, on its own thread, before the driver exists.
pub fn make_non_activating(w: RawWindow) {
    unsafe {
        let h = hwnd(w);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let want = ex | WS_EX_NOACTIVATE.0 as isize | WS_EX_TOOLWINDOW.0 as isize;
        if want != ex {
            SetWindowLongPtrW(h, GWL_EXSTYLE, want);
        }
    }
}

/// Lets dropped files reach Tauri. wry registers its drop
/// target on the webview's windows once, when the webview is created; WebView2
/// later creates `Chrome_RenderWidgetHostHWND` and registers its own target on
/// it, which wins (innermost) and refuses everything because the page has no
/// HTML5 drop handler. Revoking it lets OLE fall through to wry's target.
/// Cheap and idempotent; must run on the window's (UI) thread.
pub fn unblock_webview_drops(w: RawWindow) {
    unsafe extern "system" fn revoke(child: HWND, _: LPARAM) -> BOOL {
        let mut name = [0u16; 64];
        let len = GetClassNameW(child, &mut name);
        if len > 0 && String::from_utf16_lossy(&name[..len as usize]) == "Chrome_RenderWidgetHostHWND" {
            let _ = RevokeDragDrop(child);
        }
        BOOL(1)
    }
    unsafe {
        let _ = EnumChildWindows(Some(hwnd(w)), Some(revoke), LPARAM(0));
    }
}

/// Lets the window take the keyboard (`true`: typing in the panel) or makes it
/// non-activating again. Taking it brings the window to the foreground: this is
/// only called right after the user clicked into the panel, so Windows allows it
/// (WS_EX_NOACTIVATE only stops *clicks* from activating; `SetForegroundWindow`
/// still does). The style bit itself is the driver's to write, within its next
/// tick (see [`WANT_FOCUSABLE`]). Any thread.
pub fn set_focusable(w: RawWindow, focusable: bool) {
    /// The window that had the keyboard before ASTRA took it.
    static PREVIOUS: AtomicU64 = AtomicU64::new(0);
    let h = hwnd(w);
    WANT_FOCUSABLE.store(focusable, Ordering::Relaxed);
    unsafe {
        if focusable {
            let before = GetForegroundWindow();
            if before != h && !before.0.is_null() {
                PREVIOUS.store(before.0 as u64, Ordering::Relaxed);
            }
            let _ = SetForegroundWindow(h);
        } else {
            // Typing is over: give the keyboard back to where it was, unless
            // the user has moved on to another window meanwhile.
            // A handle kept for a while may belong to a closed window (or, once
            // recycled, to an unrelated one): only a window that still exists
            // and is on screen gets the keyboard back.
            let previous = PREVIOUS.swap(0, Ordering::Relaxed);
            let previous = HWND(previous as *mut _);
            if !previous.0.is_null()
                && GetForegroundWindow() == h
                && IsWindow(Some(previous)).as_bool()
                && IsWindowVisible(previous).as_bool()
            {
                let _ = SetForegroundWindow(previous);
            }
        }
    }
}

/// Lets the mouse pass through the window (`true`) or not, and applies the
/// keyboard's wish of the moment. The drop's driver only (one writer, see
/// [`WANT_FOCUSABLE`]); it blocks until the window's thread has taken the
/// change. Unlike tao's `set_ignore_cursor_events`, which rebuilds the whole
/// extended style from its own flags, this keeps the other bits in place.
pub fn set_click_through(w: RawWindow, through: bool) {
    unsafe {
        let h = hwnd(w);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let want = wanted_exstyle(ex, through, WANT_FOCUSABLE.load(Ordering::Relaxed));
        if want != ex {
            SetWindowLongPtrW(h, GWL_EXSTYLE, want);
        }
    }
}

/// Whether the window's style is as the driver last asked: the mouse let
/// through (or not) as `through` says, and the keyboard as the UI wants it now.
/// Read every tick and put right when not (a style changed behind the driver's
/// back, a keyboard wish that arrived since), so nothing wrong ever sticks.
pub fn input_style_in_place(w: RawWindow, through: bool) -> bool {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd(w), GWL_EXSTYLE);
        wanted_exstyle(ex, through, WANT_FOCUSABLE.load(Ordering::Relaxed)) == ex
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

/// A window and the rectangle asked for it: (window, x, y, width, height).
type Placement = (isize, i32, i32, i32, i32);

/// The last rectangle asked of `place_window`: put back after a DPI change,
/// see [`window_subclass`].
static LAST_PLACEMENT: parking_lot::Mutex<Option<Placement>> = parking_lot::Mutex::new(None);

/// Moves and resizes a window in one go, without activating or re-ordering it.
/// Asynchronous, so the caller never waits on the UI thread.
pub fn place_window(w: RawWindow, x: i32, y: i32, width: i32, height: i32) {
    *LAST_PLACEMENT.lock() = Some((w, x, y, width, height));
    unsafe {
        let _ = SetWindowPos(
            hwnd(w),
            None,
            x,
            y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// Landing on a monitor with another scale, the window is told its new DPI
/// and the toolkit (tao) answers by resizing it to keep its *logical* size —
/// but the size just asked for was already the physical one for that
/// monitor, so the window would end up scaled twice (a 150 % laptop next to
/// a 100 % screen: the drop missing from a third of the screen, the panel
/// cut short). The rectangle asked for is put back, synchronously, once the
/// toolkit is done; the DPI no longer changes, so this is the last word.
unsafe fn reapply_placement(h: HWND) {
    let Some((w, x, y, width, height)) = *LAST_PLACEMENT.lock() else {
        return;
    };
    if w != h.0 as isize {
        return;
    }
    let _ = unsafe { SetWindowPos(h, None, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE) };
}

/// Shows a window without activating it (never steals focus, e.g. from a game
/// that just left full screen). Asynchronous: safe from any thread.
pub fn show_window(w: RawWindow) {
    unsafe {
        let _ = ShowWindowAsync(hwnd(w), SW_SHOWNOACTIVATE);
    }
}

/// Over the full-screen app in front for a moment (`true`: the volume alert
/// is on show): the window goes to the top of the always-on-top windows —
/// above a full-screen game or player that keeps itself on top too, as many
/// do — without being activated (`SWP_NOACTIVATE`; the window is
/// `WS_EX_NOACTIVATE` and lets every click through meanwhile, so the app
/// keeps the keyboard and the mouse). `false`: back under the app in front
/// when that app keeps itself on top; otherwise there is nothing to undo
/// (the surface is always on top of ordinary windows). A game in
/// *exclusive* full screen (not borderless) owns the display: no window,
/// Windows' own volume pop-up included, can be drawn over it. Asynchronous:
/// safe from the drop's driver thread.
pub fn raise_over_fullscreen(w: RawWindow, on: bool) {
    unsafe {
        let h = hwnd(w);
        let after = if on {
            HWND_TOPMOST
        } else {
            let front = GetForegroundWindow();
            let on_top = GetWindowLongPtrW(front, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize != 0;
            if front.is_invalid() || front == h || !on_top {
                return;
            }
            // Right under it: still always on top, below the app in front.
            front
        };
        let _ = SetWindowPos(
            h,
            Some(after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

pub fn hide_window(w: RawWindow) {
    unsafe {
        let _ = ShowWindowAsync(hwnd(w), SW_HIDE);
    }
}

/// Whether the window is shown right now, as Windows has it.
pub fn window_shown(w: RawWindow) -> bool {
    unsafe { IsWindowVisible(hwnd(w)).as_bool() }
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

/// The regional format the user chose in Windows (dates, times, numbers), e.g.
/// "es-ES" — which can differ from the display language.
pub fn region_locale() -> String {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buf = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
                              // SAFETY: the buffer is ours and its length is passed.
    let n = unsafe { GetUserDefaultLocaleName(&mut buf) };
    if n > 1 {
        wide_to_string(&buf)
    } else {
        String::new()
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
static PRESS_CALLBACK: OnceLock<fn()> = OnceLock::new();
static HOTKEY_CALLBACK: OnceLock<fn(i32)> = OnceLock::new();
static CLIPBOARD_CALLBACK: OnceLock<fn(String)> = OnceLock::new();
static CLIPBOARD_IMAGE_CALLBACK: OnceLock<fn(crate::ClipImage)> = OnceLock::new();
/// What is read from the clipboard as it changes: its text (the history),
/// screenshots (their actions), or both.
static CLIPBOARD_TEXT_ON: AtomicBool = AtomicBool::new(false);
static CLIPBOARD_IMAGES_ON: AtomicBool = AtomicBool::new(false);
/// Wakes the thread that reads the clipboard (`clipboard_reader`).
static CLIPBOARD_WAKE: OnceLock<std::sync::mpsc::SyncSender<()>> = OnceLock::new();

/// The clipboard is read on a thread of its own, never in the window
/// procedure: an app that renders its data on request (Remote Desktop, a VM,
/// a big range in Excel) can keep `GetClipboardData` waiting for seconds, and
/// on the UI thread that froze every window. Changes that arrive while one is
/// being read are folded into one more reading.
fn clipboard_reader() -> Option<&'static std::sync::mpsc::SyncSender<()>> {
    if let Some(tx) = CLIPBOARD_WAKE.get() {
        return Some(tx);
    }
    let (tx, rx) = std::sync::mpsc::sync_channel::<()>(1);
    let started = std::thread::Builder::new().name("astra-clipboard".into()).spawn(move || {
        for () in rx {
            let text_on = CLIPBOARD_TEXT_ON.load(Ordering::Relaxed);
            let text = if text_on {
                unsafe { read_clipboard_text(HWND::default()) }
            } else {
                None
            };
            if let (Some(cb), Some(text)) = (CLIPBOARD_CALLBACK.get(), text) {
                cb(text);
            } else if let (true, Some(cb), Some(image)) = (
                CLIPBOARD_IMAGES_ON.load(Ordering::Relaxed),
                CLIPBOARD_IMAGE_CALLBACK.get(),
                unsafe { read_clipboard_image() },
            ) {
                // A picture (and no text): a screenshot, when a capture tool put it there.
                cb(image);
            }
        }
    });
    if started.is_err() {
        return None;
    }
    let _ = CLIPBOARD_WAKE.set(tx);
    CLIPBOARD_WAKE.get()
}
static SYSTEM_CALLBACK: OnceLock<fn(crate::SystemEvent)> = OnceLock::new();
const WM_HOTKEY: u32 = 0x0312;
const WM_CLIPBOARDUPDATE: u32 = 0x031D;
static PRIMARY_PRESSES: AtomicU64 = AtomicU64::new(0);

unsafe extern "system" fn window_subclass(
    h: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{
        PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, PBT_POWERSETTINGCHANGE, SPI_SETCLIENTAREAANIMATION, SPI_SETDESKWALLPAPER,
        SPI_SETWORKAREA, WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
    };
    let system = |e: crate::SystemEvent| {
        if let Some(cb) = SYSTEM_CALLBACK.get() {
            cb(e);
        }
    };
    let display = || {
        if let Some(cb) = DISPLAY_CALLBACK.get() {
            cb();
        }
    };
    // WM_DISPLAYCHANGE: resolution / monitor added or removed. WM_DPICHANGED:
    // the scale under the window changed. WM_SETTINGCHANGE is sent for many
    // things (themes, policies every ~90 min…): only the work area (taskbar
    // moved or auto-hidden) is a layout change.
    if msg == WM_DISPLAYCHANGE {
        display();
    }
    if msg == WM_DPICHANGED {
        // The toolkit first (it records the new scale and resizes), then the
        // window goes back to the size asked of it.
        let r = unsafe { DefSubclassProc(h, msg, wparam, lparam) };
        unsafe { reapply_placement(h) };
        display();
        return r;
    }
    if msg == WM_SETTINGCHANGE {
        let spi = wparam.0 as u32;
        if spi == SPI_SETWORKAREA.0 {
            display();
        } else if spi == SPI_SETCLIENTAREAANIMATION.0 {
            system(crate::SystemEvent::Animations);
        } else if spi == SPI_SETDESKWALLPAPER.0 {
            system(crate::SystemEvent::Wallpaper);
        } else if lparam.0 != 0 {
            // SAFETY: for WM_SETTINGCHANGE a non-zero lParam is the name of the
            // changed section, a NUL-terminated string the system marshals.
            let area = unsafe { windows::core::PCWSTR(lparam.0 as *const u16).to_string() }.unwrap_or_default();
            if area == "intl" {
                system(crate::SystemEvent::Locale);
            }
        }
    }
    if msg == WM_POWERBROADCAST {
        match wparam.0 as u32 {
            PBT_APMSUSPEND => system(crate::SystemEvent::Suspend),
            PBT_APMRESUMEAUTOMATIC => system(crate::SystemEvent::Resume),
            PBT_POWERSETTINGCHANGE => system(crate::SystemEvent::Power),
            _ => {}
        }
        return LRESULT(1);
    }
    if msg == WM_WTSSESSION_CHANGE {
        match wparam.0 as u32 {
            WTS_SESSION_LOCK => system(crate::SystemEvent::Lock),
            WTS_SESSION_UNLOCK => system(crate::SystemEvent::Unlock),
            _ => {}
        }
    }
    if msg == WM_INPUT {
        unsafe { on_raw_input(lparam) };
    }
    if msg == WM_HOTKEY {
        if let Some(cb) = HOTKEY_CALLBACK.get() {
            cb(wparam.0 as i32);
        }
        return LRESULT(0);
    }
    if msg == WM_CLIPBOARDUPDATE {
        if let Some(tx) = clipboard_reader() {
            // Full: a reading is already queued and will see this change too.
            let _ = tx.try_send(());
        }
        return LRESULT(0);
    }
    // WM_INPUT must reach DefWindowProc too, so the system can clean up.
    unsafe { DefSubclassProc(h, msg, wparam, lparam) }
}

unsafe fn on_raw_input(lparam: LPARAM) {
    let mut raw = RAWINPUT::default();
    let mut size = std::mem::size_of::<RAWINPUT>() as u32;
    let read = unsafe {
        GetRawInputData(
            HRAWINPUT(lparam.0 as *mut core::ffi::c_void),
            RID_INPUT,
            Some(&mut raw as *mut RAWINPUT as *mut core::ffi::c_void),
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX || raw.header.dwType != RIM_TYPEMOUSE.0 {
        return;
    }
    // Raw input reports physical buttons; with swapped buttons the primary is the right one.
    let primary = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
        RI_MOUSE_RIGHT_BUTTON_DOWN
    } else {
        RI_MOUSE_LEFT_BUTTON_DOWN
    };
    let flags = unsafe { raw.data.mouse.Anonymous.Anonymous.usButtonFlags } as u32;
    if flags & primary != 0 {
        PRIMARY_PRESSES.fetch_add(1, Ordering::Relaxed);
        if let Some(cb) = PRESS_CALLBACK.get() {
            cb();
        }
    }
}

/// Watches the window's messages: display-layout changes (`on_display_change`)
/// and primary-button presses anywhere on screen (`on_press`, only while
/// [`set_button_events`] is on).
///
/// Must run on the thread that owns `w`. A real top-level window is required:
/// broadcast messages such as WM_DISPLAYCHANGE never reach message-only windows.
pub fn watch_window(w: RawWindow, on_display_change: fn(), on_press: fn()) {
    let _ = DISPLAY_CALLBACK.set(on_display_change);
    let _ = PRESS_CALLBACK.set(on_press);
    unsafe {
        if !SetWindowSubclass(hwnd(w), Some(window_subclass), 0xA57A, 0).as_bool() {
            tracing::warn!(target: "windows", "could not watch window messages");
        }
    }
}

/// Tells `on_event` about the system changes ASTRA reacts to (animation
/// effects, language, sleep, lock, power). Must run on the thread that owns `w`.
/// The registrations last as long as the window.
pub fn watch_system(w: RawWindow, on_event: fn(crate::SystemEvent)) {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Power::RegisterPowerSettingNotification;
    use windows::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
    use windows::Win32::System::SystemServices::{
        GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING, GUID_POWER_SAVING_STATUS,
    };
    use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_WINDOW_HANDLE;
    let _ = SYSTEM_CALLBACK.set(on_event);
    // SAFETY: plain registrations against our own window handle.
    unsafe {
        if WTSRegisterSessionNotification(hwnd(w), NOTIFY_FOR_THIS_SESSION).is_err() {
            tracing::debug!(target: "windows", "no session lock/unlock notifications");
        }
        for guid in [
            GUID_ACDC_POWER_SOURCE,
            GUID_BATTERY_PERCENTAGE_REMAINING,
            GUID_POWER_SAVING_STATUS,
        ] {
            if RegisterPowerSettingNotification(HANDLE(w as *mut _), &guid, DEVICE_NOTIFY_WINDOW_HANDLE).is_err() {
                tracing::debug!(target: "windows", ?guid, "power notification unavailable");
            }
        }
    }
}

/// Registers a system-wide shortcut on `w` (whose thread must call this).
/// `on_hotkey` receives `id` when it is pressed. False if the text is not a
/// shortcut or another app already owns it.
pub fn register_hotkey(w: RawWindow, id: i32, shortcut: &str, on_hotkey: fn(i32)) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT};
    let _ = HOTKEY_CALLBACK.set(on_hotkey);
    let Some((mods, vk)) = crate::keys::parse_shortcut(shortcut) else {
        return false;
    };
    unsafe { RegisterHotKey(Some(hwnd(w)), id, HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT, vk).is_ok() }
}

pub fn unregister_hotkey(w: RawWindow, id: i32) {
    use windows::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey;
    unsafe {
        let _ = UnregisterHotKey(Some(hwnd(w)), id);
    }
}

/// Copied text, as it is copied. Apps that mark an item as private
/// (password managers: `ExcludeClipboardContentFromMonitorProcessing`,
/// `CanIncludeInClipboardHistory` = 0) are skipped. Call on `w`'s thread.
pub fn watch_clipboard(w: RawWindow, on_text: fn(String)) -> bool {
    use windows::Win32::System::DataExchange::AddClipboardFormatListener;
    let _ = CLIPBOARD_CALLBACK.set(on_text);
    CLIPBOARD_TEXT_ON.store(true, Ordering::Relaxed);
    if CLIPBOARD_IMAGES_ON.load(Ordering::Relaxed) {
        return true;
    }
    unsafe { AddClipboardFormatListener(hwnd(w)).is_ok() }
}

/// Screenshots as they reach the clipboard (Win+Shift+S, Print Screen): a
/// picture put there by a capture tool (`astra_core::shots::from_screenshot_tool`),
/// with no text and not marked private. Comes with `watch_clipboard`'s
/// listener when both are wanted; `unwatch_clipboard` ends both. Call on
/// `w`'s thread.
pub fn watch_clipboard_images(w: RawWindow, on_image: fn(crate::ClipImage)) -> bool {
    use windows::Win32::System::DataExchange::AddClipboardFormatListener;
    let _ = CLIPBOARD_IMAGE_CALLBACK.set(on_image);
    CLIPBOARD_IMAGES_ON.store(true, Ordering::Relaxed);
    if CLIPBOARD_TEXT_ON.load(Ordering::Relaxed) {
        return true;
    }
    unsafe { AddClipboardFormatListener(hwnd(w)).is_ok() }
}

/// The exe of the process that owns the clipboard now ("" when none does:
/// what Print Screen leaves without Snipping Tool).
unsafe fn clipboard_owner_exe() -> String {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::DataExchange::GetClipboardOwner;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let Ok(owner) = (unsafe { GetClipboardOwner() }) else {
        return String::new();
    };
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(owner, Some(&mut pid)) };
    if pid == 0 {
        return String::new();
    }
    let Ok(h) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        // Someone owns it, but who cannot be told: not taken for a capture.
        return "?".into();
    };
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok =
        unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len) }.is_ok();
    let _ = unsafe { CloseHandle(h) };
    if ok {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        "?".into()
    }
}

/// The picture on the clipboard, when it is a screenshot (see
/// `watch_clipboard_images`): its PNG if the tool left one, else its bitmap.
unsafe fn read_clipboard_image() -> Option<crate::ClipImage> {
    use windows::core::w;
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_UNICODETEXT};

    unsafe {
        let private = [
            RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")),
            RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
            RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")),
        ];
        let png = RegisterClipboardFormatW(w!("PNG"));
        let mut opened = false;
        for _ in 0..5 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if !opened {
            return None;
        }
        let bytes = (|| {
            if private.iter().any(|f| *f != 0 && IsClipboardFormatAvailable(*f).is_ok()) {
                return None;
            }
            if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
                return None;
            }
            if !astra_core::shots::from_screenshot_tool(&clipboard_owner_exe()) {
                return None;
            }
            let read = |format: u32| -> Option<Vec<u8>> {
                IsClipboardFormatAvailable(format).ok()?;
                let handle = GetClipboardData(format).ok()?;
                let global = HGLOBAL(handle.0);
                let ptr = GlobalLock(global) as *const u8;
                if ptr.is_null() {
                    return None;
                }
                // At most a 64-megapixel picture's worth.
                let size = GlobalSize(global).min(64_000_000 * 4 + 4096);
                let out = std::slice::from_raw_parts(ptr, size).to_vec();
                let _ = GlobalUnlock(global);
                Some(out)
            };
            if png != 0 {
                if let Some(b) = read(png) {
                    return Some((true, b));
                }
            }
            read(CF_DIBV5.0 as u32).or_else(|| read(CF_DIB.0 as u32)).map(|b| (false, b))
        })();
        let _ = CloseClipboard();
        let (is_png, bytes) = bytes?;
        let (width, height, rgba) = if is_png {
            astra_core::screenshot::decode_png_rgba(&bytes).ok()?
        } else {
            astra_core::shots::dib_to_rgba(&bytes).ok()?
        };
        Some(crate::ClipImage { width, height, rgba })
    }
}

/// Puts a picture on the clipboard (a 32-bit bitmap, which every app pastes).
pub fn write_clipboard_image(w: RawWindow, width: u32, height: u32, rgba: &[u8]) -> bool {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::CF_DIB;

    let Ok(dib) = astra_core::shots::rgba_to_dib(width, height, rgba) else {
        return false;
    };
    unsafe {
        if OpenClipboard(Some(hwnd(w))).is_err() {
            return false;
        }
        let ok = (|| {
            EmptyClipboard().ok()?;
            let global = GlobalAlloc(GMEM_MOVEABLE, dib.len()).ok()?;
            let dst = GlobalLock(global) as *mut u8;
            if dst.is_null() {
                let _ = GlobalFree(Some(global));
                return None;
            }
            std::ptr::copy_nonoverlapping(dib.as_ptr(), dst, dib.len());
            let _ = GlobalUnlock(global);
            if SetClipboardData(CF_DIB.0 as u32, Some(HANDLE(global.0))).is_err() {
                let _ = GlobalFree(Some(global));
                return None;
            }
            Some(())
        })()
        .is_some();
        let _ = CloseClipboard();
        ok
    }
}

pub fn unwatch_clipboard(w: RawWindow) {
    use windows::Win32::System::DataExchange::RemoveClipboardFormatListener;
    CLIPBOARD_TEXT_ON.store(false, Ordering::Relaxed);
    CLIPBOARD_IMAGES_ON.store(false, Ordering::Relaxed);
    unsafe {
        let _ = RemoveClipboardFormatListener(hwnd(w));
    }
}

/// The text on the clipboard right now (none if an app marked it private).
/// Only on a user's request: Settings looking for a key they just copied.
pub fn clipboard_text() -> Option<String> {
    unsafe { read_clipboard_text(HWND::default()) }
}

unsafe fn read_clipboard_text(owner: HWND) -> Option<String> {
    use windows::core::w;
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::System::Ole::CF_UNICODETEXT;

    let private = [
        RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")),
        RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
        RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")),
    ];
    // Another app may hold the clipboard for a moment.
    let mut opened = false;
    for _ in 0..5 {
        if OpenClipboard(Some(owner)).is_ok() {
            opened = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if !opened {
        return None;
    }
    let text = (|| {
        // Asked with the clipboard open, so what is read is what was checked
        // (a password manager may put a private copy there in between).
        if private.iter().any(|f| *f != 0 && IsClipboardFormatAvailable(*f).is_ok()) {
            return None;
        }
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_err() {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
        let global = HGLOBAL(handle.0);
        let ptr = GlobalLock(global) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let max = GlobalSize(global) / 2;
        let slice = std::slice::from_raw_parts(ptr, max);
        let len = slice.iter().position(|c| *c == 0).unwrap_or(max);
        let s = String::from_utf16_lossy(&slice[..len]);
        let _ = GlobalUnlock(global);
        Some(s)
    })();
    let _ = CloseClipboard();
    text.filter(|t| !t.trim().is_empty())
}

/// Puts `text` on the clipboard.
pub fn write_clipboard(w: RawWindow, text: &str) -> bool {
    put_on_clipboard(w, text, false)
}

/// Puts a secret (a one-time code) on the clipboard, marked private the way
/// password managers do: `ExcludeClipboardContentFromMonitorProcessing` (so
/// clipboard histories, ASTRA's included, leave it out),
/// `CanIncludeInClipboardHistory` = 0 (not in Win+V) and
/// `CanUploadToCloudClipboard` = 0 (not synced to other devices). Returns
/// the clipboard's sequence number right after, for `clear_clipboard_if`.
pub fn write_clipboard_private(w: RawWindow, text: &str) -> Option<u32> {
    use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
    put_on_clipboard(w, text, true).then(|| unsafe { GetClipboardSequenceNumber() })
}

/// Empties the clipboard if nothing was copied since `sequence` (what
/// `write_clipboard_private` returned): the secret goes, anything copied
/// later stays. True when it was emptied.
pub fn clear_clipboard_if(w: RawWindow, sequence: u32) -> bool {
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard};
    unsafe {
        if GetClipboardSequenceNumber() != sequence || OpenClipboard(Some(hwnd(w))).is_err() {
            return false;
        }
        // Asked again with the clipboard open: nothing can come in between.
        let emptied = GetClipboardSequenceNumber() == sequence && EmptyClipboard().is_ok();
        let _ = CloseClipboard();
        emptied
    }
}

/// `bytes` as a clipboard format's data (a moveable global block).
unsafe fn set_clipboard_bytes(format: u32, bytes: &[u8]) -> Option<()> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::SetClipboardData;
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    unsafe {
        let global = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).ok()?;
        let dst = GlobalLock(global) as *mut u8;
        if dst.is_null() {
            let _ = GlobalFree(Some(global));
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
        let _ = GlobalUnlock(global);
        // The clipboard owns the memory once SetClipboardData succeeds;
        // until then it is ours to free.
        if SetClipboardData(format, Some(HANDLE(global.0))).is_err() {
            let _ = GlobalFree(Some(global));
            return None;
        }
        Some(())
    }
}

fn put_on_clipboard(w: RawWindow, text: &str, private: bool) -> bool {
    use windows::core::w;
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW};
    use windows::Win32::System::Ole::CF_UNICODETEXT;

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes: Vec<u8> = wide.iter().flat_map(|c| c.to_le_bytes()).collect();
    unsafe {
        if OpenClipboard(Some(hwnd(w))).is_err() {
            return false;
        }
        let ok = (|| {
            EmptyClipboard().ok()?;
            if private {
                // Marked before the text is there: a history reading the
                // clipboard as soon as it changes sees the mark first.
                let zero = 0u32.to_le_bytes();
                for (name, data) in [
                    (w!("ExcludeClipboardContentFromMonitorProcessing"), &zero[..]),
                    (w!("CanIncludeInClipboardHistory"), &zero[..]),
                    (w!("CanUploadToCloudClipboard"), &zero[..]),
                ] {
                    let format = RegisterClipboardFormatW(name);
                    if format == 0 {
                        return None;
                    }
                    set_clipboard_bytes(format, data)?;
                }
            }
            set_clipboard_bytes(CF_UNICODETEXT.0 as u32, &bytes)
        })()
        .is_some();
        if !ok && private {
            // Half a private copy is no copy: nothing stays.
            let _ = EmptyClipboard();
        }
        let _ = CloseClipboard();
        ok
    }
}

/// Puts files on the clipboard (`data`: a `DROPFILES` with their names), to be
/// copied where they are pasted, not moved.
pub(crate) fn write_clipboard_files(w: RawWindow, data: &[u8]) -> bool {
    use windows::core::w;
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW};
    use windows::Win32::System::Ole::CF_HDROP;
    unsafe {
        if OpenClipboard(Some(hwnd(w))).is_err() {
            return false;
        }
        let ok = (|| {
            EmptyClipboard().ok()?;
            set_clipboard_bytes(CF_HDROP.0 as u32, data)?;
            // DROPEFFECT_COPY: pasted in a folder, the original stays.
            let effect = RegisterClipboardFormatW(w!("Preferred DropEffect"));
            if effect != 0 {
                let _ = set_clipboard_bytes(effect, &1u32.to_le_bytes());
            }
            Some(())
        })()
        .is_some();
        let _ = CloseClipboard();
        ok
    }
}

/// Primary-button presses seen so far (raw input, see [`set_button_events`]).
///
/// Unlike polling the button state, this never misses a click that is shorter
/// than a poll — a touchpad tap, for instance.
pub fn primary_presses() -> u64 {
    PRIMARY_PRESSES.load(Ordering::Relaxed)
}

/// Turns raw mouse input on or off for `w`. Raw input arrives for every mouse
/// movement while on, so it is only enabled while the Bubble is near the
/// pointer or open. Returns false if Windows refused.
pub fn set_button_events(w: RawWindow, on: bool) -> bool {
    let device = RAWINPUTDEVICE {
        usUsagePage: 0x01, // generic desktop
        usUsage: 0x02,     // mouse
        dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
        hwndTarget: if on { hwnd(w) } else { HWND::default() },
    };
    unsafe { RegisterRawInputDevices(&[device], std::mem::size_of::<RAWINPUTDEVICE>() as u32).is_ok() }
}
