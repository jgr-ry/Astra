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
pub struct CardTokens {
    pub width: f64,
    pub height: f64,
    pub radius: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BubbleTokens {
    pub diameter: f64,
    pub edge_margin: f64,
    pub snap_distance: f64,
    pub proximity_radius: f64,
    pub window_size: f64,
    pub hit_margin: f64,
    pub card: CardTokens,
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
            t.bubble.window_size >= t.bubble.card.width * 2.0,
            "the card must fit on either side of the anchor"
        );
        assert!(t.bubble.window_size >= t.bubble.card.height * 2.0);
    }
}
