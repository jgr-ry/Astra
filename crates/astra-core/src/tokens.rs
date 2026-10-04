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
    pub liquid: SpringToken,
    pub snap: SpringToken,
    pub reduced: SpringToken,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DragTokens {
    /// Logical px the pointer must travel before a press becomes a drag.
    pub threshold: f64,
    /// Seconds of pointer history used to estimate the release velocity.
    pub velocity_window: f64,
    /// Seconds of travel the release velocity is projected over (inertia).
    pub inertia: f64,
    /// Logical px/s cap on the release velocity.
    pub max_release_speed: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PanelTokens {
    pub width: f64,
    pub height: f64,
    pub radius: f64,
}

/// The Bubble: a drop that lives on the top edge of a monitor.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BubbleTokens {
    pub diameter: f64,
    pub hover_diameter: f64,
    /// The surface window, anchored at the top edge and centred on the drop.
    pub window_width: f64,
    pub window_height: f64,
    /// Closest the drop may sit to a monitor's left or right edge.
    pub side_margin: f64,
    /// Released this close to the centre of the top edge, it settles on the centre.
    pub center_snap: f64,
    /// The approach zone: half its width, and its depth from the top edge.
    pub proximity_width: f64,
    pub proximity_depth: f64,
    pub hit_margin: f64,
    /// Blur radius of the liquid (goo) effect.
    pub goo: f64,
    pub panel: PanelTokens,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PhysicsTokens {
    pub springs: Springs,
    pub drag: DragTokens,
    pub bubble: BubbleTokens,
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
        assert!(t.springs.snap.response > 0.0 && t.springs.snap.damping > 0.0);
        assert!(t.springs.reduced.damping >= 1.0, "reduced motion never overshoots");
        assert!(
            t.bubble.window_width >= t.bubble.panel.width + 6.0 * t.bubble.goo,
            "the open panel fits in the window"
        );
        assert!(t.bubble.window_height >= t.bubble.panel.height + 40.0);
        assert!(t.bubble.side_margin * 2.0 < t.bubble.window_width);
    }
}
