//! Media service: what is playing, for the panel and for the bus.
//!
//! The platform layer watches Windows' media session; this forwards every change
//! to the surface window (`astra://media`) and publishes it on the bus
//! (`media.changed`, without the cover art) so that later features — automations,
//! focus modes — can react without knowing about Windows.

use std::sync::Arc;

use astra_core::bus::topics;
use astra_core::media::{Artwork, MediaCommand, MediaInfo};
use astra_core::Source;
use astra_platform::apple_music::Favorite;
use astra_platform::media::{watch_media, MediaWatcher};
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::{surface, AppCore};

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaPayload {
    pub info: Option<MediaInfo>,
    /// `data:` URL of the cover art. Sent with the first update after it changes
    /// and in snapshots; otherwise `None` and the UI keeps the one it has.
    pub artwork: Option<String>,
}

struct Media {
    watcher: MediaWatcher,
    latest: Arc<Mutex<MediaPayload>>,
    gate: Arc<Gate>,
}

/// Lets the watcher's callbacks through until it is closed. Closing waits for
/// one already going: after `close` none emits anything (one that had begun
/// before the feature went off sent its update after the empty one, and the
/// panel showed the song again).
struct Gate(Mutex<bool>);

impl Gate {
    fn new() -> Self {
        Self(Mutex::new(true))
    }

    /// Runs `f` unless closed; holds the gate while it runs.
    fn run(&self, f: impl FnOnce()) {
        let open = self.0.lock();
        if *open {
            f();
        }
    }

    fn close(&self) {
        *self.0.lock() = false;
    }
}

/// Running while the Media feature is on; dropping it stops the watcher thread.
static MEDIA: Mutex<Option<Media>> = Mutex::new(None);

fn data_url(a: &Artwork) -> String {
    format!(
        "data:{};base64,{}",
        a.mime,
        base64::engine::general_purpose::STANDARD.encode(&a.bytes)
    )
}

/// Starts watching (if the feature is on and it is not running yet).
pub fn start(app: &AppHandle, core: Arc<AppCore>) {
    if !core.features.lock().media || MEDIA.lock().is_some() {
        return;
    }
    let handle = app.clone();
    let latest: Arc<Mutex<MediaPayload>> = Arc::default();
    let gate = Arc::new(Gate::new());
    let on_change = {
        let latest = latest.clone();
        let gate = gate.clone();
        Box::new(move |info: Option<MediaInfo>, artwork: Option<Artwork>| {
            gate.run(|| changed(&handle, &core, &latest, info, artwork));
        })
    };
    *MEDIA.lock() = Some(Media {
        watcher: watch_media(on_change),
        latest,
        gate,
    });
    tracing::info!(target: "media", "media on");
}

/// One change from the watcher: kept for snapshots, published, sent to the panel.
fn changed(
    handle: &AppHandle,
    core: &Arc<AppCore>,
    latest: &Mutex<MediaPayload>,
    info: Option<MediaInfo>,
    artwork: Option<Artwork>,
) {
    let fresh = artwork.as_ref().map(data_url);
    {
        let mut l = latest.lock();
        if fresh.is_some() {
            l.artwork.clone_from(&fresh);
        } else if info.as_ref().is_none_or(|i| i.artwork_id == 0) {
            l.artwork = None;
        }
        l.info.clone_from(&info);
    }
    core.bus.publish(
        topics::MEDIA_CHANGED,
        Source::Platform,
        serde_json::to_value(&info).unwrap_or_default(),
    );
    crate::lyrics::track_changed(handle, core, info.as_ref());
    crate::watching::observe(handle, core, info.as_ref());
    let _ = handle.emit_to(surface::LABEL, "astra://media", MediaPayload { info, artwork: fresh });
}

/// Feature switched off: the watcher stops and the panel forgets the session.
pub fn stop(app: &AppHandle) {
    let taken = MEDIA.lock().take();
    if let Some(media) = taken {
        // First: a change being sent now finishes before the empty one, and
        // none comes after it.
        media.gate.close();
        drop(media);
        tracing::info!(target: "media", "media off");
        crate::lyrics::clear(app);
        let _ = app.emit_to(surface::LABEL, "astra://media", MediaPayload::default());
    }
}

/// The current session with its cover art, for a UI that (re)loads.
pub fn snapshot() -> MediaPayload {
    MEDIA.lock().as_ref().map(|m| m.latest.lock().clone()).unwrap_or_default()
}

pub fn command(c: MediaCommand) {
    if let Some(m) = MEDIA.lock().as_ref() {
        m.watcher.command(c);
    }
}

/// The ♥ in Music (Settings › iPhone › iCloud, «Favorito en Apple Music»):
/// whether Apple Music's own Favorite button was found, and its state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteState {
    /// The switch is on, Apple Music plays and its button is there.
    pub available: bool,
    /// The song is a favourite (`None`: the button does not say).
    pub on: Option<bool>,
}

fn favorite_state(f: Favorite) -> FavoriteState {
    match f {
        Favorite::Found(on) => FavoriteState { available: true, on },
        Favorite::NotRunning | Favorite::NotFound => FavoriteState::default(),
    }
}

/// The switch is on and the session playing is Apple Music for Windows'.
fn apple_music_now(core: &AppCore) -> bool {
    core.general.lock().apple_music_favorite
        && snapshot()
            .info
            .is_some_and(|i| astra_core::apple_music::is_apple_music(&i.app_id))
}

/// Music asks, when a song of Apple Music's shows: is its ♥ there, and filled?
#[tauri::command]
pub async fn apple_music_favorite(core: State<'_, Arc<AppCore>>) -> Result<FavoriteState, String> {
    if !apple_music_now(&core) {
        return Ok(FavoriteState::default());
    }
    tauri::async_runtime::spawn_blocking(|| favorite_state(astra_platform::apple_music::favorite()))
        .await
        .map_err(|_| "system".to_string())
}

/// The ♥ pressed: Apple Music's Favorite button is pressed (no focus taken).
#[tauri::command]
pub async fn apple_music_favorite_toggle(core: State<'_, Arc<AppCore>>) -> Result<FavoriteState, String> {
    if !apple_music_now(&core) {
        return Err("appleMusicOff".into());
    }
    let f = tauri::async_runtime::spawn_blocking(astra_platform::apple_music::press_favorite)
        .await
        .map_err(|_| "system".to_string())?;
    tracing::info!(target: "media", found = !matches!(f, Favorite::NotRunning | Favorite::NotFound), "Apple Music favorite pressed");
    match f {
        Favorite::Found(_) => Ok(favorite_state(f)),
        _ => Err("appleMusicNoButton".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heart_shows_only_when_the_button_is_found() {
        assert_eq!(favorite_state(Favorite::NotRunning), FavoriteState::default());
        assert_eq!(
            favorite_state(Favorite::NotFound),
            FavoriteState {
                available: false,
                on: None
            }
        );
        assert_eq!(
            favorite_state(Favorite::Found(Some(true))),
            FavoriteState {
                available: true,
                on: Some(true)
            }
        );
        assert_eq!(
            favorite_state(Favorite::Found(None)),
            FavoriteState {
                available: true,
                on: None
            }
        );
    }
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn nothing_gets_through_a_closed_gate_and_closing_waits_for_one_going() {
        let gate = Arc::new(Gate::new());
        let ran = Arc::new(AtomicUsize::new(0));
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let going = {
            let (gate, ran) = (gate.clone(), ran.clone());
            std::thread::spawn(move || {
                gate.run(|| {
                    started_tx.send(()).unwrap();
                    std::thread::sleep(Duration::from_millis(100));
                    ran.fetch_add(1, Ordering::SeqCst);
                });
            })
        };
        started_rx.recv().unwrap();
        // Closed while the callback is going: it has finished by the time close returns.
        gate.close();
        assert_eq!(ran.load(Ordering::SeqCst), 1);
        gate.run(|| {
            ran.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(ran.load(Ordering::SeqCst), 1);
        going.join().unwrap();
    }
}
