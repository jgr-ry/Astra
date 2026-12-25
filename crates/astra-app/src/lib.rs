//! ASTRA for Windows — process wiring.
//!
//! Boot order (ASTRA_ARCHITECTURE.md §5.4.1): paths + logging → single instance →
//! configuration → bus/state → language → surface (Bubble) → services → tray.

mod actions;
mod agents;
mod airpods;
mod airpods_smart;
mod apple;
mod automations;
mod away;
mod backup;
mod calc;
mod call_controls;
mod chat;
mod commands;
mod connect;
mod contacts;
mod dev;
mod device_battery;
mod dictation;
mod features;
mod host;
mod icloud;
mod in_use;
mod input;
mod integrations;
mod iphone;
mod iphone_sync;
mod library;
mod live;
mod logging;
mod lyrics;
mod media;
mod memory;
mod note;
mod notif_ai;
mod notifications;
mod palette;
mod paths;
mod personality;
mod phone;
mod power;
mod presentation;
mod printer;
mod probe;
mod proximity;
mod push;
mod quick;
mod recent;
mod record;
#[cfg(test)]
mod release_checks;
mod reminders;
mod remote;
mod screen_time;
mod selection;
mod settings;
mod setup;
mod shortcuts;
mod shots;
mod siri;
mod smart_home;
mod snip;
mod sound;
mod steam;
mod surface;
mod system;
mod timer;
mod today;
mod tray;
mod uninstall;
mod updates;
mod upload;
mod voice;
mod wallpaper;
mod watching;
mod welcome;
mod whatsnew;

use std::path::Path;
use std::sync::Arc;

use astra_core::automations::AutomationsConfig;
use astra_core::bus::topics;
use astra_core::config::{
    self, AccessibilityConfig, AiConfig, AppearanceConfig, ConfigDomain, DeveloperConfig, FeaturesConfig, GeneralConfig,
    IntegrationsConfig, LoadOutcome, MotionConfig, MotionPreset, NotificationsConfig, PersonalityConfig, ShortcutsConfig,
};
use astra_core::i18n::{self, Catalog, ResolvedLanguage};
use astra_core::{Bus, Source, StateStore};
use parking_lot::Mutex;
use serde_json::json;
use tauri::Manager;

pub use paths::Paths;

/// Everything the commands and the driver share.
/// A settings file that could not be used at start, for the drop to tell.
pub struct RecoveredFile {
    /// Its file name (`general.json`).
    pub file: &'static str,
    /// The name it was set aside under; empty when it was left in place
    /// (locked or unreadable: read-only this session).
    pub kept: String,
}

/// Config files set aside (or left unreadable) at start.
pub static RECOVERED: Mutex<Vec<RecoveredFile>> = Mutex::new(Vec::new());

pub struct AppCore {
    pub paths: Paths,
    pub bus: Bus,
    pub state: StateStore,
    pub general: Mutex<GeneralConfig>,
    pub appearance: Mutex<AppearanceConfig>,
    pub motion: Mutex<MotionConfig>,
    pub accessibility: Mutex<AccessibilityConfig>,
    pub ai: Mutex<AiConfig>,
    pub integrations: Mutex<IntegrationsConfig>,
    pub shortcuts: Mutex<ShortcutsConfig>,
    pub automations: Mutex<AutomationsConfig>,
    pub features: Mutex<FeaturesConfig>,
    pub notifications: Mutex<NotificationsConfig>,
    /// The mascot, the modes and the achievements (Settings › Personality).
    pub personality: Mutex<PersonalityConfig>,
    pub developer: Mutex<DeveloperConfig>,
    pub language: Mutex<ResolvedLanguage>,
    pub catalog: Mutex<Catalog>,
    /// Windows' "Animation effects" are off (kept current by `system`).
    pub system_reduced_motion: std::sync::atomic::AtomicBool,
    /// Windows' text size, contrast theme, transparency and accent (kept
    /// current by `system`).
    pub system_look: Mutex<astra_platform::look::SystemLook>,
    /// Config files written by a newer ASTRA: read, never saved over.
    pub read_only: Mutex<std::collections::HashSet<&'static str>>,
}

impl AppCore {
    /// Saves a domain unless its file came from a newer ASTRA ("readOnly").
    pub fn save<T: ConfigDomain>(&self, value: &T) -> Result<(), String> {
        if self.read_only.lock().contains(T::FILE) {
            return Err("readOnly".into());
        }
        config::save(&self.paths.config, value).map_err(|e| {
            tracing::warn!(target: "core", file = T::FILE, "cannot save config: {e}");
            "disk".to_string()
        })
    }
}

impl AppCore {
    /// Reduced motion is on when the user picked it, or when Windows' animation
    /// effects are off and the user lets ASTRA follow the system (the default).
    pub fn reduced_motion(&self) -> bool {
        let m = self.motion.lock();
        m.preset == MotionPreset::Reduced
            || (m.follow_system && self.system_reduced_motion.load(std::sync::atomic::Ordering::Relaxed))
    }
}

/// Loads one config domain, reports anything unusual, and writes the file back
/// when that is safe and useful (first run, after a migration or a recovery).
fn load_domain<T: ConfigDomain>(
    dir: &Path,
    bus: &Bus,
    catalog: &Catalog,
    read_only: &mut std::collections::HashSet<&'static str>,
) -> T {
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
            read_only.insert(T::FILE);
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
            let message = if quarantined.is_some() {
                catalog.t("notice.configRecovered", &[("file", &kept)])
            } else {
                // Still there but unreadable (locked by another program): left
                // alone, and not saved over this session.
                read_only.insert(T::FILE);
                catalog.t("notice.configLocked", &[("file", T::FILE)])
            };
            // Told in the drop once it is up (nothing can show it this early).
            RECOVERED.lock().push(RecoveredFile {
                file: T::FILE,
                kept: kept.clone(),
            });
            bus.publish(
                topics::CONFIG_RECOVERED,
                Source::Core,
                json!({ "file": T::FILE, "kept": kept, "message": message }),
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

/// The features file; the first time, it takes over the two switches that used
/// to live in general.json ("showMedia", "clipboardHistory").
fn load_features(
    dir: &Path,
    bus: &Bus,
    catalog: &Catalog,
    read_only: &mut std::collections::HashSet<&'static str>,
) -> FeaturesConfig {
    let fresh = !dir.join(FeaturesConfig::FILE).exists();
    let mut features = load_domain::<FeaturesConfig>(dir, bus, catalog, read_only);
    if fresh {
        let old: serde_json::Value = std::fs::read(dir.join(GeneralConfig::FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if old.get("showMedia").and_then(|v| v.as_bool()) == Some(false) {
            features.media = false;
        }
        if old.get("clipboardHistory").and_then(|v| v.as_bool()) == Some(false) {
            features.clipboard = false;
        }
        if !features.media || !features.clipboard {
            let _ = config::save(dir, &features);
        }
    }
    features
}

pub fn run() {
    // `--probe <file>`: a read-only check of this PC, then out (tools\dev\probe.cmd).
    if let Some(out) = probe::requested() {
        probe::run(&out);
        return;
    }
    // `--uninstall-data`: the Windows uninstaller's "delete the application data".
    if uninstall::requested() {
        uninstall::run();
        return;
    }
    if uninstall::restore_requested() {
        uninstall::restore();
        return;
    }
    // Before any thread or GTK starts (Linux: XWayland on GNOME).
    host::prepare_environment();
    astra_platform::keep_mta();
    let paths = Paths::resolve();
    let paths_logs = paths.logs.clone();
    // Before anything is saved: was ASTRA set up here already (an update)?
    let already_set_up = paths.config.join("general.json").exists();
    if let Err(why) = paths.ensure() {
        // An antivirus' "controlled folder access", a full disk, a profile
        // whose AppData is read-only: nothing could be saved — not even the
        // notice being accepted, which would then be asked at every start.
        astra_platform::open::alert(
            "ASTRA",
            &format!(
                "ASTRA no puede crear su carpeta de datos y no puede arrancar sin ella. Comprueba el antivirus (acceso controlado a carpetas) o el espacio en disco.

ASTRA cannot create its data folder and cannot start without it. Check your antivirus (controlled folder access) or the disk space.

{why}"
            ),
        );
        return;
    }
    // Read before logging starts: it decides the log level. Only a peek: the
    // real load (which may set a broken file aside, and says so) comes below.
    let verbose = config::peek::<DeveloperConfig>(&paths.config).is_some_and(|d| d.verbose);
    logging::init(&paths.logs, verbose);
    tracing::info!(target: "core", version = env!("CARGO_PKG_VERSION"), root = %paths.root.display(), "ASTRA starting");

    let bus = Bus::default();
    // The language comes first so a recovery notice can already be localised.
    // A peek, so a broken general.json is still recovered (and told) below.
    let general_peek = config::peek::<GeneralConfig>(&paths.config).unwrap_or_default();
    let system_languages = astra_platform::ui_languages();
    let language = i18n::resolve(&general_peek.language, &system_languages, &i18n::supported());
    let catalog = Catalog::bundled(&language.tag);
    tracing::info!(target: "core", ?system_languages, ?language, "language");

    let mut read_only = std::collections::HashSet::new();
    let developer = load_domain::<DeveloperConfig>(&paths.config, &bus, &catalog, &mut read_only);
    let general = load_domain::<GeneralConfig>(&paths.config, &bus, &catalog, &mut read_only);
    let appearance = load_domain::<AppearanceConfig>(&paths.config, &bus, &catalog, &mut read_only);
    let motion = load_domain::<MotionConfig>(&paths.config, &bus, &catalog, &mut read_only);
    let accessibility = load_domain::<AccessibilityConfig>(&paths.config, &bus, &catalog, &mut read_only);
    let ai = load_domain::<AiConfig>(&paths.config, &bus, &catalog, &mut read_only);
    let integrations = load_domain::<IntegrationsConfig>(&paths.config, &bus, &catalog, &mut read_only);
    let shortcuts = load_domain::<ShortcutsConfig>(&paths.config, &bus, &catalog, &mut read_only);
    let automations = load_domain::<AutomationsConfig>(&paths.config, &bus, &catalog, &mut read_only);
    let mut features = load_features(&paths.config, &bus, &catalog, &mut read_only);
    // What this system cannot do stays off (in memory: the file is untouched).
    let platform = settings::platform();
    features.notifications &= platform.notifications;
    features.clipboard &= platform.clipboard;
    let notifications = load_domain::<NotificationsConfig>(&paths.config, &bus, &catalog, &mut read_only);
    let personality = load_domain::<PersonalityConfig>(&paths.config, &bus, &catalog, &mut read_only).sanitized();
    let general = general.sanitized();
    let notifications = notifications.sanitized();
    let automations = automations.sanitized();
    let ai = ai.sanitized();
    let system_reduced_motion = !astra_platform::animations_enabled();
    let system_look = astra_platform::look::system_look();
    tracing::info!(target: "core", ?system_look, "system look");

    let core = Arc::new(AppCore {
        paths,
        bus,
        state: StateStore::default(),
        general: Mutex::new(general),
        appearance: Mutex::new(appearance),
        motion: Mutex::new(motion),
        accessibility: Mutex::new(accessibility),
        ai: Mutex::new(ai),
        integrations: Mutex::new(integrations),
        shortcuts: Mutex::new(shortcuts),
        automations: Mutex::new(automations),
        features: Mutex::new(features),
        notifications: Mutex::new(notifications),
        personality: Mutex::new(personality),
        developer: Mutex::new(developer),
        language: Mutex::new(language),
        catalog: Mutex::new(catalog),
        system_reduced_motion: std::sync::atomic::AtomicBool::new(system_reduced_motion),
        system_look: Mutex::new(system_look),
        read_only: Mutex::new(read_only),
    });

    // Windows: no WebView2 (removed by a "debloat" tool, or broken mid-update)
    // would otherwise be a silent death — the window is created inside Tauri's
    // setup, whose failure is a panic with no console to print it to. The
    // installer brings WebView2 along; running the installer again puts it back.
    #[cfg(windows)]
    if let Err(e) = tauri::webview_version() {
        tracing::error!(target: "core", "WebView2 not available: {e}");
        logging::flush();
        astra_platform::open::alert(
            "ASTRA",
            &format!(
                "ASTRA necesita Microsoft Edge WebView2 y no lo encuentra en este PC. Vuelve a ejecutar el instalador de ASTRA (lo instala) o instálalo desde microsoft.com.

ASTRA needs Microsoft Edge WebView2 and cannot find it on this PC. Run ASTRA's installer again (it installs it) or install it from microsoft.com.

{e}"
            ),
        );
        return;
    }

    let setup_core = core.clone();
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // A second launch talks to this one instead of starting another ASTRA:
            // `--settings` opens Settings, `--palette` the palette (with what is
            // selected), anything else shows the drop (or, while the notice
            // waits to be accepted, the notice).
            if setup::gated() {
                setup::open(app);
            } else if argv.iter().any(|a| a == "--settings") {
                settings::open(app, None);
            } else if argv.iter().any(|a| a == "--palette") {
                input::palette(app);
            } else if let Some(s) = surface::surface() {
                s.reveal();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(core.clone())
        .invoke_handler(tauri::generate_handler![
            commands::surface_boot,
            commands::surface_set_shape,
            commands::surface_swipeable,
            commands::bubble_set_expanded,
            commands::ui_log,
            commands::media_snapshot,
            commands::lyrics_snapshot,
            commands::media_command,
            commands::media_seek,
            commands::agents_snapshot,
            commands::agent_ack,
            commands::agent_decide,
            commands::agent_decline,
            commands::agent_answer,
            commands::agent_focus_terminal,
            commands::agent_open_editor,
            commands::agent_editor_available,
            settings::settings_get,
            settings::settings_set,
            settings::autostart_set,
            settings::open_folder,
            settings::third_party_notices,
            settings::agent_hooks_status,
            settings::agent_hooks_preview,
            settings::agent_hooks_apply,
            commands::open_settings,
            chat::ai_key_present,
            chat::ai_provider_key_set,
            chat::ai_models,
            chat::ai_key_set,
            chat::chat_send,
            chat::chat_ask_selection,
            selection::selection_replace,
            selection::selection_forget,
            chat::chat_cancel,
            chat::chat_reset,
            chat::chat_history,
            chat::chat_pick_files,
            chat::chat_capture,
            chat::chat_discard,
            chat::chat_retry,
            chat::chat_edit,
            chat::chat_describe,
            chat::chat_attach_found,
            chat::chat_copy,
            actions::chat_action_answer,
            actions::chat_open_found,
            actions::chat_open_link,
            commands::sounds_quiet,
            chat::surface_set_focusable,
            commands::integrations_snapshot,
            commands::integration_key_set,
            connect::connect_open,
            connect::connect_clipboard,
            connect::connect_detect,
            connect::connect_import,
            connect::connect_openrouter,
            connect::connect_cancel,
            connect::ai_billing_open,
            commands::open_url,
            commands::system_sample,
            input::clipboard_items,
            input::clipboard_copy,
            input::clipboard_clear,
            commands::dev_logs,
            commands::dev_events,
            commands::app_quit,
            commands::system_quiet,
            commands::integrations_refresh,
            commands::integration_open_n8n,
            live::live_status,
            live::live_sign_in,
            live::live_sign_out,
            live::live_cancel,
            live::live_device_open,
            live::live_advanced_set,
            live::live_key_open,
            live::live_key_connect,
            live::live_repos,
            live::live_workflows,
            live::live_snapshot,
            live::live_open,
            notifications::notifications_snapshot,
            notifications::notifications_request_access,
            notifications::notifications_open_privacy,
            notifications::notifications_dismiss,
            notifications::notifications_copy_code,
            notif_ai::notifications_summarize,
            notif_ai::notifications_summary_cancel,
            notif_ai::parcels_detect,
            notif_ai::parcels_track,
            notifications::notifications_open,
            notifications::notifications_mute,
            timer::timer_get,
            timer::timer_start,
            timer::timer_pause,
            timer::timer_resume,
            timer::timer_stop,
            timer::timer_add,
            calc::calc_eval,
            calc::calc_copy,
            palette::palette_index,
            palette::palette_app_icon,
            palette::palette_launch,
            palette::palette_windows_settings,
            timer::stopwatch_get,
            timer::stopwatch_start,
            timer::stopwatch_pause,
            timer::stopwatch_reset,
            device_battery::devices_low_battery,
            reminders::reminders_get,
            reminders::reminder_add,
            reminders::reminder_remove,
            note::note_get,
            note::note_set,
            note::note_copy,
            dictation::dictation_status,
            in_use::in_use_snapshot,
            call_controls::call_info,
            call_controls::call_mute,
            call_controls::call_hang_up,
            call_controls::call_focus,
            away::away_boot,
            dictation::dictation_download,
            dictation::dictation_cancel_download,
            dictation::dictation_delete,
            dictation::dictation_start,
            dictation::dictation_stop,
            dictation::dictation_discard,
            voice::voice_status,
            voice::voice_speak,
            voice::voice_stop_speaking,
            voice::voice_done,
            voice::voice_cancel,
            voice::voice_listen_now,
            voice::voice_voices,
            voice::voice_try,
            chat::screen_look,
            snip::snip_start,
            snip::snip_done,
            snip::snip_info,
            sound::sound_mixer,
            sound::sound_set_app,
            sound::sound_set_main,
            sound::sound_set_mic,
            sound::sound_outputs,
            sound::sound_set_output,
            recent::files_list,
            recent::files_open,
            steam::steam_now,
            steam::steam_play,
            steam::steam_downloads,
            steam::steam_week,
            printer::printer_now,
            printer::printer_queue,
            screen_time::screen_time_summary,
            screen_time::screen_time_clear,
            quick::quick_try,
            dev::dev_now,
            dev::dev_open,
            dev::dev_copy,
            dev::dev_stop,
            dev::dev_open_error,
            dev::dev_helper_status,
            dev::dev_helper_add_to_path,
            watching::watching_list,
            watching::watching_remove,
            watching::watching_clear,
            watching::watching_open,
            sound::sound_custom_pick,
            sound::sound_custom_reset,
            sound::sound_custom_read,
            library::files_thumb,
            library::files_browse,
            library::files_search,
            library::files_keep,
            library::files_pin_folder,
            library::files_open_with,
            library::files_copy,
            library::files_copy_path,
            library::files_rename,
            library::files_move,
            library::files_trash,
            library::files_undo,
            library::files_zip,
            library::files_unzip,
            library::files_cancel,
            library::files_give,
            library::files_drag,
            library::files_folder_add,
            recent::files_text,
            shots::shot_current,
            shots::shot_copy,
            shots::shot_edit,
            shots::shot_save,
            shots::shot_file,
            shots::shot_open,
            shots::shot_drag,
            shots::shot_dismiss,
            record::record_status,
            record::record_start,
            record::record_stop,
            record::record_mics,
            today::today_snapshot,
            today::today_join,
            today::today_search_place,
            today::today_add_calendar,
            today::today_remove_calendar,
            phone::phone_status,
            phone::phone_answer,
            phone::phone_cancel,
            phone::phone_copy,
            phone::phone_reveal,
            phone::phone_devices,
            phone::phone_send,
            phone::phone_set_pin,
            phone::phone_drop_target,
            shortcuts::shortcuts_status,
            shortcuts::shortcuts_setup,
            shortcuts::shortcuts_new_token,
            shortcuts::shortcuts_copy_setup,
            shortcuts::shortcuts_copy,
            shortcuts::shortcuts_open,
            iphone::iphone_status,
            iphone_sync::iphone_note_queue,
            iphone_sync::iphone_notes_clear,
            upload::iphone_upload_pick,
            upload::iphone_upload_open,
            remote::remote_setup,
            remote::remote_new_secret,
            remote::remote_copy_link,
            remote::remote_send_clipboard,
            push::push_status,
            push::push_test,
            push::push_forget,
            push::push_find_phone,
            smart_home::home_status,
            smart_home::home_test,
            smart_home::home_save,
            smart_home::home_forget,
            smart_home::home_entities,
            smart_home::home_act,
            smart_home::home_snapshot,
            apple::apple_status,
            apple::dynamic_lock_set,
            apple::apple_open_windows,
            proximity::apple_lock_state,
            icloud::icloud_open_page,
            icloud::icloud_connect,
            icloud::icloud_reload,
            icloud::icloud_disconnect,
            icloud::icloud_status,
            icloud::icloud_photos_pick,
            contacts::contacts_status,
            contacts::contacts_refresh,
            media::apple_music_favorite,
            media::apple_music_favorite_toggle,
            airpods::airpods_noise,
            airpods::airpods_noise_set,
            airpods_smart::airpods_route_undo,
            airpods_smart::airpods_hearing,
            whatsnew::whats_new,
            whatsnew::whats_new_seen,
            automations::automations_get,
            automations::automations_set,
            automations::automations_run,
            backup::backup_list,
            backup::backup_create,
            backup::backup_export,
            backup::backup_inspect,
            backup::backup_restore,
            backup::backup_discard,
            updates::update_check,
            updates::update_install,
            setup::setup_open,
            setup::setup_finish,
            setup::setup_state,
            setup::setup_consent,
            settings::about_info,
            personality::mode_apply,
            personality::achievement_bump,
            personality::achievements_get,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            // Nothing starts before the notice is accepted (ADR 0017): no
            // drop, no service, no network — only the setup window.
            if !setup::consented(&setup_core) {
                setup::gate(&handle, &setup_core, already_set_up);
                return Ok(());
            }
            settings::keep_autostart(&setup_core);
            settings::warm_keys(&handle);
            power::init(&setup_core);
            // Before the drop loads: it asks for the chat kept from last time.
            chat::restore(&handle, &setup_core);
            // Automations listen first, so they hear the others start.
            automations::start(&handle, setup_core.clone());
            surface::start(&handle, setup_core.clone());
            // The wallpaper's colour, only while the glass or that accent wants it.
            wallpaper::apply(&handle, &setup_core.appearance.lock().clone());
            media::start(&handle, setup_core.clone());
            watching::apply(&handle, &setup_core);
            dev::apply(&handle, &setup_core);
            agents::start(&handle, setup_core.clone());
            integrations::start(&handle, setup_core.clone());
            shots::init(&handle);
            live::start(&handle, setup_core.clone());
            input::apply(&handle, &setup_core);
            notifications::init(&handle, &setup_core);
            timer::init(&handle, &setup_core);
            reminders::init(&handle, &setup_core);
            in_use::start(&handle, &setup_core);
            // Do not disturb a presentation left on (ASTRA closed meanwhile) goes off first.
            presentation::init(&handle, &setup_core);
            presentation::start(&handle, &setup_core);
            // «Oye ASTRA», when it is on and the model is there.
            voice::apply(&handle, &setup_core);
            quick::apply(&handle, &setup_core);
            away::start(&handle, &setup_core);
            steam::start(&handle, &setup_core);
            printer::start(&handle, &setup_core);
            screen_time::start(&setup_core);
            library::init(&handle, &setup_core);
            recent::init(&handle, &setup_core);
            contacts::init(&setup_core);
            device_battery::apply(&handle, &setup_core);
            today::init(&handle, &setup_core);
            phone::apply(&handle, &setup_core);
            airpods::apply(&handle, &setup_core);
            proximity::apply(&setup_core);
            shortcuts::apply(&handle, &setup_core);
            smart_home::start(&handle, setup_core.clone());
            {
                let core = setup_core.clone();
                voice::set_home_handler(Box::new(move |cmd| smart_home::voice_command(&core, cmd)));
            }
            whatsnew::init(&setup_core, already_set_up);
            personality::init(&handle, &setup_core);
            setup::init(&handle, &setup_core, already_set_up);
            updates::start(&handle, &setup_core);
            let dnd = setup_core.general.lock().do_not_disturb;
            let catalog = setup_core.catalog.lock().clone();
            // Without a tray (Linux without an indicator library: the crate
            // panics) ASTRA still runs: the drop and Settings work without it.
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tray::build(&handle, &catalog, dnd))) {
                Ok(Ok(())) => {}
                Ok(Err(err)) => tracing::error!(target: "ui", %err, "no tray icon"),
                Err(_) => tracing::error!(target: "ui", "no tray icon (the tray library failed)"),
            }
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
        Ok(app) => app.run(move |app, event| match event {
            tauri::RunEvent::ExitRequested { api, code, .. } => {
                // Closing a window never stops ASTRA; only an explicit Quit (code set) does.
                if code.is_none() {
                    api.prevent_exit();
                } else {
                    core.bus.publish(topics::APP_STOPPING, Source::Core, json!({}));
                    tracing::info!(target: "core", "ASTRA stopping");
                    // Windows' banners that ASTRA hid come back while it is not running.
                    notifications::restore_banners(app, &core);
                    // Do not disturb that a presentation turned on does not outlive ASTRA.
                    presentation::at_exit(&core);
                    // What is being watched is kept where it is.
                    watching::at_exit(&core);
                }
            }
            tauri::RunEvent::Exit => {
                // A recording going on is finished, its file kept.
                record::stop_at_exit(app);
                quick::stop();
                airpods::stop();
                proximity::stop();
                logging::flush();
            }
            _ => {}
        }),
        Err(e) => {
            tracing::error!(target: "core", "ASTRA could not start: {e}");
            logging::flush();
            // Not only in the log: whoever started it sees why.
            astra_platform::open::alert(
                "ASTRA",
                &format!(
                    "ASTRA no ha podido arrancar / ASTRA could not start.\n\n{e}\n\nRegistro / Log: {}",
                    paths_logs.display()
                ),
            );
        }
    }
}
