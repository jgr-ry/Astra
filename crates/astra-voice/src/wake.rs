//! «Oye ASTRA»: waiting for the wake phrase on a microphone that stays open,
//! at a cost the PC does not notice.
//!
//! **Why this way.** A dedicated keyword spotter (Porcupine, openWakeWord,
//! Snowboy) would mean a new native dependency, a model per phrase and
//! language, and for some of them a licence key — and none speaks "Oye
//! ASTRA" in Spanish, English and Catalan out of the box. ASTRA already has
//! a speech model on the PC (Whisper, for dictation), which understands the
//! phrase in all three and in every accent it was trained on. Run on
//! everything the microphone hears it would cost a CPU core; run only on
//! the few short moments that may be the phrase it costs a fraction of a
//! second now and then. So, in two stages:
//!
//! 1. [`WakeGate`] (here, every 20 ms, cheap arithmetic): the loudness of
//!    each frame against the room's own noise, as dictation's `Listener`
//!    does. Silence, noise, a click or a cough never go further. A stretch of
//!    voice becomes one *window* of at most [`WINDOW_MS`] (1.5 s, the phrase
//!    is about a second): as soon as it falls quiet, or once 1.5 s of it have
//!    been heard (the user said the command in the same breath, or someone
//!    is just talking); one window per stretch of voice, however long.
//! 2. The app asks Whisper how well that window fits the phrase
//!    ([`crate::Transcriber::wake_score`], about 0.2 s), loading the model for
//!    it and letting it go right after: at rest no model is in memory. What
//!    is said meanwhile is kept ([`Trails`]) for the command. [`Budget`] caps how many windows a minute go to the model
//!    (a meeting, a video with voices): past it, windows are dropped until
//!    the minute moves on.
//!
//! Nothing here keeps sound beyond the utterance being heard (at most
//! [`MAX_UTTERANCE_MS`]); nothing leaves the PC.

use std::collections::VecDeque;

use crate::SAMPLE_RATE;

const FRAME: usize = SAMPLE_RATE / 50;
/// The longest window handed to the model.
pub const WINDOW_MS: u32 = 1_500;
/// Sound kept from before the voice started (the first syllable's onset).
const PREROLL_MS: u32 = 200;
/// Quiet after voice for this long: the stretch is over. (Longer than the
/// breath some take in "Oye… ASTRA": cut there, neither half is the phrase.)
const END_QUIET_MS: u32 = 550;
/// Less voice than this is not the phrase ("oye astra" is ~0.6 s at the fastest).
const MIN_VOICE_MS: u32 = 300;
/// The most of one utterance kept (for a command said in the same breath).
pub const MAX_UTTERANCE_MS: u32 = 10_000;

/// What the gate sends on to the model.
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    /// 16 kHz mono, at most `WINDOW_MS` (plus the pre-roll).
    pub pcm: Vec<f32>,
    /// The voice went on past the window (cut at 1.5 s): what was said next
    /// is still being heard ([`WakeGate::utterance`]).
    pub cut: bool,
}

/// The first stage: voice against the room, cut into windows.
pub struct WakeGate {
    pending: Vec<f32>,
    noise: f32,
    /// The quietest a voice may be (the sensitivity moves it).
    min_rms: f32,
    preroll: VecDeque<f32>,
    /// The utterance being heard (pre-roll included), if any.
    utterance: Option<Utterance>,
}

struct Utterance {
    pcm: Vec<f32>,
    voice_ms: u32,
    quiet_ms: u32,
    /// Its window already went to the model.
    sent: bool,
}

impl WakeGate {
    /// `min_rms`: the quietest voice taken (0.012 is dictation's; higher
    /// needs a louder voice, for a low sensitivity).
    pub fn new(min_rms: f32) -> WakeGate {
        WakeGate {
            pending: Vec::with_capacity(FRAME),
            noise: f32::MAX,
            min_rms,
            preroll: VecDeque::with_capacity(SAMPLE_RATE / 5),
            utterance: None,
        }
    }

    /// Takes more of the microphone (16 kHz mono); a window when one is ready.
    pub fn feed(&mut self, samples: &[f32]) -> Option<Window> {
        let mut out = None;
        for s in samples {
            self.pending.push(*s);
            if self.pending.len() == FRAME {
                let frame = std::mem::take(&mut self.pending);
                if let Some(w) = self.frame(&frame) {
                    out = Some(w);
                }
                self.pending = frame;
                self.pending.clear();
            }
        }
        out
    }

    /// The utterance heard so far (pre-roll included), while one goes on.
    pub fn utterance(&self) -> &[f32] {
        self.utterance.as_ref().map_or(&[], |u| u.pcm.as_slice())
    }

    /// Forgets everything (after the phrase was found, or a pause).
    pub fn reset(&mut self) {
        self.pending.clear();
        self.preroll.clear();
        self.utterance = None;
    }

    fn frame(&mut self, frame: &[f32]) -> Option<Window> {
        let rms = (frame.iter().map(|s| s * s).sum::<f32>() / FRAME as f32).sqrt();
        self.noise = if rms < self.noise {
            rms
        } else {
            self.noise + (rms - self.noise) * 0.002
        };
        let loud = rms > (self.noise * 3.0).max(self.min_rms);
        let max = (MAX_UTTERANCE_MS as usize) * SAMPLE_RATE / 1000;
        match self.utterance.as_mut() {
            None if loud => {
                let mut pcm: Vec<f32> = self.preroll.drain(..).collect();
                pcm.extend_from_slice(frame);
                self.utterance = Some(Utterance {
                    pcm,
                    voice_ms: 20,
                    quiet_ms: 0,
                    sent: false,
                });
                None
            }
            None => {
                self.preroll.extend(frame);
                let keep = PREROLL_MS as usize * SAMPLE_RATE / 1000;
                while self.preroll.len() > keep {
                    self.preroll.pop_front();
                }
                None
            }
            Some(u) => {
                if u.pcm.len() < max {
                    u.pcm.extend_from_slice(frame);
                }
                if loud {
                    u.voice_ms += 20;
                    u.quiet_ms = 0;
                } else {
                    u.quiet_ms += 20;
                }
                let window = |u: &Utterance| {
                    let n = ((PREROLL_MS + WINDOW_MS) as usize * SAMPLE_RATE / 1000).min(u.pcm.len());
                    u.pcm[..n].to_vec()
                };
                if u.quiet_ms >= END_QUIET_MS {
                    // Over: a window if it was voice enough and none went yet.
                    let pcm = (!u.sent && u.voice_ms >= MIN_VOICE_MS).then(|| window(u));
                    self.utterance = None;
                    return pcm.map(|pcm| Window { pcm, cut: false });
                }
                let heard_ms = (u.pcm.len() * 1000 / SAMPLE_RATE) as u32;
                if !u.sent && heard_ms >= PREROLL_MS + WINDOW_MS && u.voice_ms >= MIN_VOICE_MS {
                    u.sent = true;
                    return Some(Window {
                        pcm: window(u),
                        cut: true,
                    });
                }
                None
            }
        }
    }
}

/// The second stage's limit: at most `per_minute` windows in any 60 s.
#[derive(Debug, Clone)]
pub struct Budget {
    per_minute: u32,
    /// When each recent window went (ms on the caller's clock).
    spent: VecDeque<u64>,
}

impl Budget {
    pub fn new(per_minute: u32) -> Budget {
        Budget {
            per_minute,
            spent: VecDeque::new(),
        }
    }

    /// Whether one more may go at `now_ms`; counted when it may.
    pub fn take(&mut self, now_ms: u64) -> bool {
        while self.spent.front().is_some_and(|t| now_ms.saturating_sub(*t) >= 60_000) {
            self.spent.pop_front();
        }
        if self.spent.len() as u32 >= self.per_minute {
            return false;
        }
        self.spent.push_back(now_ms);
        true
    }

    /// The last one taken did not go after all.
    pub fn give_back(&mut self) {
        self.spent.pop_back();
    }
}

/// A window the model is reading, and what has been heard since.
struct Trail {
    id: u64,
    cut: bool,
    heard: Vec<f32>,
}

/// What is said while the model reads a window: the command, should that
/// window be the phrase ("Oye ASTRA" … "pon música" may be two stretches of
/// voice, the second one over before the first has been read).
#[derive(Default)]
pub struct Trails {
    next: u64,
    list: Vec<Trail>,
}

impl Trails {
    /// A window went to the model; `so_far`: what of the command is already
    /// known (a cut window's whole utterance). Returns the window's id.
    pub fn start(&mut self, cut: bool, so_far: &[f32]) -> u64 {
        self.next += 1;
        self.list.push(Trail {
            id: self.next,
            cut,
            heard: so_far.to_vec(),
        });
        self.next
    }

    /// More of the microphone, for every window still being read.
    pub fn feed(&mut self, samples: &[f32]) {
        let max = MAX_UTTERANCE_MS as usize * SAMPLE_RATE / 1000;
        for t in self.list.iter_mut().filter(|t| t.heard.len() < max) {
            t.heard.extend_from_slice(samples);
        }
    }

    /// The window `id` was read. When it was the phrase: whether it was cut
    /// and what was heard since; the others are forgotten.
    pub fn read(&mut self, id: u64, phrase: bool) -> Option<(bool, Vec<f32>)> {
        let at = self.list.iter().position(|t| t.id == id)?;
        let t = self.list.remove(at);
        phrase.then(|| {
            self.list.clear();
            (t.cut, t.heard)
        })
    }

    /// Forgets them all: an answer about one of them says nothing any more.
    pub fn clear(&mut self) {
        self.list.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hiss(ms: usize, amp: f32) -> Vec<f32> {
        let mut x: u32 = 777;
        (0..ms * SAMPLE_RATE / 1000)
            .map(|_| {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
                ((x >> 16) as f32 / 32768.0 - 1.0) * amp
            })
            .collect()
    }
    fn voice(ms: usize) -> Vec<f32> {
        (0..ms * SAMPLE_RATE / 1000)
            .map(|i| (i as f32 * 2.0 * std::f32::consts::PI * 180.0 / SAMPLE_RATE as f32).sin() * 0.2)
            .collect()
    }
    /// Feeds in 10 ms pieces, as a microphone does; every window that came.
    fn run(g: &mut WakeGate, pcm: &[f32]) -> Vec<Window> {
        pcm.chunks(160).filter_map(|c| g.feed(c)).collect()
    }

    #[test]
    fn a_short_phrase_then_quiet_is_one_window() {
        let mut g = WakeGate::new(0.012);
        assert!(run(&mut g, &hiss(1_000, 0.002)).is_empty(), "the room alone");
        let mut got = run(&mut g, &voice(900));
        got.extend(run(&mut g, &hiss(700, 0.002)));
        assert_eq!(got.len(), 1);
        assert!(!got[0].cut);
        // The voice, the pre-roll before it and the quiet that ended it.
        let ms = got[0].pcm.len() * 1000 / SAMPLE_RATE;
        assert!((900..=1_700).contains(&ms), "{ms} ms");
        assert!(g.utterance().is_empty());
    }

    #[test]
    fn a_breath_inside_the_phrase_does_not_split_it() {
        let mut g = WakeGate::new(0.012);
        run(&mut g, &hiss(500, 0.002));
        let mut got = run(&mut g, &voice(260));
        got.extend(run(&mut g, &hiss(450, 0.002)));
        got.extend(run(&mut g, &voice(400)));
        got.extend(run(&mut g, &hiss(700, 0.002)));
        assert_eq!(got.len(), 1, "«Oye… ASTRA» is one window");
    }

    #[test]
    fn a_click_or_noise_never_reaches_the_model() {
        let mut g = WakeGate::new(0.012);
        run(&mut g, &hiss(500, 0.002));
        let mut got = run(&mut g, &voice(120));
        got.extend(run(&mut g, &hiss(3_000, 0.002)));
        assert!(got.is_empty());
        // A noise that starts (a fan) costs one window at most, then is the room.
        assert!(run(&mut g, &hiss(10_000, 0.05)).len() <= 1);
        assert!(run(&mut g, &hiss(10_000, 0.05)).is_empty());
    }

    #[test]
    fn long_speech_gives_one_cut_window_and_keeps_the_rest() {
        let mut g = WakeGate::new(0.012);
        run(&mut g, &hiss(500, 0.002));
        let got = run(&mut g, &voice(4_000));
        assert_eq!(got.len(), 1, "one window per stretch of voice");
        assert!(got[0].cut);
        let ms = got[0].pcm.len() * 1000 / SAMPLE_RATE;
        assert!(ms <= (PREROLL_MS + WINDOW_MS) as usize);
        // What came after the window is still there, for a command.
        assert!(g.utterance().len() * 1000 / SAMPLE_RATE >= 4_000);
        assert!(
            run(&mut g, &hiss(600, 0.002)).is_empty(),
            "no second window for the same stretch"
        );
        assert!(g.utterance().is_empty());
    }

    #[test]
    fn a_low_sensitivity_wants_a_louder_voice() {
        let mut g = WakeGate::new(0.3);
        run(&mut g, &hiss(500, 0.002));
        let mut got = run(&mut g, &voice(900));
        got.extend(run(&mut g, &hiss(700, 0.002)));
        assert!(got.is_empty());
    }

    #[test]
    fn the_budget_caps_windows_per_minute() {
        let mut b = Budget::new(3);
        assert!(b.take(0) && b.take(1_000) && b.take(2_000));
        assert!(!b.take(30_000), "a fourth within the minute");
        assert!(b.take(60_000), "the first one has left the minute");
        assert!(!b.take(60_500));
        b.give_back();
        assert!(b.take(60_600), "one that did not go is not counted");
    }

    #[test]
    fn a_command_said_while_the_phrase_is_read_is_not_lost() {
        let mut t = Trails::default();
        // "Oye ASTRA" goes to the model; "pon música" is over before it answers.
        let phrase = t.start(false, &[]);
        t.feed(&[0.1; 100]);
        let command = t.start(false, &[]);
        t.feed(&[0.2; 50]);
        let (cut, heard) = t.read(phrase, true).expect("the phrase");
        assert!(!cut);
        assert_eq!(heard.len(), 150, "all that was said since");
        // The command's own window says nothing any more.
        assert!(t.is_empty());
        assert_eq!(t.read(command, true), None);
    }

    #[test]
    fn a_window_that_is_not_the_phrase_leaves_the_others() {
        let mut t = Trails::default();
        let a = t.start(true, &[0.5; 10]);
        let b = t.start(true, &[0.5; 20]);
        assert_eq!(t.read(a, false), None);
        assert_eq!(t.read(b, true).map(|(cut, h)| (cut, h.len())), Some((true, 20)));
        t.start(false, &[]);
        t.clear();
        assert!(t.is_empty());
    }
}
