//! Dictation (ADR 0022): what the user says, as text, on the PC. OpenAI's
//! Whisper run by candle (pure Rust) on the CPU. Nothing leaves the PC but the
//! one-time download of the model from its official page, pinned to a
//! revision and checked byte for byte ([`Model`]); the voice itself lives in
//! memory while it is turned into text and is then dropped.
//!
//! This crate knows no window and no microphone: the app records (the platform
//! layer), feeds [`Listener`] to know when the user has finished, and hands
//! the samples to a [`Transcriber`].

mod catalog;
mod listen;
mod mel;
mod tokens;
mod wake;
mod whisper;

pub use catalog::{File, Model};
pub use listen::{Heard, Listener};
pub use mel::{frames_for, mel_filters, SAMPLE_RATE};
pub use tokens::Tokens;
pub use wake::{Budget, Trails, WakeGate, Window, MAX_UTTERANCE_MS, WINDOW_MS};
pub use whisper::Transcriber;
