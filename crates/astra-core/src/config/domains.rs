//! The configuration domains ASTRA has today. Each one is its own file.

use serde::{Deserialize, Serialize};

use super::store::ConfigDomain;
use crate::bubble::SavedPlacement;

/// `"auto"` follows Windows; anything else is a BCP 47 tag chosen by the user,
/// which then wins even if Windows changes language later.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "mode", content = "tag")]
pub enum LanguagePref {
    #[default]
    Auto,
    Manual(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DisplayMode {
    #[default]
    Bubble,
    Notch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GeneralConfig {
    pub language: LanguagePref,
    pub display_mode: DisplayMode,
    /// Hide the Bubble while a full-screen app (game, video, presentation) is in front.
    pub hide_in_fullscreen: bool,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            language: LanguagePref::Auto,
            display_mode: DisplayMode::Bubble,
            hide_in_fullscreen: true,
        }
    }
}

impl ConfigDomain for GeneralConfig {
    const FILE: &'static str = "general.json";
    const VERSION: u32 = 1;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppearanceConfig {
    pub theme: Theme,
}

impl ConfigDomain for AppearanceConfig {
    const FILE: &'static str = "appearance.json";
    const VERSION: u32 = 1;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MotionPreset {
    #[default]
    Full,
    Balanced,
    Minimal,
    Reduced,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MotionConfig {
    pub preset: MotionPreset,
    /// Use reduced motion whenever Windows' "Animation effects" is off.
    pub follow_system: bool,
}

impl Default for MotionConfig {
    fn default() -> Self {
        Self {
            preset: MotionPreset::Full,
            follow_system: true,
        }
    }
}

impl ConfigDomain for MotionConfig {
    const FILE: &'static str = "motion.json";
    const VERSION: u32 = 1;
}

/// Developer Mode switches (spec §75). Off by default; edited by hand or, later,
/// from Settings → Developer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DeveloperConfig {
    /// Outline the surface window and show the body's state, to debug placement.
    pub outline: bool,
    /// Debug-level logs (cursor zone, presses, releases…).
    pub verbose: bool,
}

impl ConfigDomain for DeveloperConfig {
    const FILE: &'static str = "developer.json";
    const VERSION: u32 = 1;
}

/// Volatile UI state (kept in `state\`, not `config\`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SurfaceState {
    pub bubble: Option<SavedPlacement>,
}

impl ConfigDomain for SurfaceState {
    const FILE: &'static str = "surface.json";
    const VERSION: u32 = 2;

    /// v1 placed the Bubble on any edge (`dock`, `fx`, `fy`). v2 hangs it from the
    /// top edge (ADR 0003): a top-docked v1 position keeps its horizontal place,
    /// anything else starts again from the default (top centre).
    fn migrate(from: u32, mut value: serde_json::Value) -> Result<serde_json::Value, super::MigrationError> {
        match from {
            1 => {
                let map = value
                    .as_object_mut()
                    .ok_or(super::MigrationError::Invalid("not an object".into()))?;
                let keep = map
                    .get("bubble")
                    .and_then(|b| b.get("dock"))
                    .and_then(|d| d.as_str())
                    .is_some_and(|d| d.starts_with("top"));
                if keep {
                    if let Some(b) = map.get_mut("bubble").and_then(|b| b.as_object_mut()) {
                        b.remove("dock");
                        b.remove("fy");
                    }
                } else {
                    map.insert("bubble".into(), serde_json::Value::Null);
                }
                Ok(value)
            }
            other => Err(super::MigrationError::Unsupported(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_pref_json_shape() {
        assert_eq!(serde_json::to_string(&LanguagePref::Auto).unwrap(), r#"{"mode":"auto"}"#);
        assert_eq!(
            serde_json::to_string(&LanguagePref::Manual("es-ES".into())).unwrap(),
            r#"{"mode":"manual","tag":"es-ES"}"#
        );
    }

    #[test]
    fn surface_v1_side_dock_is_dropped_top_dock_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let write = |text: &str| std::fs::write(dir.path().join("surface.json"), text).unwrap();

        write(r#"{"schemaVersion":1,"bubble":{"devicePath":"p","gdiName":"n","dock":"right","fx":1.0,"fy":0.4}}"#);
        let l = crate::config::load::<SurfaceState>(dir.path());
        assert_eq!(l.outcome, crate::config::LoadOutcome::Migrated { from: 1 });
        assert_eq!(l.value.bubble, None);

        write(r#"{"schemaVersion":1,"bubble":{"devicePath":"p","gdiName":"n","dock":"top-left","fx":0.25,"fy":0.0}}"#);
        let l = crate::config::load::<SurfaceState>(dir.path());
        let b = l.value.bubble.expect("top dock survives");
        assert_eq!(b.fx, 0.25);
        assert_eq!(b.device_path.as_deref(), Some("p"));
    }

    #[test]
    fn missing_fields_take_defaults() {
        let g: GeneralConfig = serde_json::from_str(r#"{"schemaVersion":1}"#).unwrap();
        assert_eq!(g, GeneralConfig::default());
    }
}
