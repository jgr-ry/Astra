//! The island's call page (a call going on): mute the microphone for the
//! calling app, hang up where its app has a shortcut for it (Teams, Zoom),
//! and bring the app forward. The rules are `astra_core::call_controls`; the
//! Windows work is `astra_platform::{audio, call}`. Only on a click on the
//! page, and only with Settings › Top › "Controles de llamada" on.

use std::sync::Arc;

use astra_core::call_controls::{CallApp, HangUp, MuteScope, Target};
use astra_platform::audio;
use astra_platform::call::{self, HangUpOutcome};
use serde::Serialize;
use tauri::State;

use crate::AppCore;

/// What the page shows for the call and what it may offer.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallInfo {
    pub app: CallApp,
    /// "Colgar" is offered (and how it goes); `None`: no button.
    pub hang_up: Option<HangUp>,
    /// "Abrir" can bring the app forward.
    pub can_open: bool,
    pub mute: MuteState,
    /// The app's icon (`data:` URL), when its program has one.
    pub icon: Option<String>,
}

/// The microphone as far as the call goes.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MuteState {
    /// The app does not hear the microphone (its capture muted, or the whole
    /// microphone).
    pub muted: bool,
    /// What "Silenciar" mutes: the app alone, or the whole microphone (its
    /// capture was not found).
    pub scope: MuteScope,
}

fn allowed(core: &AppCore) -> Result<(), String> {
    if core.general.lock().call_controls {
        Ok(())
    } else {
        Err("off".into())
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| "system".to_string())?
}

fn mute_state(target: &Target) -> MuteState {
    let app = audio::app_capture_muted(target, None).ok().flatten();
    let mic = audio::mic_muted().unwrap_or(false);
    MuteState {
        muted: app.unwrap_or(false) || mic,
        scope: if app.is_some() { MuteScope::App } else { MuteScope::Mic },
    }
}

#[tauri::command]
pub async fn call_info(core: State<'_, Arc<AppCore>>, target: Target) -> Result<CallInfo, String> {
    allowed(&core)?;
    blocking(move || {
        let app = CallApp::of(&target);
        Ok(CallInfo {
            app,
            hang_up: app
                .hang_up()
                .filter(|_| cfg!(windows) && target.is_known())
                .map(|(_, how)| how),
            can_open: cfg!(windows) && target.is_known(),
            mute: mute_state(&target),
            icon: target.exe.as_deref().and_then(crate::sound::icon),
        })
    })
    .await
}

/// "Silenciar" / "Activar micro": the app's own capture when it can be found,
/// else the whole microphone. Unmuting unmutes both (the page showed the call
/// as muted by either).
#[tauri::command]
pub async fn call_mute(core: State<'_, Arc<AppCore>>, target: Target, muted: bool) -> Result<MuteState, String> {
    allowed(&core)?;
    blocking(move || {
        let app = audio::app_capture_muted(&target, Some(muted))?;
        if app.is_none() || (!muted && audio::mic_muted() == Some(true)) {
            audio::set_mic_muted(muted)?;
        }
        tracing::info!(target: "core", muted, app_only = app.is_some(), "call microphone");
        Ok(mute_state(&target))
    })
    .await
}

#[tauri::command]
pub async fn call_hang_up(core: State<'_, Arc<AppCore>>, target: Target) -> Result<HangUpOutcome, String> {
    allowed(&core)?;
    blocking(move || Ok(call::hang_up(&target))).await
}

#[tauri::command]
pub async fn call_focus(core: State<'_, Arc<AppCore>>, target: Target) -> Result<bool, String> {
    allowed(&core)?;
    blocking(move || Ok(call::focus(&target))).await
}
