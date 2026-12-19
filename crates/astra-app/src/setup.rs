//! The first-run setup (ADR 0016): a small window of its own the first time
//! ASTRA opens after a new install — the language (the one of Windows
//! recommended), drop or notch, what to use, start with Windows and theme, an
//! AI to connect (optional) — and then it is gone; everything else lives in
//! Settings, which can show it again ("Set up again").
//!
//! `state/setup.json` says whether it is done. Someone who already used
//! ASTRA before this version (their settings exist) is never shown it.
//!
//! Before anything else, the notice (ADR 0017): what ASTRA does, what it
//! keeps and what leaves the PC. Until it is accepted (`state/consent.json`)
//! nothing starts — no drop, no service, no network — only this window;
//! closing it closes ASTRA. Accepting restarts ASTRA, which then starts as
//! usual (and the setup goes on where it was). Someone who had ASTRA before
//! the notice existed sees it once too, on its own.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::AppCore;

pub const LABEL: &str = "setup";
const FILE: &str = "setup.json";
const CONSENT_FILE: &str = "consent.json";
/// Raised when the notice says something new: everyone is asked again.
pub const CONSENT_VERSION: u32 = 3;

/// ASTRA is waiting for the notice to be accepted: only the setup runs.
static GATED: AtomicBool = AtomicBool::new(false);
/// Accepted: the restart under way must not be stopped by the window closing.
static ACCEPTED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Done {
    done: bool,
    /// The step to go on from after the restart that follows the notice.
    #[serde(skip_serializing_if = "Option::is_none")]
    resume: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Consent {
    version: u32,
    /// When it was accepted (Unix seconds).
    at: u64,
}

fn read(core: &AppCore) -> Option<Done> {
    std::fs::read(core.paths.state.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
}

fn write(core: &AppCore, done: bool) {
    write_state(core, &Done { done, resume: None });
}

fn write_state(core: &AppCore, state: &Done) {
    if let Ok(bytes) = serde_json::to_vec(state) {
        let _ = astra_core::backup::write_atomic(&core.paths.state.join(FILE), &bytes);
    }
}

/// The notice (this version of it) was accepted.
pub fn consented(core: &AppCore) -> bool {
    std::fs::read(core.paths.state.join(CONSENT_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Consent>(&b).ok())
        .is_some_and(|c| c.version >= CONSENT_VERSION)
}

/// Nothing may start before the notice is accepted: only this window opens.
pub fn gate(app: &AppHandle, core: &AppCore, already_set_up: bool) {
    // As `init` would: someone who used ASTRA before has the setup done.
    if read(core).is_none() {
        write(core, already_set_up);
    }
    crate::whatsnew::fresh_install(core, already_set_up);
    GATED.store(true, Ordering::SeqCst);
    tracing::info!(target: "core", "waiting for the notice to be accepted");
    open(app);
}

pub fn gated() -> bool {
    GATED.load(Ordering::SeqCst)
}

/// For the commands the setup window may call before the notice is accepted
/// (keys, sign-ins, start with Windows, Windows' permission): the page does
/// not call them until then, and this makes sure of it, since "nothing
/// starts and nothing leaves the PC before the notice" rests on it.
pub fn not_gated() -> Result<(), String> {
    if gated() {
        Err("consent".into())
    } else {
        Ok(())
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
        let (theme, glass) = {
            let a = core.appearance.lock();
            (crate::settings::window_theme(a.theme), a.glass)
        };
        let (width, height) = fitting_size(&app);
        let built = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("setup.html".into()))
            .title(title)
            .inner_size(width, height)
            .min_inner_size(width.min(560.0), height.min(420.0))
            .resizable(true)
            .maximizable(false)
            .minimizable(true)
            .center();
        let built = crate::settings::with_backdrop(built, theme, glass)
            .theme(theme)
            .focused(true)
            .additional_browser_args(crate::settings::BROWSER_ARGS)
            .build();
        match built {
            Ok(w) => {
                // Waiting for the notice: closing the window closes ASTRA.
                let app = app.clone();
                w.on_window_event(move |e| {
                    if matches!(e, tauri::WindowEvent::Destroyed) && gated() && !ACCEPTED.load(Ordering::SeqCst) {
                        tracing::info!(target: "core", "notice not accepted: ASTRA closes");
                        app.exit(0);
                    }
                });
            }
            Err(err) => {
                tracing::error!(target: "ui", %err, "cannot open the setup");
                // Waiting for the notice there is nothing else: no drop, no
                // tray. Without this window ASTRA would run on unseen, with no
                // way to accept or to quit.
                if gated() {
                    crate::logging::flush();
                    astra_platform::open::alert(
                        "ASTRA",
                        &format!(
                            "ASTRA no puede abrir su ventana de configuración y se cierra. Si vuelve a pasar, reinstala ASTRA (el instalador comprueba WebView2).

ASTRA cannot open its setup window and will close. If it happens again, reinstall ASTRA (the installer checks WebView2).

{err}"
                        ),
                    );
                    app.exit(0);
                }
            }
        }
    });
}

/// 760 × 600 (more with a larger text size), or less on a small screen: the
/// footer's buttons must stay on screen.
fn fitting_size(app: &AppHandle) -> (f64, f64) {
    let k = crate::settings::text_scale(&app.state::<Arc<AppCore>>());
    fitting(app, 760.0 * k, 600.0 * k, 480.0, 400.0)
}

/// `w` × `h` logical pixels, or less on a small screen (the work area of the
/// main screen, minus room for the title bar), never under `min_w` × `min_h`.
pub fn fitting(app: &AppHandle, w: f64, h: f64, min_w: f64, min_h: f64) -> (f64, f64) {
    let (mut w, mut h) = (w, h);
    if let Ok(Some(m)) = app.primary_monitor() {
        let scale = m.scale_factor().max(1.0);
        let area = m.work_area().size;
        w = f64::min(w, area.width as f64 / scale - 24.0);
        h = f64::min(h, area.height as f64 / scale - 56.0);
    }
    (w.max(min_w), h.max(min_h))
}

/// What the setup window shows: the notice first if it is still to be
/// accepted, and where to go on from after the restart that follows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupState {
    consent_needed: bool,
    /// The setup itself was done before (someone who had ASTRA already):
    /// only the notice is shown.
    done: bool,
    resume: Option<String>,
}

#[tauri::command]
pub fn setup_state(core: State<'_, Arc<AppCore>>) -> SetupState {
    let saved = read(&core).unwrap_or_default();
    SetupState {
        consent_needed: gated(),
        done: saved.done,
        resume: saved.resume,
    }
}

/// The notice accepted: written down, and ASTRA restarts to start for real.
#[tauri::command]
pub fn setup_consent(app: AppHandle, core: State<'_, Arc<AppCore>>) -> Result<(), String> {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let bytes = serde_json::to_vec(&Consent {
        version: CONSENT_VERSION,
        at,
    })
    .map_err(|e| e.to_string())?;
    astra_core::backup::write_atomic(&core.paths.state.join(CONSENT_FILE), &bytes).map_err(|e| e.to_string())?;
    let saved = read(&core).unwrap_or_default();
    if !saved.done {
        write_state(
            &core,
            &Done {
                done: false,
                resume: Some("shape".into()),
            },
        );
    }
    tracing::info!(target: "core", version = CONSENT_VERSION, "notice accepted; restarting");
    ACCEPTED.store(true, Ordering::SeqCst);
    app.request_restart();
    Ok(())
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
    if gated() {
        return;
    }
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
