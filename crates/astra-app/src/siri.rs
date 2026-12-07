//! «Oye Siri» and the Apple Watch control the PC (`astra_core::siri` has the
//! list and its tests): `POST /do` on the Shortcuts listener, with its token,
//! limits and home-network rule (`crate::shortcuts`). Off until switched on
//! in Settings › iPhone › Atajos (`general.iphone.siri`), each action with
//! its own switch there.
//!
//! What is done here is what «Oye ASTRA» does without the AI
//! (crate::voice `route`): the lock (`LockWorkStation`), the music
//! (`media::command`), the volume (`desktop::set_volume`), Do not disturb,
//! ASTRA's modes; and the screen off. Recording, the screenshot and the
//! palette are the island's own, as for the voice: they go to it as
//! `astra://siri`. A quick alert in the island says what was done («Siri:
//! Pausa»); the Shortcut gets a sentence in the user's language to show (or
//! for Siri to say). Only the action's id is logged.

use std::sync::Arc;

use astra_core::media::MediaCommand;
use astra_core::shortcuts::Reject;
use astra_core::siri::{self, Command, Doer, SiriAction};
use serde_json::json;
use tauri::{AppHandle, Emitter};

use crate::quick::{self, Hud};
use crate::{surface, AppCore};

/// A request to `/do`, its body read: done, with what to answer the Shortcut.
pub(crate) async fn take(app: &AppHandle, core: &Arc<AppCore>, body: &[u8]) -> Result<serde_json::Value, Reject> {
    let command = siri::parse_do(body)?;
    let enabled = core.general.lock().iphone.siri_actions.clone();
    if let Err(r) = siri::allowed(&command, &enabled, crate::screen_time::locked()) {
        tracing::info!(target: "phone", action = command.action.id(), status = r.status(), "siri: refused");
        return Err(r);
    }
    let value = run(app, core, command).await.inspect_err(|r| {
        tracing::info!(target: "phone", action = command.action.id(), status = r.status(), "siri: could not");
    })?;
    tracing::info!(target: "phone", action = command.action.id(), "siri: done");
    // The lock screen and a dark screen show nothing; the island's own show
    // themselves (the capture's chooser, the recording, the palette).
    let shows = command.action.doer() == Doer::Pc && !matches!(command.action, SiriAction::Lock | SiriAction::ScreenOff);
    if shows {
        quick::show(
            app,
            core,
            Hud::Siri {
                action: command.action.id(),
                value,
            },
        );
    }
    let catalog = astra_core::i18n::Catalog::bundled(&core.language.lock().tag);
    let level = value.map(|v| v.to_string()).unwrap_or_default();
    let said = catalog.t(&format!("siri.said.{}", command.action.id()), &[("value", &level)]);
    Ok(json!({ "ok": true, "action": command.action.id(), "value": value, "said": said }))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tauri::async_runtime::spawn_blocking(f).await.ok()
}

/// Does it; the volume it left, for the volume ones.
async fn run(app: &AppHandle, core: &Arc<AppCore>, command: Command) -> Result<Option<u8>, Reject> {
    use SiriAction as A;
    match command.action {
        A::Lock => match blocking(astra_platform::phone_presence::lock_session).await {
            Some(Ok(())) => Ok(None),
            _ => Err(Reject::Cannot("ASTRA cannot lock this PC (Windows only)")),
        },
        A::ScreenOff => match blocking(astra_platform::desktop::screen_off).await {
            Some(Ok(())) => Ok(None),
            _ => Err(Reject::Cannot("ASTRA cannot turn this PC's screen off")),
        },
        A::PlayPause | A::Play | A::Pause | A::Next | A::Previous => {
            let Some(info) = crate::media::snapshot().info else {
                return Err(Reject::Cannot("nothing is playing on the PC"));
            };
            let c = match command.action {
                A::PlayPause => Some(MediaCommand::TogglePlayPause),
                A::Play => (!info.playing).then_some(MediaCommand::TogglePlayPause),
                A::Pause => info.playing.then_some(MediaCommand::TogglePlayPause),
                A::Next => Some(MediaCommand::Next),
                _ => Some(MediaCommand::Previous),
            };
            if let Some(c) = c {
                crate::media::command(c);
            }
            Ok(None)
        }
        A::VolumeUp | A::VolumeDown | A::VolumeSet | A::Mute | A::Unmute => {
            let (level, step, mute) = match command.action {
                A::VolumeUp => (None, Some(siri::VOLUME_STEP), None),
                A::VolumeDown => (None, Some(-siri::VOLUME_STEP), None),
                A::VolumeSet => (command.value, None, None),
                A::Mute => (None, None, Some(true)),
                _ => (None, None, Some(false)),
            };
            match blocking(move || astra_platform::desktop::set_volume(level, step, mute)).await {
                Some(Ok((now, _muted))) => Ok(Some(now)),
                _ => Err(Reject::Cannot("ASTRA cannot change the volume on this PC")),
            }
        }
        A::DndOn | A::DndOff => {
            let on = command.action == A::DndOn;
            let (a, c) = (app.clone(), core.clone());
            match blocking(move || crate::settings::set_do_not_disturb(&a, &c, on)).await {
                Some(Ok(())) => Ok(None),
                _ => Err(Reject::Cannot("could not change Do not disturb")),
            }
        }
        A::ModeWork | A::ModeGame | A::ModeNight | A::ModeOff => {
            let Some(mode) = command.action.mode() else {
                return Err(Reject::UnknownAction);
            };
            if !core.personality.lock().modes {
                return Err(Reject::Cannot("ASTRA's modes are off (Settings › Personality)"));
            }
            let (a, c) = (app.clone(), core.clone());
            match blocking(move || crate::personality::switch_mode(&a, &c, mode)).await {
                Some(Ok(())) => Ok(None),
                _ => Err(Reject::Cannot("could not switch the mode")),
            }
        }
        A::RecordStart | A::RecordStop | A::Screenshot | A::Palette => {
            let target = match command.action {
                A::RecordStart => "record",
                A::RecordStop => "recordStop",
                A::Screenshot => "snip",
                _ => "palette",
            };
            if app
                .emit_to(surface::LABEL, "astra://siri", json!({ "target": target }))
                .is_err()
            {
                return Err(Reject::Cannot("the island is not running"));
            }
            Ok(None)
        }
    }
}
