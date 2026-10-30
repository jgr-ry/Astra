//! ASTRA's platform layer: Windows, and Linux in beta.
//!
//! Everything that calls Win32 (or X11, D-Bus, /sys on Linux) lives here, behind
//! plain functions, so the app and the core never touch an HWND or a Win32
//! struct. Other systems get inert stand-ins so the workspace still type-checks.

pub mod agents;
pub mod audio;
pub mod autostart;
pub mod bluetooth;
pub mod capture;
pub mod certificate;
pub mod desktop;
pub mod folders;
pub mod idle;
pub mod inuse;
pub mod keys;
pub mod look;
pub mod media;
pub mod mic;
pub mod mirror;
pub mod notifications;
pub mod ocr;
pub mod open;
pub mod os;
pub mod power;
pub mod secrets;
pub mod selection;
pub mod system;

/// A raw window handle passed between threads (`HWND` as an integer; unused on Linux).
pub type RawWindow = isize;

/// Something changed in Windows that ASTRA reacts to (see `watch_system`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemEvent {
    /// "Animation effects" switched (Settings › Accessibility › Visual effects).
    Animations,
    /// Text size, contrast theme, transparency effects or the accent colour
    /// changed (see `look`).
    Look,
    /// Display language or regional formats changed.
    Locale,
    /// The PC is going to sleep / came back.
    Suspend,
    Resume,
    /// The session was locked / unlocked.
    Lock,
    Unlock,
    /// Plugged in or unplugged, battery level, or energy saver changed.
    Power,
}

/// What the drop finds under the pointer at the top edge (`edge_hit`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EdgeHit {
    /// A minimise / maximise / close / help button of the window the user sees
    /// there: the drop stays away so it remains clickable.
    pub caption_button: bool,
    /// That window's frame reaches the top edge of its monitor (maximised,
    /// snapped to the top, borderless): its tabs and title bar start right at
    /// the edge, where the drop lives.
    pub flush_top: bool,
}

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;
#[cfg(windows)]
mod winrt;

#[cfg(not(windows))]
mod stub;
#[cfg(not(any(windows, target_os = "linux")))]
pub use stub::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

/// Waits for a started program on a thread of its own, so it does not stay
/// behind as a zombie (Linux) once it exits; nothing waits for it here.
pub(crate) fn reap(mut child: std::process::Child) {
    let _ = std::thread::Builder::new().name("astra-reap".into()).spawn(move || {
        let _ = child.wait();
    });
}

/// Windows: keeps the process's multithreaded COM apartment alive, so a
/// thread that never set up COM (a Tauri command off the main thread) can
/// still ask WinRT (`ToastNotificationManager`, the notification listener).
pub fn keep_mta() {
    #[cfg(windows)]
    {
        static DONE: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        DONE.get_or_init(|| {
            // SAFETY: plain call; the cookie is kept for the life of the process.
            if let Err(err) = unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() } {
                tracing::warn!(target: "windows", %err, "no process-wide COM apartment");
            }
        });
    }
}

/// Can ASTRA follow the pointer anywhere on screen? Always on Windows; on
/// Linux only in an X11 session.
#[cfg(windows)]
pub fn global_pointer() -> bool {
    true
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn global_pointer() -> bool {
    false
}
