//! Recording the screen (the monitor the drop is on) to an MP4: what is
//! platform-independent — the state it is in, when it must stop by itself,
//! the bit rate, the frame clock and the sound's conversion to what the AAC
//! encoder takes. The platform (astra-platform `record`) captures and encodes.

use serde::Serialize;

/// Frames a second written (a frame repeats when the screen did not change).
pub const FPS: u32 = 30;
/// The longest recording: it stops by itself then (a forgotten one does not
/// fill the disk overnight).
pub const MAX_MS: u64 = 2 * 60 * 60 * 1000;
/// Free space needed to start, besides what the whole recording could take.
pub const MIN_FREE_START: u64 = 1024 * 1024 * 1024;
/// It stops by itself when the disk gets this full.
pub const MIN_FREE_KEEP: u64 = 512 * 1024 * 1024;
/// Media Foundation's time unit: 100 ns.
pub const TICKS_PER_SEC: u64 = 10_000_000;

/// H.264 wants even sizes (its colours are kept per 2×2 pixels).
pub fn even(n: u32) -> u32 {
    n & !1
}

/// The video's bit rate (bits a second) for a monitor of `w`×`h` at `fps`:
/// about 0.08 bits per pixel, sharp enough for text, between 6 and 40 Mbit/s.
pub fn bitrate(w: u32, h: u32, fps: u32) -> u32 {
    let bits = u64::from(w) * u64::from(h) * u64::from(fps) * 8 / 100;
    bits.clamp(6_000_000, 40_000_000) as u32
}

/// About how many bytes the whole recording (the longest) takes at `bitrate`, sound included.
pub fn worst_size(bitrate: u32) -> u64 {
    (u64::from(bitrate) + 192_000) / 8 * (MAX_MS / 1000)
}

/// Whether there is room to start: what the recording could take at most
/// (capped at 8 GB: it is checked as it goes, too) and some to spare.
pub fn room_to_start(free: u64, bitrate: u32) -> bool {
    free >= MIN_FREE_START + worst_size(bitrate).min(8 * 1024 * 1024 * 1024)
}

/// Why a recording ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StopWhy {
    /// The user stopped it.
    Asked,
    /// It reached [`MAX_MS`].
    MaxLength,
    /// The disk got too full.
    DiskFull,
    /// ASTRA is closing.
    Exit,
}

/// Whether a recording `elapsed_ms` long, with `free` bytes left on its
/// disk (None: not known), must stop by itself.
pub fn must_stop(elapsed_ms: u64, free: Option<u64>) -> Option<StopWhy> {
    if elapsed_ms >= MAX_MS {
        return Some(StopWhy::MaxLength);
    }
    if free.is_some_and(|f| f < MIN_FREE_KEEP) {
        return Some(StopWhy::DiskFull);
    }
    None
}

/// Which frame is due `elapsed` ticks after the start.
pub fn frame_at(elapsed: u64, fps: u32) -> u64 {
    elapsed * u64::from(fps) / TICKS_PER_SEC
}

/// When frame `n` starts, in ticks.
pub fn frame_time(n: u64, fps: u32) -> u64 {
    n * TICKS_PER_SEC / u64::from(fps)
}

/// What the recorder is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum State {
    Idle,
    /// Asked for: the capture is being set up.
    Starting,
    /// Since when (ms since the epoch).
    Recording {
        since: u64,
    },
    /// Stopped: the file is being finished.
    Saving,
}

/// The recorder's states and the moves between them: one recording at a
/// time, a stop only for one going on, and whatever happens it ends idle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Machine {
    state: State,
}

impl Default for Machine {
    fn default() -> Self {
        Self::new()
    }
}

impl Machine {
    pub const fn new() -> Self {
        Machine { state: State::Idle }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// Asked to start: only from idle.
    pub fn start(&mut self) -> Result<(), &'static str> {
        if self.state != State::Idle {
            return Err("busy");
        }
        self.state = State::Starting;
        Ok(())
    }

    /// The first frame is on its way.
    pub fn started(&mut self, now_ms: u64) {
        if self.state == State::Starting {
            self.state = State::Recording { since: now_ms };
        }
    }

    /// Asked to stop: true when there was one to stop (it is saving now).
    pub fn stop(&mut self) -> bool {
        match self.state {
            State::Starting | State::Recording { .. } => {
                self.state = State::Saving;
                true
            }
            State::Idle | State::Saving => false,
        }
    }

    /// Finished (saved, or it failed): idle again.
    pub fn finish(&mut self) {
        self.state = State::Idle;
    }

    /// How long it has been recording at `now_ms` (0 when not recording).
    pub fn elapsed(&self, now_ms: u64) -> u64 {
        match self.state {
            State::Recording { since } => now_ms.saturating_sub(since),
            _ => 0,
        }
    }
}

/// The sound as the AAC encoder takes it: 16-bit stereo. `frames` of
/// `channels` 32-bit floats (what Windows mixes in) are cut to the first two
/// channels (a mono one is doubled), clipped and scaled.
pub fn float_to_stereo_i16(samples: &[f32], channels: usize) -> Vec<i16> {
    if channels == 0 {
        return Vec::new();
    }
    let conv = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16;
    samples
        .chunks_exact(channels)
        .flat_map(|f| {
            let l = f[0];
            let r = if channels > 1 { f[1] } else { f[0] };
            [conv(l), conv(r)]
        })
        .collect()
}

/// The same for 16-bit sound (already the right kind of sample).
pub fn i16_to_stereo(samples: &[i16], channels: usize) -> Vec<i16> {
    if channels == 0 {
        return Vec::new();
    }
    samples
        .chunks_exact(channels)
        .flat_map(|f| [f[0], if channels > 1 { f[1] } else { f[0] }])
        .collect()
}

/// The sample rates the AAC encoder takes.
pub fn aac_rate(rate: u32) -> bool {
    rate == 44_100 || rate == 48_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_recording_at_a_time_and_it_always_ends_idle() {
        let mut m = Machine::new();
        assert!(!m.stop(), "nothing to stop");
        m.start().unwrap();
        assert_eq!(m.start(), Err("busy"));
        assert_eq!(m.elapsed(5_000), 0);
        m.started(1_000);
        assert_eq!(m.state(), State::Recording { since: 1_000 });
        assert_eq!(m.elapsed(43_500), 42_500);
        assert!(m.stop());
        assert_eq!(m.state(), State::Saving);
        assert!(!m.stop(), "already saving");
        assert_eq!(m.start(), Err("busy"));
        m.finish();
        assert_eq!(m.state(), State::Idle);
        // Stopped before the first frame: saving too (the capture is let go).
        m.start().unwrap();
        assert!(m.stop());
        m.started(9);
        assert_eq!(m.state(), State::Saving, "a late start does not bring it back");
    }

    #[test]
    fn it_stops_by_itself_when_too_long_or_the_disk_is_full() {
        assert_eq!(must_stop(1_000, Some(10 << 30)), None);
        assert_eq!(must_stop(MAX_MS, Some(10 << 30)), Some(StopWhy::MaxLength));
        assert_eq!(must_stop(1_000, Some(MIN_FREE_KEEP - 1)), Some(StopWhy::DiskFull));
        assert_eq!(must_stop(1_000, None), None);
    }

    #[test]
    fn the_bit_rate_follows_the_screen_within_bounds() {
        // 1080p is at the floor; a 1440p screen above it.
        assert_eq!(bitrate(1920, 1080, 30), 6_000_000);
        assert_eq!(bitrate(2560, 1440, 30), 2560 * 1440 * 30 * 8 / 100);
        assert_eq!(bitrate(640, 480, 30), 6_000_000);
        assert_eq!(bitrate(7680, 4320, 60), 40_000_000);
        assert!(room_to_start(20 << 30, bitrate(1920, 1080, 30)));
        assert!(!room_to_start(1 << 30, bitrate(1920, 1080, 30)));
    }

    #[test]
    fn sizes_are_even_and_frames_keep_time() {
        assert_eq!((even(1366), even(767)), (1366, 766));
        assert_eq!(frame_at(0, FPS), 0);
        assert_eq!(frame_at(TICKS_PER_SEC, FPS), 30);
        assert_eq!(frame_at(TICKS_PER_SEC - 1, FPS), 29);
        assert_eq!(frame_time(30, FPS), TICKS_PER_SEC);
        assert_eq!(frame_time(1, FPS), 333_333);
    }

    #[test]
    fn sound_becomes_16_bit_stereo() {
        assert_eq!(float_to_stereo_i16(&[0.0, 1.0, -1.0, 2.0], 2), vec![0, 32767, -32767, 32767]);
        // Mono: both sides. Six channels: the front two.
        assert_eq!(float_to_stereo_i16(&[0.5], 1), vec![16384, 16384]);
        assert_eq!(float_to_stereo_i16(&[0.0, 0.5, 1.0, 1.0, 1.0, 1.0], 6), vec![0, 16384]);
        assert_eq!(i16_to_stereo(&[1, 2, 3, 4, 5, 6], 3), vec![1, 2, 4, 5]);
        assert!(float_to_stereo_i16(&[1.0], 0).is_empty());
        assert!(aac_rate(48_000) && aac_rate(44_100) && !aac_rate(96_000));
    }

    #[test]
    fn its_state_reads_as_the_page_expects() {
        let v = serde_json::to_value(State::Recording { since: 7 }).unwrap();
        assert_eq!(v, serde_json::json!({"state": "recording", "since": 7}));
        assert_eq!(
            serde_json::to_value(State::Idle).unwrap(),
            serde_json::json!({"state": "idle"})
        );
    }
}
