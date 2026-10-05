//! ASTRA's Windows layer.
//!
//! Everything that calls Win32 lives here, behind plain functions, so the app and
//! the core never touch an HWND or a Win32 struct. Non-Windows builds get inert
//! stand-ins so the workspace still type-checks on other CI machines.

pub mod agents;
pub mod autostart;
pub mod keys;
pub mod media;
pub mod notifications;
pub mod power;
pub mod secrets;
pub mod system;

/// A raw window handle passed between threads (`HWND` as an integer).
pub type RawWindow = isize;

/// Something changed in Windows that ASTRA reacts to (see `watch_system`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemEvent {
    /// "Animation effects" switched (Settings › Accessibility › Visual effects).
    Animations,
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

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::*;
