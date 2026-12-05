//! The app in front, for screen time (`astra_core::screen_time`): its
//! program file and the program's own description. Never the window's title,
//! never what is in it.
//!
//! - **Windows**: `GetForegroundWindow` → its process → the program file
//!   (`QueryFullProcessImageNameW`) and its `FileDescription`. A Store app's
//!   frame (`ApplicationFrameHost.exe`) stands in for the app inside it: the
//!   app is found among the frame's child windows.
//! - **Elsewhere**: not known yet.

/// The program the window in front belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontApp {
    pub pid: u32,
    /// Its file ("C:\\…\\chrome.exe").
    pub exe: String,
    /// The program's own description ("Google Chrome"), when it has one.
    pub description: Option<String>,
}

pub fn front_app() -> Option<FrontApp> {
    imp::front_app()
}

#[cfg(windows)]
mod imp {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetForegroundWindow, GetWindowThreadProcessId};

    use super::FrontApp;

    fn pid_of(w: HWND) -> u32 {
        let mut pid = 0u32;
        // SAFETY: a plain query on a window handle (0 if it has gone).
        unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
        pid
    }

    /// The first child window that belongs to another process than `frame`'s.
    fn hosted(w: HWND, frame: u32) -> Option<u32> {
        struct Find {
            frame: u32,
            found: u32,
        }
        unsafe extern "system" fn each(child: HWND, l: LPARAM) -> BOOL {
            // SAFETY: `l` points at the `Find` below for the whole enumeration.
            let f = unsafe { &mut *(l.0 as *mut Find) };
            let pid = pid_of(child);
            if pid != 0 && pid != f.frame {
                f.found = pid;
                return BOOL(0);
            }
            BOOL(1)
        }
        let mut f = Find { frame, found: 0 };
        // SAFETY: the callback only touches `f`, which outlives the call.
        let _ = unsafe { EnumChildWindows(Some(w), Some(each), LPARAM(&mut f as *mut Find as isize)) };
        (f.found != 0).then_some(f.found)
    }

    pub fn front_app() -> Option<FrontApp> {
        // SAFETY: a plain query.
        let w = unsafe { GetForegroundWindow() };
        if w.0.is_null() {
            return None;
        }
        let mut pid = pid_of(w);
        let mut exe = crate::audio::exe_of(pid)?;
        if exe.to_ascii_lowercase().ends_with("\\applicationframehost.exe") {
            pid = hosted(w, pid)?;
            exe = crate::audio::exe_of(pid)?;
        }
        Some(FrontApp {
            pid,
            description: crate::audio::description(&exe),
            exe,
        })
    }
}

#[cfg(not(windows))]
mod imp {
    use super::FrontApp;

    pub fn front_app() -> Option<FrontApp> {
        None
    }
}
