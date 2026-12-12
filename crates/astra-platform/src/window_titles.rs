//! The titles of a program's windows, for «Te quedaste en…»
//! (`astra_core::watching`): a browser's media session often says only
//! «Netflix»; its window's title («Dark | Netflix - Google Chrome») says
//! which service plays (the active tab of each window).
//!
//! - **Windows**: the visible top-level windows (`EnumWindows`), each one's
//!   program (`QueryFullProcessImageNameW`) and title (`GetWindowTextW`, the
//!   caption Windows keeps for the taskbar; nothing is sent to the program).
//!   Only the programs asked for; read when a new session appears, never
//!   polled. Nothing is kept or logged.
//! - **Elsewhere**: none.

/// The titles of the visible windows whose program file is one of `exes`
/// (file names, any case: `chrome.exe`).
pub fn titles_of(exes: &[&str]) -> Vec<String> {
    if exes.is_empty() {
        return Vec::new();
    }
    imp::titles_of(exes)
}

#[cfg(windows)]
mod imp {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    };

    struct Scan<'a> {
        exes: &'a [&'a str],
        /// Programs already looked up: (pid, wanted).
        pids: Vec<(u32, bool)>,
        found: Vec<String>,
    }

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

    unsafe extern "system" fn each(w: HWND, l: LPARAM) -> BOOL {
        // SAFETY: `l` points at the `Scan` in `titles_of` for the whole enumeration.
        let scan = unsafe { &mut *(l.0 as *mut Scan) };
        // SAFETY: plain queries on a window handle (empty if it has gone).
        unsafe {
            if !IsWindowVisible(w).as_bool() || cloaked(w) || GetWindowTextLengthW(w) == 0 {
                return BOOL(1);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(w, Some(&mut pid));
            let wanted = match scan.pids.iter().find(|(p, _)| *p == pid) {
                Some((_, wanted)) => *wanted,
                None => {
                    let exe = crate::audio::exe_of(pid).unwrap_or_default();
                    let file = exe.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
                    let wanted = scan.exes.iter().any(|e| e.eq_ignore_ascii_case(&file));
                    scan.pids.push((pid, wanted));
                    wanted
                }
            };
            if wanted {
                let mut buf = [0u16; 512];
                let len = GetWindowTextW(w, &mut buf);
                let title = String::from_utf16_lossy(&buf[..len.clamp(0, buf.len() as i32) as usize]);
                if !title.trim().is_empty() {
                    scan.found.push(title);
                }
            }
        }
        BOOL(1)
    }

    pub fn titles_of(exes: &[&str]) -> Vec<String> {
        let mut scan = Scan {
            exes,
            pids: Vec::new(),
            found: Vec::new(),
        };
        // SAFETY: the callback only touches `scan`, which outlives the call.
        let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut scan as *mut Scan as isize)) };
        scan.found
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn titles_of(_exes: &[&str]) -> Vec<String> {
        Vec::new()
    }
}
