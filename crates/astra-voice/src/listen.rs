//! When the user has finished speaking: the loudness of each 20 ms of the
//! recording against the room's own noise. Speech that then stops for a
//! while ends the recording; a recording where nothing is said ends too.

use crate::SAMPLE_RATE;

const FRAME: usize = SAMPLE_RATE / 50;
/// Enough speech to be words, not a click or a cough.
const SPEECH_MS: u32 = 250;
/// Quiet after speech for this long: done.
const END_QUIET_MS: u32 = 1_200;
/// Nothing said for this long from the start: done, nothing heard.
const NOTHING_MS: u32 = 8_000;
/// The quietest a voice is taken to be, whatever the room.
const MIN_SPEECH_RMS: f32 = 0.012;

/// What the recording sounds like so far.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    /// The loudness of the latest frame, 0–1 (for the meter).
    pub level: f32,
    /// Words have been heard.
    pub speech: bool,
    /// Finished: speech then quiet, or nothing at all for a while.
    pub done: bool,
}

pub struct Listener {
    pending: Vec<f32>,
    /// The room's noise, as the quietest frames say (rises slowly).
    noise: f32,
    speech_ms: u32,
    quiet_ms: u32,
    total_ms: u32,
    last: Heard,
}

impl Default for Listener {
    fn default() -> Self {
        Listener::new()
    }
}

impl Listener {
    pub fn new() -> Listener {
        Listener {
            pending: Vec::with_capacity(FRAME),
            noise: f32::MAX,
            speech_ms: 0,
            quiet_ms: 0,
            total_ms: 0,
            last: Heard {
                level: 0.0,
                speech: false,
                done: false,
            },
        }
    }

    /// Takes more of the recording (16 kHz mono).
    pub fn feed(&mut self, samples: &[f32]) -> Heard {
        for s in samples {
            self.pending.push(*s);
            if self.pending.len() == FRAME {
                self.frame();
                self.pending.clear();
            }
        }
        self.last
    }

    fn frame(&mut self) {
        let rms = (self.pending.iter().map(|s| s * s).sum::<f32>() / FRAME as f32).sqrt();
        self.total_ms += 20;
        self.noise = if rms < self.noise {
            rms
        } else {
            self.noise + (rms - self.noise) * 0.002
        };
        let loud = rms > (self.noise * 3.0).max(MIN_SPEECH_RMS);
        if loud {
            self.speech_ms += 20;
            self.quiet_ms = 0;
        } else {
            self.quiet_ms += 20;
        }
        let speech = self.speech_ms >= SPEECH_MS;
        let done = (speech && self.quiet_ms >= END_QUIET_MS) || (!speech && self.total_ms >= NOTHING_MS);
        // A meter from −60 dB (silence) to 0: a voice reads in its upper half.
        let level = ((20.0 * rms.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0);
        self.last = Heard { level, speech, done };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(ms: usize, amp: f32) -> Vec<f32> {
        // A deterministic hiss.
        let mut x: u32 = 12345;
        (0..ms * SAMPLE_RATE / 1000)
            .map(|_| {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
                ((x >> 16) as f32 / 32768.0 - 1.0) * amp
            })
            .collect()
    }
    fn voice(ms: usize) -> Vec<f32> {
        (0..ms * SAMPLE_RATE / 1000)
            .map(|i| (i as f32 * 2.0 * std::f32::consts::PI * 220.0 / SAMPLE_RATE as f32).sin() * 0.2)
            .collect()
    }

    #[test]
    fn speech_then_quiet_ends_the_recording() {
        let mut l = Listener::new();
        assert!(!l.feed(&noise(500, 0.002)).speech);
        let h = l.feed(&voice(1_000));
        assert!(h.speech && !h.done && h.level > 0.6, "{h:?}");
        assert!(!l.feed(&noise(1_000, 0.002)).done, "a pause between words");
        assert!(l.feed(&noise(400, 0.002)).done);
    }

    #[test]
    fn nothing_said_ends_it_too_and_a_click_is_not_speech() {
        let mut l = Listener::new();
        assert!(!l.feed(&noise(3_000, 0.002)).done);
        assert!(!l.feed(&voice(100)).speech, "100 ms is a click");
        let h = l.feed(&noise(5_000, 0.002));
        assert!(h.done && !h.speech, "{h:?}");
    }

    #[test]
    fn a_noisy_room_needs_a_louder_voice() {
        let mut l = Listener::new();
        l.feed(&noise(1_000, 0.05));
        // Speech barely above the room is not taken for words…
        let soft: Vec<f32> = voice(600).iter().map(|s| s * 0.25).collect();
        assert!(!l.feed(&soft).speech);
        // …a clear voice is.
        assert!(l.feed(&voice(600)).speech);
    }
}
