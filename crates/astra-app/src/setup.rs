//! The first-run setup (ADR 0016): a small window of its own the first time
//! ASTRA opens after a new install — the language (the one of Windows
//! recommended), drop or notch, what to use, start with Windows and theme, an
//! AI to connect (optional) — and then it is gone; everything else lives in
//! Settings, which can show it again ("Set up again").
//!
//! `state/setup.json` says whether it is done. Someone who already used
//! ASTRA before this version (their settings exist) is never shown it.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::AppCore;

pub const LABEL: &str = "setup";
const FILE: &str = "setup.json";

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Done {
    done: bool,
}

fn read(core: &AppCore) -> Option<Done> {
    std::fs::read(core.paths.state.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
}

fn write(core: &AppCore, done: bool) {
    if let Ok(bytes) = serde_json::to_vec(&Done { done }) {
        let _ = astra_core::backup::write_atomic(&core.paths.state.join(FILE), &bytes);
    }
}

/// At start. `already_set_up`: ASTRA's settings existed before this start.
/// The first time this version runs, that decides: an existing user is done;
/// a new install is not (and is shown the setup until it is finished or
/// skipped, even if the window was closed in between).
pub fn init(app: &AppHandle, core: &Arc<AppCore>, already_set_up: bool) {
    let saved = read(core).map(|d| d.done);
    let (show, record) = decide(saved, already_set_up);
    if let Some(done) = record {
        write(core, done);
    }
    if show {
        tracing::info!(target: "core", "first run: setup shown");
        open(app);
    }
}

/// Whether to show the setup, and what to write down first (only the first
/// time this version runs).
fn decide(saved: Option<bool>, already_set_up: bool) -> (bool, Option<bool>) {
    match saved {
        Some(done) => (!done, None),
        None => (!already_set_up, Some(already_set_up)),
    }
}

/// Shows the setup window (or brings it forward).
pub fn open(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let core = app.state::<Arc<AppCore>>().inner().clone();
        // Copied out first: build() waits for the main thread (see settings::open).
        let title = core.catalog.lock().t("setup.title", &[]);
        let theme = crate::settings::window_theme(core.appearance.lock().theme);
        let built = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("setup.html".into()))
            .title(title)
            .inner_size(760.0, 600.0)
            .resizable(false)
            .maximizable(false)
            .minimizable(true)
            .center()
            .transparent(cfg!(windows))
            .effects(
                tauri::window::EffectsBuilder::new()
                    .effect(tauri::window::Effect::Mica)
                    .build(),
            )
            .background_color(if cfg!(windows) {
                tauri::window::Color(0, 0, 0, 0)
            } else {
                tauri::window::Color(31, 31, 35, 255)
            })
            .theme(theme)
            .focused(true)
            .additional_browser_args(crate::settings::BROWSER_ARGS)
            .build();
        if let Err(err) = built {
            tracing::error!(target: "ui", %err, "cannot open the setup");
        }
    });
}

/// Settings › General › "Set up again".
#[tauri::command]
pub fn setup_open(app: AppHandle) {
    open(&app);
}

/// The setup is over (finished, or skipped: what was not chosen stays as it
/// is). The window goes and the drop says hello where it lives.
#[tauri::command]
pub fn setup_finish(app: AppHandle, core: State<'_, Arc<AppCore>>, skipped: bool) {
    write(&core, true);
    tracing::info!(target: "core", skipped, "setup over");
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.close();
    }
    if let Some(s) = crate::surface::surface() {
        s.alert(false);
    }
}

#[cfg(test)]
mod tests {
    use super::decide;

    #[test]
    fn only_a_new_install_is_shown_the_setup_until_it_is_done() {
        // A new install: shown, and written down as not done.
        assert_eq!(decide(None, false), (true, Some(false)));
        // Someone who used ASTRA before: never shown.
        assert_eq!(decide(None, true), (false, Some(true)));
        // The window was closed without finishing: shown again.
        assert_eq!(decide(Some(false), true), (true, None));
        // Finished or skipped.
        assert_eq!(decide(Some(true), true), (false, None));
    }
}
