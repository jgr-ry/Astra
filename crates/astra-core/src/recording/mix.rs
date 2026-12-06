//! The recording's sound: what the PC plays (WASAPI loopback) and the
//! microphone, each in its own format, brought to one (stereo 32-bit float
//! at the encoder's rate), put in its place on the recording's clock by the
//! time stamps the system gives each packet, and mixed into the one sound
//! track of the MP4.
//!
//! - **Format.** [`stereo_from_f32`] / [`stereo_from_i16`] take any channel
//!   layout (a mono microphone is heard on both sides; surround keeps its
//!   front pair); [`Resampler`] brings any rate to the encoder's (linear
//!   interpolation, exact over any number of pieces).
//! - **Time.** Each packet says when its first frame was captured; the
//!   [`Mixer`] places it there. Packets that follow on (within [`JITTER_MS`])
//!   are laid end to end, so a stamp's jitter never makes a click; a hole (the
//!   loopback sends nothing while nothing plays, a microphone pulled out) is
//!   silence; sound that arrives for a moment already written is dropped.
//! - **Mixing.** Frames are mixed once every source has had its chance to
//!   bring them ([`HOLD_MS`] at most: a silent source does not hold the
//!   others back), summed and softly limited ([`soft_clip`]) instead of
//!   clipping hard.

use std::collections::VecDeque;

use super::TICKS_PER_SEC;

/// The track is stereo.
pub const CHANNELS: usize = 2;
/// A packet stamped this close to where the previous one ended follows it
/// directly (the stamps wobble by a few milliseconds).
pub const JITTER_MS: u64 = 30;
/// How long the mix waits for a source that sent nothing before it counts
/// as silent there.
pub const HOLD_MS: u64 = 500;
/// Below this level the sum passes untouched; above it, it bends towards ±1.
const KNEE: f32 = 0.8;

/// `frames` frames of `channels` interleaved samples → stereo: a mono source
/// on both sides, more than two channels cut to the front pair.
pub fn stereo_from_f32(samples: &[f32], channels: usize) -> Vec<f32> {
    if channels == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(samples.len() / channels * CHANNELS);
    for f in samples.chunks_exact(channels) {
        let l = f[0];
        let r = if channels > 1 { f[1] } else { f[0] };
        out.push(sane(l));
        out.push(sane(r));
    }
    out
}

/// The same for 16-bit samples.
pub fn stereo_from_i16(samples: &[i16], channels: usize) -> Vec<f32> {
    if channels == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(samples.len() / channels * CHANNELS);
    for f in samples.chunks_exact(channels) {
        let l = f32::from(f[0]) / 32768.0;
        let r = if channels > 1 { f32::from(f[1]) / 32768.0 } else { l };
        out.push(l);
        out.push(r);
    }
    out
}

/// A sample that is a number (a driver's NaN or infinity is silence).
fn sane(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// Bends a sum that goes past [`KNEE`] smoothly towards ±1 (never past it),
/// instead of cutting it flat: two loud sources mixed do not crackle.
pub fn soft_clip(x: f32) -> f32 {
    let x = sane(x);
    let a = x.abs();
    if a <= KNEE {
        return x;
    }
    let room = 1.0 - KNEE;
    let bent = KNEE + room * ((a - KNEE) / room).tanh();
    bent.copysign(x)
}

/// Floats in −1…1 → the 16-bit samples the AAC encoder takes.
pub fn to_i16(samples: &[f32]) -> Vec<i16> {
    samples
        .iter()
        .map(|v| (sane(*v).clamp(-1.0, 1.0) * 32767.0).round() as i16)
        .collect()
}

/// The frame (at `rate`) that is `ticks` (100 ns) after the recording's start.
pub fn frame_of(ticks: i64, rate: u32) -> i64 {
    let f = i128::from(ticks) * i128::from(rate) / i128::from(TICKS_PER_SEC);
    f.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

/// `ms` milliseconds in frames at `rate`.
pub fn frames_in_ms(ms: u64, rate: u32) -> u64 {
    ms * u64::from(rate) / 1000
}

/// Stereo from one rate to another, piece by piece: what comes out of many
/// pieces is what one piece would give (the position is kept as an exact
/// fraction, the last frame for the next piece's first interpolation).
#[derive(Debug, Clone)]
pub struct Resampler {
    from: u32,
    to: u32,
    /// Where the next output frame is, in input frames × `to`, counted from
    /// `last` (0) — the first frame of the next piece is at `to`.
    pos: u64,
    last: [f32; 2],
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        Resampler {
            from: from.max(1),
            to: to.max(1),
            pos: u64::from(to.max(1)),
            last: [0.0; 2],
        }
    }

    pub fn is_identity(&self) -> bool {
        self.from == self.to
    }

    /// One piece of stereo at `from` → stereo at `to`.
    pub fn process(&mut self, input: &[f32]) -> Vec<f32> {
        if self.is_identity() {
            return input.to_vec();
        }
        let n = input.len() / CHANNELS;
        if n == 0 {
            return Vec::new();
        }
        let (from, to) = (u64::from(self.from), u64::from(self.to));
        // v[0] is `last`, v[k] is input frame k − 1.
        let at = |k: usize, c: usize| if k == 0 { self.last[c] } else { input[(k - 1) * CHANNELS + c] };
        let end = n as u64 * to;
        let mut out = Vec::with_capacity((n as u64 * to / from + 2) as usize * CHANNELS);
        while self.pos < end {
            let i = (self.pos / to) as usize;
            let frac = (self.pos % to) as f32 / to as f32;
            for c in 0..CHANNELS {
                let a = at(i, c);
                let b = at(i + 1, c);
                out.push(a + (b - a) * frac);
            }
            self.pos += from;
        }
        self.pos -= end;
        self.last = [input[(n - 1) * CHANNELS], input[(n - 1) * CHANNELS + 1]];
        out
    }
}

/// One source of the mix: what it brought and has not been mixed yet.
#[derive(Debug, Clone, Default)]
struct Source {
    /// The frame `buf` starts at.
    start: u64,
    /// Stereo frames from `start` on.
    buf: VecDeque<f32>,
    /// It has sent something (its next packet may follow on).
    heard: bool,
}

impl Source {
    fn end(&self) -> u64 {
        self.start + (self.buf.len() / CHANNELS) as u64
    }
}

/// The sources (the PC's sound, the microphone) placed on the recording's
/// clock and mixed into one track. Frame numbers count from the recording's
/// start at the track's rate.
#[derive(Debug, Clone)]
pub struct Mixer {
    rate: u32,
    /// Frames already handed out: nothing before this changes any more.
    written: u64,
    sources: Vec<Source>,
}

impl Mixer {
    pub fn new(rate: u32, sources: usize) -> Self {
        Mixer {
            rate: rate.max(1),
            written: 0,
            sources: vec![Source::default(); sources],
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Frames handed out so far (the track's length).
    pub fn written(&self) -> u64 {
        self.written
    }

    /// A packet of `source`: stereo frames whose first was captured at frame
    /// `at` (which may be before the start), the time being `now`. A packet
    /// stamped later than now is taken as now.
    pub fn push(&mut self, source: usize, at: i64, now: u64, stereo: &[f32]) {
        let jitter = frames_in_ms(JITTER_MS, self.rate) as i64;
        let written = self.written as i64;
        let Some(s) = self.sources.get_mut(source) else { return };
        let frames = (stereo.len() / CHANNELS) as i64;
        if frames == 0 {
            return;
        }
        let at = at.min(now.min(i64::MAX as u64) as i64);
        let end = s.end() as i64;
        // Follows on from the last packet: end to end, whatever the stamp's wobble.
        let mut pos = if s.heard && (at - end).abs() <= jitter { end } else { at };
        s.heard = true;
        // What falls before what is already written, or over what this
        // source already brought, is dropped.
        let floor = written.max(if s.buf.is_empty() { written } else { end });
        let mut skip = 0i64;
        if pos < floor {
            skip = floor - pos;
            pos = floor;
        }
        if skip >= frames {
            return;
        }
        if s.buf.is_empty() {
            s.start = pos as u64;
        } else if pos > end {
            // A hole: silence until this packet.
            let gap = (pos - end) as usize * CHANNELS;
            s.buf.extend(std::iter::repeat_n(0.0, gap));
        }
        s.buf
            .extend(stereo[skip as usize * CHANNELS..frames as usize * CHANNELS].iter().copied());
    }

    /// How far the mix can go at `now`: as far as every source has brought
    /// sound, but never more than [`HOLD_MS`] behind `now` (a source silent
    /// that long is silent there).
    pub fn ready(&self, now: u64) -> u64 {
        let floor = now.saturating_sub(frames_in_ms(HOLD_MS, self.rate));
        let upto = self.sources.iter().map(|s| s.end().max(floor)).min().unwrap_or(floor);
        upto.max(self.written)
    }

    /// The mix from what was written up to frame `upto`: each source where it
    /// brought something, silence where it did not, summed and softly limited.
    pub fn take(&mut self, upto: u64) -> Vec<f32> {
        let from = self.written;
        if upto <= from {
            return Vec::new();
        }
        let len = (upto - from) as usize * CHANNELS;
        let mut out = vec![0.0f32; len];
        for s in &mut self.sources {
            // A buffer that starts later than `from` leaves silence before it.
            let begin = s.start.max(from);
            let stop = s.end().min(upto);
            if stop > begin {
                let skip = (begin - s.start) as usize * CHANNELS;
                let at = (begin - from) as usize * CHANNELS;
                let n = (stop - begin) as usize * CHANNELS;
                for (o, v) in out[at..at + n].iter_mut().zip(s.buf.range(skip..skip + n)) {
                    *o += *v;
                }
            }
            // What is mixed (and anything before it) leaves the buffer.
            let used = upto.saturating_sub(s.start).min((s.buf.len() / CHANNELS) as u64);
            s.buf.drain(..used as usize * CHANNELS);
            s.start += used;
            if s.buf.is_empty() {
                s.start = s.start.max(upto);
            }
        }
        for v in &mut out {
            *v = soft_clip(*v);
        }
        self.written = upto;
        out
    }

    /// The end: everything up to `now` (silence where nothing came), and
    /// nothing after it.
    pub fn finish(&mut self, now: u64) -> Vec<f32> {
        let out = self.take(now.max(self.written));
        for s in &mut self.sources {
            s.buf.clear();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn tone(frames: usize, v: f32) -> Vec<f32> {
        vec![v; frames * CHANNELS]
    }

    #[test]
    fn any_layout_becomes_stereo() {
        assert_eq!(stereo_from_f32(&[0.5], 1), vec![0.5, 0.5]);
        assert_eq!(stereo_from_f32(&[0.1, 0.2, 0.3, 0.4, 0.5, 0.6], 6), vec![0.1, 0.2]);
        assert_eq!(stereo_from_f32(&[f32::NAN, f32::INFINITY], 2), vec![0.0, 0.0]);
        assert!(stereo_from_f32(&[1.0], 0).is_empty());
        assert_eq!(stereo_from_i16(&[16384, -32768], 2), vec![0.5, -1.0]);
        assert_eq!(stereo_from_i16(&[16384], 1), vec![0.5, 0.5]);
        assert_eq!(to_i16(&[0.0, 1.0, -1.0, 2.0, 0.5]), vec![0, 32767, -32767, 32767, 16384]);
    }

    #[test]
    fn loud_sums_bend_instead_of_clipping() {
        assert_eq!(soft_clip(0.5), 0.5);
        assert_eq!(soft_clip(-0.8), -0.8);
        let a = soft_clip(1.2);
        let b = soft_clip(2.0);
        assert!(a > 0.8 && a < 1.0, "{a}");
        assert!(b > a && b < 1.0, "{b}");
        assert_eq!(soft_clip(-2.0), -b);
        assert_eq!(soft_clip(f32::NAN), 0.0);
    }

    #[test]
    fn the_resampler_keeps_time_over_any_pieces() {
        // 44.1 kHz → 48 kHz: one second in, one second out, however it is cut.
        let input: Vec<f32> = (0..44_100).flat_map(|i| [i as f32 / 44_100.0, 0.25]).collect();
        let mut whole = Resampler::new(44_100, RATE);
        let one = whole.process(&input);
        let mut pieces = Resampler::new(44_100, RATE);
        let mut many = Vec::new();
        for chunk in input.chunks(441 * 2 + 6) {
            many.extend(pieces.process(chunk));
        }
        assert_eq!(one.len(), many.len());
        assert!(
            (one.len() / 2) as i64 - 48_000 <= 1 && 48_000 - (one.len() / 2) as i64 <= 1,
            "{}",
            one.len()
        );
        for (a, b) in one.iter().zip(&many) {
            assert!((a - b).abs() < 1e-6);
        }
        // A constant stays constant; a ramp stays a ramp.
        assert!(one.chunks(2).skip(1).all(|f| (f[1] - 0.25).abs() < 1e-6));
        let ramp: Vec<f32> = one.chunks(2).map(|f| f[0]).collect();
        assert!(ramp.windows(2).skip(1).all(|w| w[1] >= w[0]));
        // 48 kHz → 16 kHz: a third. Same rate: untouched.
        let mut down = Resampler::new(RATE, 16_000);
        assert_eq!(down.process(&tone(4_800, 0.1)).len(), 1_600 * 2);
        let mut same = Resampler::new(RATE, RATE);
        assert!(same.is_identity());
        assert_eq!(same.process(&[0.1, 0.2]), vec![0.1, 0.2]);
        assert!(down.process(&[]).is_empty());
    }

    #[test]
    fn two_sources_are_summed_frame_by_frame() {
        let mut m = Mixer::new(RATE, 2);
        m.push(0, 0, 480, &tone(480, 0.25));
        m.push(1, 0, 480, &tone(480, 0.5));
        assert_eq!(m.ready(480), 480);
        let out = m.take(m.ready(480));
        assert_eq!(out.len(), 480 * 2);
        assert!(out.iter().all(|v| (*v - 0.75).abs() < 1e-6));
        assert_eq!(m.written(), 480);
    }

    #[test]
    fn a_source_is_placed_by_its_time_stamp() {
        // The microphone starts 10 ms (480 frames) after the PC's sound.
        let mut m = Mixer::new(RATE, 2);
        m.push(0, 0, 960, &tone(960, 0.25));
        m.push(1, 480, 960, &tone(480, 0.5));
        let out = m.take(960);
        assert!((out[0] - 0.25).abs() < 1e-6);
        assert!((out[479 * 2] - 0.25).abs() < 1e-6);
        assert!((out[480 * 2] - 0.75).abs() < 1e-6);
    }

    #[test]
    fn stamps_that_wobble_do_not_cut_or_gap_the_sound() {
        let mut m = Mixer::new(RATE, 1);
        // 10 ms packets, each stamped up to 2 ms off where the last ended.
        let mut at = 0i64;
        for (i, wobble) in [0i64, 96, -80, 40, -96, 0].iter().enumerate() {
            m.push(0, at + wobble, 480 * (i as u64 + 1), &tone(480, 0.5));
            at += 480;
        }
        let out = m.take(480 * 6);
        assert!(out.iter().all(|v| (*v - 0.5).abs() < 1e-6), "no hole, nothing lost");
    }

    #[test]
    fn a_silent_source_does_not_hold_the_mix_back_and_holes_are_silence() {
        let hold = frames_in_ms(HOLD_MS, RATE);
        let mut m = Mixer::new(RATE, 2);
        // The microphone keeps sending; the loopback sends nothing (nothing plays).
        for i in 0..100u64 {
            m.push(1, (i * 480) as i64, (i + 1) * 480, &tone(480, 0.5));
        }
        let now = 100 * 480;
        // It waits a little for the loopback, then goes on without it.
        assert_eq!(m.ready(now), now - hold);
        let first = m.take(m.ready(now));
        assert!(first.iter().all(|v| (*v - 0.5).abs() < 1e-6));
        // Sound plays again 2 s in: the loopback's packet lands at its time,
        // silence before it in its own part of the mix.
        let later = 2 * RATE as u64;
        for i in 100..(later / 480 + 10) {
            m.push(1, (i * 480) as i64, (i + 1) * 480, &tone(480, 0.5));
        }
        m.push(0, later as i64, later + 480, &tone(480, 0.25));
        let out = m.take(later + 480);
        let at = (later - (now - hold)) as usize * 2;
        assert!((out[at - 2] - 0.5).abs() < 1e-6, "before: the microphone alone");
        assert!((out[at] - 0.75).abs() < 1e-6, "from its stamp: both");
        // Nothing at all from anyone: silence keeps the track going with the clock.
        let mut quiet = Mixer::new(RATE, 2);
        let now = 10 * RATE as u64;
        let out = quiet.take(quiet.ready(now));
        assert_eq!(out.len() as u64, (now - hold) * 2);
        assert!(out.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn late_or_overlapping_sound_is_dropped_never_written_twice() {
        let mut m = Mixer::new(RATE, 1);
        m.push(0, 0, 960, &tone(960, 0.5));
        let _ = m.take(960);
        // Arrives for frames already written: only its new part is kept.
        m.push(0, 480, 1_440, &tone(960, 0.25));
        let out = m.take(1_440);
        assert_eq!(out.len(), 480 * 2);
        assert!(out.iter().all(|v| (*v - 0.25).abs() < 1e-6));
        // Stamped before the start: cut to the start.
        let mut m = Mixer::new(RATE, 1);
        m.push(0, -480, 480, &tone(960, 0.5));
        assert_eq!(m.take(480).len(), 480 * 2);
        // Stamped far in the future: taken as now.
        let mut m = Mixer::new(RATE, 1);
        m.push(0, 1 << 40, 480, &tone(480, 0.5));
        assert_eq!(m.ready(480), 960);
        // A source that is not there: ignored.
        m.push(7, 0, 480, &tone(480, 0.5));
    }

    #[test]
    fn the_end_fills_up_to_now_and_no_further() {
        let mut m = Mixer::new(RATE, 2);
        m.push(0, 0, 4_800, &tone(4_800, 0.5));
        m.push(1, 0, 4_800, &tone(9_600, 0.5));
        let out = m.finish(4_800);
        assert_eq!(out.len(), 4_800 * 2);
        assert_eq!(m.written(), 4_800);
        assert_eq!(m.ready(4_800), 4_800);
        // A source that lost its device mid-way: silence for it from then on.
        let mut m = Mixer::new(RATE, 2);
        m.push(0, 0, 480, &tone(480, 0.25));
        m.push(1, 0, 480, &tone(480, 0.5));
        let _ = m.take(480);
        m.push(0, 480, 960, &tone(480, 0.25));
        let out = m.finish(960);
        assert!(out.iter().all(|v| (*v - 0.25).abs() < 1e-6));
    }

    #[test]
    fn time_stamps_become_frames() {
        assert_eq!(frame_of(TICKS_PER_SEC as i64, RATE), 48_000);
        assert_eq!(frame_of(-(TICKS_PER_SEC as i64) / 2, 44_100), -22_050);
        assert_eq!(frames_in_ms(JITTER_MS, RATE), 1_440);
    }
}
