//! Physics tokens shared with the UI (`ui/src/shared/tokens/physics.json`).
//!
//! One file feeds both sides so that the Bubble window, moved by Rust, settles with
//! exactly the same spring as anything the UI animates.

use std::sync::OnceLock;

use serde::Deserialize;

const PHYSICS_JSON: &str = include_str!("../../../ui/src/shared/tokens/physics.json");

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
pub struct SpringToken {
    /// Seconds for one undamped oscillation (SwiftUI-style `response`).
    pub response: f64,
    /// Damping fraction: 1 = critically damped, < 1 overshoots.
    pub damping: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Springs {
    pub snappy: SpringToken,
    pub gentle: SpringToken,
    pub morph: SpringToken,
    pub unfold: SpringToken,
    pub follow: SpringToken,
    pub swing: SpringToken,
    pub drip: SpringToken,
    pub reduced: SpringToken,
}

/// The drop: a black liquid drop hanging from the top edge of the monitor the
/// pointer is on (ADR 0004). Only what Rust needs; the shape itself is the UI's.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropTokens {
    /// Height of the surface window, which spans the monitor's full width.
    pub window_height: f64,
    /// The pointer within this distance of the top edge brings the drop out.
    pub zone_depth: f64,
    /// Within this distance the surface is shown and follows the pointer (≥ zone).
    pub wake_depth: f64,
    /// Closest the drop's centre may come to a monitor's side.
    pub edge_margin: f64,
    /// Extra margin around the drawn shape that still counts as "on the drop".
    pub hit_margin: f64,
    /// Seconds without anything drawn before the window is hidden altogether.
    pub hide_after: f64,
    /// Over a window whose tabs reach the top edge (maximised, snapped up),
    /// the closed drop takes a click only after the pointer has rested on it
    /// this long (ms) within `rest_move` logical px (ADR 0019).
    pub rest_ms: f64,
    pub rest_move: f64,
}

/// The resting notch (Notch mode): Rust draws it on the other chosen screens.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotchTokens {
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    pub ear: f64,
}

/// The island (Island mode): a pill floating `gap` px below the top edge,
/// drawn by Rust on the other chosen screens too.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandTokens {
    pub width: f64,
    pub height: f64,
    pub activity_width: f64,
    pub gap: f64,
    pub hover_grow: f64,
    pub hover_drop: f64,
    pub panel_radius: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PhysicsTokens {
    pub springs: Springs,
    #[serde(rename = "drop")]
    pub drop_: DropTokens,
    pub notch: NotchTokens,
    pub island: IslandTokens,
}

/// The parsed tokens. The JSON ships inside the binary, so a parse failure is a
/// build defect and is caught by the test below.
pub fn physics() -> &'static PhysicsTokens {
    static TOKENS: OnceLock<PhysicsTokens> = OnceLock::new();
    TOKENS.get_or_init(|| serde_json::from_str(PHYSICS_JSON).expect("physics.json is valid"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn physics_tokens_parse_and_are_sane() {
        let t = super::physics();
        assert!(t.springs.morph.response > 0.0 && t.springs.morph.damping > 0.0);
        assert!(t.notch.width > t.notch.radius * 2.0 && t.notch.height > t.notch.ear);
        assert!(t.springs.reduced.damping >= 1.0, "reduced motion never overshoots");
        assert!(t.drop_.wake_depth >= t.drop_.zone_depth);
        // The widest click zone (Settings › Drop) stays well inside the zone.
        let widest = crate::config::GeneralConfig::GRAB_RANGE.end();
        assert!(f64::from(*widest) < t.drop_.zone_depth / 2.0);
        assert!(t.drop_.window_height > t.drop_.zone_depth * 2.0);
        // Resting on the drop: a moment, not a wait; a few px, not a jitter.
        assert!((100.0..=600.0).contains(&t.drop_.rest_ms));
        assert!((2.0..=12.0).contains(&t.drop_.rest_move));
        // The island: a pill (full radius) that never touches the edge.
        assert!(t.island.gap >= 4.0 && t.island.height > 0.0 && t.island.width > t.island.height);
        assert!(t.island.activity_width > t.island.width);
    }
}
