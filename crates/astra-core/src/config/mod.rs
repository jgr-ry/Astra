//! Versioned, per-domain configuration files with migrations and safe writes.
//!
//! Rules (see ASTRA_ARCHITECTURE.md §5.4.3):
//! * one JSON file per domain, each with a `schemaVersion`;
//! * older versions are migrated step by step, newer ones are never overwritten;
//! * a file that cannot be read is moved aside (`*.corrupt-<time>`), the last
//!   known good copy (`*.bak`) is tried, and only then the defaults — never a
//!   silent reset followed by an overwrite;
//! * writes go to a temporary file that replaces the original in one rename.

mod domains;
mod store;

pub use domains::{custom_sound_file_ok, SOUND_EVENTS};
pub use domains::{
    AccentSource, AccessibilityConfig, AiConfig, AiProviderSetting, AppearanceConfig, Arrival, BatterySaver, CalendarEntry,
    DevSettings, DeveloperConfig, DisplayMode, DropTone, FeaturesConfig, FilesSettings, GeneralConfig, HomeConfig,
    IcloudCalendar, IcloudCalendars, IntegrationsConfig, IphoneSettings, LanguagePref, MotionConfig, MotionPreset, NotchItem,
    NotchScreen, NotificationsConfig, PanelPage, PersonalityConfig, PhonePush, QuickAlerts, ShortcutsConfig, ShotAfter, Shown,
    TapOpens, TextSize, Theme, TodayConfig, VoiceSettings, SCREEN_SHORTCUT,
};
pub use store::{check, load, peek, save, ConfigDomain, LoadOutcome, Loaded, MigrationError};

/// A unique temp file name for an atomic write of `file`.
pub fn store_temp_name(file: &str) -> String {
    store::temp_name(file)
}
