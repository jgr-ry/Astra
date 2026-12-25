//! Structured logs in `%LOCALAPPDATA%\ASTRA\logs\astra.<date>.log`, one file per
//! day, a week kept. Targets are the categories of §5.4.5 (`core`, `ui`,
//! `windows`, …).
//!
//! Every line goes through `astra_core::redact` first, so a key or a token
//! never reaches the file, and the last lines are kept in memory for Developer
//! Mode. The level can be switched live (Settings › Developer › Detailed log).

use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use parking_lot::Mutex;
use tracing_appender::non_blocking::{NonBlocking, WorkerGuard};
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{reload, EnvFilter, Registry};

const DETAILED: &str = "debug,tao=info,wry=info,tauri=info,reqwest=info,hyper=info,hyper_util=info";
const NORMAL: &str = "info";
/// Lines kept in memory for Developer Mode.
const RECENT: usize = 600;

static RING: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static RELOAD: OnceLock<reload::Handle<EnvFilter, Registry>> = OnceLock::new();
static FROM_ENV: OnceLock<bool> = OnceLock::new();
/// Keeps the background log writer alive; dropped on exit to flush it.
static GUARD: Mutex<Option<WorkerGuard>> = Mutex::new(None);
/// The file writer, swappable: flushed and closed before handing over to an
/// installer, opened again if the installer could not start.
static FILE: Mutex<Option<NonBlocking>> = Mutex::new(None);
static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Redacts each formatted line, keeps a copy in memory, then writes it to the
/// file (and stderr in development).
#[derive(Clone)]
struct Sink;

struct SinkWriter {
    file: Option<NonBlocking>,
}

impl Write for SinkWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let text = String::from_utf8_lossy(buf);
        let clean = astra_core::redact::redact(&text);
        {
            let mut ring = RING.lock();
            if ring.len() >= RECENT {
                ring.pop_front();
            }
            ring.push_back(clean.trim_end().to_string());
        }
        if let Some(f) = self.file.as_mut() {
            let _ = f.write_all(clean.as_bytes());
        }
        if cfg!(debug_assertions) {
            let _ = std::io::stderr().write_all(clean.as_bytes());
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if let Some(f) = self.file.as_mut() {
            f.flush()?;
        }
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Sink {
    type Writer = SinkWriter;
    fn make_writer(&'a self) -> SinkWriter {
        SinkWriter {
            file: FILE.lock().clone(),
        }
    }
}

/// The daily log files in `dir`, written in the background.
fn open(dir: &Path) -> Option<(NonBlocking, WorkerGuard)> {
    let appender = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("astra")
        .filename_suffix("log")
        .max_log_files(7)
        .build(dir);
    match appender {
        Ok(a) => Some(tracing_appender::non_blocking(a)),
        Err(e) => {
            eprintln!("[astra] file logging unavailable: {e}");
            None
        }
    }
}

pub fn init(dir: &Path, verbose: bool) {
    let _ = DIR.set(dir.to_path_buf());
    let from_env = EnvFilter::try_from_env("ASTRA_LOG").ok();
    let _ = FROM_ENV.set(from_env.is_some());
    let filter = from_env.unwrap_or_else(|| EnvFilter::new(if cfg!(debug_assertions) || verbose { DETAILED } else { NORMAL }));
    let (filter, handle) = reload::Layer::new(filter);
    let _ = RELOAD.set(handle);

    let (file, guard) = open(dir).unzip();
    *FILE.lock() = file;

    let fmt = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_target(true)
        .with_writer(Sink);
    if let Err(e) = tracing_subscriber::registry().with(filter).with(fmt).try_init() {
        eprintln!("[astra] logging already initialised: {e}");
    }

    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(target: "core", "panic: {info}");
        previous(info);
    }));
    *GUARD.lock() = guard;
}

/// Writes out whatever is still queued (ASTRA is about to exit).
pub fn flush() {
    FILE.lock().take();
    GUARD.lock().take();
}

/// Logs to the file again after `flush` (the exit did not happen).
#[cfg(windows)]
pub fn reopen() {
    if FILE.lock().is_some() {
        return;
    }
    if let Some((file, guard)) = DIR.get().and_then(|d| open(d)) {
        *FILE.lock() = Some(file);
        *GUARD.lock() = Some(guard);
    }
}

/// Settings › Developer › Detailed log, applied without a restart. An
/// `ASTRA_LOG` environment filter, when set, always wins.
pub fn set_verbose(verbose: bool) {
    if FROM_ENV.get().copied().unwrap_or(false) {
        return;
    }
    if let Some(h) = RELOAD.get() {
        let _ = h.reload(EnvFilter::new(if verbose { DETAILED } else { NORMAL }));
        tracing::info!(target: "core", verbose, "log level changed");
    }
}

/// The last log lines (already redacted), oldest first.
pub fn recent() -> Vec<String> {
    RING.lock().iter().cloned().collect()
}
