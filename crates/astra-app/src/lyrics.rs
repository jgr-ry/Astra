//! Lyrics service (ADR 0021): when a new track starts playing, asks LRCLIB
//! for its words and sends them to the surface window (`astra://lyrics`); the
//! panel sings along by the track's position (the UI already runs that clock).
//!
//! What leaves the PC: the track's title, artist, album and length, only to
//! lrclib.net, only while Lyrics (and Media) are on — off until the user turns
//! them on in Music — and once per track: a pause, a seek or the same song
//! again come out of the cache. A change is debounced so skipping through a
//! playlist asks for the one that stays.
//!
//! A lookup that fails (no network, LRCLIB busy) is not "no lyrics": it is
//! tried again after a few seconds, then a little later (astra-core
//! `lyrics::Cache`), and the page is told it failed only when it gives up;
//! "no lyrics" is told as such (the page says «Sin letra para esta canción»).
//! Every payload carries a sequence number, so a page that asks for the
//! snapshot while an event is on its way keeps the newer of the two.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::lyrics::{self, Cache, Lookup, Lyrics, Track};
use astra_core::media::MediaInfo;
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::{surface, AppCore};

/// A new track must stay this long before it is looked up.
const DEBOUNCE: Duration = Duration::from_millis(1500);
/// Between two requests for the same track (LRCLIB asks clients to pace them).
const PACE: Duration = Duration::from_millis(300);
/// The biggest reply read (a song is a few KB; a search, 20 of them).
const MAX_REPLY: usize = 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsPayload {
    /// The track these belong to (`Track::key`); empty when there is none.
    pub key: String,
    pub lyrics: Option<Lyrics>,
    /// Still being looked up (retries included).
    pub pending: bool,
    /// The lookup failed (no network, the service busy) and is not being
    /// tried again for now: not the same as "this song has no lyrics".
    pub failed: bool,
    /// Grows with every payload sent: the page keeps the newest.
    pub seq: u64,
}

struct State {
    /// The track playing now (its key; empty when nothing plays).
    current: String,
    /// Its latest report (the length may arrive after the title).
    track: Option<Track>,
    /// Bumped at every change of track: an answer for an older one is dropped.
    generation: u64,
    cache: Cache,
    latest: LyricsPayload,
    seq: u64,
}

static STATE: Mutex<State> = Mutex::new(State {
    current: String::new(),
    track: None,
    generation: 0,
    cache: Cache::new(),
    latest: LyricsPayload {
        key: String::new(),
        lyrics: None,
        pending: false,
        failed: false,
        seq: 0,
    },
    seq: 0,
});

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Keeps what the page was last told and tells it, under the lock: an answer
/// for the previous track can then never reach the page after the next
/// track's (events leave in the order they are sent).
fn emit_locked(st: &mut State, app: &AppHandle, mut payload: LyricsPayload) {
    st.seq += 1;
    payload.seq = st.seq;
    st.latest = payload.clone();
    let _ = app.emit_to(surface::LABEL, "astra://lyrics", payload);
}

fn track_of(info: &MediaInfo) -> Track {
    Track {
        title: info.title.clone(),
        artist: info.artist.clone(),
        album: info.album.clone(),
        duration_ms: info.duration_ms,
        browser: lyrics::is_browser(&info.app_id),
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
    let now = now_ms();
    let generation = {
        let mut st = STATE.lock();
        if st.current == key {
            st.track = Some(track.clone());
            // The same song reported again (a pause, a seek): nothing to do,
            // unless its lookup gave up and may be tried again by now.
            if !(st.latest.failed && st.cache.wait(&key, now) == 0) {
                return;
            }
        }
        st.current.clone_from(&key);
        st.track = Some(track);
        st.generation += 1;
        if let Some(known) = st.cache.get(&key, now) {
            emit_locked(
                &mut st,
                app,
                LyricsPayload {
                    key,
                    lyrics: known,
                    ..LyricsPayload::default()
                },
            );
            return;
        }
        emit_locked(
            &mut st,
            app,
            LyricsPayload {
                key: key.clone(),
                pending: true,
                ..LyricsPayload::default()
            },
        );
        st.generation
    };
    let handle = app.clone();
    tauri::async_runtime::spawn(look_up(handle, key, generation));
}

/// Looks the track up (after the debounce), trying again after a failure
/// while it is still the one playing; tells the page what came of it.
async fn look_up(app: AppHandle, key: String, generation: u64) {
    tokio::time::sleep(DEBOUNCE).await;
    loop {
        // The latest report of the track (its length may have come since);
        // a failure that must rest first waits here.
        let (track, wait) = {
            let st = STATE.lock();
            if st.generation != generation {
                return;
            }
            let Some(track) = st.track.clone() else { return };
            (track, st.cache.wait(&key, now_ms()))
        };
        if wait > 0 {
            tokio::time::sleep(Duration::from_millis(wait)).await;
            if STATE.lock().generation != generation {
                return;
            }
        }
        let found = fetch(&track).await;
        // Decided under the lock, waited for without it.
        let retry = {
            let mut st = STATE.lock();
            match found {
                Ok(lyrics) => {
                    st.cache.found(&key, lyrics.clone(), now_ms());
                    if st.generation != generation {
                        return;
                    }
                    match &lyrics {
                        Some(l) => tracing::info!(target: "lyrics", synced = l.synced, lines = l.lines.len(), "lyrics found"),
                        None => tracing::info!(target: "lyrics", "no lyrics for this track"),
                    }
                    emit_locked(
                        &mut st,
                        &app,
                        LyricsPayload {
                            key,
                            lyrics,
                            ..LyricsPayload::default()
                        },
                    );
                    return;
                }
                Err(failure) => {
                    let retry = st.cache.failed(&key, now_ms(), failure.retry_after_ms);
                    tracing::info!(target: "lyrics", retry_ms = retry.unwrap_or(0), status = failure.status, "lyrics lookup failed");
                    if st.generation != generation {
                        return;
                    }
                    let Some(ms) = retry else {
                        emit_locked(
                            &mut st,
                            &app,
                            LyricsPayload {
                                key,
                                failed: true,
                                ..LyricsPayload::default()
                            },
                        );
                        return;
                    };
                    ms
                }
            }
        };
        // Still "looking" on the page while it waits to try again.
        tokio::time::sleep(Duration::from_millis(retry)).await;
    }
}

/// Nothing plays (or the feature went off): the panel forgets the words.
pub fn clear(app: &AppHandle) {
    let mut st = STATE.lock();
    let had = !st.current.is_empty() || !st.latest.key.is_empty() || st.latest.pending;
    st.current.clear();
    st.track = None;
    st.generation += 1;
    if had {
        emit_locked(&mut st, app, LyricsPayload::default());
    }
}

/// Settings › Features (or the button in Music): Lyrics switched. On: the
/// track playing now is looked up at once; off: the words go away and
/// nothing more is asked.
pub fn set_enabled(app: &AppHandle, core: &Arc<AppCore>, on: bool) {
    tracing::info!(target: "lyrics", on, "lyrics");
    // Either way the page starts from nothing: on, the track playing now is
    // taken as new (a lookup that had given up is tried again).
    clear(app);
    if on {
        let snapshot = crate::media::snapshot();
        track_changed(app, core, snapshot.info.as_ref());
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

/// A lookup that did not get an answer: worth trying again later.
#[derive(Debug, Clone, Copy, Default)]
struct Failure {
    /// The HTTP status, when there was one (0: the network).
    status: u16,
    /// LRCLIB's own "come back in" (429 `Retry-After`).
    retry_after_ms: Option<u64>,
}

impl Failure {
    fn network() -> Self {
        Failure::default()
    }
}

/// A reply's body, or nothing for "not there" (404) or "not a request it
/// takes" (400: a field it refuses), to go on to the next lookup. A network
/// failure, a busy or broken service and an oversized body are `Err`.
async fn body(client: &reqwest::Client, url: String) -> Result<Option<String>, Failure> {
    let mut resp = client.get(url).send().await.map_err(|_| Failure::network())?;
    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::BAD_REQUEST {
        return Ok(None);
    }
    if !status.is_success() {
        let retry_after_ms = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(|s| s.min(3_600) * 1000);
        return Err(Failure {
            status: status.as_u16(),
            retry_after_ms,
        });
    }
    if resp.content_length().is_some_and(|n| n > MAX_REPLY as u64) {
        return Err(Failure::network());
    }
    // Piece by piece: a reply without a length (chunked) stops at the limit
    // instead of filling memory first.
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|_| Failure::network())? {
        if bytes.len() + chunk.len() > MAX_REPLY {
            return Err(Failure::network());
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map(Some).map_err(|_| Failure::network())
}

/// Asks in turn what `lyrics::lookups` lists (as the player names it, cleaned,
/// searched), and stops at the first that has the words. `Ok(None)`: none of
/// them has them (cached as "no lyrics"); `Err`: one could not be asked
/// (tried again later, never taken for "no lyrics").
async fn fetch(track: &Track) -> Result<Option<Lyrics>, Failure> {
    let client = client().map_err(|()| Failure::network())?;
    for (i, lookup) in lyrics::lookups(track).into_iter().enumerate() {
        if i > 0 {
            tokio::time::sleep(PACE).await;
        }
        let found = match lookup {
            Lookup::Get(url) => body(&client, url).await?.and_then(|text| lyrics::parse_get(&text)),
            Lookup::Search(url) => body(&client, url).await?.and_then(|text| lyrics::pick(&text, track)),
        };
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}
