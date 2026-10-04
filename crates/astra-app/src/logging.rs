//! Structured logs in `%LOCALAPPDATA%\ASTRA\logs\astra.<date>.log`, one file per
//! day, a week kept. Targets are the categories of §5.4.5 (`core`, `ui`,
//! `windows`, …). Secrets never reach a log line: nothing secret exists yet, and
//! the redaction layer lands together with the secret store.

use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::fmt::writer::MakeWriterExt;
use tracing_subscriber::EnvFilter;

pub fn init(dir: &Path, verbose: bool) -> Option<WorkerGuard> {
    let default = if cfg!(debug_assertions) || verbose {
        "debug,tao=info,wry=info,tauri=info"
    } else {
        "info"
    };
    let filter = EnvFilter::try_from_env("ASTRA_LOG").unwrap_or_else(|_| EnvFilter::new(default));

    let appender = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("astra")
        .filename_suffix("log")
        .max_log_files(7)
        .build(dir);

    let (file, guard) = match appender {
        Ok(a) => {
            let (w, g) = tracing_appender::non_blocking(a);
            (Some(w), Some(g))
        }
        Err(e) => {
            eprintln!("[astra] file logging unavailable: {e}");
            (None, None)
        }
    };

    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_target(true);
    let result = match file {
        Some(file) => builder.with_writer(file.and(std::io::stderr)).try_init(),
        None => builder.with_writer(std::io::stderr).try_init(),
    };
    if let Err(e) = result {
        eprintln!("[astra] logging already initialised: {e}");
    }

    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(target: "core", "panic: {info}");
        previous(info);
    }));
    guard
}
