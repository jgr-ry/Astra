//! ASTRA Settings: its window and the commands behind it.
//!
//! The window is created on demand and destroyed on close (a WebView2 costs
//! tens of MB; Settings is opened rarely). It is created from an async task,
//! never from a synchronous handler, which on Windows can deadlock WebView2.
//!
//! Every change is validated by deserialising it into the domain's type, saved
//! atomically, applied live, and announced (`astra://settings-changed`) so
//! every window redraws with it.

use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use astra_core::claude_hooks::{self, HookPreview, HookStatus};
use astra_core::config::{
    self, AiConfig, AppearanceConfig, ConfigDomain, DeveloperConfig, GeneralConfig, IntegrationsConfig, MotionConfig,
    ShortcutsConfig,
};
use astra_core::i18n::{self, Catalog, ResolvedLanguage};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::window::{Color, Effect, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::{agents, tray, AppCore};

pub const LABEL: &str = "settings";
const AUTOSTART_NAME: &str = "ASTRA";

/// Pages the panel may open Settings on.
const PAGES: &[&str] = &[
    "general",
    "appearance",
    "motion",
    "drop",
    "notifications",
    "media",
    "claude",
    "integrations",
    "ai",
    "automations",
    "plugins",
    "shortcuts",
    "clipboard",
    "system",
    "privacy",
    "backups",
    "developer",
    "about",
];

pub fn open(app: &AppHandle, page: Option<&str>) {
    let page = page.filter(|p| PAGES.contains(p));
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if let Some(p) = page {
            let _ = w.emit("astra://settings-page", p);
        }
        return;
    }
    let url = match page {
        Some(p) => format!("settings.html?page={p}"),
        None => "settings.html".to_string(),
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let title = app.state::<Arc<AppCore>>().catalog.lock().t("settings.title", &[]);
        let built = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App(url.into()))
            .title(title)
            .inner_size(920.0, 640.0)
            .min_inner_size(760.0, 520.0)
            .center()
            .transparent(true)
            .effects(EffectsBuilder::new().effect(Effect::Mica).build())
            .background_color(Color(0, 0, 0, 0))
            .theme(None)
            .focused(true)
            .build();
        if let Err(err) = built {
            tracing::error!(target: "ui", %err, "cannot open Settings");
        }
    });
}

/// A choice with a stable id and a display name (languages, models).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageOption {
    tag: &'static str,
    /// The language's own name ("Español"), the model's name…
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshot {
    version: &'static str,
    general: GeneralConfig,
    appearance: AppearanceConfig,
    motion: MotionConfig,
    developer: DeveloperConfig,
    ai: AiConfig,
    ai_key_present: bool,
    integrations: IntegrationsConfig,
    shortcuts: ShortcutsConfig,
    /// What Windows actually registered (a shortcut can be taken by another app).
    shortcut_status: crate::input::ShortcutsStatus,
    integration_keys: std::collections::BTreeMap<&'static str, bool>,
    n8n_url_present: bool,
    models: Vec<LanguageOption>,
    language: ResolvedLanguage,
    languages: Vec<LanguageOption>,
    system_reduced_motion: bool,
    autostart: bool,
    paths: Value,
}

pub fn snapshot(core: &AppCore) -> SettingsSnapshot {
    // Each value is copied out under its own short lock: guards created inside
    // the struct literal below would all be held together until its end.
    let general = core.general.lock().clone();
    let appearance = core.appearance.lock().clone();
    let motion = core.motion.lock().clone();
    let developer = core.developer.lock().clone();
    let ai = core.ai.lock().clone();
    let integrations = core.integrations.lock().clone();
    let shortcuts = core.shortcuts.lock().clone();
    let language = core.language.lock().clone();
    SettingsSnapshot {
        version: env!("CARGO_PKG_VERSION"),
        general,
        appearance,
        motion,
        developer,
        ai,
        ai_key_present: crate::chat::ai_key_present(),
        integrations,
        shortcuts,
        shortcut_status: crate::input::status(),
        integration_keys: crate::integrations::keys_present(),
        n8n_url_present: astra_platform::secrets::read_secret(astra_core::integrations::N8N_URL).is_some(),
        models: astra_core::ai::MODELS
            .iter()
            .map(|(tag, name)| LanguageOption {
                tag,
                name: (*name).to_string(),
            })
            .collect(),
        language,
        languages: i18n::supported()
            .into_iter()
            .map(|tag| LanguageOption {
                tag,
                name: Catalog::bundled(tag).t("$language", &[]),
            })
            .collect(),
        system_reduced_motion: core.system_reduced_motion,
        autostart: astra_platform::autostart::autostart_command(AUTOSTART_NAME).is_some(),
        paths: json!({
            "data": core.paths.root.display().to_string(),
            "logs": core.paths.logs.display().to_string(),
        }),
    }
}

#[tauri::command]
pub fn settings_get(core: State<'_, Arc<AppCore>>) -> SettingsSnapshot {
    snapshot(&core)
}

fn save<T: ConfigDomain>(dir: &Path, value: &T) -> Result<(), String> {
    config::save(dir, value).map_err(|e| e.to_string())
}

fn parse<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| e.to_string())
}

/// Replaces one domain with `value`, saves it and applies it at once.
#[tauri::command]
pub fn settings_set(
    app: AppHandle,
    core: State<'_, Arc<AppCore>>,
    domain: String,
    value: Value,
) -> Result<SettingsSnapshot, String> {
    let dir = core.paths.config.clone();
    match domain.as_str() {
        "general" => {
            let next: GeneralConfig = parse(value)?;
            save(&dir, &next)?;
            let previous = std::mem::replace(&mut *core.general.lock(), next.clone());
            agents::set_paused(next.do_not_disturb);
            if previous.do_not_disturb != next.do_not_disturb || previous.language != next.language {
                apply_language(&app, &core, &next);
            }
            if previous.clipboard_history != next.clipboard_history {
                crate::input::apply(&app, &core);
            }
        }
        "appearance" => {
            let next: AppearanceConfig = parse(value)?;
            save(&dir, &next)?;
            *core.appearance.lock() = next;
        }
        "motion" => {
            let next: MotionConfig = parse(value)?;
            save(&dir, &next)?;
            *core.motion.lock() = next;
        }
        "developer" => {
            let next: DeveloperConfig = parse(value)?;
            save(&dir, &next)?;
            *core.developer.lock() = next;
        }
        "shortcuts" => {
            let next: ShortcutsConfig = parse(value)?;
            for combo in [&next.palette, &next.media].into_iter().flatten() {
                if astra_platform::keys::parse_shortcut(combo).is_none() {
                    return Err(format!("invalid shortcut: {combo}"));
                }
            }
            save(&dir, &next)?;
            *core.shortcuts.lock() = next;
            crate::input::apply(&app, &core);
        }
        "integrations" => {
            let next: IntegrationsConfig = parse(value)?;
            save(&dir, &next)?;
            *core.integrations.lock() = next;
            for p in astra_core::integrations::Provider::ALL {
                crate::integrations::refresh(p);
            }
        }
        "ai" => {
            let next: AiConfig = parse(value)?;
            if !astra_core::ai::MODELS.iter().any(|(m, _)| *m == next.model) {
                return Err("unknown model".into());
            }
            save(&dir, &next)?;
            *core.ai.lock() = next;
        }
        other => return Err(format!("unknown settings domain: {other}")),
    }
    tracing::info!(target: "core", domain, "settings changed");
    let snap = snapshot(&core);
    let _ = app.emit("astra://settings-changed", &snap);
    Ok(snap)
}

/// A new language (or do-not-disturb state) reaches the tray and every window now.
fn apply_language(app: &AppHandle, core: &AppCore, general: &GeneralConfig) {
    let system = astra_platform::ui_languages();
    let language = i18n::resolve(&general.language, &system, &i18n::supported());
    let catalog = Catalog::bundled(&language.tag);
    tray::refresh(app, &catalog, general.do_not_disturb);
    *core.catalog.lock() = catalog;
    *core.language.lock() = language;
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.set_title(&core.catalog.lock().t("settings.title", &[]));
    }
}

/// Start with Windows (HKCU Run key, no admin rights).
#[tauri::command]
pub fn autostart_set(enabled: bool) -> Result<bool, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let command = format!("\"{}\"", exe.display());
    let ok = astra_platform::autostart::set_autostart(AUTOSTART_NAME, enabled.then_some(command.as_str()));
    tracing::info!(target: "core", enabled, ok, "start with Windows");
    if ok {
        Ok(enabled)
    } else {
        Err("registry".into())
    }
}

/// Opens one of ASTRA's own folders in Explorer. Only these two: nothing the
/// UI passes in becomes a path.
#[tauri::command]
pub fn open_folder(core: State<'_, Arc<AppCore>>, which: String) {
    let path = match which.as_str() {
        "logs" => core.paths.logs.clone(),
        "data" => core.paths.root.clone(),
        "backups" => core.paths.backups.clone(),
        _ => return,
    };
    if let Err(err) = std::process::Command::new("explorer.exe").arg(&path).spawn() {
        tracing::warn!(target: "ui", %err, "cannot open folder");
    }
}

#[tauri::command]
pub fn third_party_notices() -> &'static str {
    include_str!("../../../THIRD_PARTY_NOTICES.md")
}

// ── Claude Code hooks ───────────────────────────────────────────────────────

fn claude_settings() -> Result<std::path::PathBuf, String> {
    dirs::home_dir()
        .map(|h| claude_hooks::settings_path(&h))
        .ok_or_else(|| "no home folder".into())
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

#[tauri::command]
pub fn claude_hooks_status(core: State<'_, Arc<AppCore>>) -> Result<HookStatus, String> {
    Ok(claude_hooks::status(&claude_settings()?, &agents::hook_exe_path(&core)))
}

#[tauri::command]
pub fn claude_hooks_preview(core: State<'_, Arc<AppCore>>, install: bool) -> Result<HookPreview, String> {
    claude_hooks::preview(&claude_settings()?, &agents::hook_exe_path(&core), install, unix_secs())
}

/// Writes exactly the previewed change (same fingerprint), after a backup.
#[tauri::command]
pub fn claude_hooks_apply(core: State<'_, Arc<AppCore>>, install: bool, fingerprint: String) -> Result<String, String> {
    let result = claude_hooks::write(
        &claude_settings()?,
        &agents::hook_exe_path(&core),
        install,
        &fingerprint,
        unix_secs(),
    );
    match &result {
        Ok(backup) => tracing::info!(target: "agents", install, backup, "Claude Code settings updated"),
        Err(err) => tracing::warn!(target: "agents", install, err, "Claude Code settings not changed"),
    }
    result
}
