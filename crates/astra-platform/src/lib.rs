//! ASTRA's Windows layer.
//!
//! Everything that calls Win32 lives here, behind plain functions, so the app and
//! the core never touch an HWND or a Win32 struct. Non-Windows builds get inert
//! stand-ins so the workspace still type-checks on other CI machines.

pub mod agents;
pub mod autostart;
pub mod keys;
pub mod media;
pub mod secrets;
pub mod system;

/// A raw window handle passed between threads (`HWND` as an integer).
pub type RawWindow = isize;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::*;
