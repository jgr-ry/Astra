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

/// Which screen the notch lives on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotchScreen {
    /// The main monitor, always (like a laptop's notch).
    #[default]
    Primary,
    /// Whichever monitor the pointer is on.
    Cursor,
}

/// When ASTRA saves battery (laptops only; ignored on a desktop).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatterySaver {
    /// With Windows' energy saver on, or on battery below 20 %.
    #[default]
    Auto,
    /// Whenever the laptop runs on battery.
    OnBattery,
    /// Never.
    Off,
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
    /// While a game or video plays full screen: nothing opens by itself and
    /// agents ask in their terminal (do not disturb, automatically).
    pub game_mode: bool,
    /// Short sounds for alerts (permission, finished, notifications).
    pub sounds: bool,
    /// 0–100.
    pub sound_volume: u8,
    /// An open panel with the pointer away closes after this many seconds.
    pub auto_close_secs: u32,
    pub notch_screen: NotchScreen,
    pub battery_saver: BatterySaver,
    /// Windows' Do not disturb / Focus also quiets ASTRA.
    pub follow_windows_quiet: bool,
}

impl GeneralConfig {
    pub const AUTO_CLOSE_RANGE: std::ops::RangeInclusive<u32> = 3..=60;

    /// Out-of-range values (a hand-edited file) brought back in range.
    pub fn sanitized(mut self) -> Self {
        self.sound_volume = self.sound_volume.min(100);
        self.auto_close_secs = self
            .auto_close_secs
            .clamp(*Self::AUTO_CLOSE_RANGE.start(), *Self::AUTO_CLOSE_RANGE.end());
        self
    }
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            language: LanguagePref::Auto,
            display_mode: DisplayMode::Bubble,
            hide_in_fullscreen: true,
            do_not_disturb: false,
            announce_agent_finished: true,
            game_mode: true,
            sounds: true,
            sound_volume: 40,
            auto_close_secs: 5,
            notch_screen: NotchScreen::Primary,
            battery_saver: BatterySaver::Auto,
            follow_windows_quiet: true,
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

/// What ASTRA does at all. A feature that is off is fully off: its service is
/// not running (no polling, no network, no listeners) and its view is gone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FeaturesConfig {
    /// Now Playing (Windows media sessions).
    pub media: bool,
    /// Claude Code (the relay and its permission cards).
    pub agents: bool,
    /// Ask Claude from the drop.
    pub chat: bool,
    /// Stripe, Vercel, GitHub… cards.
    pub integrations: bool,
    /// Clipboard history (memory only).
    pub clipboard: bool,
    /// The command palette and its shortcut.
    pub palette: bool,
    /// CPU, memory, disk and battery view.
    pub system: bool,
    pub automations: bool,
    /// Windows notifications shown in the drop (needs Windows' permission).
    pub notifications: bool,
}

impl Default for FeaturesConfig {
    fn default() -> Self {
        Self {
            media: true,
            agents: true,
            chat: true,
            integrations: true,
            clipboard: true,
            palette: true,
            system: true,
            automations: true,
            notifications: false,
        }
    }
}

impl ConfigDomain for FeaturesConfig {
    const FILE: &'static str = "features.json";
    const VERSION: u32 = 1;
}

/// Windows notifications in ASTRA.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NotificationsConfig {
    /// Hide Windows' own banners for apps whose notifications ASTRA shows
    /// (they still reach the notification centre). Off unless the user turns it on.
    pub hide_windows_banners: bool,
    /// Apps never shown in ASTRA (app ids).
    pub muted: Vec<String>,
}

impl ConfigDomain for NotificationsConfig {
    const FILE: &'static str = "notifications.json";
    const VERSION: u32 = 1;
}
