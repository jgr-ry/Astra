//! The call going on, from the island's call page: its app's window brought
//! forward ("Abrir") and, where the app has a shortcut for it, the call hung
//! up ("Colgar") — `astra_core::call_controls` decides which apps and keys.
//!
//! - **Windows**: the program's visible top-level windows (`EnumWindows`,
//!   the same file as the call's, or the same Store package), brought forward
//!   with `SetForegroundWindow` — allowed right after the click on the island
//!   (the last input was ASTRA's); where Windows still refuses, through the
//!   window in front's input queue (`AttachThreadInput`) for that one call.
//!   The shortcut goes with `SendInput`, only once that very window is in
//!   front, no key is held and its program is still Teams or Zoom: never to
//!   another app, never from a name.
//! - **Linux**: not offered (the page shows only the mute).

use astra_core::call_controls::Target;
use serde::Serialize;

/// What "Colgar" did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HangUpOutcome {
    /// The app's shortcut was pressed in its call window.
    Sent,
    /// It could not be pressed (no call window, Windows refused): the app's
    /// window was brought forward instead, to hang up there.
    Opened,
    /// No window of the app was found.
    NotFound,
}

/// Brings the call's app forward. Whether a window of it is now in front.
pub fn focus(target: &Target) -> bool {
    target.is_known() && imp::focus(target)
}

/// Hangs the call up with its app's own shortcut (Teams, Zoom); else brings
/// the app forward.
pub fn hang_up(target: &Target) -> HangUpOutcome {
    if !target.is_known() {
        return HangUpOutcome::NotFound;
    }
    imp::hang_up(target)
}

#[cfg(windows)]
mod imp {
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    use astra_core::call_controls::{hang_up_window, CallApp, Chord, Target};
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY,
        VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowTextLengthW,
        GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PeekMessageW, SetForegroundWindow, ShowWindow, GW_OWNER,
        MSG, PM_NOREMOVE, SW_RESTORE,
    };

    use super::HangUpOutcome;
    use crate::audio::exe_of;

    /// One of the app's windows.
    struct Win {
        hwnd: HWND,
        pid: u32,
        exe: String,
        class: String,
    }

    struct Search<'a> {
        target: &'a Target,
        exes: HashMap<u32, Option<String>>,
        found: Vec<Win>,
    }

    fn owner(h: HWND) -> u32 {
        let mut pid = 0u32;
        // SAFETY: a plain query; `pid` is written by the call.
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid
    }

    fn cloaked(h: HWND) -> bool {
        let mut value = 0u32;
        // SAFETY: a DWORD-sized attribute into a DWORD.
        unsafe {
            DwmGetWindowAttribute(
                h,
                DWMWA_CLOAKED,
                (&mut value as *mut u32).cast(),
                std::mem::size_of::<u32>() as u32,
            )
            .is_ok()
                && value != 0
        }
    }

    fn class_of(h: HWND) -> String {
        let mut buf = [0u16; 256];
        // SAFETY: the buffer's length is passed with it.
        let n = unsafe { GetClassNameW(h, &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` is the `Search` `windows_of` passes, alive for the whole walk.
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        // SAFETY: plain queries on a window Windows just handed over.
        let shown = unsafe {
            IsWindowVisible(hwnd).as_bool()
                && !GetWindow(hwnd, GW_OWNER).map(|h| !h.is_invalid()).unwrap_or(false)
                && GetWindowTextLengthW(hwnd) > 0
        };
        if !shown || cloaked(hwnd) {
            return BOOL(1);
        }
        let pid = owner(hwnd);
        let exe = search.exes.entry(pid).or_insert_with(|| exe_of(pid)).clone();
        if let Some(exe) = exe.filter(|e| search.target.matches(e)) {
            search.found.push(Win {
                hwnd,
                pid,
                exe,
                class: class_of(hwnd),
            });
        }
        BOOL(1)
    }

    /// The program's visible top-level windows, the one on top first.
    fn windows_of(target: &Target) -> Vec<Win> {
        let mut search = Search {
            target,
            exes: HashMap::new(),
            found: Vec::new(),
        };
        // SAFETY: the callback only uses `search` through the pointer, during the call.
        unsafe {
            let _ = EnumWindows(Some(each), LPARAM(&mut search as *mut Search as isize));
        }
        search.found
    }

    fn wait_for(max: Duration, ok: impl Fn() -> bool) -> bool {
        let until = Instant::now() + max;
        while !ok() {
            if Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }

    fn in_front(h: HWND) -> bool {
        // SAFETY: a plain query.
        unsafe { GetForegroundWindow() == h }
    }

    /// Brings `w` forward (restored if minimised). Whether it is in front.
    fn bring_forward(w: &Win) -> bool {
        let h = w.hwnd;
        // SAFETY: plain window calls on a handle checked to be that program's window.
        unsafe {
            if !IsWindow(Some(h)).as_bool() || owner(h) != w.pid {
                return false;
            }
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            if SetForegroundWindow(h).as_bool() && wait_for(Duration::from_millis(300), || in_front(h)) {
                return true;
            }
            // Windows refused (the click on the island no longer counts as
            // the last input): join the input queue of the window in front for
            // this call only, as an app the user is in may hand the keyboard on.
            let front = GetForegroundWindow();
            let theirs = GetWindowThreadProcessId(front, None);
            let ours = GetCurrentThreadId();
            if theirs != 0 && theirs != ours {
                // AttachThreadInput needs a message queue on this thread: one is
                // made by looking at it.
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                if AttachThreadInput(ours, theirs, true).as_bool() {
                    let _ = BringWindowToTop(h);
                    let _ = SetForegroundWindow(h);
                    let _ = AttachThreadInput(ours, theirs, false);
                }
            }
            wait_for(Duration::from_millis(300), || in_front(h))
        }
    }

    pub fn focus(target: &Target) -> bool {
        let wins = windows_of(target);
        let ok = wins.first().is_some_and(bring_forward);
        tracing::info!(target: "core", windows = wins.len(), ok, "call app brought forward");
        ok
    }

    fn held(vk: VIRTUAL_KEY) -> bool {
        // SAFETY: a plain query of the physical key.
        (unsafe { GetAsyncKeyState(i32::from(vk.0)) } as u16 & 0x8000) != 0
    }

    fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    /// Presses `chord` in `w`, once it is in front and nothing else is held.
    fn press(w: &Win, target: &Target, chord: Chord) -> bool {
        if !bring_forward(w) {
            return false;
        }
        // The window puts the keyboard back where it was.
        std::thread::sleep(Duration::from_millis(80));
        if !wait_for(Duration::from_millis(400), || {
            ![VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(held)
        }) {
            return false;
        }
        // Still that window of that program in front (the user may have moved
        // on; a process id may have been given to another program).
        if !in_front(w.hwnd) || owner(w.hwnd) != w.pid || !exe_of(w.pid).is_some_and(|e| target.matches(&e)) {
            return false;
        }
        let mods: Vec<VIRTUAL_KEY> = [(chord.ctrl, VK_CONTROL), (chord.shift, VK_SHIFT), (chord.alt, VK_MENU)]
            .into_iter()
            .filter_map(|(on, vk)| on.then_some(vk))
            .collect();
        let letter = VIRTUAL_KEY(chord.key.to_ascii_uppercase() as u16);
        let mut keys: Vec<INPUT> = mods.iter().map(|&m| key(m, false)).collect();
        keys.push(key(letter, false));
        keys.push(key(letter, true));
        keys.extend(mods.iter().rev().map(|&m| key(m, true)));
        // SAFETY: a slice of fully built keyboard inputs.
        unsafe { SendInput(&keys, std::mem::size_of::<INPUT>() as i32) == keys.len() as u32 }
    }

    pub fn hang_up(target: &Target) -> HangUpOutcome {
        let wins = windows_of(target);
        let Some(top) = wins.first() else {
            return HangUpOutcome::NotFound;
        };
        // What the window's own program is decides, never the name asked for.
        let app = CallApp::of_program(&top.exe);
        let chosen = app.hang_up().and_then(|(chord, _)| {
            let of_app: Vec<(usize, String)> = wins
                .iter()
                .enumerate()
                .filter(|(_, w)| CallApp::of_program(&w.exe) == app)
                .map(|(i, w)| (i, w.class.clone()))
                .collect();
            hang_up_window(app, &of_app).map(|i| (i, chord))
        });
        let outcome = match chosen {
            Some((i, chord)) if press(&wins[i], target, chord) => HangUpOutcome::Sent,
            _ => {
                let _ = bring_forward(top);
                HangUpOutcome::Opened
            }
        };
        tracing::info!(target: "core", app = ?app, outcome = ?outcome, "call hang-up");
        outcome
    }
}

#[cfg(not(windows))]
mod imp {
    use astra_core::call_controls::Target;

    use super::HangUpOutcome;

    pub fn focus(_target: &Target) -> bool {
        false
    }

    pub fn hang_up(_target: &Target) -> HangUpOutcome {
        HangUpOutcome::NotFound
    }
}
