//! «Para programar»: the developer's local servers and builds on the island.
//!
//! Pure logic only — the platform layer lists processes and listening ports
//! (`astra_platform::dev`), the app polls and talks to the UI
//! (`astra-app/src/dev.rs`); here is what those processes *mean*:
//!
//! * [`servers`]: which listening process is a development server (vite,
//!   next, a cargo-built `target\debug` binary, `python -m http.server`…),
//!   its name, its project, and when one appeared or stopped by itself;
//! * [`builds`]: which process is a build or a test run (`cargo build`,
//!   `npm run build`, `pytest`…) and its start/end state machine;
//! * [`diagnostics`]: the errors in a build's output (rustc/cargo, tsc,
//!   eslint, vite/esbuild, pytest, dotnet/msbuild, gcc, go), with
//!   file:line:col, and cargo's progress, for `astra run`;
//! * [`run`]: the lines `astra run` sends ASTRA over its local channel;
//! * [`path_env`]: adding ASTRA's `bin` folder to the user's PATH.
//!
//! Nothing here touches the network or another process: the HTTP probe's
//! answer is parsed here ([`servers::read_probe`]), made by the app to
//! `localhost` only.

pub mod ansi;
pub mod builds;
pub mod cmdline;
pub mod diagnostics;
pub mod path_env;
pub mod run;
pub mod servers;

use serde::{Deserialize, Serialize};

/// How a watched process is doing, as the platform layer can tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// Still there.
    Running,
    /// Gone, with its exit code (Windows: `GetExitCodeProcess` on a handle
    /// opened while it ran; `astra run`: its own child's status).
    Exited(i64),
    /// Gone, and why is not known: Linux cannot give another process's exit
    /// code to anyone but its parent (wait(2)), nor Windows to a process
    /// ASTRA could not open.
    Unknown,
}

/// What an end means for the island.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    /// Exit code 0.
    Ok,
    /// Any other code.
    Failed,
    /// Stopped by the user: Ctrl+C or the console closed
    /// (`STATUS_CONTROL_C_EXIT`), or a signal's conventional 128+n for
    /// SIGINT, SIGTERM, SIGKILL.
    Stopped,
    /// It ended; how is not known (see [`Ended::Unknown`]).
    Unknown,
}

/// `STATUS_CONTROL_C_EXIT` (ntstatus.h): what a console program that did not
/// handle Ctrl+C (or Ctrl+Break, or its console closing) exits with.
/// <https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-erref/596a1078-e883-4972-9bbc-49e60bebca55>
pub const STATUS_CONTROL_C_EXIT: u32 = 0xC000_013A;

/// The outcome of an exit code (Windows' 32-bit code, or a Unix status as a
/// shell reports it: 128 + the signal).
pub fn outcome(ended: Ended) -> Option<Outcome> {
    match ended {
        Ended::Running => None,
        Ended::Unknown => Some(Outcome::Unknown),
        Ended::Exited(0) => Some(Outcome::Ok),
        // Windows' code is a DWORD: compared as one, whichever sign it came with.
        Ended::Exited(code) if code as u32 == STATUS_CONTROL_C_EXIT => Some(Outcome::Stopped),
        // 128 + SIGINT (2), SIGKILL (9), SIGTERM (15).
        Ended::Exited(130 | 137 | 143) => Some(Outcome::Stopped),
        Ended::Exited(_) => Some(Outcome::Failed),
    }
}

/// "0:42", "1:12", "1:02:03": how long something has been running.
pub fn elapsed_text(ms: u64) -> String {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_say_how_it_ended() {
        assert_eq!(outcome(Ended::Running), None);
        assert_eq!(outcome(Ended::Exited(0)), Some(Outcome::Ok));
        assert_eq!(outcome(Ended::Exited(101)), Some(Outcome::Failed)); // cargo's "could not compile"
        assert_eq!(outcome(Ended::Exited(1)), Some(Outcome::Failed));
        // Ctrl+C on Windows, as unsigned and as the i32 Rust's ExitStatus gives.
        assert_eq!(outcome(Ended::Exited(0xC000_013A)), Some(Outcome::Stopped));
        assert_eq!(outcome(Ended::Exited(-1_073_741_510)), Some(Outcome::Stopped));
        assert_eq!(outcome(Ended::Exited(130)), Some(Outcome::Stopped));
        assert_eq!(outcome(Ended::Exited(143)), Some(Outcome::Stopped));
        assert_eq!(outcome(Ended::Unknown), Some(Outcome::Unknown));
    }

    #[test]
    fn elapsed_reads_like_a_stopwatch() {
        assert_eq!(elapsed_text(0), "0:00");
        assert_eq!(elapsed_text(42_400), "0:42");
        assert_eq!(elapsed_text(72_000), "1:12");
        assert_eq!(elapsed_text(3_723_000), "1:02:03");
    }
}
