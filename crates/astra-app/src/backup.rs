//! Backups from Settings: make one, save one where you like, restore one.
//!
//! The file format and its checks live in `astra_core::backup`. Restoring is
//! two steps so nothing is written by surprise: `backup_inspect` reads and
//! checks a file and shows what it holds; `backup_restore` then saves a copy of
//! the current settings first, writes the backup's files and restarts ASTRA so
//! every part starts from them.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use astra_core::backup::{self, Backup, Summary};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::AppCore;

/// Left in `state\` before restarting: the new ASTRA reopens Settings on Backups.
pub const REOPEN_MARKER: &str = "reopen-settings";

/// File-name label of the copy made before every restore (Settings shows it in
/// the user's language).
pub const AUTO_LABEL: &str = "auto";

/// The backup that was inspected and is waiting for "Restore", and its file.
static PENDING: Mutex<Option<(Backup, PathBuf)>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFile {
    pub name: String,
    pub modified_ms: i64,
    pub bytes: u64,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

fn stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H.%M.%S").to_string()
}

fn list(dir: &Path) -> Vec<BackupFile> {
    backup::list(dir)
        .into_iter()
        .filter_map(|p| {
            let meta = std::fs::metadata(&p).ok()?;
            Some(BackupFile {
                name: p.file_name()?.to_string_lossy().to_string(),
                modified_ms: meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or_default(),
                bytes: meta.len(),
            })
        })
        .collect()
}

/// Writes a backup of the current settings into ASTRA's folder. `spare`: the
/// backup about to be restored, which pruning must not delete.
fn make(core: &AppCore, label: Option<&str>, spare: Option<&Path>) -> Result<PathBuf, String> {
    let b = backup::create(&core.paths.config, env!("CARGO_PKG_VERSION"), now_ms());
    std::fs::create_dir_all(&core.paths.backups).map_err(|_| "disk".to_string())?;
    let path = core.paths.backups.join(backup::file_name(&stamp(), label));
    backup::write_atomic(&path, &backup::encode(&b)).map_err(|_| "disk".to_string())?;
    backup::prune(&core.paths.backups, backup::KEEP, AUTO_LABEL, spare);
    tracing::info!(target: "backup", file = %path.display(), parts = b.config.len(), "backup made");
    Ok(path)
}

/// A name from the list, resolved inside the backups folder only.
fn local(core: &AppCore, name: &str) -> Result<PathBuf, String> {
    let ok = !name.contains(['/', '\\', ':']) && !name.starts_with('.') && name.ends_with(backup::EXTENSION);
    if !ok {
        return Err("invalid".into());
    }
    Ok(core.paths.backups.join(name))
}

/// The dialog's title and file-type name, in ASTRA's language (Windows would
/// otherwise use its own).
fn dialog_texts(core: &AppCore, title: &str) -> (String, String) {
    let c = core.catalog.lock();
    (c.t(title, &[]), c.t("settings.backups.dialogFilter", &[]))
}

#[tauri::command]
pub fn backup_list(core: State<'_, Arc<AppCore>>) -> Vec<BackupFile> {
    list(&core.paths.backups)
}

#[tauri::command]
pub fn backup_create(core: State<'_, Arc<AppCore>>) -> Result<Vec<BackupFile>, String> {
    make(&core, None, None)?;
    Ok(list(&core.paths.backups))
}

/// Asks where to save a backup (Windows' own Save dialog). None if cancelled.
#[tauri::command]
pub async fn backup_export(app: AppHandle) -> Result<Option<String>, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let window = app.get_webview_window(crate::settings::LABEL);
    let b = backup::create(&core.paths.config, env!("CARGO_PKG_VERSION"), now_ms());
    let name = backup::file_name(&stamp(), None);
    let (title, filter) = dialog_texts(&core, "settings.backups.dialogSave");
    let dialog = app.dialog().clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut d = dialog
            .file()
            .set_title(&title)
            .add_filter(&filter, &[backup::EXTENSION])
            .set_file_name(&name);
        if let Some(w) = window.as_ref() {
            d = d.set_parent(w);
        }
        d.blocking_save_file()
    })
    .await
    .map_err(|_| "disk".to_string())?;
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    backup::write_atomic(&path, &backup::encode(&b)).map_err(|_| "disk".to_string())?;
    tracing::info!(target: "backup", file = %path.display(), "backup exported");
    Ok(path.file_name().map(|n| n.to_string_lossy().to_string()))
}

/// Reads and checks a backup — one from the list (`name`) or one picked with
/// Windows' Open dialog (`name` = None) — and says what it holds. Nothing is
/// written. None if the dialog was cancelled.
#[tauri::command]
pub async fn backup_inspect(app: AppHandle, name: Option<String>) -> Result<Option<Summary>, String> {
    let core = app.state::<Arc<AppCore>>().inner().clone();
    let path = match name {
        Some(n) => local(&core, &n)?,
        None => {
            let window = app.get_webview_window(crate::settings::LABEL);
            let (title, filter) = dialog_texts(&core, "settings.backups.dialogOpen");
            let dialog = app.dialog().clone();
            let picked = tauri::async_runtime::spawn_blocking(move || {
                let mut d = dialog.file().set_title(&title).add_filter(&filter, &[backup::EXTENSION]);
                if let Some(w) = window.as_ref() {
                    d = d.set_parent(w);
                }
                d.blocking_pick_file()
            })
            .await
            .map_err(|_| "disk".to_string())?;
            match picked.and_then(|p| p.into_path().ok()) {
                Some(p) => p,
                None => return Ok(None),
            }
        }
    };
    let meta = std::fs::metadata(&path).map_err(|_| "disk".to_string())?;
    if meta.len() as usize > backup::MAX_BYTES {
        return Err(backup::BackupError::TooLarge.code().into());
    }
    let bytes = std::fs::read(&path).map_err(|_| "disk".to_string())?;
    let b = backup::decode(&bytes).map_err(|e| {
        tracing::info!(target: "backup", "not restorable: {e}");
        e.code().to_string()
    })?;
    let summary = backup::summary(&b);
    *PENDING.lock() = Some((b, path));
    Ok(Some(summary))
}

/// Restores the inspected backup: the current settings are saved first, then
/// ASTRA restarts on the restored ones.
#[tauri::command]
pub fn backup_restore(app: AppHandle, core: State<'_, Arc<AppCore>>) -> Result<(), String> {
    let Some((b, source)) = PENDING.lock().take() else {
        return Err("nothing".into());
    };
    make(&core, Some(AUTO_LABEL), Some(&source))?;
    // From here to the restart nothing may save settings over the restored
    // ones (an automation, the tray's Do not disturb).
    let locked: Vec<&'static str> = {
        let mut read_only = core.read_only.lock();
        backup::files().filter(|f| read_only.insert(f)).collect()
    };
    if let Err(e) = backup::restore(&core.paths.config, &b) {
        tracing::warn!(target: "backup", "restore failed: {e}");
        let mut read_only = core.read_only.lock();
        for f in locked {
            read_only.remove(f);
        }
        return Err(e.code().to_string());
    }
    tracing::info!(target: "backup", parts = b.config.len(), "backup restored; restarting");
    let _ = std::fs::write(core.paths.state.join(REOPEN_MARKER), "backups");
    // Through the normal exit (logs flushed, single-instance released), then a
    // new ASTRA starts on the restored settings.
    app.request_restart();
    Ok(())
}

#[tauri::command]
pub fn backup_discard() {
    PENDING.lock().take();
}
