//! Inert stand-ins for non-Windows builds. Linux (`linux.rs`) replaces the ones it
//! can do; the rest stay inert there too.

// Linux shadows some of these with real ones.
#![cfg_attr(target_os = "linux", allow(dead_code))]

use astra_core::bubble::Monitor;
use astra_core::geometry::{Point, Rect};

use crate::RawWindow;

pub fn monitors() -> Vec<Monitor> {
    vec![Monitor {
        device_path: None,
        gdi_name: "stub".into(),
        name: None,
        primary: true,
        bounds: Rect::new(0.0, 0.0, 1920.0, 1080.0),
        work: Rect::new(0.0, 0.0, 1920.0, 1040.0),
        scale: 1.0,
    }]
}
pub fn cursor() -> Option<Point> {
    None
}
pub fn primary_button_down() -> bool {
    false
}
pub fn edge_hit(_own_window: RawWindow, _p: Point, _monitor_top: f64) -> crate::EdgeHit {
    crate::EdgeHit::default()
}
pub fn input_style_in_place(_w: RawWindow, _through: bool) -> bool {
    true
}
pub fn window_shown(_w: RawWindow) -> bool {
    false
}
pub fn primary_button() -> (bool, bool) {
    (false, false)
}
pub fn set_click_through(_w: RawWindow, _through: bool) {}
pub fn make_non_activating(_w: RawWindow) {}
pub fn set_focusable(_w: RawWindow, _focusable: bool) {}
pub fn unblock_webview_drops(_w: RawWindow) {}
pub fn move_window(_w: RawWindow, _x: i32, _y: i32) {}
pub fn place_window(_w: RawWindow, _x: i32, _y: i32, _width: i32, _height: i32) {}
pub fn show_window(_w: RawWindow) {}
pub fn hide_window(_w: RawWindow) {}
pub fn raise_over_fullscreen(_w: RawWindow, _on: bool) {}
pub fn wait_for_vblank() -> bool {
    false
}
pub fn fullscreen_on(_monitor: Rect, _own_window: RawWindow) -> bool {
    false
}
pub fn ui_languages() -> Vec<String> {
    Vec::new()
}
pub fn region_locale() -> String {
    String::new()
}
pub fn animations_enabled() -> bool {
    true
}
pub fn watch_window(_w: RawWindow, _on_display_change: fn(), _on_press: fn()) {}
pub fn watch_system(_w: RawWindow, _on_event: fn(crate::SystemEvent)) {}
pub fn primary_presses() -> u64 {
    0
}
pub fn set_button_events(_w: RawWindow, _on: bool) -> bool {
    false
}
pub fn register_hotkey(_w: RawWindow, _id: i32, _shortcut: &str, _on_hotkey: fn(i32)) -> bool {
    false
}
pub fn unregister_hotkey(_w: RawWindow, _id: i32) {}
pub fn watch_clipboard(_w: RawWindow, _on_text: fn(String)) -> bool {
    false
}
pub fn unwatch_clipboard(_w: RawWindow) {}
pub fn watch_clipboard_images(_w: RawWindow, _on_image: fn(crate::ClipImage)) -> bool {
    false
}
pub fn write_clipboard_image(_w: RawWindow, _width: u32, _height: u32, _rgba: &[u8]) -> bool {
    false
}
pub fn write_clipboard(_w: RawWindow, _text: &str) -> bool {
    false
}
pub fn write_clipboard_private(_w: RawWindow, _text: &str) -> Option<u32> {
    None
}
pub fn clear_clipboard_if(_w: RawWindow, _sequence: u32) -> bool {
    false
}
pub fn clipboard_text() -> Option<String> {
    None
}
