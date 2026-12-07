//! The system's current media session (Windows' Global System Media Transport
//! Controls, "SMTC"; MPRIS over D-Bus on Linux): what is playing in Spotify, a
//! browser, Media Player… and play/pause/next/previous for it.
//!
//! One thread owns every WinRT object. Windows calls back on its own threads
//! when the session, its metadata, its playback state or its timeline change;
//! those callbacks only post a message, and the thread re-reads the session
//! after a short debounce (players fire several events per track change).
//! Nothing polls: with nothing playing the thread sleeps on its channel.

use std::sync::mpsc::{self, Sender};

use astra_core::media::{Artwork, MediaCommand, MediaInfo};

/// Called with the current session (`None` = nothing to show) and, only when
/// the picture changed, the new cover art.
pub type MediaCallback = Box<dyn Fn(Option<MediaInfo>, Option<Artwork>) + Send>;

#[cfg_attr(not(windows), allow(dead_code))]
enum Msg {
    Changed,
    SessionChanged,
    Command(MediaCommand),
    Stop,
}

/// Keeps the media thread alive; dropping it stops the thread.
pub struct MediaWatcher {
    tx: Sender<Msg>,
}

impl MediaWatcher {
    pub fn command(&self, c: MediaCommand) {
        let _ = self.tx.send(Msg::Command(c));
    }
}

impl Drop for MediaWatcher {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Stop);
    }
}

/// Starts watching the current media session.
pub fn watch_media(on_change: MediaCallback) -> MediaWatcher {
    let (tx, rx) = mpsc::channel();
    let thread_tx = tx.clone();
    let spawned = std::thread::Builder::new()
        .name("astra-media".into())
        .spawn(move || imp::run(rx, thread_tx, on_change));
    if let Err(err) = spawned {
        tracing::warn!(target: "media", %err, "cannot start the media thread");
    }
    MediaWatcher { tx }
}

#[cfg(windows)]
mod imp {
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
    use std::time::{Duration, Instant};

    use astra_core::media::{app_name, span_to_ms, ticks_to_unix_ms, Artwork, MediaCommand, MediaInfo};
    use windows::core::Interface;
    use windows::Foundation::TypedEventHandler;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    use windows_future::IAsyncOperation;

    use super::{MediaCallback, Msg};
    use crate::winrt::join_within;

    /// Players fire several events per change (metadata, then artwork, then
    /// timeline); one read after they settle is enough.
    const DEBOUNCE: Duration = Duration::from_millis(90);
    /// Longest wait on a player (its properties, its cover, a command): a
    /// player that hangs must not stop this thread.
    const PLAYER_LIMIT: Duration = Duration::from_secs(2);
    /// Cover art bigger than this is not worth carrying to the UI.
    const MAX_ARTWORK: u64 = 4 << 20;

    struct Subscribed {
        session: Session,
        tokens: [i64; 3],
    }

    pub(super) fn run(rx: Receiver<Msg>, tx: Sender<Msg>, on_change: MediaCallback) {
        // SAFETY: called once at the start of this thread, which then owns every
        // WinRT object it creates. A failure (already initialised) is harmless.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let manager =
            match Manager::RequestAsync().and_then(|op| crate::winrt::join_within(op, std::time::Duration::from_secs(20))) {
                Ok(m) => m,
                Err(err) => {
                    tracing::warn!(target: "media", %err, "media sessions unavailable");
                    return;
                }
            };
        let t = tx.clone();
        let session_token = manager
            .CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
                let _ = t.send(Msg::SessionChanged);
                Ok(())
            }))
            .ok();
        tracing::info!(target: "media", "watching media sessions");

        let mut current: Option<Subscribed> = None;
        let mut last: Option<MediaInfo> = None;
        let mut last_artwork = ArtCache::default();
        let mut dirty_since: Option<Instant> = Some(Instant::now());
        let mut resubscribe = true;

        loop {
            let wait = match dirty_since {
                Some(t0) => DEBOUNCE.saturating_sub(t0.elapsed()),
                None => Duration::from_secs(3600),
            };
            match rx.recv_timeout(wait) {
                Ok(Msg::Changed) => {
                    dirty_since.get_or_insert_with(Instant::now);
                }
                Ok(Msg::SessionChanged) => {
                    resubscribe = true;
                    dirty_since.get_or_insert_with(Instant::now);
                }
                Ok(Msg::Command(c)) => {
                    let session = current
                        .as_ref()
                        .map(|s| s.session.clone())
                        .or_else(|| manager.GetCurrentSession().ok());
                    if let Some(s) = session {
                        command(&s, c);
                    }
                }
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    if dirty_since.take().is_none() {
                        continue;
                    }
                    if resubscribe {
                        resubscribe = false;
                        unsubscribe(current.take());
                        current = subscribe(&manager, &tx);
                    }
                    let (info, artwork) = read(current.as_ref().map(|s| &s.session), &mut last_artwork);
                    if info != last || artwork.is_some() {
                        if info.as_ref().map(|i| (&i.title, i.playing)) != last.as_ref().map(|i| (&i.title, i.playing)) {
                            tracing::debug!(
                                target: "media",
                                app = info.as_ref().map(|i| i.app.as_str()).unwrap_or("-"),
                                playing = info.as_ref().is_some_and(|i| i.playing),
                                "media session"
                            );
                        }
                        on_change(info.clone(), artwork);
                        last = info;
                    }
                }
            }
        }
        unsubscribe(current.take());
        if let Some(token) = session_token {
            let _ = manager.RemoveCurrentSessionChanged(token);
        }
    }

    fn notify<A: windows::core::RuntimeType + 'static>(tx: &Sender<Msg>) -> TypedEventHandler<Session, A> {
        let tx = tx.clone();
        TypedEventHandler::new(move |_, _| {
            let _ = tx.send(Msg::Changed);
            Ok(())
        })
    }

    fn subscribe(manager: &Manager, tx: &Sender<Msg>) -> Option<Subscribed> {
        let session = manager.GetCurrentSession().ok()?;
        let tokens = [
            session.MediaPropertiesChanged(&notify(tx)).unwrap_or(0),
            session.PlaybackInfoChanged(&notify(tx)).unwrap_or(0),
            session.TimelinePropertiesChanged(&notify(tx)).unwrap_or(0),
        ];
        Some(Subscribed { session, tokens })
    }

    fn unsubscribe(s: Option<Subscribed>) {
        if let Some(s) = s {
            let [a, b, c] = s.tokens;
            let _ = s.session.RemoveMediaPropertiesChanged(a);
            let _ = s.session.RemovePlaybackInfoChanged(b);
            let _ = s.session.RemoveTimelinePropertiesChanged(c);
        }
    }

    /// The cover art of the track last read: re-read only when the track
    /// changes (playback and timeline events, every few seconds, do not).
    #[derive(Default)]
    pub(super) struct ArtCache {
        key: String,
        id: u64,
    }

    fn read(session: Option<&Session>, last_artwork: &mut ArtCache) -> (Option<MediaInfo>, Option<Artwork>) {
        let Some(s) = session else {
            *last_artwork = ArtCache::default();
            return (None, None);
        };
        let props = s
            .TryGetMediaPropertiesAsync()
            .and_then(|op| join_within(op, PLAYER_LIMIT))
            .ok();
        let text = |f: &dyn Fn(
            &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
        ) -> windows::core::Result<windows::core::HSTRING>| {
            props
                .as_ref()
                .and_then(|p| f(p).ok())
                .map(|h| h.to_string())
                .unwrap_or_default()
        };
        let title = text(&|p| p.Title());
        if title.trim().is_empty() {
            // A session without metadata (a silent browser tab) is nothing to show.
            *last_artwork = ArtCache::default();
            return (None, None);
        }
        let artist = text(&|p| p.Artist());
        let album = text(&|p| p.AlbumTitle());
        let app_id = s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();

        let playback = s.GetPlaybackInfo().ok();
        let playing = playback.as_ref().and_then(|p| p.PlaybackStatus().ok()) == Some(Status::Playing);
        let controls = playback.as_ref().and_then(|p| p.Controls().ok());
        let can = |f: &dyn Fn(
            &windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackControls,
        ) -> windows::core::Result<bool>| { controls.as_ref().and_then(|c| f(c).ok()).unwrap_or(false) };

        let timeline = s.GetTimelineProperties().ok();
        let (position_ms, duration_ms, updated_at_ms) = match &timeline {
            Some(t) => {
                let start = t.StartTime().map(|v| v.Duration).unwrap_or(0);
                let end = t.EndTime().map(|v| v.Duration).unwrap_or(0);
                let position = t.Position().map(|v| v.Duration).unwrap_or(0);
                let duration = span_to_ms(end - start);
                (
                    duration.map(|_| (position - start).max(0) as u64 / 10_000),
                    duration,
                    t.LastUpdatedTime().ok().and_then(|d| ticks_to_unix_ms(d.UniversalTime)),
                )
            }
            None => (None, None, None),
        };

        let key = format!("{app_id}\u{1}{title}\u{1}{artist}\u{1}{album}");
        // Players often send the cover a moment after the title: while there
        // is none yet, look again.
        let (artwork, artwork_id, fresh) = if key == last_artwork.key && last_artwork.id != 0 {
            (None, last_artwork.id, false)
        } else {
            let artwork = props.as_ref().and_then(|p| p.Thumbnail().ok()).and_then(|r| read_artwork(&r));
            let id = artwork.as_ref().map(Artwork::id).unwrap_or(0);
            let fresh = id != last_artwork.id;
            *last_artwork = ArtCache { key, id };
            (artwork, id, fresh)
        };

        let info = MediaInfo {
            app: app_name(&app_id),
            app_id,
            title,
            artist,
            album,
            playing,
            can_toggle: can(&|c| c.IsPlayPauseToggleEnabled()),
            can_next: can(&|c| c.IsNextEnabled()),
            can_previous: can(&|c| c.IsPreviousEnabled()),
            can_seek: duration_ms.is_some() && can(&|c| c.IsPlaybackPositionEnabled()),
            position_ms,
            duration_ms,
            updated_at_ms,
            artwork_id,
        };
        (Some(info), if fresh { artwork } else { None })
    }

    fn read_artwork(r: &IRandomAccessStreamReference) -> Option<Artwork> {
        let stream = join_within(r.OpenReadAsync().ok()?, PLAYER_LIMIT).ok()?;
        let size = stream.Size().ok()?;
        if size == 0 || size > MAX_ARTWORK {
            return None;
        }
        let declared = stream.ContentType().map(|h| h.to_string()).unwrap_or_default();
        let reader = DataReader::CreateDataReader(&stream).ok()?;
        let load = reader.LoadAsync(size as u32).ok()?.cast::<IAsyncOperation<u32>>().ok()?;
        let n = join_within(load, PLAYER_LIMIT).ok()?;
        let mut bytes = vec![0u8; n as usize];
        reader.ReadBytes(&mut bytes).ok()?;
        let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            "image/png".to_string()
        } else if bytes.starts_with(&[0xFF, 0xD8]) {
            "image/jpeg".to_string()
        } else if declared.starts_with("image/") {
            declared
        } else {
            return None;
        };
        Some(Artwork { mime, bytes })
    }

    fn command(s: &Session, c: MediaCommand) {
        let op = match c {
            MediaCommand::TogglePlayPause => s.TryTogglePlayPauseAsync(),
            MediaCommand::Pause => s.TryPauseAsync(),
            MediaCommand::Play => s.TryPlayAsync(),
            MediaCommand::Next => s.TrySkipNextAsync(),
            MediaCommand::Previous => s.TrySkipPreviousAsync(),
            MediaCommand::Seek(ms) => {
                // The timeline may not start at 0; positions are 100 ns ticks.
                let timeline = s.GetTimelineProperties().ok();
                let start = timeline
                    .as_ref()
                    .and_then(|t| t.StartTime().ok())
                    .map(|v| v.Duration)
                    .unwrap_or(0);
                let end = timeline
                    .as_ref()
                    .and_then(|t| t.EndTime().ok())
                    .map(|v| v.Duration)
                    .unwrap_or(0);
                let Some(ms) = astra_core::media::seek_target(ms, span_to_ms(end - start)) else {
                    return;
                };
                s.TryChangePlaybackPositionAsync(start + ms as i64 * 10_000)
            }
        };
        match op.and_then(|op| join_within(op, PLAYER_LIMIT)) {
            Ok(true) => {}
            Ok(false) => tracing::debug!(target: "media", ?c, "player refused the command"),
            Err(err) => tracing::debug!(target: "media", ?c, %err, "media command failed"),
        }
    }
}

/// Linux: MPRIS players on the session bus (`org.mpris.MediaPlayer2.*`). A
/// listener thread turns their `PropertiesChanged` signals (and players
/// appearing or leaving) into `Msg::Changed`; this thread debounces, re-reads
/// and runs commands, like the Windows one. The player shown is the one
/// playing, else a paused one. Cover art is read only from local files
/// (`file://`): ASTRA does not download it.
#[cfg(target_os = "linux")]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
    use std::sync::Arc;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use astra_core::media::{app_name, Artwork, MediaCommand, MediaInfo};
    use dbus::arg::{PropMap, RefArg};
    use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
    use dbus::blocking::Connection;
    use dbus::message::MatchRule;

    use super::{MediaCallback, Msg};

    const PREFIX: &str = "org.mpris.MediaPlayer2.";
    const PATH: &str = "/org/mpris/MediaPlayer2";
    const ROOT: &str = "org.mpris.MediaPlayer2";
    const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
    const TIMEOUT: Duration = Duration::from_millis(400);
    const DEBOUNCE: Duration = Duration::from_millis(90);
    const MAX_ARTWORK: u64 = 4 << 20;

    pub(super) fn run(rx: Receiver<Msg>, tx: Sender<Msg>, on_change: MediaCallback) {
        let conn = match Connection::new_session() {
            Ok(c) => c,
            Err(err) => {
                tracing::warn!(target: "media", %err, "no session bus: media unavailable");
                while let Ok(msg) = rx.recv() {
                    if matches!(msg, Msg::Stop) {
                        break;
                    }
                }
                return;
            }
        };
        listen(tx);
        tracing::info!(target: "media", "watching MPRIS players");
        let mut last: Option<MediaInfo> = None;
        let mut art = (String::new(), 0u64);
        let mut current: Option<String> = None;
        let mut dirty_since: Option<Instant> = Some(Instant::now());
        loop {
            let wait = match dirty_since {
                Some(t0) => DEBOUNCE.saturating_sub(t0.elapsed()),
                None => Duration::from_secs(3600),
            };
            match rx.recv_timeout(wait) {
                Ok(Msg::Changed | Msg::SessionChanged) => {
                    dirty_since.get_or_insert_with(Instant::now);
                }
                Ok(Msg::Command(c)) => {
                    if let Some(name) = current.clone().or_else(|| pick(&conn, None)) {
                        command(&conn, &name, c);
                    }
                }
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    if dirty_since.take().is_none() {
                        continue;
                    }
                    current = pick(&conn, current.as_deref());
                    let (info, artwork) = match &current {
                        Some(name) => read(&conn, name, &mut art),
                        None => {
                            art = (String::new(), 0);
                            (None, None)
                        }
                    };
                    if info != last || artwork.is_some() {
                        on_change(info.clone(), artwork);
                        last = info;
                    }
                }
            }
        }
    }

    /// Its own connection, blocked on the socket: wakes only for a signal. Ends
    /// at the first signal after ASTRA's media thread is gone (a send fails).
    fn listen(tx: Sender<Msg>) {
        let spawned = std::thread::Builder::new().name("astra-mpris".into()).spawn(move || {
            let Ok(conn) = Connection::new_session() else { return };
            let gone = Arc::new(AtomicBool::new(false));
            let changed = MatchRule::new_signal("org.freedesktop.DBus.Properties", "PropertiesChanged").with_path(PATH);
            let (t, g) = (tx.clone(), gone.clone());
            let a = conn.add_match(changed, move |_: (), _, _| {
                let ok = t.send(Msg::Changed).is_ok();
                g.store(!ok, Ordering::Relaxed);
                ok
            });
            // `Position` changes without a PropertiesChanged; a jump comes as `Seeked`.
            let seeked = MatchRule::new_signal(PLAYER, "Seeked").with_path(PATH);
            let (t, g) = (tx.clone(), gone.clone());
            let c = conn.add_match(seeked, move |(_,): (i64,), _, _| {
                let ok = t.send(Msg::Changed).is_ok();
                g.store(!ok, Ordering::Relaxed);
                ok
            });
            let owners = MatchRule::new_signal("org.freedesktop.DBus", "NameOwnerChanged");
            let (t, g) = (tx, gone.clone());
            let b = conn.add_match(owners, move |(name,): (String,), _, _| {
                if !name.starts_with(PREFIX) {
                    return true;
                }
                let ok = t.send(Msg::SessionChanged).is_ok();
                g.store(!ok, Ordering::Relaxed);
                ok
            });
            if a.is_err() || b.is_err() || c.is_err() {
                tracing::warn!(target: "media", "cannot listen to MPRIS players");
                return;
            }
            while !gone.load(Ordering::Relaxed) && conn.process(Duration::from_secs(3600)).is_ok() {}
        });
        if let Err(err) = spawned {
            tracing::warn!(target: "media", %err, "cannot start the MPRIS listener");
        }
    }

    fn players(conn: &Connection) -> Vec<String> {
        let proxy = conn.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", TIMEOUT);
        let names: Result<(Vec<String>,), _> = proxy.method_call("org.freedesktop.DBus", "ListNames", ());
        names
            .map(|(n,)| n)
            .unwrap_or_default()
            .into_iter()
            // playerctld mirrors the other players: it would show them twice.
            .filter(|n| n.starts_with(PREFIX) && !n.ends_with(".playerctld"))
            .collect()
    }

    fn status(conn: &Connection, name: &str) -> String {
        conn.with_proxy(name, PATH, TIMEOUT)
            .get::<String>(PLAYER, "PlaybackStatus")
            .unwrap_or_default()
    }

    /// The player playing, else a paused one; the one shown stays while it
    /// still qualifies (D-Bus lists names in no set order, so with two players
    /// playing the panel would otherwise jump between them).
    fn pick(conn: &Connection, current: Option<&str>) -> Option<String> {
        let statuses: Vec<(String, String)> = players(conn).into_iter().map(|n| (status(conn, &n), n)).collect();
        choose(statuses, current)
    }

    /// `pick` without D-Bus: (status, name) pairs and the player shown now.
    pub(super) fn choose(mut statuses: Vec<(String, String)>, current: Option<&str>) -> Option<String> {
        statuses.sort_by(|a, b| a.1.cmp(&b.1));
        let with = |wanted: &str| -> Option<String> {
            let all: Vec<&String> = statuses.iter().filter(|(s, _)| s == wanted).map(|(_, n)| n).collect();
            let kept = all.iter().copied().find(|n| current == Some(String::as_str(n)));
            kept.or(all.first().copied()).cloned()
        };
        with("Playing").or_else(|| with("Paused"))
    }

    fn command(conn: &Connection, name: &str, c: MediaCommand) {
        let proxy = conn.with_proxy(name, PATH, TIMEOUT);
        let r: Result<(), dbus::Error> = match c {
            MediaCommand::TogglePlayPause => proxy.method_call(PLAYER, "PlayPause", ()),
            MediaCommand::Pause => proxy.method_call(PLAYER, "Pause", ()),
            MediaCommand::Play => proxy.method_call(PLAYER, "Play", ()),
            MediaCommand::Next => proxy.method_call(PLAYER, "Next", ()),
            MediaCommand::Previous => proxy.method_call(PLAYER, "Previous", ()),
            MediaCommand::Seek(ms) => seek(&proxy, ms),
        };
        if let Err(err) = r {
            tracing::debug!(target: "media", ?c, %err, "media command failed");
        }
    }

    /// MPRIS `SetPosition` (µs) for the current track; players without a
    /// track id get a relative `Seek` from where they are.
    fn seek(proxy: &dbus::blocking::Proxy<'_, &Connection>, ms: u64) -> Result<(), dbus::Error> {
        let meta = proxy.get::<PropMap>(PLAYER, "Metadata").unwrap_or_default();
        let length = meta
            .get("mpris:length")
            .and_then(|v| v.0.as_i64().or_else(|| v.0.as_u64().map(|u| u as i64)))
            .filter(|us| *us > 0)
            .map(|us| us as u64 / 1000);
        let Some(ms) = astra_core::media::seek_target(ms, length) else {
            return Ok(());
        };
        let target = ms as i64 * 1000;
        let track = meta
            .get("mpris:trackid")
            .and_then(|v| v.0.as_str())
            .filter(|t| !t.ends_with("/NoTrack"))
            .and_then(|t| dbus::Path::new(t.to_string()).ok());
        match track {
            Some(track) => proxy.method_call(PLAYER, "SetPosition", (track, target)),
            None => {
                let now = proxy.get::<i64>(PLAYER, "Position")?;
                proxy.method_call(PLAYER, "Seek", (target - now,))
            }
        }
    }

    fn text(m: &PropMap, key: &str) -> String {
        m.get(key).and_then(|v| v.0.as_str()).unwrap_or_default().to_string()
    }

    fn read(conn: &Connection, name: &str, art: &mut (String, u64)) -> (Option<MediaInfo>, Option<Artwork>) {
        let proxy = conn.with_proxy(name, PATH, TIMEOUT);
        let Ok(meta) = proxy.get::<PropMap>(PLAYER, "Metadata") else {
            return (None, None);
        };
        let title = text(&meta, "xesam:title");
        if title.trim().is_empty() {
            return (None, None);
        }
        let artist = meta
            .get("xesam:artist")
            .and_then(|v| v.0.as_iter())
            .map(|it| {
                it.filter_map(|a| a.as_str().map(str::to_string))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let album = text(&meta, "xesam:album");
        let duration_ms = meta
            .get("mpris:length")
            .and_then(|v| v.0.as_i64().or_else(|| v.0.as_u64().map(|u| u as i64)))
            .filter(|us| *us > 0)
            .map(|us| us as u64 / 1000);
        let position_ms = proxy
            .get::<i64>(PLAYER, "Position")
            .ok()
            .filter(|p| *p >= 0)
            .map(|us| us as u64 / 1000);
        let flag = |p: &str| proxy.get::<bool>(PLAYER, p).unwrap_or(false);
        let playing = status(conn, name) == "Playing";
        let suffix = name.trim_start_matches(PREFIX).split('.').next().unwrap_or_default();
        let app = proxy
            .get::<String>(ROOT, "Identity")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| app_name(suffix));

        let url = text(&meta, "mpris:artUrl");
        let (artwork, artwork_id) = if url == art.0 {
            (None, art.1)
        } else {
            let a = read_artwork(&url);
            let id = a.as_ref().map(Artwork::id).unwrap_or(0);
            *art = (url, id);
            (a, id)
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_millis() as i64);
        let info = MediaInfo {
            app_id: name.to_string(),
            app,
            title,
            artist,
            album,
            playing,
            can_toggle: flag("CanPause") || flag("CanPlay"),
            can_next: flag("CanGoNext"),
            can_previous: flag("CanGoPrevious"),
            can_seek: duration_ms.is_some() && flag("CanSeek"),
            position_ms: position_ms.filter(|_| duration_ms.is_some()),
            duration_ms,
            updated_at_ms: now,
            artwork_id,
        };
        (Some(info), artwork)
    }

    fn read_artwork(url: &str) -> Option<Artwork> {
        let path = url.strip_prefix("file://")?;
        let path = percent_decode(path);
        let meta = std::fs::metadata(&path).ok()?;
        if meta.len() == 0 || meta.len() > MAX_ARTWORK {
            return None;
        }
        let bytes = std::fs::read(&path).ok()?;
        let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            "image/png"
        } else if bytes.starts_with(&[0xFF, 0xD8]) {
            "image/jpeg"
        } else {
            return None;
        };
        Some(Artwork {
            mime: mime.to_string(),
            bytes,
        })
    }

    /// `%20` → space, for file URLs.
    pub(super) fn percent_decode(s: &str) -> String {
        let b = s.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        // On bytes: slicing the &str after a '%' could cut a character in two
        // and panic (a player's art URL like "50%aé"), killing the media thread.
        let hex = |c: u8| (c as char).to_digit(16);
        while i < b.len() {
            if b[i] == b'%' && i + 2 < b.len() {
                if let (Some(hi), Some(lo)) = (hex(b[i + 1]), hex(b[i + 2])) {
                    out.push((hi * 16 + lo) as u8);
                    i += 3;
                    continue;
                }
            }
            out.push(b[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn file_urls_are_decoded() {
            assert_eq!(
                super::percent_decode("/home/a/My%20Music/c%C3%A1.png"),
                "/home/a/My Music/cá.png"
            );
            assert_eq!(super::percent_decode("/x/100%"), "/x/100%");
        }

        #[test]
        fn the_player_shown_stays_while_it_still_plays() {
            let st = |list: &[(&str, &str)]| -> Vec<(String, String)> {
                list.iter().map(|(s, n)| (s.to_string(), n.to_string())).collect()
            };
            let two = st(&[
                ("Playing", "org.mpris.MediaPlayer2.spotify"),
                ("Playing", "org.mpris.MediaPlayer2.firefox"),
            ]);
            // Whatever order D-Bus lists them in, the one shown stays…
            let shown = super::choose(two.clone(), Some("org.mpris.MediaPlayer2.spotify"));
            assert_eq!(shown.as_deref(), Some("org.mpris.MediaPlayer2.spotify"));
            let mut reversed = two.clone();
            reversed.reverse();
            assert_eq!(super::choose(reversed, shown.as_deref()), shown);
            // …and with none shown yet, the choice does not depend on that order.
            assert_eq!(super::choose(two, None).as_deref(), Some("org.mpris.MediaPlayer2.firefox"));
            // Playing beats a paused one shown before; paused is the fallback.
            let mixed = st(&[("Paused", "a"), ("Playing", "b"), ("Stopped", "c")]);
            assert_eq!(super::choose(mixed, Some("a")).as_deref(), Some("b"));
            let paused = st(&[("Paused", "a"), ("Paused", "b")]);
            assert_eq!(super::choose(paused.clone(), Some("b")).as_deref(), Some("b"));
            assert_eq!(super::choose(paused, Some("gone")).as_deref(), Some("a"));
            assert_eq!(super::choose(st(&[("Stopped", "a")]), Some("a")), None);
        }

        #[test]
        fn odd_escapes_never_panic_and_are_kept_as_written() {
            // A '%' before a multi-byte character used to slice it in two.
            assert_eq!(super::percent_decode("/m/50%aé.jpg"), "/m/50%aé.jpg");
            assert_eq!(super::percent_decode("/m/é%"), "/m/é%");
            assert_eq!(super::percent_decode("%zz%+1%-1"), "%zz%+1%-1");
            assert_eq!(super::percent_decode("%%41"), "%A");
            assert_eq!(super::percent_decode("%41"), "A");
            assert_eq!(super::percent_decode("%"), "%");
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use std::sync::mpsc::{Receiver, Sender};

    use super::{MediaCallback, Msg};

    pub(super) fn run(rx: Receiver<Msg>, _tx: Sender<Msg>, _on_change: MediaCallback) {
        while let Ok(msg) = rx.recv() {
            if matches!(msg, Msg::Stop) {
                break;
            }
        }
    }
}
