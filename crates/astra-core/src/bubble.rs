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

/// Where the drop hangs from on monitor `m`, physical pixels: its top edge —
/// or, with the taskbar docked up there, the taskbar's lower edge (the top of
/// the work area), so the Start button and the pinned apps stay clear and the
/// drop meets the maximised windows where their title bars begin.
pub fn edge_top(m: &Monitor) -> f64 {
    if m.work.top() > m.bounds.top() && m.work.top() < m.bounds.bottom() {
        m.work.top()
    } else {
        m.bounds.top()
    }
}

/// Distance of `p` below monitor `m`'s top edge, in logical pixels.
pub fn depth_below_top(m: &Monitor, p: Point) -> f64 {
    (p.y - edge_top(m)) / m.scale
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
        edge_top(m).round() as i32,
        m.bounds.width.round() as i32,
        (height * m.scale).round() as i32,
    )
}

/// How a monitor is remembered in Settings: its device path (stable across
/// boots) or, without one, its name for this session.
pub fn monitor_key(m: &Monitor) -> String {
    m.device_path.clone().unwrap_or_else(|| m.gdi_name.clone())
}

/// The monitors chosen for the notch (by key), in screen order; none chosen
/// (or none of them connected now): the primary.
pub fn chosen_monitors(monitors: &[Monitor], keys: &[String]) -> Vec<usize> {
    let chosen: Vec<usize> = (0..monitors.len())
        .filter(|&i| keys.contains(&monitor_key(&monitors[i])))
        .collect();
    if !chosen.is_empty() {
        return chosen;
    }
    monitors
        .iter()
        .position(|m| m.primary)
        .or((!monitors.is_empty()).then_some(0))
        .into_iter()
        .collect()
}

/// Where the notch lives with several chosen screens: the one under the
/// pointer if it is chosen, else where it already is, else the first chosen.
pub fn chosen_home(chosen: &[usize], under_pointer: Option<usize>, active: Option<usize>) -> Option<usize> {
    under_pointer
        .filter(|i| chosen.contains(i))
        .or(active.filter(|i| chosen.contains(i)))
        .or(chosen.first().copied())
}

/// The resting notch drawn on a monitor that does not hold the drop: its
/// window in physical pixels (x, y, width, height), the notch's outline
/// (`width`, `height`, `radius`, `ear`, logical) centred at the top.
pub fn mirror_rect(m: &Monitor, width: f64, height: f64, ear: f64) -> (i32, i32, i32, i32) {
    let w = ((width + 2.0 * ear) * m.scale).ceil();
    let h = (height * m.scale).ceil();
    let x = m.bounds.left() + (m.bounds.width - w) / 2.0;
    (x.round() as i32, edge_top(m).round() as i32, w as i32, h as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notch_can_live_on_chosen_screens() {
        let mut ms = layout();
        ms[0].gdi_name = "main".into();
        ms[1].device_path = Some("dell".into());
        let keys = |k: &[&str]| k.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(monitor_key(&ms[1]), "dell");
        assert_eq!(monitor_key(&ms[0]), "main");
        assert_eq!(chosen_monitors(&ms, &keys(&["main", "dell"])), vec![0, 1]);
        // Nothing chosen, or a monitor that is not connected: the primary.
        assert_eq!(chosen_monitors(&ms, &[]), vec![0]);
        assert_eq!(chosen_monitors(&ms, &keys(&["gone"])), vec![0]);
        assert_eq!(chosen_monitors(&[], &[]), Vec::<usize>::new());
        // It follows the pointer among the chosen ones, and stays put elsewhere.
        assert_eq!(chosen_home(&[0, 1], Some(1), Some(0)), Some(1));
        assert_eq!(chosen_home(&[0, 1], Some(2), Some(1)), Some(1));
        assert_eq!(chosen_home(&[0, 1], Some(2), None), Some(0));
        assert_eq!(chosen_home(&[1], Some(0), Some(0)), Some(1));
        assert_eq!(chosen_home(&[], Some(0), None), None);
        // The mirror: centred at the top, in the monitor's own pixels (150 %).
        assert_eq!(mirror_rect(&ms[1], 168.0, 28.0, 6.0), (2560 + 825, 0, 270, 42));
    }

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
    fn a_taskbar_docked_at_the_top_pushes_the_edge_down() {
        let mut m = mon(0.0, 0.0, 1920.0, 1080.0, 1.0, true);
        assert_eq!(edge_top(&m), 0.0);
        // Taskbar at the top: the work area starts 48 px down.
        m.work = Rect::new(0.0, 48.0, 1920.0, 1032.0);
        assert_eq!(edge_top(&m), 48.0);
        assert_eq!(surface_rect(&m, 480.0), (0, 48, 1920, 480));
        assert_eq!(mirror_rect(&m, 168.0, 28.0, 6.0).1, 48);
        // The pointer on the taskbar is above the edge: no zone; just under it, yes.
        assert_eq!(top_zone(&[m.clone()], Point::new(100.0, 20.0), 64.0), None);
        assert_eq!(top_zone(&[m.clone()], Point::new(100.0, 60.0), 64.0), Some(0));
        assert_eq!(depth_below_top(&m, Point::new(100.0, 60.0)), 12.0);
        // A work area that is the whole monitor (auto-hide), or nonsense, changes nothing.
        m.work = m.bounds;
        assert_eq!(edge_top(&m), 0.0);
        m.work = Rect::new(0.0, 2000.0, 1920.0, 10.0);
        assert_eq!(edge_top(&m), 0.0);
    }

    #[test]
    fn no_monitors_no_zone() {
        assert_eq!(top_zone(&[], Point::new(0.0, 0.0), 64.0), None);
        assert_eq!(monitor_for(&[], Point::new(0.0, 0.0)), None);
    }
}
