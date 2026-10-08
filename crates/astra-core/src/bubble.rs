//! Where the drop lives: the top edge of whichever monitor the pointer is near.
//!
//! The drop has no fixed place (ADR 0004): it follows the pointer along the top
//! edge of any monitor and opens where it is clicked. This module answers the two
//! geometric questions the driver asks every tick, in physical pixels: which
//! monitor's top edge is the pointer near, and how far below that edge is it.

use serde::{Deserialize, Serialize};

use crate::geometry::{Point, Rect};

/// A monitor as the core needs it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    /// Stable identity across boots (`monitorDevicePath` on Windows), if known.
    pub device_path: Option<String>,
    /// GDI name (`\\.\DISPLAY1`): stable within a session only.
    pub gdi_name: String,
    /// The monitor's own name ("DELL U2720Q"), when the system gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub primary: bool,
    /// Full bounds and work area (without the taskbar), physical pixels.
    pub bounds: Rect,
    pub work: Rect,
    /// DPI scale: 1.0 = 96 DPI, 1.5 = 144 DPI…
    pub scale: f64,
}

/// The monitor that contains `p`, or the nearest one.
pub fn monitor_for(monitors: &[Monitor], p: Point) -> Option<usize> {
    if let Some(i) = monitors.iter().position(|m| m.bounds.contains(p)) {
        return Some(i);
    }
    monitors
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.bounds.distance_to(p).total_cmp(&b.bounds.distance_to(p)))
        .map(|(i, _)| i)
}

/// Distance of `p` below monitor `m`'s top edge, in logical pixels.
pub fn depth_below_top(m: &Monitor, p: Point) -> f64 {
    (p.y - m.bounds.top()) / m.scale
}

/// The monitor whose top edge the pointer is within `depth` logical pixels of.
///
/// Only the monitor that contains the pointer counts: in a stacked layout the
/// bottom edge of the upper monitor is not "the top" of anything.
pub fn top_zone(monitors: &[Monitor], p: Point, depth: f64) -> Option<usize> {
    let i = monitors.iter().position(|m| m.bounds.contains(p))?;
    let d = depth_below_top(&monitors[i], p);
    (d >= 0.0 && d <= depth).then_some(i)
}

/// The surface window for monitor `m`: its full width, `height` logical pixels
/// tall, hanging from its top edge. Physical pixels: (x, y, width, height).
pub fn surface_rect(m: &Monitor, height: f64) -> (i32, i32, i32, i32) {
    (
        m.bounds.left().round() as i32,
        m.bounds.top().round() as i32,
        m.bounds.width.round() as i32,
        (height * m.scale).round() as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(x: f64, y: f64, w: f64, h: f64, scale: f64, primary: bool) -> Monitor {
        Monitor {
            device_path: None,
            gdi_name: format!("m{x}"),
            name: None,
            primary,
            bounds: Rect::new(x, y, w, h),
            work: Rect::new(x, y, w, h - 48.0),
            scale,
        }
    }

    /// The development PC: 2560×1440 primary with 1920×1080 at 150 % to its
    /// right, plus a monitor stacked below the primary for the edge cases.
    fn layout() -> Vec<Monitor> {
        vec![
            mon(0.0, 0.0, 2560.0, 1440.0, 1.0, true),
            mon(2560.0, 0.0, 1920.0, 1080.0, 1.5, false),
            mon(0.0, 1440.0, 1920.0, 1080.0, 1.0, false),
        ]
    }

    #[test]
    fn near_the_top_of_any_monitor() {
        let ms = layout();
        assert_eq!(top_zone(&ms, Point::new(100.0, 10.0), 64.0), Some(0));
        assert_eq!(top_zone(&ms, Point::new(3000.0, 10.0), 64.0), Some(1));
        assert_eq!(top_zone(&ms, Point::new(100.0, 1450.0), 64.0), Some(2));
    }

    #[test]
    fn depth_is_logical() {
        let ms = layout();
        // 90 physical px on a 150 % monitor is 60 logical: inside a 64 zone.
        assert_eq!(top_zone(&ms, Point::new(3000.0, 90.0), 64.0), Some(1));
        // 90 physical px at 100 % is 90 logical: outside.
        assert_eq!(top_zone(&ms, Point::new(100.0, 90.0), 64.0), None);
    }

    #[test]
    fn bottom_of_the_upper_monitor_is_not_a_top() {
        let ms = layout();
        assert_eq!(top_zone(&ms, Point::new(100.0, 1430.0), 64.0), None);
    }

    #[test]
    fn surface_spans_the_monitor_width() {
        let ms = layout();
        assert_eq!(surface_rect(&ms[1], 360.0), (2560, 0, 1920, 540));
    }

    #[test]
    fn monitor_for_falls_back_to_nearest() {
        assert_eq!(monitor_for(&layout(), Point::new(-500.0, -500.0)), Some(0));
        assert_eq!(monitor_for(&layout(), Point::new(3000.0, 10.0)), Some(1));
    }

    #[test]
    fn no_monitors_no_zone() {
        assert_eq!(top_zone(&[], Point::new(0.0, 0.0), 64.0), None);
        assert_eq!(monitor_for(&[], Point::new(0.0, 0.0)), None);
    }
}
