//! Whisper on the CPU (candle): the spectrogram, the encoder once, then the
//! decoder token by token (greedy), in the user's language, without
//! timestamps. Silence is told apart (the model's own "no speech" guess)
//! rather than written down as one of the phrases Whisper invents for it.

use std::path::Path;

use candle_core::{Device, IndexOp, Tensor, D};
use candle_nn::VarBuilder;
use candle_transformers::models::whisper::{self as m, audio, model::Whisper, Config};

use crate::{frames_for, mel_filters, Tokens, SAMPLE_RATE};

/// At most this many tokens for one recording (30 s of speech is well under).
const MAX_TOKENS: usize = 200;
/// Tokens allowed for a recording of no length, and for each second of it
/// (fast speech is about six): a model gone astray stops soon.
const TOKENS_BASE: usize = 24;
const TOKENS_PER_SECOND: usize = 8;
/// The wake phrase as Whisper's tokens (both models share the tokenizer, whose
/// SHA-256 is pinned; `load` checks what they spell).
const WAKE_PHRASES: &[(&str, &[u32])] = &[
    ("Oye Astra", &[422, 1200, 45242]),
    ("Oye, Astra", &[422, 1200, 11, 45242]),
    ("Hey Astra", &[1911, 45242]),
    ("Hey, Astra", &[1911, 11, 45242]),
    ("Ei Astra", &[29786, 45242]),
];
/// What was said just before, for the model: it then writes "Oye Astra", not
/// "o ya extra", in a command said in the same breath.
const WAKE_HINT: (&str, &[u32]) = (
    "Oye Astra, pon música. Oye Astra.",
    &[422, 1200, 45242, 11, 9224, 20091, 13, 422, 1200, 45242, 13],
);
/// The wake phrase's window is read in 10 s of spectrogram: enough for its
/// 1.7 s, and the quickest that recognises it.
const WAKE_FRAMES: usize = 1_000;
/// The model's "no speech" probability above which nothing was said.
const NO_SPEECH: f64 = 0.6;
/// What Whisper writes for silence and noise, learnt from subtitled video:
/// never a dictation.
const INVENTED: &[&str] = &[
    "amara.org",
    "subtítulos realizados por",
    "subtitulado por",
    "¡suscríbete",
    "thanks for watching",
];

pub struct Transcriber {
    model: Whisper,
    config: Config,
    filters: Vec<f32>,
    tokens: Tokens,
    sot: u32,
    transcribe: u32,
    no_timestamps: u32,
    eot: u32,
    no_speech: Option<u32>,
    /// "What was said before" starts here (the hint).
    prev: Option<u32>,
    /// Added to the logits at every step: the tokens never written
    /// (timestamps, special tokens, the model's own list).
    suppress: Tensor,
}

impl Transcriber {
    /// Loads a model folder (`config.json`, `tokenizer.json`,
    /// `model.safetensors`, already checked by the app). The weights are
    /// mapped from the file, not copied.
    pub fn load(dir: &Path) -> Result<Transcriber, String> {
        let read = |name: &str| std::fs::read(dir.join(name)).map_err(|e| format!("{name}: {e}"));
        let config: Config = serde_json::from_slice(&read("config.json")?).map_err(|e| format!("config: {e}"))?;
        let tokens = Tokens::from_json(&read("tokenizer.json")?)?;
        let device = Device::Cpu;
        // SAFETY: the file is ASTRA's own copy, checked against its SHA-256
        // when it was downloaded, and nothing writes to it while it is mapped.
        let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[dir.join("model.safetensors")], m::DTYPE, &device) }
            .map_err(|e| format!("weights: {e}"))?;
        let model = Whisper::load(&vb, config.clone()).map_err(|e| format!("model: {e}"))?;
        let id = |name: &str| tokens.special(name).ok_or_else(|| format!("tokenizer: no {name}"));
        let (sot, transcribe, no_timestamps, eot) = (
            id(m::SOT_TOKEN)?,
            id(m::TRANSCRIBE_TOKEN)?,
            id(m::NO_TIMESTAMPS_TOKEN)?,
            id(m::EOT_TOKEN)?,
        );
        let no_speech = m::NO_SPEECH_TOKENS.iter().find_map(|t| tokens.special(t));
        let prev = tokens.special("<|startofprev|>");
        if let Some((text, _)) = WAKE_PHRASES
            .iter()
            .chain(std::iter::once(&WAKE_HINT))
            .find(|(text, ids)| tokens.decode(ids) != *text)
        {
            return Err(format!("tokenizer: not the one expected ({text})"));
        }
        let mut suppress = vec![0f32; config.vocab_size];
        for (i, s) in suppress.iter_mut().enumerate() {
            let i = u32::try_from(i).unwrap_or(u32::MAX);
            if i > eot || config.suppress_tokens.contains(&i) {
                *s = f32::NEG_INFINITY;
            }
        }
        let suppress = Tensor::new(suppress.as_slice(), &device).map_err(|e| e.to_string())?;
        let filters = mel_filters(config.num_mel_bins);
        Ok(Transcriber {
            model,
            config,
            filters,
            tokens,
            sot,
            transcribe,
            no_timestamps,
            eot,
            no_speech,
            prev,
            suppress,
        })
    }

    /// The words in `pcm` (16 kHz mono, up to 30 s), in `language` ("es",
    /// "en", "ca"…; another one the model does not know falls back to
    /// English). Empty when nothing was said.
    pub fn transcribe(&mut self, pcm: &[f32], language: &str) -> Result<String, String> {
        self.run(pcm, language, false).map_err(|e| e.to_string())
    }

    /// The same for a recording that starts with the wake phrase (a command
    /// said in the same breath): the model is told to expect it.
    pub fn transcribe_after_wake(&mut self, pcm: &[f32], language: &str) -> Result<String, String> {
        self.run(pcm, language, true).map_err(|e| e.to_string())
    }

    /// How well the start of `pcm` (a [`crate::Window`]) fits the wake phrase:
    /// the log-probability the model gives to its best-fitting form (0 would
    /// be certainty; the phrase scores about −3 to −9, other speech below −10).
    ///
    /// Asking the model this, rather than reading what it writes, finds the
    /// phrase twice as often: "Astra" is a rare word, and written freely it
    /// comes out as "extra", "a estra", "hasta"… It is quicker too, and cannot
    /// run on (docs/dev/performance.md).
    pub fn wake_score(&mut self, pcm: &[f32], language: &str) -> Result<f32, String> {
        self.score(pcm, language).map_err(|e| e.to_string())
    }

    fn score(&mut self, pcm: &[f32], language: &str) -> candle_core::Result<f32> {
        let features = self.hear(pcm, WAKE_FRAMES)?;
        let start = self.start_tokens(language);
        let mut best = f32::NEG_INFINITY;
        for (i, (_, phrase)) in WAKE_PHRASES.iter().enumerate() {
            let input: Vec<u32> = start.iter().chain(phrase.iter()).copied().collect();
            let input = Tensor::new(input.as_slice(), &Device::Cpu)?.unsqueeze(0)?;
            let hidden = self.model.decoder.forward(&input, &features, i == 0)?;
            // Each token of the phrase is guessed at the one before it.
            let hidden = hidden.narrow(1, start.len() - 1, phrase.len())?;
            let logits = self
                .model
                .decoder
                .final_linear(&hidden)?
                .i(0)?
                .broadcast_add(&self.suppress)?;
            let logp = candle_nn::ops::log_softmax(&logits, D::Minus1)?;
            let mut sum = 0f32;
            for (k, token) in phrase.iter().enumerate() {
                sum += logp.i((k, *token as usize))?.to_scalar::<f32>()?;
            }
            best = best.max(sum);
        }
        self.model.reset_kv_cache();
        Ok(best)
    }

    /// What the decoder starts from: transcribe, in `language`, no timestamps.
    fn start_tokens(&self, language: &str) -> Vec<u32> {
        let lang = self
            .tokens
            .special(&format!("<|{language}|>"))
            .or_else(|| self.tokens.special("<|en|>"));
        let mut tokens = vec![self.sot];
        tokens.extend(lang);
        tokens.extend([self.transcribe, self.no_timestamps]);
        tokens
    }

    /// The encoder's reading of `pcm`, over `frames` spectrogram frames.
    fn hear(&mut self, pcm: &[f32], frames: usize) -> candle_core::Result<Tensor> {
        let mel = audio::pcm_to_mel(&self.config, pcm, &self.filters);
        let bins = self.config.num_mel_bins;
        let total = mel.len() / bins;
        let mel = Tensor::from_vec(mel, (1, bins, total), &Device::Cpu)?;
        let mel = mel.narrow(2, 0, frames.min(total))?;
        self.model.encoder.forward(&mel, true)
    }

    fn run(&mut self, pcm: &[f32], language: &str, after_wake: bool) -> candle_core::Result<String> {
        let device = Device::Cpu;
        let pcm = &pcm[..pcm.len().min(m::N_SAMPLES)];
        let features = self.hear(pcm, frames_for(pcm.len()))?;

        let mut tokens = Vec::new();
        if let Some(prev) = self.prev.filter(|_| after_wake) {
            tokens.push(prev);
            tokens.extend_from_slice(WAKE_HINT.1);
        }
        let sot_at = tokens.len();
        tokens.extend(self.start_tokens(language));
        let prompt = tokens.len();
        let most = (TOKENS_BASE + TOKENS_PER_SECOND * pcm.len() / SAMPLE_RATE).min(MAX_TOKENS);
        for step in 0..most {
            let input = Tensor::new(tokens.as_slice(), &device)?.unsqueeze(0)?;
            let hidden = self.model.decoder.forward(&input, &features, step == 0)?;
            let (_, seq, _) = hidden.dims3()?;
            let logits = self.model.decoder.final_linear(&hidden.i((..1, seq - 1..))?)?.i(0)?.i(0)?;
            // The model's guess that nothing is said is read where Whisper
            // reads it: right after the start-of-transcript token.
            if step == 0 {
                if let Some(ns) = self.no_speech {
                    let at_sot = self
                        .model
                        .decoder
                        .final_linear(&hidden.i((..1, sot_at..=sot_at))?)?
                        .i(0)?
                        .i(0)?;
                    let p = candle_nn::ops::softmax(&at_sot, D::Minus1)?
                        .i(ns as usize)?
                        .to_scalar::<f32>()?;
                    if f64::from(p) > NO_SPEECH {
                        self.model.reset_kv_cache();
                        return Ok(String::new());
                    }
                }
            }
            let next = logits.broadcast_add(&self.suppress)?.argmax(D::Minus1)?.to_scalar::<u32>()?;
            if next == self.eot {
                break;
            }
            tokens.push(next);
            // The same words over and over are the model stuck, not speech.
            if let Some(keep) = looped(&tokens[prompt..]) {
                tokens.truncate(prompt + keep);
                break;
            }
        }
        self.model.reset_kv_cache();
        let text = self.tokens.decode(&tokens[prompt..]);
        let lower = text.to_lowercase();
        if INVENTED.iter().any(|p| lower.contains(p)) {
            return Ok(String::new());
        }
        Ok(text)
    }
}

/// Whether `written` ends in the same words said three times over (one or two
/// tokens: five times): how much of it to keep, the words said once.
fn looped(written: &[u32]) -> Option<usize> {
    let n = written.len();
    (1..=n / 3).find_map(|size| {
        let times = if size < 3 { 5 } else { 3 };
        let from = n.checked_sub(size * times)?;
        let tail = &written[from..];
        tail.iter().zip(&tail[size..]).all(|(a, b)| a == b).then_some(from + size)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_over_and_over_are_kept_once() {
        assert_eq!(looped(&[]), None);
        assert_eq!(looped(&[1, 2, 3, 4, 5, 6]), None);
        // A sentence said twice may be meant; three times is the model stuck.
        assert_eq!(looped(&[1, 2, 3, 1, 2, 3]), None);
        assert_eq!(looped(&[1, 2, 3, 1, 2, 3, 1, 2, 3]), Some(3));
        assert_eq!(looped(&[9, 8, 1, 2, 3, 4, 1, 2, 3, 4, 1, 2, 3, 4]), Some(6));
        // "No, no, no" is speech; five the same are not.
        assert_eq!(looped(&[7, 7, 7]), None);
        assert_eq!(looped(&[5, 7, 7, 7, 7, 7]), Some(2));
    }

    /// With a real model and recording: `ASTRA_WHISPER_DIR=<model folder>
    /// ASTRA_WHISPER_PCM=<16 kHz f32le file> cargo test -p astra-voice -- --ignored`.
    #[test]
    #[ignore]
    fn a_real_recording_becomes_text() {
        let (Ok(dir), Ok(pcm)) = (std::env::var("ASTRA_WHISPER_DIR"), std::env::var("ASTRA_WHISPER_PCM")) else {
            return;
        };
        let bytes = std::fs::read(pcm).unwrap();
        let pcm: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
        let mut t = Transcriber::load(Path::new(&dir)).unwrap();
        let started = std::time::Instant::now();
        let text = t.transcribe(&pcm, "es").unwrap();
        eprintln!("{:?} in {:?}", text, started.elapsed());
        assert!(!text.is_empty());
        // Silence says nothing (and invents nothing).
        // Speech that is not the wake phrase does not pass for it.
        let score = t.wake_score(&pcm[..pcm.len().min(16_000 * 17 / 10)], "es").unwrap();
        eprintln!("wake score: {score}");
        let silence = t.transcribe(&vec![0.0; 16_000 * 3], "es").unwrap();
        eprintln!("silence: {silence:?}");
        assert_eq!(silence, "");
    }
}
