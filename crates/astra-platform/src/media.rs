//! The system's current media session (Windows' Global System Media Transport
//! Controls, "SMTC"): what is playing in Spotify, a browser, Media Player… and
//! play/pause/next/previous for it.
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
    use windows::Foundation::TypedEventHandler;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    use super::{MediaCallback, Msg};

    /// Players fire several events per change (metadata, then artwork, then
    /// timeline); one read after they settle is enough.
    const DEBOUNCE: Duration = Duration::from_millis(90);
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
        let manager = match Manager::RequestAsync().and_then(|op| op.join()) {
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
        let props = s.TryGetMediaPropertiesAsync().and_then(|op| op.join()).ok();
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
            position_ms,
            duration_ms,
            updated_at_ms,
            artwork_id,
        };
        (Some(info), if fresh { artwork } else { None })
    }

    fn read_artwork(r: &IRandomAccessStreamReference) -> Option<Artwork> {
        let stream = r.OpenReadAsync().ok()?.join().ok()?;
        let size = stream.Size().ok()?;
        if size == 0 || size > MAX_ARTWORK {
            return None;
        }
        let declared = stream.ContentType().map(|h| h.to_string()).unwrap_or_default();
        let reader = DataReader::CreateDataReader(&stream).ok()?;
        let n = reader.LoadAsync(size as u32).ok()?.join().ok()?;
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
            MediaCommand::Next => s.TrySkipNextAsync(),
            MediaCommand::Previous => s.TrySkipPreviousAsync(),
        };
        match op.and_then(|op| op.join()) {
            Ok(true) => {}
            Ok(false) => tracing::debug!(target: "media", ?c, "player refused the command"),
            Err(err) => tracing::debug!(target: "media", ?c, %err, "media command failed"),
        }
    }
}

#[cfg(not(windows))]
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
