//! Where the Bubble lives: a drop hanging from the **top edge** of a monitor.
//!
//! The drop can be dragged along the top edge (and onto another monitor's top
//! edge); released, it glides with its own inertia and settles, drawn to the
//! centre when it lands close to it. Its place is remembered across restarts and
//! recovered when monitors change.
//!
//! Pure logic in physical pixels. The platform layer supplies the monitors; the
//! app moves the window. The *anchor* is the point on the top edge the drop hangs
//! from: `(x, monitor.bounds.top)`.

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

/// A resolved placement on the current monitor layout.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    pub monitor_index: usize,
    /// Anchor x in physical screen pixels; the anchor's y is the monitor's top.
    pub x: f64,
}

impl Placement {
    pub fn anchor(&self, monitors: &[Monitor]) -> Point {
        let top = monitors.get(self.monitor_index).map(|m| m.bounds.top()).unwrap_or(0.0);
        Point::new(self.x, top)
    }
}

/// What is written to disk. A fraction survives resolution changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPlacement {
    pub device_path: Option<String>,
    pub gdi_name: String,
    /// Anchor as a fraction of the monitor's track (0 = leftmost, 1 = rightmost).
    pub fx: f64,
}

/// The horizontal range the anchor may occupy on a monitor's top edge.
pub fn track(m: &Monitor, t: &PhysicsTokens) -> (f64, f64) {
    let margin = t.bubble.side_margin * m.scale;
    let (l, r) = (m.bounds.left() + margin, m.bounds.right() - margin);
    if l <= r {
        (l, r)
    } else {
        let c = m.bounds.center().x;
        (c, c)
    }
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

/// Caps a speed to `max` (same units), keeping its sign.
pub fn cap_speed(v: f64, max: f64) -> f64 {
    v.clamp(-max, max)
}

/// Keeps `x` on monitor `index`'s track, drawn to the centre when close to it.
pub fn settle_x(m: &Monitor, x: f64, t: &PhysicsTokens) -> f64 {
    let (l, r) = track(m, t);
    let x = x.clamp(l, r);
    let centre = m.bounds.center().x;
    if (x - centre).abs() < t.bubble.center_snap * m.scale {
        centre.clamp(l, r)
    } else {
        x
    }
}

/// Where the drop comes to rest after being released at `release_x` on monitor
/// `monitor_index`, moving at `velocity_x` (physical px/s).
///
/// The velocity is projected forward (inertia); if that carries it past the
/// monitor's side onto a neighbour whose top edge it can reach, it continues there.
pub fn snap_target(
    monitors: &[Monitor],
    monitor_index: usize,
    release_x: f64,
    velocity_x: f64,
    t: &PhysicsTokens,
) -> Option<Placement> {
    let here = monitors.get(monitor_index)?;
    let v = cap_speed(velocity_x, t.drag.max_release_speed * here.scale);
    let projected = release_x + v * t.drag.inertia;
    // Probe just below the current top edge: that is where the drop travels.
    let probe = Point::new(projected, here.bounds.top() + 1.0);
    let index = monitors
        .iter()
        .position(|m| m.bounds.contains(probe))
        .unwrap_or(monitor_index);
    let x = settle_x(&monitors[index], projected, t);
    Some(Placement { monitor_index: index, x })
}

pub fn save(monitors: &[Monitor], placement: &Placement, t: &PhysicsTokens) -> Option<SavedPlacement> {
    let m = monitors.get(placement.monitor_index)?;
    let (l, r) = track(m, t);
    let fx = if r > l {
        ((placement.x - l) / (r - l)).clamp(0.0, 1.0)
    } else {
        0.5
    };
    Some(SavedPlacement {
        device_path: m.device_path.clone(),
        gdi_name: m.gdi_name.clone(),
        fx,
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
    let (l, r) = track(&monitors[index], t);
    let x = settle_x(&monitors[index], l + (r - l) * saved.fx.clamp(0.0, 1.0), t);
    Some(Placement { monitor_index: index, x })
}

/// First run: the centre of the primary monitor's top edge.
pub fn default_placement(monitors: &[Monitor], index: usize, t: &PhysicsTokens) -> Placement {
    let m = &monitors[index];
    Placement {
        monitor_index: index,
        x: settle_x(m, m.bounds.center().x, t),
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

    /// The layout on the development PC: 2560×1440 primary, 1920×1080 to its right
    /// (made 150 % here to exercise scaling).
    fn layout() -> Vec<Monitor> {
        vec![
            mon(0.0, 2560.0, 1440.0, 1.0, true, "path-a", r"\\.\DISPLAY1"),
            mon(2560.0, 1920.0, 1080.0, 1.5, false, "path-b", r"\\.\DISPLAY2"),
        ]
    }

    #[test]
    fn first_run_is_top_centre_of_primary() {
        let t = physics();
        let ms = layout();
        let p = restore(&ms, None, t).unwrap();
        assert_eq!(p.monitor_index, 0);
        assert_eq!(p.anchor(&ms), Point::new(1280.0, 0.0));
    }

    #[test]
    fn release_near_the_centre_is_drawn_to_it() {
        let t = physics();
        let p = snap_target(&layout(), 0, 1280.0 + 60.0, 0.0, t).unwrap();
        assert_eq!(p.x, 1280.0);
    }

    #[test]
    fn release_elsewhere_stays_where_it_lands() {
        let t = physics();
        let p = snap_target(&layout(), 0, 600.0, 0.0, t).unwrap();
        assert_eq!(p.x, 600.0);
    }

    #[test]
    fn never_closer_to_a_side_than_the_margin() {
        let t = physics();
        let ms = layout();
        let p = snap_target(&ms, 0, 3.0, 0.0, t).unwrap();
        assert_eq!(p.x, t.bubble.side_margin);
    }

    #[test]
    fn inertia_carries_a_flick() {
        let t = physics();
        let p = snap_target(&layout(), 0, 600.0, 2000.0, t).unwrap();
        assert!((p.x - (600.0 + 2000.0 * t.drag.inertia)).abs() < 1e-9);
    }

    #[test]
    fn a_flick_can_cross_to_the_next_monitor_and_uses_its_scale() {
        let t = physics();
        let ms = layout();
        let p = snap_target(&ms, 0, 2500.0, 5000.0, t).unwrap();
        assert_eq!(p.monitor_index, 1);
        let (l, r) = track(&ms[1], t);
        assert!(p.x >= l && p.x <= r);
        assert_eq!(l - ms[1].bounds.left(), t.bubble.side_margin * 1.5);
    }

    #[test]
    fn save_and_restore_round_trip() {
        let t = physics();
        let ms = layout();
        let placed = snap_target(&ms, 1, 3000.0, 0.0, t).unwrap();
        let saved = save(&ms, &placed, t).unwrap();
        let back = restore(&ms, Some(&saved), t).unwrap();
        assert_eq!(back.monitor_index, placed.monitor_index);
        assert!((back.x - placed.x).abs() < 1e-6);
    }

    #[test]
    fn missing_monitor_falls_back_to_primary_at_the_same_relative_place() {
        let t = physics();
        let ms = layout();
        let placed = Placement {
            monitor_index: 1,
            x: track(&ms[1], t).0,
        };
        let saved = save(&ms, &placed, t).unwrap();
        assert_eq!(saved.fx, 0.0);
        let only_primary = vec![ms[0].clone()];
        let back = restore(&only_primary, Some(&saved), t).unwrap();
        assert_eq!(back.monitor_index, 0);
        assert_eq!(back.x, track(&only_primary[0], t).0);
    }

    #[test]
    fn monitor_found_by_device_path_even_if_renumbered() {
        let t = physics();
        let mut ms = layout();
        let saved = save(
            &ms,
            &Placement {
                monitor_index: 1,
                x: 3000.0,
            },
            t,
        )
        .unwrap();
        ms.swap(0, 1);
        ms[0].gdi_name = r"\\.\DISPLAY7".into();
        assert_eq!(restore(&ms, Some(&saved), t).unwrap().monitor_index, 0);
    }

    #[test]
    fn tiny_monitor_has_a_single_point_track() {
        let t = physics();
        let m = mon(0.0, 100.0, 100.0, 1.0, true, "p", "n");
        assert_eq!(track(&m, t), (50.0, 50.0));
    }

    #[test]
    fn no_monitors_no_placement() {
        assert!(restore(&[], None, physics()).is_none());
        assert!(snap_target(&[], 0, 0.0, 0.0, physics()).is_none());
    }

    #[test]
    fn monitor_for_falls_back_to_nearest() {
        assert_eq!(monitor_for(&layout(), Point::new(-500.0, -500.0)), Some(0));
        assert_eq!(monitor_for(&layout(), Point::new(3000.0, 10.0)), Some(1));
    }
}
