//! Commands the surface window may call. Thin: they hand over to the core or the
//! Bubble driver and never block on the system.

use std::sync::Arc;

use astra_core::config::Theme;
use astra_core::i18n::ResolvedLanguage;
use serde::Serialize;
use tauri::State;

use astra_core::media::MediaCommand;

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
    /// Developer Mode: outline the window and show the body's state.
    outline: bool,
    placement: Option<PlacementPayload>,
}

#[tauri::command]
pub fn surface_boot(core: State<'_, Arc<AppCore>>) -> BootInfo {
    BootInfo {
        version: env!("CARGO_PKG_VERSION"),
        language: core.language.clone(),
        theme: core.appearance.lock().theme,
        reduced_motion: core.reduced_motion(),
        outline: core.developer.outline,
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
