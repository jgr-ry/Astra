//! Commands the surface window may call. Thin: they hand over to the core or the
//! Bubble driver and never block on the system.

use std::sync::Arc;

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{Manager, State};

use astra_core::media::MediaCommand;

use crate::agents::{self, AgentsPayload};
use crate::lyrics::{self, LyricsPayload};
use crate::media::{self, MediaPayload};
use crate::surface::{self, PlacementPayload, Shape};
use crate::AppCore;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootInfo {
    version: &'static str,
    /// Reduced motion as it applies now (ASTRA's preset or Windows' switch).
    reduced_motion: bool,
    /// Developer Mode: outline the window and show the body's state.
    outline: bool,
    placement: Option<PlacementPayload>,
    /// Everything else the drop needs (language, features, battery saver…),
    /// the same snapshot Settings receives.
    settings: crate::settings::SettingsSnapshot,
    /// Notes for the user from start-up (a settings file that had to be reset).
    notices: Vec<Value>,
    /// This page's number, sent back with every shape report (`surface_set_shape`).
    page: u64,
}

#[tauri::command(async)]
pub fn surface_boot(app: tauri::AppHandle, core: State<'_, Arc<AppCore>>) -> BootInfo {
    // A (re)loaded page starts with nothing open: Rust forgets what the last
    // page reported. The chat is kept (the page asks for it: `chat_history`).
    let page = surface::surface().map_or(0, |s| s.reset());
    // Nor is anything being typed: a page that reloaded while it held the
    // keyboard (chat, palette) would leave the window taking focus on every
    // tap, away from the user's app.
    if let Some(w) = app.get_webview_window(surface::LABEL) {
        crate::host::set_focusable(&w, false);
    }
    // One lock at a time: a guard taken inside a struct literal lives until
    // the end of it, and parking_lot mutexes are not re-entrant.
    let outline = core.developer.lock().outline;
    let recovered = std::mem::take(&mut *crate::RECOVERED.lock());
    // Newest first, as the drop stacks them: what was said while the page was
    // loading (a reminder that came due while ASTRA was closed), then what
    // start-up had to fix.
    let mut notices: Vec<Value> = surface::take_early_notices();
    notices.reverse();
    {
        let c = core.catalog.lock();
        notices.extend(recovered.iter().enumerate().map(|(i, r)| {
            let text = if r.kept.is_empty() {
                c.t("notice.configLocked", &[("file", r.file)])
            } else {
                c.t("notice.configRecovered", &[("file", &r.kept)])
            };
            json!({
                "id": format!("recovered-{i}"),
                "title": c.t("app.name", &[]),
                "text": text,
            })
        }));
    }
    BootInfo {
        version: env!("CARGO_PKG_VERSION"),
        reduced_motion: core.reduced_motion(),
        outline,
        placement: surface::surface().and_then(|s| s.placement()),
        settings: crate::settings::snapshot(&core),
        notices,
        page,
    }
}

/// The body's current shape (window-logical px); outside it, clicks go through.
/// `page` is the number `surface_boot` gave the page and `seq` counts its
/// reports: these commands run concurrently and an older report must never
/// replace a newer one. `placement` is the number of the placement the shape
/// was drawn for (`astra://placement`): one for an earlier monitor or scale is
/// not applied. The page repeats its shape every few seconds, so a silence
/// means it is gone (`surface.rs`).
/// The closed drop takes sideways swipes (the music on show) or not.
#[tauri::command]
pub fn surface_swipeable(on: bool) {
    surface::set_swipeable(on);
}

#[tauri::command(async)]
pub fn surface_set_shape(x: f64, y: f64, width: f64, height: f64, page: u64, seq: u64, placement: u64) {
    if let Some(s) = surface::surface() {
        let ok = [x, y, width, height].iter().all(|v| v.is_finite());
        s.set_shape(
            if ok {
                Shape {
                    x,
                    y,
                    w: width.max(0.0),
                    h: height.max(0.0),
                }
            } else {
                Shape::default()
            },
            page,
            seq,
            placement,
        );
    }
}

#[tauri::command]
pub fn bubble_set_expanded(expanded: bool, page: u64) {
    if let Some(s) = surface::surface() {
        s.set_expanded(expanded, page);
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

/// Go to a point of the current track (the progress bar).
#[tauri::command]
pub fn media_seek(position_ms: u64) {
    media::command(MediaCommand::Seek(position_ms));
}

/// The words of the track playing now (for a UI that just loaded).
#[tauri::command]
pub fn lyrics_snapshot() -> LyricsPayload {
    lyrics::snapshot()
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

/// Answers to Claude's multiple-choice question (option numbers per question,
/// or the user's own words).
#[tauri::command]
pub fn agent_answer(request_id: String, picks: Vec<Vec<usize>>, other: Vec<Option<String>>) -> bool {
    agents::answer(&request_id, picks, other)
}

/// Bring a session's terminal window to the front.
#[tauri::command]
pub fn agent_focus_terminal(session_id: String) -> bool {
    agents::focus_terminal(&session_id)
}

/// Opens the session's project in VS Code.
/// Off the main thread: the session's folder may be on a network drive that
/// takes a while to answer.
#[tauri::command]
pub async fn agent_open_editor(session_id: String) -> bool {
    tauri::async_runtime::spawn_blocking(move || agents::open_in_editor(&session_id))
        .await
        .unwrap_or(false)
}

#[tauri::command]
pub fn agent_editor_available() -> bool {
    agents::editor_available()
}

/// Opens ASTRA Settings (from the panel), optionally on one page. Not before
/// the notice is accepted: Settings' own commands reach the network and the
/// Credential Manager, and are not gated one by one.
#[tauri::command]
pub fn open_settings(app: tauri::AppHandle, page: Option<String>) -> Result<(), String> {
    crate::setup::not_gated()?;
    crate::settings::open(&app, page.as_deref());
    Ok(())
}

/// The integration cards (for a UI that just loaded).
#[tauri::command]
pub fn integrations_snapshot() -> crate::integrations::IntegrationsPayload {
    crate::integrations::snapshot()
}

/// Stores (or, empty, removes) an integration's key — or n8n's URL — in
/// Credential Manager, then polls it. Returns whether one is now stored.
#[tauri::command(async)]
pub fn integration_key_set(provider: String, value: String) -> Result<bool, String> {
    use astra_core::integrations::{Provider, N8N_URL};
    let value = value.trim();
    let (name, p) = if provider == "n8n-url" {
        (N8N_URL, Provider::N8n)
    } else {
        let p = Provider::from_id(&provider).ok_or("invalid")?;
        (p.secret(), p)
    };
    let store = |r: Result<(), String>| {
        r.map_err(|e| {
            tracing::warn!(target: "integrations", "credential store: {e}");
            "keyStore".to_string()
        })
    };
    if value.is_empty() {
        store(astra_platform::secrets::delete_secret(name))?;
    } else {
        if name == N8N_URL && !(value.starts_with("https://") || value.starts_with("http://")) {
            return Err("bad-url".into());
        }
        store(astra_platform::secrets::write_secret(name, value))?;
    }
    crate::settings::keys_changed();
    tracing::info!(target: "integrations", provider = p.id(), stored = !value.is_empty(), "integration key");
    crate::integrations::refresh(p);
    crate::live::key_replaced(p);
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
        // Settings › About: the weather's credit.
        "open-meteo.com",
        // «Abrir Buscar» (Settings › iPhone, the palette, «Buscar mi iPhone»):
        // icloud.com/find rings the iPhone even on silent.
        "www.icloud.com",
    ];
    let rest = url.strip_prefix("https://").ok_or("invalid")?;
    // Browsers read "\\" as "/" and "user@host" as host: neither may hide the
    // real host from the check below.
    if url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\' | '@'))
    {
        return Err("invalid".into());
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    let host_ok = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    let allowed = HOSTS.contains(&host.as_str()) || host.ends_with(".vercel.app") || host.ends_with(".notion.site");
    if !(host_ok && allowed) {
        return Err("invalid".into());
    }
    // Straight to the default browser, without a shell.
    astra_platform::open::open_url(&url)
        .then_some(())
        .ok_or_else(|| "open".to_string())
}

/// CPU, memory, battery and disk right now (the System view asks once a second).
#[tauri::command]
pub fn system_sample() -> astra_platform::system::SystemSample {
    astra_platform::system::sample()
}

/// Developer Mode: the last log lines (already free of secrets).
#[tauri::command]
pub fn dev_logs() -> Vec<String> {
    crate::logging::recent()
}

/// Developer Mode: the last events on the bus.
#[tauri::command]
pub fn dev_events(core: State<'_, Arc<AppCore>>) -> Vec<astra_core::bus::Event> {
    core.bus.recent()
}

/// Quit ASTRA (palette, Settings), like the tray's Quit.
#[tauri::command]
pub fn app_quit(app: tauri::AppHandle) {
    tracing::info!(target: "core", "quit requested");
    app.exit(0);
}

/// Whether Windows wants quiet right now (Do not disturb / Focus, quiet time,
/// a presentation or a full-screen app), for the UI's sounds.
#[tauri::command(async)]
pub fn system_quiet() -> Option<astra_platform::power::Quiet> {
    astra_platform::power::quiet()
}

/// Whether ASTRA's sounds should keep quiet now: its own Do not disturb,
/// Windows' quiet (when followed), or a game or video full screen in front
/// with game mode on.
/// Off the main thread: these ask Windows' notification service.
#[tauri::command(async)]
pub fn sounds_quiet(core: tauri::State<'_, std::sync::Arc<crate::AppCore>>) -> bool {
    let (dnd, follow, game) = {
        let g = core.general.lock();
        (g.do_not_disturb, g.follow_windows_quiet, g.game_mode)
    };
    dnd || (follow && astra_platform::power::quiet().is_some()) || (game && crate::surface::fullscreen_in_front())
}

/// Ask every switched-on integration now (the panel's refresh button).
#[tauri::command]
pub fn integrations_refresh() {
    crate::integrations::refresh_all();
}

/// Opens the user's own n8n. Its address is a stored secret, so Rust opens it:
/// the UI never sees it, and only an http(s) address is ever handed over.
#[tauri::command(async)]
pub fn integration_open_n8n() -> Result<(), String> {
    let base = astra_platform::secrets::read_secret(astra_core::integrations::N8N_URL).ok_or("no-url")?;
    let ok = (base.starts_with("https://") || base.starts_with("http://"))
        && !base
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\'));
    if !ok {
        return Err("bad-url".into());
    }
    astra_platform::open::open_url(&base)
        .then_some(())
        .ok_or_else(|| "open".into())
}
