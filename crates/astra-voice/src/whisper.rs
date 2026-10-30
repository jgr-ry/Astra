//! Whisper on the CPU (candle): the spectrogram, the encoder once, then the
//! decoder token by token (greedy), in the user's language, without
//! timestamps. Silence is told apart (the model's own "no speech" guess)
//! rather than written down as one of the phrases Whisper invents for it.

use std::path::Path;

use candle_core::{Device, IndexOp, Tensor, D};
use candle_nn::VarBuilder;
use candle_transformers::models::whisper::{self as m, audio, model::Whisper, Config};

use crate::{frames_for, mel_filters, Tokens};

/// At most this many tokens for one recording (30 s of speech is well under).
const MAX_TOKENS: usize = 200;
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
            suppress,
        })
    }

    /// The words in `pcm` (16 kHz mono, up to 30 s), in `language` ("es",
    /// "en", "ca"…; another one the model does not know falls back to
    /// English). Empty when nothing was said.
    pub fn transcribe(&mut self, pcm: &[f32], language: &str) -> Result<String, String> {
        self.run(pcm, language).map_err(|e| e.to_string())
    }

    fn run(&mut self, pcm: &[f32], language: &str) -> candle_core::Result<String> {
        let device = Device::Cpu;
        let pcm = &pcm[..pcm.len().min(m::N_SAMPLES)];
        let mel = audio::pcm_to_mel(&self.config, pcm, &self.filters);
        let bins = self.config.num_mel_bins;
        let total = mel.len() / bins;
        let mel = Tensor::from_vec(mel, (1, bins, total), &device)?;
        let mel = mel.narrow(2, 0, frames_for(pcm.len()).min(total))?;
        let features = self.model.encoder.forward(&mel, true)?;

        let lang = self
            .tokens
            .special(&format!("<|{language}|>"))
            .or_else(|| self.tokens.special("<|en|>"));
        let mut tokens = vec![self.sot];
        tokens.extend(lang);
        tokens.extend([self.transcribe, self.no_timestamps]);
        let prompt = tokens.len();
        let mut repeats = 0;
        for step in 0..MAX_TOKENS {
            let input = Tensor::new(tokens.as_slice(), &device)?.unsqueeze(0)?;
            let hidden = self.model.decoder.forward(&input, &features, step == 0)?;
            let (_, seq, _) = hidden.dims3()?;
            let logits = self.model.decoder.final_linear(&hidden.i((..1, seq - 1..))?)?.i(0)?.i(0)?;
            // The model's guess that nothing is said is read where Whisper
            // reads it: right after the start-of-transcript token.
            if step == 0 {
                if let Some(ns) = self.no_speech {
                    let at_sot = self.model.decoder.final_linear(&hidden.i((..1, ..1))?)?.i(0)?.i(0)?;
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
            // A token over and over is the model stuck, not speech.
            repeats = if tokens.last() == Some(&next) { repeats + 1 } else { 0 };
            if repeats >= 4 {
                break;
            }
            tokens.push(next);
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

#[cfg(test)]
mod tests {
    use super::*;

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
        let silence = t.transcribe(&vec![0.0; 16_000 * 3], "es").unwrap();
        eprintln!("silence: {silence:?}");
        assert_eq!(silence, "");
    }
}
