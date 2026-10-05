//! Commands the surface window may call. Thin: they hand over to the core or the
//! Bubble driver and never block on the system.

use std::sync::Arc;

use astra_core::config::{DisplayMode, MotionPreset, Theme};
use astra_core::i18n::ResolvedLanguage;
use serde::Serialize;
use tauri::State;

use astra_core::media::MediaCommand;

use crate::agents::{self, AgentsPayload};
use crate::media::{self, MediaPayload};
use crate::surface::{self, PlacementPayload, Shape};
use crate::AppCore;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootInfo {
    version: &'static str,
    language: ResolvedLanguage,
    theme: Theme,
    reduced_motion: bool,
    motion_preset: MotionPreset,
    show_media: bool,
    display_mode: DisplayMode,
    /// Developer Mode: outline the window and show the body's state.
    outline: bool,
    placement: Option<PlacementPayload>,
}

#[tauri::command]
pub fn surface_boot(core: State<'_, Arc<AppCore>>) -> BootInfo {
    // One lock per mutex: a guard taken inside a struct literal lives until the
    // end of it, and parking_lot mutexes are not re-entrant.
    let (show_media, display_mode) = {
        let g = core.general.lock();
        (g.show_media, g.display_mode)
    };
    BootInfo {
        version: env!("CARGO_PKG_VERSION"),
        language: core.language.lock().clone(),
        theme: core.appearance.lock().theme,
        reduced_motion: core.reduced_motion(),
        motion_preset: core.motion.lock().preset,
        show_media,
        display_mode,
        outline: core.developer.lock().outline,
        placement: surface::surface().and_then(|s| s.placement()),
    }
}

/// The body's current shape (window-logical px); outside it, clicks go through.
#[tauri::command]
pub fn surface_set_shape(x: f64, y: f64, width: f64, height: f64) {
    if let Some(s) = surface::surface() {
        let ok = [x, y, width, height].iter().all(|v| v.is_finite());
        s.set_shape(if ok {
            Shape {
                x,
                y,
                w: width.max(0.0),
                h: height.max(0.0),
            }
        } else {
            Shape::default()
        });
    }
}

#[tauri::command]
pub fn bubble_set_expanded(expanded: bool) {
    if let Some(s) = surface::surface() {
        s.set_expanded(expanded);
    }
}

/// The UI writes to the same log as the core.
#[tauri::command]
pub fn ui_log(level: String, message: String) {
    // Presence changes and errors are worth a line; the UI never logs per frame.
    let message: String = message.chars().take(2000).collect();
    match level.as_str() {
        "error" => tracing::error!(target: "ui", "{message}"),
        "warn" => tracing::warn!(target: "ui", "{message}"),
        "debug" => tracing::debug!(target: "ui", "{message}"),
        _ => tracing::info!(target: "ui", "{message}"),
    }
}

/// What is playing right now, cover art included (for a UI that just loaded).
#[tauri::command]
pub fn media_snapshot() -> MediaPayload {
    media::snapshot()
}

/// Play/pause, next, previous on the current player.
#[tauri::command]
pub fn media_command(action: String) {
    match MediaCommand::parse(&action) {
        Some(c) => media::command(c),
        None => tracing::warn!(target: "ui", action, "unknown media command"),
    }
}

/// Agent sessions and the pending permission request (for a UI that just loaded).
#[tauri::command]
pub fn agents_snapshot() -> Option<AgentsPayload> {
    agents::snapshot()
}

/// The permission card is on screen: the relay may wait for a human.
#[tauri::command]
pub fn agent_ack(request_id: String) {
    agents::acknowledge(&request_id);
}

/// Allow or Deny from the panel.
#[tauri::command]
pub fn agent_decide(request_id: String, decision: String) {
    agents::decide(&request_id, &decision);
}

/// Hand a request back to the terminal unanswered.
#[tauri::command]
pub fn agent_decline(request_id: String) {
    agents::decline(&request_id);
}

/// Bring a session's terminal window to the front.
#[tauri::command]
pub fn agent_focus_terminal(session_id: String) -> bool {
    agents::focus_terminal(&session_id)
}

/// Opens the session's project in VS Code.
#[tauri::command]
pub fn agent_open_editor(session_id: String) -> bool {
    agents::open_in_editor(&session_id)
}

#[tauri::command]
pub fn agent_editor_available() -> bool {
    agents::editor_available()
}

/// Opens ASTRA Settings (from the panel), optionally on one page.
#[tauri::command]
pub fn open_settings(app: tauri::AppHandle, page: Option<String>) {
    crate::settings::open(&app, page.as_deref());
}

/// The integration cards (for a UI that just loaded).
#[tauri::command]
pub fn integrations_snapshot() -> crate::integrations::IntegrationsPayload {
    crate::integrations::snapshot()
}

/// Stores (or, empty, removes) an integration's key — or n8n's URL — in
/// Credential Manager, then polls it. Returns whether one is now stored.
#[tauri::command]
pub fn integration_key_set(provider: String, value: String) -> Result<bool, String> {
    use astra_core::integrations::{Provider, N8N_URL};
    let value = value.trim();
    let (name, p) = if provider == "n8n-url" {
        (N8N_URL, Provider::N8n)
    } else {
        let p = Provider::from_id(&provider).ok_or("unknown provider")?;
        (p.secret(), p)
    };
    if value.is_empty() {
        astra_platform::secrets::delete_secret(name)?;
    } else {
        if name == N8N_URL && !(value.starts_with("https://") || value.starts_with("http://")) {
            return Err("bad-url".into());
        }
        astra_platform::secrets::write_secret(name, value)?;
    }
    tracing::info!(target: "integrations", provider = p.id(), stored = !value.is_empty(), "integration key");
    crate::integrations::refresh(p);
    Ok(!value.is_empty())
}

/// Opens a link from a card in the default browser: https only, and only to
/// the services ASTRA integrates with.
#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    const HOSTS: &[&str] = &[
        "dashboard.stripe.com",
        "github.com",
        "vercel.com",
        "resend.com",
        "www.notion.so",
        "notion.so",
        "app.cal.com",
        "cal.com",
    ];
    let rest = url.strip_prefix("https://").ok_or("https only")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let ok = HOSTS.contains(&host) || host.ends_with(".vercel.app") || host.ends_with(".notion.site");
    if !ok || url.chars().any(|c| c.is_whitespace() || c == '"') {
        return Err("not allowed".into());
    }
    // rundll32 url.dll hands the URL to the default browser without a shell.
    std::process::Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", &url])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// CPU, memory, battery and disk right now (the System view asks once a second).
#[tauri::command]
pub fn system_sample() -> astra_platform::system::SystemSample {
    astra_platform::system::sample()
}
