//! `astra --uninstall-data`: run by the Windows uninstaller only when the user
//! ticked "Delete the application data" (bundle/nsis/hooks.nsh, ADR 0016),
//! from a copy of ASTRA, after ASTRA has been closed. Forgets ASTRA's keys
//! (Credential Manager) and deletes its settings, state, logs and backups.
//!
//! The relay (`bin`) stays while Claude Code, Codex or Cursor still point at
//! it: deleting it would make every one of their hooks fail. Settings › Coding
//! agents removes them; then a later uninstall takes the relay too. Nothing in
//! those tools' own files is touched here.
//!
//! Runs before anything else: no window, no single-instance, no log file.

use astra_core::agent_hooks::{self, Tool};

use crate::paths::Paths;

pub fn requested() -> bool {
    std::env::args().skip(1).any(|a| a == "--uninstall-data")
}

/// `astra --restore-banners`: run by every uninstall (not an update), with
/// ASTRA already closed — which may have been a kill, so its own goodbye that
/// puts Windows' banners back never ran.
pub fn restore_requested() -> bool {
    std::env::args().skip(1).any(|a| a == "--restore-banners")
}

pub fn restore() {
    let back = crate::notifications::restore_banners_from(&Paths::resolve().state);
    eprintln!("[astra] uninstall: {back} Windows banner settings put back");
}

/// Would deleting the relay break a coding agent's hooks?
fn relay_in_use(hook: &std::path::Path) -> bool {
    let Some(home) = dirs::home_dir() else { return true };
    [Tool::Claude, Tool::Codex, Tool::Cursor]
        .into_iter()
        .any(|t| agent_hooks::status(t, &agent_hooks::config_path(t, &home), hook).installed)
}

pub fn run() {
    let paths = Paths::resolve();
    // First: banners.json is the only record of what Windows had before.
    crate::notifications::restore_banners_from(&paths.state);
    let keys = astra_platform::secrets::delete_all();
    // The dictation model goes too (it can be hundreds of MB).
    for dir in [
        &paths.config,
        &paths.state,
        &paths.logs,
        &paths.backups,
        &paths.root.join("models"),
        &paths.root.join("updates"),
    ] {
        let _ = std::fs::remove_dir_all(dir);
    }
    let bin = paths.root.join("bin");
    let hook = bin.join(crate::agents::HOOK_EXE);
    let keep_relay = relay_in_use(&hook);
    if !keep_relay {
        let _ = std::fs::remove_dir_all(&bin);
    }
    // Only if nothing else is left (the uninstaller removes the program first).
    let _ = std::fs::remove_dir(&paths.root);
    eprintln!("[astra] uninstall: {keys} keys forgotten, data deleted, relay kept: {keep_relay}");
}
