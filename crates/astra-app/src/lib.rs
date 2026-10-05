//! ASTRA for Windows — process wiring.
//!
//! Boot order (ASTRA_ARCHITECTURE.md §5.4.1): paths + logging → single instance →
//! configuration → bus/state → language → surface (Bubble) → services → tray.

mod agents;
mod automations;
mod backup;
mod chat;
mod commands;
mod input;
mod integrations;
mod logging;
mod media;
mod paths;
mod settings;
mod surface;
mod tray;

use std::path::Path;
use std::sync::Arc;

use astra_core::automations::AutomationsConfig;
use astra_core::bus::topics;
use astra_core::config::{
    self, AiConfig, AppearanceConfig, ConfigDomain, DeveloperConfig, GeneralConfig, IntegrationsConfig, LoadOutcome,
    MotionConfig, MotionPreset, ShortcutsConfig,
};
use astra_core::i18n::{self, Catalog, ResolvedLanguage};
use astra_core::{Bus, Source, StateStore};
use parking_lot::Mutex;
use serde_json::json;
use tauri::Manager;

pub use paths::Paths;

/// Everything the commands and the driver share.
pub struct AppCore {
    pub paths: Paths,
    pub bus: Bus,
    pub state: StateStore,
    pub general: Mutex<GeneralConfig>,
    pub appearance: Mutex<AppearanceConfig>,
    pub motion: Mutex<MotionConfig>,
    pub ai: Mutex<AiConfig>,
    pub integrations: Mutex<IntegrationsConfig>,
    pub shortcuts: Mutex<ShortcutsConfig>,
    pub automations: Mutex<AutomationsConfig>,
    pub developer: Mutex<DeveloperConfig>,
    pub language: Mutex<ResolvedLanguage>,
    pub catalog: Mutex<Catalog>,
    pub system_reduced_motion: bool,
}

impl AppCore {
    /// Reduced motion is on when the user picked it, or when Windows' animation
    /// effects are off and the user lets ASTRA follow the system (the default).
    pub fn reduced_motion(&self) -> bool {
        let m = self.motion.lock();
        m.preset == MotionPreset::Reduced || (m.follow_system && self.system_reduced_motion)
    }
}

/// Loads one config domain, reports anything unusual, and writes the file back
/// when that is safe and useful (first run, after a migration or a recovery).
fn load_domain<T: ConfigDomain>(dir: &Path, bus: &Bus, catalog: &Catalog) -> T {
    let loaded = config::load::<T>(dir);
    let write_back = match &loaded.outcome {
        LoadOutcome::Fresh => true,
        LoadOutcome::Loaded => false,
        LoadOutcome::Migrated { from } => {
            tracing::info!(target: "core", file = T::FILE, from, to = T::VERSION, "config migrated");
            true
        }
        LoadOutcome::FromFuture { version } => {
            tracing::warn!(target: "core", file = T::FILE, version, "config written by a newer ASTRA — read only this session");
            false
        }
        LoadOutcome::Recovered {
            reason,
            quarantined,
            from_backup,
        } => {
            let kept = quarantined
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            tracing::warn!(target: "core", file = T::FILE, reason, kept, from_backup, "config recovered");
            bus.publish(
                topics::CONFIG_RECOVERED,
                Source::Core,
                json!({ "file": T::FILE, "kept": kept, "message": catalog.t("notice.configRecovered", &[("file", &kept)]) }),
            );
            quarantined.is_some()
        }
    };
    if write_back && loaded.writable() {
        if let Err(e) = config::save(dir, &loaded.value) {
            tracing::warn!(target: "core", file = T::FILE, "cannot write config: {e}");
        }
    }
    loaded.value
}

pub fn run() {
    let paths = Paths::resolve();
    paths.ensure();
    // Read before logging starts: it decides the log level.
    let developer = config::load::<DeveloperConfig>(&paths.config).value;
    let _log_guard = logging::init(&paths.logs, developer.verbose);
    tracing::info!(target: "core", version = env!("CARGO_PKG_VERSION"), root = %paths.root.display(), "ASTRA starting");

    let bus = Bus::default();
    // The language comes first so a recovery notice can already be localised.
    let general_peek = config::load::<GeneralConfig>(&paths.config).value;
    let system_languages = astra_platform::ui_languages();
    let language = i18n::resolve(&general_peek.language, &system_languages, &i18n::supported());
    let catalog = Catalog::bundled(&language.tag);
    tracing::info!(target: "core", ?system_languages, ?language, "language");

    let general = load_domain::<GeneralConfig>(&paths.config, &bus, &catalog);
    let appearance = load_domain::<AppearanceConfig>(&paths.config, &bus, &catalog);
    let motion = load_domain::<MotionConfig>(&paths.config, &bus, &catalog);
    let ai = load_domain::<AiConfig>(&paths.config, &bus, &catalog);
    let integrations = load_domain::<IntegrationsConfig>(&paths.config, &bus, &catalog);
    let shortcuts = load_domain::<ShortcutsConfig>(&paths.config, &bus, &catalog);
    let automations = load_domain::<AutomationsConfig>(&paths.config, &bus, &catalog);
    let system_reduced_motion = !astra_platform::animations_enabled();

    let core = Arc::new(AppCore {
        paths,
        bus,
        state: StateStore::default(),
        general: Mutex::new(general),
        appearance: Mutex::new(appearance),
        motion: Mutex::new(motion),
        ai: Mutex::new(ai),
        integrations: Mutex::new(integrations),
        shortcuts: Mutex::new(shortcuts),
        automations: Mutex::new(automations),
        developer: Mutex::new(developer),
        language: Mutex::new(language),
        catalog: Mutex::new(catalog),
        system_reduced_motion,
    });

    let setup_core = core.clone();
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // A second launch talks to this one instead of starting another ASTRA:
            // `--settings` opens Settings, anything else shows the drop.
            if argv.iter().any(|a| a == "--settings") {
                settings::open(app, None);
            } else if let Some(s) = surface::surface() {
                s.reveal();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(core.clone())
        .invoke_handler(tauri::generate_handler![
            commands::surface_boot,
            commands::surface_set_shape,
            commands::bubble_set_expanded,
            commands::ui_log,
            commands::media_snapshot,
            commands::media_command,
            commands::agents_snapshot,
            commands::agent_ack,
            commands::agent_decide,
            commands::agent_decline,
            commands::agent_focus_terminal,
            commands::agent_open_editor,
            commands::agent_editor_available,
            settings::settings_get,
            settings::settings_set,
            settings::autostart_set,
            settings::open_folder,
            settings::third_party_notices,
            settings::claude_hooks_status,
            settings::claude_hooks_preview,
            settings::claude_hooks_apply,
            commands::open_settings,
            chat::ai_key_present,
            chat::ai_key_set,
            chat::chat_send,
            chat::chat_cancel,
            chat::chat_reset,
            chat::surface_set_focusable,
            commands::integrations_snapshot,
            commands::integration_key_set,
            commands::open_url,
            commands::system_sample,
            input::clipboard_items,
            input::clipboard_copy,
            input::clipboard_clear,
            automations::automations_get,
            automations::automations_set,
            automations::automations_run,
            backup::backup_list,
            backup::backup_create,
            backup::backup_export,
            backup::backup_inspect,
            backup::backup_restore,
            backup::backup_discard,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            // Automations listen first, so they hear the others start.
            automations::start(&handle, setup_core.clone());
            surface::start(&handle, setup_core.clone());
            media::start(&handle, setup_core.clone());
            agents::start(&handle, setup_core.clone());
            integrations::start(&handle, setup_core.clone());
            input::apply(&handle, &setup_core);
            let dnd = setup_core.general.lock().do_not_disturb;
            tray::build(&handle, &setup_core.catalog.lock(), dnd)?;
            if std::env::args().any(|a| a == "--settings") {
                settings::open(&handle, None);
            }
            // Restarted after restoring a backup: back where the user was.
            let marker = setup_core.paths.state.join(backup::REOPEN_MARKER);
            if let Ok(page) = std::fs::read_to_string(&marker) {
                let _ = std::fs::remove_file(&marker);
                settings::open(&handle, Some(page.trim()));
            }
            if app.get_webview_window(surface::LABEL).is_none() {
                tracing::error!(target: "ui", "no surface window: running without UI");
            }
            Ok(())
        })
        .build(tauri::generate_context!());

    match result {
        Ok(app) => app.run(move |_app, event| {
            if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
                // Closing a window never stops ASTRA; only an explicit Quit (code set) does.
                if code.is_none() {
                    api.prevent_exit();
                } else {
                    core.bus.publish(topics::APP_STOPPING, Source::Core, json!({}));
                    tracing::info!(target: "core", "ASTRA stopping");
                }
            }
        }),
        Err(e) => tracing::error!(target: "core", "ASTRA could not start: {e}"),
    }
}
