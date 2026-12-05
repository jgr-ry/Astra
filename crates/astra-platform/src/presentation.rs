//! Is the user presenting or sharing the screen? (Presentation mode,
//! `astra_core::presentation`.)
//!
//! - **Windows**: Windows' own presentation mode (`power::presentation_mode`),
//!   then the visible top-level windows (`EnumWindows`): each one's class and
//!   title (`GetClassNameW`, `GetWindowTextW`, which reads the caption Windows
//!   keeps and sends nothing to the app), and only for the few that could be a
//!   sign, its program's file. The rules are the core's (`sharing_signal`).
//!   Nothing is kept or logged but which sign it was.
//! - **Elsewhere**: never presenting (the feature is not offered).

pub use astra_core::presentation::Why;

/// What says the user is presenting right now, if anything.
pub fn presenting() -> Option<Why> {
    imp::presenting()
}

#[cfg(windows)]
mod imp {
    use astra_core::presentation::{candidate, sharing_signal, Why};
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    };

    struct Scan {
        own: u32,
        found: Option<Why>,
    }

    /// Hidden by DWM though "visible" (another virtual desktop, a suspended
    /// Store app): not on screen.
    fn cloaked(w: HWND) -> bool {
        let mut c = 0u32;
        // SAFETY: out-parameter of the size passed.
        let ok = unsafe {
            DwmGetWindowAttribute(
                w,
                DWMWA_CLOAKED,
                &mut c as *mut u32 as *mut _,
                std::mem::size_of::<u32>() as u32,
            )
        }
        .is_ok();
        ok && c != 0
    }

    fn text(buf: &[u16], len: i32) -> String {
        String::from_utf16_lossy(&buf[..len.clamp(0, buf.len() as i32) as usize])
    }

    unsafe extern "system" fn each(w: HWND, l: LPARAM) -> BOOL {
        // SAFETY: `l` points at the `Scan` in `presenting` for the whole enumeration.
        let scan = unsafe { &mut *(l.0 as *mut Scan) };
        // SAFETY: plain queries on a window handle (empty if it has gone).
        unsafe {
            if !IsWindowVisible(w).as_bool() || cloaked(w) {
                return BOOL(1);
            }
            let mut buf = [0u16; 128];
            let len = GetClassNameW(w, &mut buf);
            let class = text(&buf, len);
            let mut buf = [0u16; 256];
            let len = GetWindowTextW(w, &mut buf);
            let title = text(&buf, len);
            if !candidate(&class, &title) {
                return BOOL(1);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(w, Some(&mut pid));
            if pid == scan.own {
                return BOOL(1);
            }
            let exe = crate::audio::exe_of(pid).unwrap_or_default();
            if let Some(why) = sharing_signal(&class, &title, &exe) {
                scan.found = Some(why);
                return BOOL(0);
            }
        }
        BOOL(1)
    }

    pub fn presenting() -> Option<Why> {
        if crate::power::presentation_mode() {
            return Some(Why::Windows);
        }
        let mut scan = Scan {
            own: std::process::id(),
            found: None,
        };
        // SAFETY: the callback only touches `scan`, which outlives the call.
        // Stopping early (a sign found) makes EnumWindows report an error: ignored.
        let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut scan as *mut Scan as isize)) };
        scan.found
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Why;

    pub fn presenting() -> Option<Why> {
        None
    }
}
