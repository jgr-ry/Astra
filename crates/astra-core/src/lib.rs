//! ASTRA Core — everything that does not need a window or a Windows API.
//!
//! The core owns configuration, the event bus, shared state, localisation and the
//! pure logic of the bodies (Bubble placement, snapping, springs). The Tauri app
//! and the Windows platform layer sit on top of it; the UI never talks to it
//! directly, only through the app's commands and presentation events.

pub mod bubble;
pub mod bus;
pub mod config;
pub mod geometry;
pub mod motion;
pub mod state;
pub mod tokens;
