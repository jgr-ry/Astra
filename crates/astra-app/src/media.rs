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
use astra_platform::media::{watch_media, MediaWatcher};
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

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
    let on_change = {
        let latest = latest.clone();
        Box::new(move |info: Option<MediaInfo>, artwork: Option<Artwork>| {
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
            crate::lyrics::track_changed(&handle, &core, info.as_ref());
            let _ = handle.emit_to(surface::LABEL, "astra://media", MediaPayload { info, artwork: fresh });
        })
    };
    *MEDIA.lock() = Some(Media {
        watcher: watch_media(on_change),
        latest,
    });
    tracing::info!(target: "media", "media on");
}

/// Feature switched off: the watcher stops and the panel forgets the session.
pub fn stop(app: &AppHandle) {
    if MEDIA.lock().take().is_some() {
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
