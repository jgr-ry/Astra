//! Caps Lock and Num Lock switched on or off (M-6, the quick alerts), seen
//! whichever app has the keyboard. Only the two lock lights are read — never
//! a key press, nor anything typed.
//!
//! - **Windows**: a thread of its own reads the toggle bit of
//!   `GetKeyState(VK_CAPITAL)` and `GetKeyState(VK_NUMLOCK)` every
//!   `POLL_EVERY`. `GetKeyState` answers from the calling thread's own copy
//!   of the keyboard state, which Windows keeps in step for threads that do
//!   not have the focus as they look at their message queue (on real
//!   Windows an unfocused thread sees the toggle change without ever getting
//!   the key: Wine bug 35907 has the test). So the thread has a message
//!   queue (made with `PeekMessageW` before the first reading) and empties
//!   it before each reading — it never has a window, so nothing real is in
//!   it. Why not the others:
//!   - `GetAsyncKeyState` tells whether a key is down, not whether its light
//!     is on (its low bit is "pressed since the last call", shared by every
//!     app and documented as not to be relied on);
//!   - a low-level keyboard hook (`volume_keys`) would put ASTRA on the path
//!     of every key typed on the PC, for two lights, and would still have to
//!     ask `GetKeyState` for the state (Windows changes it only after the
//!     hook has run), and miss a light changed with no key at all (an app's
//!     `SendInput`, Shift switching Caps Lock off where Windows is set so);
//!   - `AttachThreadInput` to the app in front joins its input queue to
//!     ours: a hung app could hang the reading, and the focus can move
//!     while attached.
//!
//!   Polling is cheap (two reads every 150 ms) and sees every change however
//!   it was made, at most `POLL_EVERY` late.
//! - **Linux (X11)**: the core keyboard state of `QueryPointer` on the
//!   connection the drop already has: Lock is Caps Lock, Mod2 is Num Lock
//!   (X's usual layout). Wayland lets no app read it: no alerts there.
//!
//! The first reading is where the lights are (said nothing); only a change
//! after it is told (`LockTracker`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;

/// One of the two lock keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LockKey {
    Caps,
    Num,
}

/// How often the lights are read: a switch is told at most this late.
pub const POLL_EVERY: Duration = Duration::from_millis(150);

/// Both lights as read once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Locks {
    pub caps: bool,
    pub num: bool,
}

/// What was last read, so only real changes are told.
#[derive(Debug, Default)]
pub struct LockTracker {
    last: Option<Locks>,
}

impl LockTracker {
    /// A new reading: what was switched since the last one (Caps Lock first).
    /// The first reading is where things are, with nothing to say; one that
    /// failed (`None`) changes nothing.
    pub fn read(&mut self, now: Option<Locks>) -> Vec<(LockKey, bool)> {
        let Some(now) = now else { return Vec::new() };
        let Some(before) = self.last.replace(now) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if before.caps != now.caps {
            out.push((LockKey::Caps, now.caps));
        }
        if before.num != now.num {
            out.push((LockKey::Num, now.num));
        }
        out
    }
}

/// Reading the lights; dropping it stops (the thread ends within `POLL_EVERY`).
pub struct LockWatch {
    stop: Arc<AtomicBool>,
}

impl Drop for LockWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Starts reading the lights; `on` hears each switch (key, now on). `None`
/// where they cannot be read (Wayland, another system, no thread).
pub fn watch(on: impl Fn(LockKey, bool) + Send + 'static) -> Option<LockWatch> {
    if !imp::available() {
        return None;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::Builder::new()
        .name("astra-lock-keys".into())
        .spawn(move || {
            let mut reader = imp::Reader::new();
            let mut tracker = LockTracker::default();
            while !flag.load(Ordering::Relaxed) {
                for (key, now_on) in tracker.read(reader.read()) {
                    on(key, now_on);
                }
                std::thread::sleep(POLL_EVERY);
            }
        })
        .ok()?;
    tracing::info!(target: "platform", "reading the Caps Lock and Num Lock lights");
    Some(LockWatch { stop })
}

#[cfg(windows)]
mod imp {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL, VK_NUMLOCK};
    use windows::Win32::UI::WindowsAndMessaging::{PeekMessageW, MSG, PM_NOREMOVE, PM_REMOVE};

    use super::Locks;

    pub fn available() -> bool {
        true
    }

    /// Lives on the watch's own thread (its message queue is that thread's).
    pub struct Reader;

    impl Reader {
        pub fn new() -> Reader {
            let mut msg = MSG::default();
            // SAFETY: makes this thread's message queue; `msg` is ours.
            let _ = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE) };
            Reader
        }

        pub fn read(&mut self) -> Option<Locks> {
            let mut msg = MSG::default();
            // SAFETY: empties this thread's own queue (it has no window, so
            // nothing in it is anyone's); lets Windows bring this thread's
            // copy of the keyboard state up to date before it is read.
            unsafe { while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {} }
            // SAFETY: plain reads of this thread's keyboard state.
            let (caps, num) = unsafe { (GetKeyState(i32::from(VK_CAPITAL.0)), GetKeyState(i32::from(VK_NUMLOCK.0))) };
            Some(Locks {
                caps: caps & 1 != 0,
                num: num & 1 != 0,
            })
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::Locks;

    pub fn available() -> bool {
        !crate::linux::wayland_session()
    }

    pub struct Reader;

    impl Reader {
        pub fn new() -> Reader {
            Reader
        }

        pub fn read(&mut self) -> Option<Locks> {
            crate::linux::lock_lights().map(|(caps, num)| Locks { caps, num })
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::Locks;

    pub fn available() -> bool {
        false
    }

    pub struct Reader;

    impl Reader {
        pub fn new() -> Reader {
            Reader
        }

        pub fn read(&mut self) -> Option<Locks> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFF: Locks = Locks { caps: false, num: false };

    #[test]
    fn the_first_reading_is_never_a_change() {
        let mut t = LockTracker::default();
        // ASTRA starts with Num Lock on (as most desktops boot): nothing said.
        assert!(t.read(Some(Locks { caps: false, num: true })).is_empty());
        assert!(t.read(Some(Locks { caps: false, num: true })).is_empty());
        // Caps Lock switched on, then off.
        assert_eq!(t.read(Some(Locks { caps: true, num: true })), vec![(LockKey::Caps, true)]);
        assert_eq!(t.read(Some(Locks { caps: false, num: true })), vec![(LockKey::Caps, false)]);
        assert_eq!(t.read(Some(OFF)), vec![(LockKey::Num, false)]);
    }

    #[test]
    fn a_failed_reading_changes_nothing_and_both_can_switch_at_once() {
        let mut t = LockTracker::default();
        assert!(t.read(None).is_empty(), "nothing read yet");
        assert!(t.read(Some(OFF)).is_empty(), "this is the first reading");
        assert!(t.read(None).is_empty());
        assert_eq!(
            t.read(Some(Locks { caps: true, num: true })),
            vec![(LockKey::Caps, true), (LockKey::Num, true)]
        );
        // A reading lost meanwhile: the next good one is compared with the last good one.
        assert!(t.read(None).is_empty());
        assert!(t.read(Some(Locks { caps: true, num: true })).is_empty());
    }
}
