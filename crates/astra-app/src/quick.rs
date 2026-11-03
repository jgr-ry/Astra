//! Quick alerts (M-6): a second or two in the closed notch or island when
//! something small happens — the volume or the microphone changed, a
//! Bluetooth audio device came or went, a screenshot went to Files, text was
//! copied — then back to whatever was showing. Sent to the drop as
//! `astra://hud`; the drop leaves them out while its panel is open.
//!
//! Each one has its own switch (Settings › Drop › Quick alerts), and none is
//! sent in the drop mode (no closed pill to show it in), with Do not disturb,
//! Windows' quiet (when followed) or a full-screen app in front. The sound
//! devices are listened to only while the volume or Bluetooth alert is on in
//! notch or island mode, with the system's own notifications (no polling).
//! What was copied is never sent: only that something was.

use std::sync::Arc;
use std::time::{Duration, Instant};

use astra_core::config::QuickAlerts;
use astra_platform::audio_watch::{self, SoundChange, SoundWatch};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{surface, AppCore};

/// What the drop shows for a moment.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Hud {
    Volume {
        volume: u8,
        muted: bool,
    },
    Mic {
        muted: bool,
    },
    Bluetooth {
        name: String,
        connected: bool,
    },
    /// The new screenshot's path: the drop has its thumbnail from Files.
    Screenshot {
        path: String,
    },
    Copied,
}

impl Hud {
    fn wanted(&self, q: QuickAlerts) -> bool {
        match self {
            Hud::Volume { .. } | Hud::Mic { .. } => q.sound,
            Hud::Bluetooth { .. } => q.bluetooth,
            Hud::Screenshot { .. } => q.screenshot,
            Hud::Copied => q.copied,
        }
    }
}

impl From<SoundChange> for Hud {
    fn from(c: SoundChange) -> Self {
        match c {
            SoundChange::Volume { volume, muted } => Hud::Volume { volume, muted },
            SoundChange::Mic { muted } => Hud::Mic { muted },
            SoundChange::Bluetooth { name, connected } => Hud::Bluetooth { name, connected },
        }
    }
}

static WATCH: Mutex<Option<SoundWatch>> = Mutex::new(None);
static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
/// Whether something asks for quiet, looked at most once a second (a volume
/// slider dragged sends dozens of changes).
static QUIET: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
const QUIET_EVERY: Duration = Duration::from_secs(1);

/// The alerts that may show now, by the settings alone.
fn settings_allow(core: &AppCore, hud: &Hud) -> bool {
    let g = core.general.lock();
    g.display_mode.is_fixed() && !g.do_not_disturb && hud.wanted(g.quick)
}

/// Something asks for quiet: Windows' Do not disturb (when followed) or a
/// full-screen app in front (a game, a video, a presentation).
fn quiet(core: &AppCore) -> bool {
    if let Some((at, q)) = *QUIET.lock() {
        if at.elapsed() < QUIET_EVERY {
            return q;
        }
    }
    let follow = core.general.lock().follow_windows_quiet;
    let q = (follow && astra_platform::power::quiet().is_some()) || surface::fullscreen_in_front();
    *QUIET.lock() = Some((Instant::now(), q));
    q
}

/// Whether `hud` would be shown now (the panel aside: the drop decides that).
pub fn would_show(core: &AppCore, hud: &Hud) -> bool {
    settings_allow(core, hud) && !quiet(core)
}

/// Shows `hud` for a moment, when it may.
pub fn show(app: &AppHandle, core: &AppCore, hud: Hud) {
    if !would_show(core, &hud) {
        return;
    }
    tracing::debug!(target: "ui", kind = ?std::mem::discriminant(&hud), "quick alert");
    let _ = app.emit_to(surface::LABEL, "astra://hud", &hud);
}

/// Text was copied (the clipboard history recorded it): "Copied", never what.
pub fn copied() {
    let Some(app) = APP.get() else { return };
    let core = app.state::<Arc<AppCore>>();
    if core.features.lock().clipboard {
        show(app, &core, Hud::Copied);
    }
}

/// Starts or stops listening to the sound devices, as the settings now ask.
pub fn apply(app: &AppHandle, core: &Arc<AppCore>) {
    let _ = APP.set(app.clone());
    let wanted = {
        let g = core.general.lock();
        g.display_mode.is_fixed() && g.quick.wants_audio()
    };
    let mut watch = WATCH.lock();
    if wanted == watch.is_some() {
        return;
    }
    if !wanted {
        *watch = None;
        return;
    }
    let (a, c) = (app.clone(), core.clone());
    *watch = audio_watch::watch(move |change| show(&a, &c, Hud::from(change)));
    if watch.is_none() {
        tracing::info!(target: "core", "no sound devices to listen to for the quick alerts");
    }
}

/// ASTRA is quitting: the listener goes (its thread, the `pactl` child).
pub fn stop() {
    WATCH.lock().take();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_alert_has_its_switch() {
        let all = QuickAlerts::default();
        let off = QuickAlerts {
            sound: false,
            bluetooth: false,
            screenshot: false,
            copied: false,
        };
        let huds = [
            Hud::Volume {
                volume: 40,
                muted: false,
            },
            Hud::Mic { muted: true },
            Hud::Bluetooth {
                name: "AirPods".into(),
                connected: true,
            },
            Hud::Screenshot { path: "a.png".into() },
            Hud::Copied,
        ];
        for h in &huds {
            assert!(h.wanted(all));
            assert!(!h.wanted(off));
        }
        let only_sound = QuickAlerts { sound: true, ..off };
        assert!(huds[0].wanted(only_sound) && huds[1].wanted(only_sound));
        assert!(!huds[2].wanted(only_sound));
    }

    #[test]
    fn the_drop_reads_it_by_kind_and_never_gets_the_copied_text() {
        let v = serde_json::to_value(Hud::Volume { volume: 30, muted: true }).unwrap();
        assert_eq!(v, serde_json::json!({ "kind": "volume", "volume": 30, "muted": true }));
        let v = serde_json::to_value(Hud::Bluetooth {
            name: "AirPods".into(),
            connected: false,
        })
        .unwrap();
        assert_eq!(
            v,
            serde_json::json!({ "kind": "bluetooth", "name": "AirPods", "connected": false })
        );
        assert_eq!(
            serde_json::to_value(Hud::Copied).unwrap(),
            serde_json::json!({ "kind": "copied" })
        );
        let v = serde_json::to_value(Hud::Screenshot { path: "C:/a.png".into() }).unwrap();
        assert_eq!(v["kind"], "screenshot");
    }
}
