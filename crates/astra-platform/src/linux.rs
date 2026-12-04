//! ASTRA's Linux layer (beta).
//!
//! Linux has no single desktop API, and Wayland deliberately gives an app no
//! global pointer and no say over where its windows go. So:
//!
//! - **X11 session** (no `WAYLAND_DISPLAY`): the pointer, the primary button and
//!   the active window are read from the X server directly (`x11rb`, pure Rust,
//!   one connection owned by whoever asks — the drop's driver thread). The drop
//!   can then follow the pointer as on Windows.
//! - **Wayland session**: none of that exists. [`cursor`] returns `None`, the
//!   app falls back to the page's own mouse events (only over ASTRA's own
//!   shape) and the notch is the only display mode.
//!
//! Window work (layer-shell, input region, focus) needs GTK on its own thread,
//! so it lives in the app, next to Tauri's GTK window. Functions this file does
//! not define come from `stub.rs` (inert on Linux, as on any other system).

use std::sync::Mutex;

use astra_core::geometry::{Point, Rect};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, KeyButMask, Window};
use x11rb::rust_connection::RustConnection;

pub use crate::stub::*;
use crate::RawWindow;

/// Is this a Wayland session? Then X11 (even XWayland) only sees the pointer
/// over X11 windows, which is not a global pointer.
pub fn wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

struct X11 {
    conn: RustConnection,
    root: Window,
    active_window: u32,
    wm_state: u32,
    fullscreen: u32,
    wm_pid: u32,
}

enum Slot {
    Untried,
    Up(Box<X11>),
    /// No X server, or the connection broke (the server restarted): tried
    /// again after `X11_RETRY`, never in a busy loop.
    Down(std::time::Instant),
}

static X: Mutex<Slot> = Mutex::new(Slot::Untried);
const X11_RETRY: std::time::Duration = std::time::Duration::from_secs(5);

fn with_x11<T>(f: impl FnOnce(&X11) -> Option<T>) -> Option<T> {
    if wayland_session() {
        return None;
    }
    // A panic elsewhere while holding the lock must not cut ASTRA off X for good.
    let mut slot = X.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match &*slot {
        Slot::Up(_) => {}
        Slot::Down(since) if since.elapsed() < X11_RETRY => return None,
        Slot::Untried => *slot = connect(true).map_or(Slot::Down(std::time::Instant::now()), |x| Slot::Up(Box::new(x))),
        Slot::Down(_) => *slot = connect(false).map_or(Slot::Down(std::time::Instant::now()), |x| Slot::Up(Box::new(x))),
    }
    let Slot::Up(x) = &*slot else { return None };
    let out = f(x);
    if out.is_none() && broken(&x.conn) {
        tracing::info!(target: "windows", "X11 connection lost; reconnecting");
        *slot = Slot::Down(std::time::Instant::now());
    }
    out
}

/// The connection itself is gone (not just one request that failed).
fn broken(conn: &RustConnection) -> bool {
    match conn.get_input_focus() {
        Err(_) => true,
        Ok(cookie) => matches!(cookie.reply(), Err(x11rb::errors::ReplyError::ConnectionError(_))),
    }
}

/// `first`: the first attempt says why there is no global pointer; retries
/// stay quiet.
fn connect(first: bool) -> Option<X11> {
    let (conn, screen) = match RustConnection::connect(None) {
        Ok(c) => c,
        Err(err) => {
            if first {
                tracing::info!(target: "windows", %err, "no X server: no global pointer");
            }
            return None;
        }
    };
    let root = conn.setup().roots.get(screen)?.root;
    let atom = |name: &[u8]| -> Option<u32> { Some(conn.intern_atom(false, name).ok()?.reply().ok()?.atom) };
    let x = X11 {
        active_window: atom(b"_NET_ACTIVE_WINDOW")?,
        wm_state: atom(b"_NET_WM_STATE")?,
        fullscreen: atom(b"_NET_WM_STATE_FULLSCREEN")?,
        wm_pid: atom(b"_NET_WM_PID")?,
        root,
        conn,
    };
    tracing::info!(target: "windows", "X11: global pointer available");
    Some(x)
}

/// Can ASTRA see the pointer anywhere on screen? (X11 only.)
pub fn global_pointer() -> bool {
    with_x11(|_| Some(())).is_some()
}

/// The pointer in physical screen pixels (X11 root coordinates).
pub fn cursor() -> Option<Point> {
    with_x11(|x| {
        let r = x.conn.query_pointer(x.root).ok()?.reply().ok()?;
        Some(Point::new(f64::from(r.root_x), f64::from(r.root_y)))
    })
}

/// Is the primary button held? Polled; nothing counts presses in between.
pub fn primary_button() -> (bool, bool) {
    let down = with_x11(|x| {
        let r = x.conn.query_pointer(x.root).ok()?.reply().ok()?;
        Some(r.mask.contains(KeyButMask::BUTTON1))
    })
    .unwrap_or(false);
    (down, false)
}

pub fn primary_button_down() -> bool {
    primary_button().0
}

/// Caps Lock and Num Lock lit (`lock_keys`): the core keyboard state, where
/// Lock is Caps Lock and Mod2 is Num Lock (X's usual layout). X11 only.
pub(crate) fn lock_lights() -> Option<(bool, bool)> {
    with_x11(|x| {
        let r = x.conn.query_pointer(x.root).ok()?.reply().ok()?;
        Some((r.mask.contains(KeyButMask::LOCK), r.mask.contains(KeyButMask::MOD2)))
    })
}

/// Is the active window full screen (EWMH `_NET_WM_STATE_FULLSCREEN`) and
/// covering `monitor` (physical pixels)? ASTRA's own windows never count.
pub fn fullscreen_on(monitor: Rect, _own_window: RawWindow) -> bool {
    with_x11(|x| {
        let active = x
            .conn
            .get_property(false, x.root, x.active_window, AtomEnum::WINDOW, 0, 1)
            .ok()?
            .reply()
            .ok()?
            .value32()?
            .next()?;
        if active == 0 {
            return Some(false);
        }
        let pid = x
            .conn
            .get_property(false, active, x.wm_pid, AtomEnum::CARDINAL, 0, 1)
            .ok()?
            .reply()
            .ok()
            .and_then(|r| r.value32().and_then(|mut v| v.next()));
        if pid == Some(std::process::id()) {
            return Some(false);
        }
        let state = x
            .conn
            .get_property(false, active, x.wm_state, AtomEnum::ATOM, 0, 32)
            .ok()?
            .reply()
            .ok()?;
        let full = state.value32().is_some_and(|mut v| v.any(|a| a == x.fullscreen));
        if !full {
            return Some(false);
        }
        let g = x.conn.get_geometry(active).ok()?.reply().ok()?;
        let at = x.conn.translate_coordinates(active, x.root, 0, 0).ok()?.reply().ok()?;
        let r = Rect::new(
            f64::from(at.dst_x),
            f64::from(at.dst_y),
            f64::from(g.width),
            f64::from(g.height),
        );
        Some(covers(r, monitor))
    })
    .unwrap_or(false)
}

fn covers(r: Rect, m: Rect) -> bool {
    r.left() <= m.left() + 1.0
        && r.top() <= m.top() + 1.0
        && r.left() + r.width >= m.left() + m.width - 1.0
        && r.top() + r.height >= m.top() + m.height - 1.0
}

/// "es_ES.UTF-8@euro" → "es-ES"; "C" and "POSIX" mean no language.
fn tag(locale: &str) -> Option<String> {
    let base = locale.split(['.', '@']).next()?.trim();
    if base.is_empty() || base == "C" || base == "POSIX" {
        return None;
    }
    Some(base.replace('_', "-"))
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// The user's languages, most preferred first (`LANGUAGE`, then the locale).
pub fn ui_languages() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |t: Option<String>| {
        if let Some(t) = t {
            if !out.contains(&t) {
                out.push(t);
            }
        }
    };
    if let Some(list) = env("LANGUAGE") {
        for l in list.split(':') {
            push(tag(l));
        }
    }
    for name in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        push(env(name).and_then(|l| tag(&l)));
    }
    out
}

/// Regional formats: `LC_ALL`, else `LC_TIME`, else `LANG`.
pub fn region_locale() -> String {
    ["LC_ALL", "LC_TIME", "LANG"]
        .iter()
        .find_map(|n| env(n).and_then(|l| tag(&l)))
        .unwrap_or_default()
}

/// Power changes: Linux sends ASTRA no message, so a thread looks every 30 s
/// (two small files under /sys, and power-profiles-daemon over D-Bus — only
/// here, never on the UI thread) and reports a change.
pub fn watch_system(_w: RawWindow, on_event: fn(crate::SystemEvent)) {
    let spawned = std::thread::Builder::new().name("astra-power".into()).spawn(move || {
        let mut last = crate::power::power_state();
        loop {
            crate::power::refresh_saver();
            let now = crate::power::power_state();
            if now != last {
                last = now;
                on_event(crate::SystemEvent::Power);
            }
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    });
    if let Err(err) = spawned {
        tracing::warn!(target: "windows", %err, "cannot watch power");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_become_language_tags() {
        assert_eq!(tag("es_ES.UTF-8"), Some("es-ES".into()));
        assert_eq!(tag("en_US.UTF-8@euro"), Some("en-US".into()));
        assert_eq!(tag("de"), Some("de".into()));
        assert_eq!(tag("C.UTF-8"), None);
        assert_eq!(tag("POSIX"), None);
        assert_eq!(tag(""), None);
    }

    #[test]
    fn full_screen_means_covering_the_monitor() {
        let m = Rect::new(1920.0, 0.0, 2560.0, 1440.0);
        assert!(covers(Rect::new(1920.0, 0.0, 2560.0, 1440.0), m));
        assert!(!covers(Rect::new(1920.0, 30.0, 2560.0, 1410.0), m));
        assert!(!covers(Rect::new(0.0, 0.0, 1920.0, 1080.0), m));
    }
}
