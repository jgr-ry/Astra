//! "What's new" after an update (ADR 0015): the drop says once what this
//! version brings. `state/version.json` keeps the last version the user saw.

use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::{surface, AppCore};

const FILE: &str = "version.json";
const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// The version to tell the user about, until they have seen it.
static PENDING: Mutex<Option<String>> = Mutex::new(None);

#[derive(Serialize, Deserialize)]
struct Seen {
    seen: String,
}

fn save(core: &AppCore) {
    if let Ok(bytes) = serde_json::to_vec(&Seen {
        seen: CURRENT.to_string(),
    }) {
        let _ = astra_core::backup::write_atomic(&core.paths.state.join(FILE), &bytes);
    }
}

/// While the notice waits on a new install: this version is the one seen. The
/// language chosen before accepting saves settings, so the start after the
/// notice would otherwise take the install for an update and show its news.
pub fn fresh_install(core: &AppCore, already_set_up: bool) {
    if !already_set_up && !core.paths.state.join(FILE).exists() {
        save(core);
    }
}

/// `already_set_up`: ASTRA's settings were there before this start.
pub fn init(core: &Arc<AppCore>, already_set_up: bool) {
    let seen = std::fs::read(core.paths.state.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Seen>(&b).ok())
        .map(|s| s.seen);
    let pending = astra_core::whatsnew::announce(seen.as_deref(), CURRENT, already_set_up);
    if pending.is_none() && seen.as_deref() != Some(CURRENT) {
        // A fresh install (or a step back): nothing to tell, this is the one seen.
        save(core);
    }
    tracing::info!(target: "core", seen = ?seen, pending = ?pending, "what's new");
    let tell = pending.is_some() && !core.general.lock().do_not_disturb;
    *PENDING.lock() = pending;
    if tell {
        // Once the drop is up, it comes out to say so (not over a game).
        tauri::async_runtime::spawn(async {
            tokio::time::sleep(Duration::from_secs(5)).await;
            if PENDING.lock().is_some() {
                if let Some(s) = surface::surface() {
                    s.alert(false);
                }
            }
        });
    }
}

/// The version whose news the drop shows, if the user has not seen them.
#[tauri::command]
pub fn whats_new() -> Option<String> {
    PENDING.lock().clone()
}

/// Seen: not shown again.
#[tauri::command]
pub fn whats_new_seen(_app: AppHandle, core: State<'_, Arc<AppCore>>) {
    if PENDING.lock().take().is_some() {
        save(&core);
    }
}
