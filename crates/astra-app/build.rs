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
    "chat_cancel",
    "chat_reset",
    "chat_history",
    "chat_pick_files",
    "chat_capture",
    "chat_discard",
    "integrations_snapshot",
    "integrations_refresh",
    "integration_open_n8n",
    "open_url",
    "system_sample",
    "clipboard_items",
    "clipboard_copy",
    "notifications_dismiss",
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
];

fn main() {
    // The exe's icon is embedded here (Windows resource): rebuild it when the
    // pictures change, not only when the config does.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)))
        .expect("tauri build");
}
