//! The text selected in the app in front, for the palette's actions with it
//! (ADR 0022), and pasting an answer back over it.
//!
//! - **Windows**: UI Automation — the element with the keyboard, its text
//!   (`TextPattern`, on it or on the document it is in), and the selection's
//!   ranges. Read once, when the user presses the palette's shortcut, before
//!   ASTRA takes the keyboard. Never from a password field, never from ASTRA
//!   itself, and never by pressing Ctrl+C in the user's app. Pasting back is
//!   the clipboard and Ctrl+V into the same window, only when it is still the
//!   one in front (or ASTRA may hand it the keyboard back).
//! - **Linux**: the PRIMARY selection (the text last selected anywhere), read
//!   with `wl-paste` or `xclip`/`xsel`; nothing is pasted back.
//!
//! The text never leaves this function on its own: what the AI gets is up to
//! the user's next click.

use crate::RawWindow;

/// What was selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selected {
    pub text: String,
    /// More was selected than was asked for: the rest was left out.
    pub cut: bool,
    /// Windows: the window it was selected in and its process, to paste back.
    pub window: Option<(RawWindow, u32)>,
}

/// The text selected in the app in front, at most `max` characters. Calls
/// `captured` once what is in front is pinned down (ASTRA may take the
/// keyboard after that without changing the answer), or after a moment if
/// the app is slow to say; then waits a little longer for the text itself.
/// Blocking: call it off the UI thread.
pub fn read(max: usize, captured: &mut dyn FnMut()) -> Option<Selected> {
    imp::read(max, captured)
}

/// Gets ready to read (Windows: UI Automation loaded on its own thread), so
/// the first press of the shortcut is as quick as the next ones.
pub fn prepare() {
    imp::prepare()
}

/// Pastes the clipboard into `window` (Ctrl+V), giving it the keyboard back
/// first if ASTRA has it; false when that window is gone, belongs to another
/// process now, cannot be brought back, or a key is still held down.
pub fn paste_into(window: RawWindow, pid: u32) -> bool {
    imp::paste_into(window, pid)
}

/// The first `max` characters of `text`, and whether anything was left out.
pub fn clip(text: &str, max: usize) -> (String, bool) {
    match text.char_indices().nth(max) {
        Some((i, _)) => (text[..i].to_string(), true),
        None => (text.to_string(), false),
    }
}

/// What came back is something to act on: not empty, not only spaces.
fn worth_it(text: &str) -> bool {
    !text.trim().is_empty()
}

#[cfg(windows)]
mod imp {
    use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use windows::core::Interface;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::UI::Accessibility::{
        CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern, UIA_TextPatternId,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY,
        VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow};

    use super::{clip, worth_it, Selected};
    use crate::RawWindow;

    /// How long the drop waits for the app in front to be pinned down before
    /// it opens anyway (an app that does not answer never holds it up).
    const CAPTURE_WAIT: Duration = Duration::from_millis(150);
    /// How long the text itself may take after that.
    const TEXT_WAIT: Duration = Duration::from_millis(1500);
    /// Levels looked up from the element with the keyboard for the text it
    /// is in (a link or a button inside a web page: the page).
    const UP: usize = 6;

    struct Job {
        max: usize,
        captured: SyncSender<()>,
        reply: SyncSender<Option<(String, bool)>>,
    }

    /// One thread keeps UI Automation (COM, multithreaded) for every read.
    fn worker() -> Option<Sender<Job>> {
        static WORKER: OnceLock<Option<Mutex<Sender<Job>>>> = OnceLock::new();
        WORKER
            .get_or_init(|| {
                let (tx, rx) = mpsc::channel::<Job>();
                std::thread::Builder::new()
                    .name("astra-selection".into())
                    .spawn(move || serve(rx))
                    .ok()?;
                Some(Mutex::new(tx))
            })
            .as_ref()
            .and_then(|m| m.lock().ok().map(|s| s.clone()))
    }

    pub fn prepare() {
        let _ = worker();
    }

    fn serve(rx: Receiver<Job>) {
        // SAFETY: COM for this thread, for its whole life.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // SAFETY: an in-process COM object, used on this thread only.
        let uia: Option<IUIAutomation> = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.ok();
        if let Some(two) = uia.as_ref().and_then(|u| u.cast::<IUIAutomation2>().ok()) {
            // An app that does not answer holds the next read up for a second at most.
            // SAFETY: plain setters on the object above.
            unsafe {
                let _ = two.SetConnectionTimeout(500);
                let _ = two.SetTransactionTimeout(1000);
            }
        }
        for job in rx {
            let answer = match &uia {
                Some(uia) => selected(uia, job.max, &job.captured),
                None => {
                    let _ = job.captured.send(());
                    None
                }
            };
            let _ = job.reply.send(answer);
        }
    }

    /// The element's text, or that of the nearest element above it that has one.
    fn text_pattern(uia: &IUIAutomation, el: &IUIAutomationElement) -> Option<IUIAutomationTextPattern> {
        // SAFETY: COM calls on live objects of this thread; every result is checked.
        unsafe {
            let walker = uia.ControlViewWalker().ok()?;
            let mut at = el.clone();
            for _ in 0..UP {
                if let Ok(p) = at.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
                    return Some(p);
                }
                at = walker.GetParentElement(&at).ok()?;
            }
            None
        }
    }

    fn selected(uia: &IUIAutomation, max: usize, captured: &SyncSender<()>) -> Option<(String, bool)> {
        // SAFETY: COM calls on live objects of this thread; every result is checked.
        unsafe {
            let focused = uia.GetFocusedElement();
            // What has the keyboard is known: ASTRA may take it now.
            let _ = captured.send(());
            let el = focused.ok()?;
            if el.CurrentProcessId().ok()? as u32 == std::process::id() {
                return None;
            }
            // A password field is never read (nor is one that cannot say whether it is).
            if el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(true) {
                return None;
            }
            let ranges = text_pattern(uia, &el)?.GetSelection().ok()?;
            let mut text = String::new();
            for i in 0..ranges.Length().ok()?.min(64) {
                let left = max.saturating_sub(text.chars().count());
                if left == 0 {
                    break;
                }
                let Ok(range) = ranges.GetElement(i) else { continue };
                // One more than room is left for: says whether there was more.
                let Ok(part) = range.GetText(i32::try_from(left + 1).unwrap_or(i32::MAX)) else {
                    continue;
                };
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&part.to_string());
            }
            let (text, cut) = clip(&text.replace("\r\n", "\n"), max);
            worth_it(&text).then_some((text, cut))
        }
    }

    fn owner(h: HWND) -> u32 {
        let mut pid = 0u32;
        // SAFETY: a plain query; `pid` is written by the call.
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid
    }

    pub fn read(max: usize, captured: &mut dyn FnMut()) -> Option<Selected> {
        // SAFETY: a plain query.
        let front = unsafe { GetForegroundWindow() };
        let pid = owner(front);
        if front.0.is_null() || pid == std::process::id() {
            captured();
            return None;
        }
        let Some(worker) = worker() else {
            captured();
            return None;
        };
        let (captured_tx, captured_rx) = mpsc::sync_channel(1);
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        let sent = worker.send(Job {
            max,
            captured: captured_tx,
            reply: reply_tx,
        });
        if sent.is_err() {
            captured();
            return None;
        }
        let _ = captured_rx.recv_timeout(CAPTURE_WAIT);
        captured();
        let (text, cut) = reply_rx.recv_timeout(TEXT_WAIT).ok().flatten()?;
        Some(Selected {
            text,
            cut,
            window: Some((front.0 as RawWindow, pid)),
        })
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

    /// Waits until `ok` holds, at most `max`; whether it did.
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

    pub fn paste_into(window: RawWindow, pid: u32) -> bool {
        let h = HWND(window as *mut _);
        // SAFETY: plain window queries and calls; the handle is checked first.
        unsafe {
            // A handle kept for a while may belong to a closed window, or to
            // another one since: only the same window of the same app.
            if !IsWindow(Some(h)).as_bool() || owner(h) != pid {
                return false;
            }
            if GetForegroundWindow() != h {
                let _ = SetForegroundWindow(h);
                if !wait_for(Duration::from_millis(500), || GetForegroundWindow() == h) {
                    return false;
                }
                // The window puts the keyboard back in the field it was in.
                std::thread::sleep(Duration::from_millis(80));
            }
            // A key still held would turn Ctrl+V into another shortcut.
            if !wait_for(Duration::from_millis(400), || {
                ![VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(held)
            }) {
                return false;
            }
            // Still the one in front (the wait above may have let the user move on).
            if GetForegroundWindow() != h {
                return false;
            }
            let keys = [
                key(VK_CONTROL, false),
                key(VK_V, false),
                key(VK_V, true),
                key(VK_CONTROL, true),
            ];
            SendInput(&keys, std::mem::size_of::<INPUT>() as i32) == keys.len() as u32
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::io::Read;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;

    use super::{clip, worth_it, Selected};
    use crate::RawWindow;

    /// The program that owns the selection may be slow to hand it over.
    const WAIT: Duration = Duration::from_millis(700);

    fn which(program: &str) -> Option<PathBuf> {
        std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|d| d.join(program)).find(|p| p.is_file()))
    }

    fn tool() -> Option<(&'static str, &'static [&'static str])> {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() && which("wl-paste").is_some() {
            return Some(("wl-paste", &["--primary", "--no-newline", "--type", "text"]));
        }
        if std::env::var_os("DISPLAY").is_some() {
            if which("xclip").is_some() {
                return Some(("xclip", &["-o", "-selection", "primary"]));
            }
            if which("xsel").is_some() {
                return Some(("xsel", &["--primary", "--output"]));
            }
        }
        None
    }

    pub fn read(max: usize, captured: &mut dyn FnMut()) -> Option<Selected> {
        // PRIMARY does not move with the keyboard: nothing to pin down first.
        captured();
        let (program, args) = tool()?;
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let out = child.stdout.take()?;
        // UTF-8 takes at most four bytes a character.
        let room = (max.saturating_add(1)).saturating_mul(4) as u64;
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("astra-selection".into()).spawn(move || {
            let mut bytes = Vec::new();
            let _ = out.take(room).read_to_end(&mut bytes);
            let _ = tx.send(bytes);
        });
        let bytes = rx.recv_timeout(WAIT).ok();
        let _ = child.kill();
        crate::reap(child);
        let text = String::from_utf8_lossy(&bytes?).replace("\r\n", "\n");
        let (text, cut) = clip(&text, max);
        worth_it(&text).then_some(Selected { text, cut, window: None })
    }

    pub fn paste_into(_window: RawWindow, _pid: u32) -> bool {
        false
    }

    pub fn prepare() {}
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::Selected;
    use crate::RawWindow;

    pub fn read(_max: usize, captured: &mut dyn FnMut()) -> Option<Selected> {
        captured();
        None
    }

    pub fn paste_into(_window: RawWindow, _pid: u32) -> bool {
        false
    }

    pub fn prepare() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_selections_are_cut_by_characters_and_say_so() {
        assert_eq!(clip("hola", 10), ("hola".to_string(), false));
        assert_eq!(clip("hola", 4), ("hola".to_string(), false));
        assert_eq!(clip("añoñaño", 3), ("año".to_string(), true));
        assert_eq!(clip("", 3), (String::new(), false));
        assert!(!worth_it("  \n\t"));
        assert!(worth_it(" x "));
    }
}
