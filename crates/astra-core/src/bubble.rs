//! Where the Bubble lives: snapping after a drag, and remembering/recovering its
//! place across restarts and monitor changes.
//!
//! Pure logic in physical pixels. The platform layer supplies the monitors; the app
//! moves the window. The Bubble's *anchor* is the centre of the collapsed bubble.

use serde::{Deserialize, Serialize};

use crate::geometry::{Point, Rect};
use crate::tokens::PhysicsTokens;

/// A monitor as the core needs it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    /// Stable identity across boots (`monitorDevicePath` on Windows), if known.
    pub device_path: Option<String>,
    /// GDI name (`\\.\DISPLAY1`): stable within a session only.
    pub gdi_name: String,
    pub primary: bool,
    /// Full bounds and work area (without the taskbar), physical pixels.
    pub bounds: Rect,
    pub work: Rect,
    /// DPI scale: 1.0 = 96 DPI, 1.5 = 144 DPI…
    pub scale: f64,
}

/// Which edge or corner the Bubble is attached to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Dock {
    Free,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Dock {
    fn from_edges(left: bool, right: bool, top: bool, bottom: bool) -> Dock {
        match (left, right, top, bottom) {
            (true, _, true, _) => Dock::TopLeft,
            (_, true, true, _) => Dock::TopRight,
            (true, _, _, true) => Dock::BottomLeft,
            (_, true, _, true) => Dock::BottomRight,
            (true, _, _, _) => Dock::Left,
            (_, true, _, _) => Dock::Right,
            (_, _, true, _) => Dock::Top,
            (_, _, _, true) => Dock::Bottom,
            _ => Dock::Free,
        }
    }

    pub fn touches_left(self) -> bool {
        matches!(self, Dock::Left | Dock::TopLeft | Dock::BottomLeft)
    }
    pub fn touches_right(self) -> bool {
        matches!(self, Dock::Right | Dock::TopRight | Dock::BottomRight)
    }
    pub fn touches_top(self) -> bool {
        matches!(self, Dock::Top | Dock::TopLeft | Dock::TopRight)
    }
    pub fn touches_bottom(self) -> bool {
        matches!(self, Dock::Bottom | Dock::BottomLeft | Dock::BottomRight)
    }
}

/// A resolved placement on the current monitor layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    pub monitor_index: usize,
    pub anchor: Point,
    pub dock: Dock,
}

/// What is written to disk. Relative coordinates survive resolution changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPlacement {
    pub device_path: Option<String>,
    pub gdi_name: String,
    pub dock: Dock,
    /// Anchor as fractions of the monitor's allowed area.
    pub fx: f64,
    pub fy: f64,
}

/// The area the anchor may occupy on a monitor: the work area minus the bubble's
/// radius and margin, so the collapsed bubble is always fully on screen.
pub fn allowed_area(m: &Monitor, t: &PhysicsTokens) -> Rect {
    m.work.inset((t.bubble.diameter / 2.0 + t.bubble.edge_margin) * m.scale)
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

/// Caps a velocity to `max` (same units).
pub fn cap_velocity(v: Point, max: f64) -> Point {
    let speed = (v.x * v.x + v.y * v.y).sqrt();
    if speed <= max || speed == 0.0 {
        v
    } else {
        Point::new(v.x * max / speed, v.y * max / speed)
    }
}

/// Where the Bubble comes to rest after being released at `release` with
/// `velocity` (physical px/s).
///
/// The release velocity is projected forward (inertia), the monitor under that
/// point is chosen, the point is kept inside the allowed area, and if it lands
/// within the snap distance of edges it is attached to them — two adjacent edges
/// make a corner. Anything else stays where it lands: free placement is allowed.
pub fn snap_target(monitors: &[Monitor], release: Point, velocity: Point, t: &PhysicsTokens) -> Option<Placement> {
    let here = monitor_for(monitors, release)?;
    let scale = monitors[here].scale;
    let v = cap_velocity(velocity, t.drag.max_release_speed * scale);
    let projected = Point::new(release.x + v.x * t.drag.inertia, release.y + v.y * t.drag.inertia);
    let index = monitor_for(monitors, projected)?;
    let m = &monitors[index];
    let area = allowed_area(m, t);
    let mut p = area.clamp(projected);

    let snap = t.bubble.snap_distance * m.scale;
    let left = p.x - area.left() < snap;
    let right = area.right() - p.x < snap;
    let top = p.y - area.top() < snap;
    let bottom = area.bottom() - p.y < snap;
    // On a tiny area both sides can be "near": prefer the closer one.
    let (left, right) = if left && right {
        (
            p.x - area.left() <= area.right() - p.x,
            p.x - area.left() > area.right() - p.x,
        )
    } else {
        (left, right)
    };
    let (top, bottom) = if top && bottom {
        (
            p.y - area.top() <= area.bottom() - p.y,
            p.y - area.top() > area.bottom() - p.y,
        )
    } else {
        (top, bottom)
    };

    let dock = Dock::from_edges(left, right, top, bottom);
    p = apply_dock(area, p, dock);
    Some(Placement {
        monitor_index: index,
        anchor: p,
        dock,
    })
}

/// Puts `p` exactly on the edges named by `dock`.
pub fn apply_dock(area: Rect, mut p: Point, dock: Dock) -> Point {
    if dock.touches_left() {
        p.x = area.left();
    }
    if dock.touches_right() {
        p.x = area.right();
    }
    if dock.touches_top() {
        p.y = area.top();
    }
    if dock.touches_bottom() {
        p.y = area.bottom();
    }
    area.clamp(p)
}

pub fn save(monitors: &[Monitor], placement: &Placement, t: &PhysicsTokens) -> Option<SavedPlacement> {
    let m = monitors.get(placement.monitor_index)?;
    let (fx, fy) = allowed_area(m, t).fraction_of(placement.anchor);
    Some(SavedPlacement {
        device_path: m.device_path.clone(),
        gdi_name: m.gdi_name.clone(),
        dock: placement.dock,
        fx,
        fy,
    })
}

/// Finds the saved monitor again — by stable device path first, then by GDI name —
/// or falls back to the primary monitor, keeping the same relative position.
pub fn restore(monitors: &[Monitor], saved: Option<&SavedPlacement>, t: &PhysicsTokens) -> Option<Placement> {
    let primary = monitors
        .iter()
        .position(|m| m.primary)
        .or(if monitors.is_empty() { None } else { Some(0) })?;
    let Some(saved) = saved else {
        return Some(default_placement(monitors, primary, t));
    };
    let by_path = saved
        .device_path
        .as_ref()
        .and_then(|path| monitors.iter().position(|m| m.device_path.as_deref() == Some(path.as_str())));
    let by_name = || {
        monitors
            .iter()
            .position(|m| m.device_path.is_none() && saved.device_path.is_none() && m.gdi_name == saved.gdi_name)
    };
    let index = by_path.or_else(by_name).unwrap_or(primary);
    let area = allowed_area(&monitors[index], t);
    let anchor = apply_dock(area, area.at_fraction(saved.fx, saved.fy), saved.dock);
    Some(Placement {
        monitor_index: index,
        anchor,
        dock: saved.dock,
    })
}

/// First run: right edge, a little above the middle of the primary monitor.
pub fn default_placement(monitors: &[Monitor], index: usize, t: &PhysicsTokens) -> Placement {
    let area = allowed_area(&monitors[index], t);
    let anchor = apply_dock(area, area.at_fraction(1.0, 0.4), Dock::Right);
    Placement {
        monitor_index: index,
        anchor,
        dock: Dock::Right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::physics;

    fn mon(x: f64, w: f64, h: f64, scale: f64, primary: bool, path: &str, name: &str) -> Monitor {
        Monitor {
            device_path: Some(path.into()),
            gdi_name: name.into(),
            primary,
            bounds: Rect::new(x, 0.0, w, h),
            work: Rect::new(x, 0.0, w, h - 48.0 * scale),
            scale,
        }
    }

    fn layout() -> Vec<Monitor> {
        vec![
            mon(0.0, 2560.0, 1440.0, 1.0, true, "path-a", r"\\.\DISPLAY1"),
            mon(2560.0, 2880.0, 1620.0, 1.5, false, "path-b", r"\\.\DISPLAY2"),
        ]
    }

    #[test]
    fn release_near_right_edge_docks_right() {
        let t = physics();
        let ms = layout();
        let p = snap_target(&ms, Point::new(2500.0, 700.0), Point::default(), t).unwrap();
        assert_eq!(p.dock, Dock::Right);
        assert_eq!(p.monitor_index, 0);
        assert_eq!(p.anchor.x, allowed_area(&ms[0], t).right());
        assert_eq!(p.anchor.y, 700.0);
    }

    #[test]
    fn release_in_the_middle_stays_free() {
        let t = physics();
        let p = snap_target(&layout(), Point::new(1280.0, 700.0), Point::default(), t).unwrap();
        assert_eq!(p.dock, Dock::Free);
        assert_eq!(p.anchor, Point::new(1280.0, 700.0));
    }

    #[test]
    fn near_two_edges_is_a_corner() {
        let t = physics();
        let p = snap_target(&layout(), Point::new(30.0, 30.0), Point::default(), t).unwrap();
        assert_eq!(p.dock, Dock::TopLeft);
    }

    #[test]
    fn a_flick_carries_it_to_the_edge() {
        let t = physics();
        // Released mid-screen moving fast to the left: inertia takes it to the edge.
        let p = snap_target(&layout(), Point::new(500.0, 700.0), Point::new(-4000.0, 0.0), t).unwrap();
        assert_eq!(p.dock, Dock::Left);
    }

    #[test]
    fn a_flick_can_cross_to_the_next_monitor_and_uses_its_scale() {
        let t = physics();
        let ms = layout();
        let p = snap_target(&ms, Point::new(2400.0, 700.0), Point::new(5000.0, 0.0), t).unwrap();
        assert_eq!(p.monitor_index, 1);
        let area = allowed_area(&ms[1], t);
        assert!(area.contains(p.anchor) || p.anchor.x == area.right() || p.anchor.y == area.bottom());
        // The inset scales with the monitor's DPI.
        assert_eq!(
            area.left() - ms[1].work.left(),
            (t.bubble.diameter / 2.0 + t.bubble.edge_margin) * 1.5
        );
    }

    #[test]
    fn released_outside_every_monitor_lands_on_the_nearest() {
        let t = physics();
        let p = snap_target(&layout(), Point::new(-500.0, -500.0), Point::default(), t).unwrap();
        assert_eq!(p.monitor_index, 0);
        assert_eq!(p.dock, Dock::TopLeft);
    }

    #[test]
    fn save_and_restore_round_trip() {
        let t = physics();
        let ms = layout();
        let placed = snap_target(&ms, Point::new(4000.0, 300.0), Point::default(), t).unwrap();
        let saved = save(&ms, &placed, t).unwrap();
        assert_eq!(restore(&ms, Some(&saved), t).unwrap(), placed);
    }

    #[test]
    fn missing_monitor_falls_back_to_primary_at_the_same_relative_place() {
        let t = physics();
        let ms = layout();
        let placed = snap_target(&ms, Point::new(5400.0, 800.0), Point::default(), t).unwrap();
        assert_eq!(placed.monitor_index, 1);
        assert_eq!(placed.dock, Dock::Right);
        let saved = save(&ms, &placed, t).unwrap();
        let only_primary = vec![ms[0].clone()];
        let back = restore(&only_primary, Some(&saved), t).unwrap();
        assert_eq!(back.monitor_index, 0);
        assert_eq!(back.dock, Dock::Right);
        assert_eq!(back.anchor.x, allowed_area(&only_primary[0], t).right());
    }

    #[test]
    fn monitor_found_by_device_path_even_if_renumbered() {
        let t = physics();
        let mut ms = layout();
        let placed = snap_target(&ms, Point::new(4000.0, 300.0), Point::default(), t).unwrap();
        let saved = save(&ms, &placed, t).unwrap();
        ms.swap(0, 1);
        ms[0].gdi_name = r"\\.\DISPLAY7".into();
        assert_eq!(restore(&ms, Some(&saved), t).unwrap().monitor_index, 0);
    }

    #[test]
    fn first_run_docks_right_on_primary() {
        let t = physics();
        let p = restore(&layout(), None, t).unwrap();
        assert_eq!(p.monitor_index, 0);
        assert_eq!(p.dock, Dock::Right);
    }

    #[test]
    fn no_monitors_no_placement() {
        assert!(restore(&[], None, physics()).is_none());
        assert!(snap_target(&[], Point::default(), Point::default(), physics()).is_none());
    }
}
