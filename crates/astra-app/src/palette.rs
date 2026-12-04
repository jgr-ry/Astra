//! What the command palette finds without an AI (astra-core `palette`): the
//! installed apps (the Start menu's own list on Windows, Store apps
//! included; the applications menu on Linux), the Files page's recent files
//! and the pages of Windows Settings. The page asks for the list once per
//! palette opened; the apps come from the list the chat's actions keep
//! (listed off the main thread, reused for two minutes).
//!
//! Only what these lists hold is ever started or opened: the page names an
//! app by its id from the list and a Settings page by its id in the table,
//! never a path or a link of its own. Files open through `files_open`.

use std::sync::Arc;

use astra_core::actions::App;
use astra_core::palette;
use astra_core::recent::RecentFile;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::AppCore;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaletteIndex {
    /// Apps worth listing, as named in the Start menu.
    pub apps: Vec<App>,
    /// The Files page's files that are still there, newest first.
    pub files: Vec<RecentFile>,
    /// Windows Settings pages that can be opened here (none off Windows).
    pub windows_settings: Vec<&'static str>,
}

/// The apps the palette lists (no uninstallers, read-mes or help files).
async fn apps() -> Vec<App> {
    crate::actions::apps()
        .await
        .iter()
        .filter(|a| palette::listed_app(a))
        .cloned()
        .collect()
}

/// An app the palette listed, by its id (exactly as the list gave it).
async fn listed(id: &str) -> Result<App, String> {
    crate::actions::apps()
        .await
        .iter()
        .find(|a| a.id == id && palette::listed_app(a))
        .cloned()
        .ok_or_else(|| "gone".to_string())
}

/// Everything the palette can find, for one palette opened.
#[tauri::command]
pub async fn palette_index(app: AppHandle) -> PaletteIndex {
    // The Files page's files only while it is on (screenshots, downloads or the phone).
    let files_on = {
        let core = app.state::<Arc<AppCore>>();
        let f = core.features.lock();
        f.screenshots || f.downloads || f.phone
    };
    let apps = apps().await;
    // Whether each file is still there is asked of the disk: off the main thread.
    let files = if files_on {
        tauri::async_runtime::spawn_blocking(crate::recent::present)
            .await
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let windows_settings = if astra_platform::desktop::settings_pages() {
        palette::windows_settings_ids()
    } else {
        Vec::new()
    };
    PaletteIndex {
        apps,
        files,
        windows_settings,
    }
}

/// A listed app's icon (`data:` URL), when the system has one (Windows).
#[tauri::command]
pub async fn palette_app_icon(id: String) -> Option<String> {
    let app = listed(&id).await.ok()?;
    crate::actions::icon(&app).await
}

/// Starts a listed app.
#[tauri::command]
pub async fn palette_launch(id: String) -> Result<(), String> {
    let app = listed(&id).await?;
    tauri::async_runtime::spawn_blocking(move || astra_platform::desktop::launch(&app))
        .await
        .map_err(|_| "system".to_string())??;
    tracing::info!(target: "core", "app started from the palette");
    Ok(())
}

/// Opens a page of Windows Settings from the palette's table, by its id.
#[tauri::command]
pub async fn palette_windows_settings(id: String) -> Result<(), String> {
    let uri = palette::windows_settings_uri(&id).ok_or("invalid")?;
    if !astra_platform::desktop::settings_pages() {
        return Err("unsupported".into());
    }
    tauri::async_runtime::spawn_blocking(move || astra_platform::desktop::open_uri(uri))
        .await
        .map_err(|_| "system".to_string())?
}
