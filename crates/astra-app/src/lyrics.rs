//! Lyrics service (ADR 0021): when a new track starts playing, asks LRCLIB
//! for its words and sends them to the surface window (`astra://lyrics`); the
//! panel sings along by the track's position (the UI already runs that clock).
//!
//! What leaves the PC: the track's title, artist, album and length, only to
//! lrclib.net, only while Lyrics (and Media) are on, and once per track — a
//! pause, a seek or the same song again come out of the cache. A change is
//! debounced so skipping through a playlist asks for the one that stays.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use astra_core::lyrics::{self, Lyrics, Track};
use astra_core::media::MediaInfo;
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::{surface, AppCore};

/// A new track must stay this long before it is looked up.
const DEBOUNCE: Duration = Duration::from_millis(1500);
/// Tracks remembered (found or not); the whole cache is dropped past it.
const MAX_CACHE: usize = 80;
/// The biggest reply read (a song is a few KB).
const MAX_REPLY: usize = 512 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsPayload {
    /// The track these belong to (`Track::key`); empty when there is none.
    pub key: String,
    pub lyrics: Option<Lyrics>,
    /// Still being looked up.
    pub pending: bool,
}

struct State {
    /// The track playing now (its key; empty when nothing plays).
    current: String,
    /// Bumped at every change of track: an answer for an older one is dropped.
    generation: u64,
    cache: BTreeMap<String, Option<Lyrics>>,
    latest: LyricsPayload,
}

static STATE: Mutex<State> = Mutex::new(State {
    current: String::new(),
    generation: 0,
    cache: BTreeMap::new(),
    latest: LyricsPayload {
        key: String::new(),
        lyrics: None,
        pending: false,
    },
});

/// Keeps what the page was last told and tells it, under the lock: an answer
/// for the previous track can then never reach the page after the next
/// track's (events leave in the order they are sent).
fn emit_locked(st: &mut State, app: &AppHandle, payload: LyricsPayload) {
    st.latest = payload.clone();
    let _ = app.emit_to(surface::LABEL, "astra://lyrics", payload);
}

fn track_of(info: &MediaInfo) -> Track {
    Track {
        title: info.title.clone(),
        artist: info.artist.clone(),
        album: info.album.clone(),
        duration_ms: info.duration_ms,
    }
}

/// The media session changed (the media service calls this on every report).
pub fn track_changed(app: &AppHandle, core: &Arc<AppCore>, info: Option<&MediaInfo>) {
    let on = {
        let f = core.features.lock();
        f.lyrics && f.media
    };
    let track = info.filter(|_| on).map(track_of).filter(Track::worth_asking);
    let Some(track) = track else {
        clear(app);
        return;
    };
    let key = track.key();
    let generation = {
        let mut st = STATE.lock();
        if st.current == key {
            return;
        }
        st.current.clone_from(&key);
        st.generation += 1;
        if let Some(known) = st.cache.get(&key).cloned() {
            emit_locked(
                &mut st,
                app,
                LyricsPayload {
                    key,
                    lyrics: known,
                    pending: false,
                },
            );
            return;
        }
        emit_locked(
            &mut st,
            app,
            LyricsPayload {
                key: key.clone(),
                lyrics: None,
                pending: true,
            },
        );
        st.generation
    };
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(DEBOUNCE).await;
        if STATE.lock().generation != generation {
            return;
        }
        let found = fetch(&track).await;
        let mut st = STATE.lock();
        if let Ok(result) = &found {
            if st.cache.len() >= MAX_CACHE {
                st.cache.clear();
            }
            st.cache.insert(key.clone(), result.clone());
        }
        if st.generation != generation {
            return;
        }
        let lyrics = found.unwrap_or_default();
        match &lyrics {
            Some(l) => tracing::info!(target: "lyrics", synced = l.synced, lines = l.lines.len(), "lyrics found"),
            None => tracing::info!(target: "lyrics", "no lyrics for this track"),
        }
        emit_locked(
            &mut st,
            &handle,
            LyricsPayload {
                key,
                lyrics,
                pending: false,
            },
        );
    });
}

/// Nothing plays (or the feature went off): the panel forgets the words.
pub fn clear(app: &AppHandle) {
    let mut st = STATE.lock();
    let had = !st.current.is_empty() || !st.latest.key.is_empty() || st.latest.pending;
    st.current.clear();
    st.generation += 1;
    if had {
        emit_locked(&mut st, app, LyricsPayload::default());
    }
}

/// Settings › Features: Lyrics switched. On: the track playing now is looked
/// up at once; off: the words go away and nothing more is asked.
pub fn set_enabled(app: &AppHandle, core: &Arc<AppCore>, on: bool) {
    tracing::info!(target: "lyrics", on, "lyrics");
    if on {
        let snapshot = crate::media::snapshot();
        track_changed(app, core, snapshot.info.as_ref());
    } else {
        clear(app);
    }
}

/// The words of the track playing now, for a UI that (re)loads.
pub fn snapshot() -> LyricsPayload {
    STATE.lock().latest.clone()
}

fn client() -> Result<reqwest::Client, ()> {
    let mut headers = reqwest::header::HeaderMap::new();
    // LRCLIB asks every client to say who it is.
    headers.insert(
        "Lrclib-Client",
        reqwest::header::HeaderValue::from_static(concat!(
            "ASTRA/",
            env!("CARGO_PKG_VERSION"),
            " (https://github.com/jgr-ry/Astra)"
        )),
    );
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent(concat!("ASTRA/", env!("CARGO_PKG_VERSION")))
        .default_headers(headers)
        .build()
        .map_err(|_| ())
}

/// A reply's body, or nothing for an error status, a network failure or an
/// oversized body. `Ok(None)` is "not there" (404), to go on to the search.
async fn body(client: &reqwest::Client, url: String) -> Result<Option<String>, ()> {
    let mut resp = client.get(url).send().await.map_err(|_| ())?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(());
    }
    if resp.content_length().is_some_and(|n| n > MAX_REPLY as u64) {
        return Err(());
    }
    // Piece by piece: a reply without a length (chunked) stops at the limit
    // instead of filling memory first.
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|_| ())? {
        if bytes.len() + chunk.len() > MAX_REPLY {
            return Err(());
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map(Some).map_err(|_| ())
}

/// The exact lookup first; when that is not there, the search, picking the
/// result of this length. `Err` is a failure worth trying again later (not
/// cached); `Ok(None)` is "this track has no lyrics there" (cached).
async fn fetch(track: &Track) -> Result<Option<Lyrics>, ()> {
    let client = client()?;
    if let Some(url) = lyrics::get_url(track) {
        if let Some(text) = body(&client, url).await? {
            if let Some(found) = lyrics::parse_get(&text) {
                return Ok(Some(found));
            }
        }
    }
    let Some(url) = lyrics::search_url(track) else {
        return Ok(None);
    };
    match body(&client, url).await? {
        Some(text) => Ok(lyrics::pick(&text, track.duration_ms)),
        None => Ok(None),
    }
}
