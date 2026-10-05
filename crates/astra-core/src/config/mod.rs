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

pub use domains::{
    AiConfig, AppearanceConfig, DeveloperConfig, DisplayMode, GeneralConfig, IntegrationsConfig, LanguagePref, MotionConfig,
    MotionPreset, ShortcutsConfig, Theme,
};
pub use store::{check, load, save, ConfigDomain, LoadOutcome, Loaded, MigrationError};
