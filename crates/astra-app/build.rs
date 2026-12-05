//! ASTRA's commands get a permission each (`allow-<command>`), so a window can
//! call only what its capability file grants it: the drop cannot store keys,
//! restore backups or edit Claude Code's settings; only Settings can.
//! Every command registered in `lib.rs` must be listed here (a UI test checks).

const COMMANDS: &[&str] = &[
    // The drop (surface).
    "surface_boot",
    "surface_set_shape",
    "bubble_set_expanded",
    "surface_set_focusable",
    "media_snapshot",
    "media_command",
    "media_seek",
    "lyrics_snapshot",
    "agents_snapshot",
    "agent_ack",
    "agent_decide",
    "agent_decline",
    "agent_answer",
    "agent_focus_terminal",
    "agent_open_editor",
    "agent_editor_available",
    "open_settings",
    "ai_key_present",
    "chat_send",
    "chat_ask_selection",
    "selection_replace",
    "selection_forget",
    "chat_cancel",
    "chat_reset",
    "chat_history",
    "chat_pick_files",
    "chat_capture",
    "chat_discard",
    "chat_retry",
    "chat_edit",
    "chat_describe",
    "chat_attach_found",
    "chat_copy",
    "chat_action_answer",
    "chat_open_found",
    "chat_open_link",
    "sounds_quiet",
    "integrations_snapshot",
    "integrations_refresh",
    "integration_open_n8n",
    "open_url",
    "system_sample",
    "clipboard_items",
    "clipboard_copy",
    "notifications_dismiss",
    "notifications_copy_code",
    "notifications_open",
    "notifications_mute",
    "timer_get",
    "timer_start",
    "timer_pause",
    "timer_resume",
    "timer_stop",
    "timer_add",
    "calc_eval",
    "calc_copy",
    "palette_index",
    "palette_app_icon",
    "palette_launch",
    "palette_windows_settings",
    "stopwatch_get",
    "stopwatch_start",
    "stopwatch_pause",
    "stopwatch_reset",
    "devices_low_battery",
    "reminders_get",
    "reminder_add",
    "reminder_remove",
    "note_get",
    "note_set",
    "note_copy",
    "dictation_status",
    "in_use_snapshot",
    "away_boot",
    "dictation_download",
    "dictation_cancel_download",
    "dictation_delete",
    "dictation_start",
    "dictation_stop",
    "dictation_discard",
    "snip_start",
    "snip_done",
    "snip_info",
    "sound_mixer",
    "sound_set_app",
    "sound_set_main",
    "sound_set_mic",
    "files_list",
    "files_open",
    "steam_now",
    "steam_play",
    "steam_downloads",
    "steam_week",
    "files_forget",
    "files_text",
    "files_drag",
    "today_snapshot",
    "today_join",
    "today_search_place",
    "today_add_calendar",
    "today_remove_calendar",
    "phone_status",
    "phone_answer",
    "phone_cancel",
    "phone_copy",
    "phone_reveal",
    "phone_devices",
    "phone_send",
    "phone_set_pin",
    "phone_drop_target",
    "shortcuts_copy",
    "shortcuts_open",
    "shortcuts_status",
    "shortcuts_setup",
    "shortcuts_new_token",
    "shortcuts_copy_setup",
    "apple_status",
    "dynamic_lock_set",
    "apple_open_windows",
    "whats_new",
    "whats_new_seen",
    // Both windows.
    "ui_log",
    "settings_set",
    "app_quit",
    "system_quiet",
    "clipboard_clear",
    "notifications_snapshot",
    // Settings.
    "settings_get",
    "autostart_set",
    "open_folder",
    "third_party_notices",
    "agent_hooks_status",
    "agent_hooks_preview",
    "agent_hooks_apply",
    "ai_key_set",
    "ai_provider_key_set",
    "ai_models",
    "integration_key_set",
    "connect_open",
    "connect_clipboard",
    "connect_detect",
    "connect_import",
    "connect_openrouter",
    "connect_cancel",
    "ai_billing_open",
    "dev_logs",
    "dev_events",
    "notifications_request_access",
    "notifications_open_privacy",
    "automations_get",
    "automations_set",
    "automations_run",
    "backup_list",
    "backup_create",
    "backup_export",
    "backup_inspect",
    "backup_restore",
    "backup_discard",
    "update_check",
    "update_install",
    "setup_open",
    "setup_finish",
    "setup_state",
    "setup_consent",
    "about_info",
];

fn main() {
    // The exe's icon is embedded here (Windows resource): rebuild it when the
    // pictures change, not only when the config does.
    println!("cargo:rerun-if-changed=icons");
    println!("cargo:rerun-if-changed=licenses");
    build_info();
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)))
        .expect("tauri build");
}

/// Settings › About shows the commit and the date this build was made from
/// (`ASTRA_COMMIT`, `ASTRA_BUILT`); outside a git checkout, nothing.
fn build_info() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for f in [".git/HEAD", ".git/refs/heads/main", ".git/packed-refs"] {
        if root.join(f).exists() {
            println!("cargo:rerun-if-changed={}", root.join(f).display());
        }
    }
    let commit = std::process::Command::new("git")
        .args(["rev-parse", "--short=8", "HEAD"])
        .current_dir(&root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let built = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    println!("cargo:rustc-env=ASTRA_COMMIT={commit}");
    println!("cargo:rustc-env=ASTRA_BUILT={built}");
}
