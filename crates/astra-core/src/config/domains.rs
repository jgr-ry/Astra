//! The configuration domains ASTRA has today. Each one is its own file.

use serde::{Deserialize, Serialize};

use super::store::ConfigDomain;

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
    /// Nothing opens by itself and agents ask in their own terminal.
    pub do_not_disturb: bool,
    /// Open the panel when a coding agent finishes or stops on an error.
    pub announce_agent_finished: bool,
    /// Show what is playing (Now Playing) in the panel.
    pub show_media: bool,
    /// Remember copied text (in memory only, never on disk) for the palette.
    pub clipboard_history: bool,
    /// While a game or video plays full screen: nothing opens by itself and
    /// agents ask in their terminal (do not disturb, automatically).
    pub game_mode: bool,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            language: LanguagePref::Auto,
            display_mode: DisplayMode::Bubble,
            hide_in_fullscreen: true,
            do_not_disturb: false,
            announce_agent_finished: true,
            show_media: true,
            clipboard_history: true,
            game_mode: true,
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
    /// Follow Windows (light or dark apps).
    #[default]
    System,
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

/// The AI assistant in the drop. The API key is not here: it lives in Windows
/// Credential Manager.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AiConfig {
    pub model: String,
    /// Let the model search the web when it needs to.
    pub web_search: bool,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            model: crate::ai::MODELS[0].0.to_string(),
            web_search: true,
        }
    }
}

impl ConfigDomain for AiConfig {
    const FILE: &'static str = "ai.json";
    const VERSION: u32 = 1;
}

/// Which integrations are switched on. Their keys live in Credential Manager.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct IntegrationsConfig {
    /// Provider ids (`stripe`, `github`…).
    pub enabled: Vec<String>,
    /// Open the panel when something happens (a payment, a deploy…).
    pub announce: bool,
}

impl Default for IntegrationsConfig {
    fn default() -> Self {
        Self {
            enabled: Vec::new(),
            announce: true,
        }
    }
}

impl ConfigDomain for IntegrationsConfig {
    const FILE: &'static str = "integrations.json";
    const VERSION: u32 = 1;
}

/// Global shortcuts. `None` = off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ShortcutsConfig {
    /// Opens the drop with the command palette (and the keyboard).
    pub palette: Option<String>,
    /// Play / pause what is playing.
    pub media: Option<String>,
}

impl Default for ShortcutsConfig {
    fn default() -> Self {
        Self {
            palette: Some("Ctrl+Alt+Space".into()),
            media: None,
        }
    }
}

impl ConfigDomain for ShortcutsConfig {
    const FILE: &'static str = "shortcuts.json";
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
    fn missing_fields_take_defaults() {
        let g: GeneralConfig = serde_json::from_str(r#"{"schemaVersion":1}"#).unwrap();
        assert_eq!(g, GeneralConfig::default());
    }
}
