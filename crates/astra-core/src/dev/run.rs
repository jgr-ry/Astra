//! What `astra run <command…>` tells ASTRA, one JSON object per line, over
//! the user's own local channel (`\\.\pipe\astra-run-<sid>` on Windows,
//! `$XDG_RUNTIME_DIR/astra-run.sock` on Linux):
//!
//! ```text
//! {"t":"start","argv":["cargo","build"],"cwd":"C:\\dev\\astra","pid":1234}
//! {"t":"out","s":"   Compiling astra-core v0.5.1 (C:\\dev\\astra\\crates\\astra-core)\n"}
//! {"t":"dropped","n":12}
//! {"t":"end","code":101}
//! ```
//!
//! `pid` is the helper's own: the command is its child. `out` is the
//! command's output as printed (colours and all), in pieces; `dropped` says
//! the helper let some go rather than slow the command down while ASTRA was
//! busy. Written by `crates/astra-hook/src/run.rs`.

use serde::Deserialize;

/// The longest line read from the helper.
pub const MAX_LINE: usize = 256 * 1024;
/// At most this many arguments, each this long, are kept.
pub const MAX_ARGS: usize = 64;
pub const MAX_ARG: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum RunMessage {
    Start {
        argv: Vec<String>,
        cwd: String,
        pid: u32,
    },
    Out {
        s: String,
    },
    Dropped {
        n: u64,
    },
    End {
        code: Option<i64>,
    },
}

/// One line from the helper; anything else is nothing.
pub fn read(line: &[u8]) -> Option<RunMessage> {
    if line.len() > MAX_LINE {
        return None;
    }
    let mut m: RunMessage = serde_json::from_slice(line).ok()?;
    if let RunMessage::Start { argv, cwd, .. } = &mut m {
        if argv.is_empty() {
            return None;
        }
        argv.truncate(MAX_ARGS);
        for a in argv.iter_mut() {
            if a.len() > MAX_ARG {
                let mut end = MAX_ARG;
                while !a.is_char_boundary(end) {
                    end -= 1;
                }
                a.truncate(end);
            }
        }
        if cwd.len() > MAX_ARG {
            return None;
        }
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The very lines the helper writes (crates/astra-hook/src/run.rs tests them too).
    #[test]
    fn the_helpers_lines_are_read() {
        assert_eq!(
            read(br#"{"t":"start","argv":["cargo","build"],"cwd":"C:\\dev\\astra","pid":1234}"#),
            Some(RunMessage::Start {
                argv: vec!["cargo".into(), "build".into()],
                cwd: r"C:\dev\astra".into(),
                pid: 1234
            })
        );
        assert_eq!(read(br#"{"t":"out","s":"error: x\n"}"#), Some(RunMessage::Out { s: "error: x\n".into() }));
        assert_eq!(read(br#"{"t":"dropped","n":3}"#), Some(RunMessage::Dropped { n: 3 }));
        assert_eq!(read(br#"{"t":"end","code":101}"#), Some(RunMessage::End { code: Some(101) }));
        assert_eq!(read(br#"{"t":"end","code":null}"#), Some(RunMessage::End { code: None }));
        assert_eq!(read(br#"{"t":"start","argv":[],"cwd":"/","pid":1}"#), None);
        assert_eq!(read(b"not json"), None);
        assert_eq!(read(br#"{"t":"rm","path":"/"}"#), None);
    }
}
