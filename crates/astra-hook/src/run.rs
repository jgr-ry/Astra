//! `astra run <command…>`: runs the command exactly as given — same
//! arguments, same input, its output to the terminal as it comes, the same
//! exit code — and tells ASTRA how it goes, over the user's own local
//! channel (`\\.\pipe\astra-run-<sid>` on Windows, `$XDG_RUNTIME_DIR/
//! astra-run.sock` on Linux). ASTRA reads the output for errors and
//! progress (`astra_core::dev::diagnostics`) and shows them in the island.
//!
//! * ASTRA closed, or «Compilaciones y tests» off: the command runs with
//!   the terminal itself (nothing in between), exactly as without ASTRA.
//! * Otherwise its output passes through this helper, so the command sees a
//!   pipe instead of the terminal. When this helper writes to a terminal it
//!   asks for colours the usual ways (`FORCE_COLOR`, `CARGO_TERM_COLOR`,
//!   `CLICOLOR_FORCE`, `PY_COLORS`…; never over a value the user set);
//!   a program that ignores those prints without them.
//! * The command is never slowed down: what ASTRA is too busy to take is
//!   dropped for ASTRA (and said so), never for the terminal.
//! * Ctrl+C reaches the command (it shares the console); this helper waits
//!   for it and returns its code.
//!
//! Lines sent: see `astra_core::dev::run`.

use std::ffi::OsString;
use std::io::{IsTerminal, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::time::Duration;

/// Pieces of output waiting for ASTRA; past this they are dropped for it.
const QUEUE: usize = 512;
/// How long the last lines get to reach ASTRA once the command is done.
const FLUSH_BUDGET: Duration = Duration::from_secs(1);

const USAGE: &str = "astra run <comando> [argumentos…]

  Ejecuta el comando tal cual y le cuenta a ASTRA cómo va: el progreso y los
  errores aparecen en la isla (Ajustes › Agentes de código › Programación).
  Runs the command as is and tells ASTRA how it goes (progress and errors on
  the island).

  astra run cargo build
  astra run npm test
  astra run dotnet build";

/// What goes to ASTRA.
enum Message {
    Out(String),
    Dropped(u64),
    End(Option<i64>),
}

fn json_line(m: &Message) -> String {
    let v = match m {
        Message::Out(s) => serde_json::json!({ "t": "out", "s": s }),
        Message::Dropped(n) => serde_json::json!({ "t": "dropped", "n": n }),
        Message::End(code) => serde_json::json!({ "t": "end", "code": code }),
    };
    let mut line = v.to_string();
    line.push('\n');
    line
}

fn start_line(argv: &[OsString], cwd: &str, pid: u32) -> String {
    let argv: Vec<String> = argv.iter().map(|a| a.to_string_lossy().to_string()).collect();
    let mut line = serde_json::json!({ "t": "start", "argv": argv, "cwd": cwd, "pid": pid }).to_string();
    line.push('\n');
    line
}

/// `astra run …` (`args`: what follows `run`). Never returns.
pub fn main(args: Vec<OsString>) -> ! {
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        eprintln!("{USAGE}");
        std::process::exit(if args.is_empty() { 2 } else { 0 });
    }
    sys::keep_running_on_ctrl_c();
    let program = sys::resolve(&args[0]);
    let mut cmd = Command::new(&program);
    cmd.args(&args[1..]);

    let Some(mut channel) = sys::connect() else {
        // Nobody to tell: the command and the terminal, nothing in between.
        let code = match cmd.status() {
            Ok(status) => sys::code(status),
            Err(err) => cannot_start(&args[0], &err),
        };
        std::process::exit(code.unwrap_or(1) as i32);
    };

    let cwd = std::env::current_dir()
        .map(|d| d.to_string_lossy().to_string())
        .unwrap_or_default();
    if channel
        .write_all(start_line(&args, &cwd, std::process::id()).as_bytes())
        .is_err()
    {
        std::process::exit(
            sys::code(
                cmd.status()
                    .unwrap_or_else(|e| std::process::exit(cannot_start(&args[0], &e).unwrap_or(1) as i32)),
            )
            .unwrap_or(1) as i32,
        );
    }
    let out_tty = std::io::stdout().is_terminal();
    let err_tty = std::io::stderr().is_terminal();
    if out_tty || err_tty {
        ask_for_colours(&mut cmd, err_tty);
        sys::enable_colours();
    }
    cmd.stdin(Stdio::inherit()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            let code = cannot_start(&args[0], &err);
            let _ = channel.write_all(json_line(&Message::End(code)).as_bytes());
            std::process::exit(code.unwrap_or(1) as i32);
        }
    };

    let (tx, rx) = sync_channel::<Message>(QUEUE);
    let writer = std::thread::spawn(move || send_all(channel, rx));
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        let tx = tx.clone();
        readers.push(std::thread::spawn(move || pump(out, std::io::stdout(), tx)));
    }
    if let Some(err) = child.stderr.take() {
        let tx = tx.clone();
        readers.push(std::thread::spawn(move || pump(err, std::io::stderr(), tx)));
    }
    let status = child.wait();
    for r in readers {
        let _ = r.join();
    }
    let code = match status {
        Ok(s) => sys::code(s),
        Err(_) => None,
    };
    // The end must arrive: wait for room (the writer drains) — but not for ever.
    let _ = tx.send(Message::End(code));
    drop(tx);
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = writer.join();
        let _ = done_tx.send(());
    });
    let _ = done_rx.recv_timeout(FLUSH_BUDGET);
    std::process::exit(code.unwrap_or(1) as i32);
}

fn cannot_start(program: &OsString, err: &std::io::Error) -> Option<i64> {
    eprintln!("astra run: {}: {err}", program.to_string_lossy());
    // The shells' "command not found".
    Some(if err.kind() == std::io::ErrorKind::NotFound {
        127
    } else {
        126
    })
}

/// The usual ways of asking a program for colours when it writes to a pipe;
/// a value the user set stays.
fn colour_env(width: Option<u16>, err_tty: bool) -> Vec<(&'static str, String)> {
    let mut env = vec![
        ("FORCE_COLOR", "1".to_string()),
        ("CLICOLOR_FORCE", "1".to_string()),
        ("CARGO_TERM_COLOR", "always".to_string()),
        ("PY_COLORS", "1".to_string()),
        ("NPM_CONFIG_COLOR", "always".to_string()),
        ("DOTNET_SYSTEM_CONSOLE_ALLOW_ANSI_COLOR_REDIRECTION", "1".to_string()),
    ];
    // cargo's progress bar, as on a terminal (it is what "Compilando 47/120" reads).
    if err_tty {
        env.push(("CARGO_TERM_PROGRESS_WHEN", "always".to_string()));
        env.push(("CARGO_TERM_PROGRESS_WIDTH", width.unwrap_or(80).to_string()));
    }
    env
}

fn ask_for_colours(cmd: &mut Command, err_tty: bool) {
    for (k, v) in colour_env(sys::width(), err_tty) {
        if std::env::var_os(k).is_none() {
            cmd.env(k, v);
        }
    }
}

/// Copies one of the command's streams to ours as it comes, and a copy to
/// ASTRA when there is room.
fn pump(mut from: impl Read, mut to: impl Write, tx: SyncSender<Message>) {
    let mut buf = [0u8; 8192];
    let mut carry: Vec<u8> = Vec::new();
    let mut dropped = 0u64;
    let mut terminal_gone = false;
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        if !terminal_gone && (to.write_all(&buf[..n]).is_err() || to.flush().is_err()) {
            // The terminal went away: the command still runs to its end.
            terminal_gone = true;
        }
        carry.extend_from_slice(&buf[..n]);
        let text = take_utf8(&mut carry);
        if text.is_empty() {
            continue;
        }
        if dropped > 0 && tx.try_send(Message::Dropped(dropped)).is_ok() {
            dropped = 0;
        }
        match tx.try_send(Message::Out(text)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => dropped += 1,
            Err(TrySendError::Disconnected(_)) => {}
        }
    }
    if !carry.is_empty() {
        let _ = tx.try_send(Message::Out(String::from_utf8_lossy(&carry).to_string()));
    }
    if dropped > 0 {
        let _ = tx.try_send(Message::Dropped(dropped));
    }
}

/// The complete UTF-8 text at the front of `buf` (a character cut by the
/// read waits for the rest); invalid bytes become U+FFFD.
fn take_utf8(buf: &mut Vec<u8>) -> String {
    let keep = match std::str::from_utf8(buf) {
        Ok(_) => 0,
        // Only an incomplete sequence at the very end waits.
        Err(e) if e.error_len().is_none() => buf.len() - e.valid_up_to(),
        Err(_) => 0,
    };
    let rest = buf.split_off(buf.len() - keep);
    let text = String::from_utf8_lossy(buf).to_string();
    *buf = rest;
    text
}

/// Writes everything that comes to ASTRA; stops writing (and keeps
/// draining) once ASTRA is gone.
fn send_all(mut channel: impl Write, rx: Receiver<Message>) {
    let mut open = true;
    for m in rx {
        if open && (channel.write_all(json_line(&m).as_bytes()).is_err() || channel.flush().is_err()) {
            open = false;
        }
    }
}

#[cfg(windows)]
mod sys {
    use std::ffi::{OsStr, OsString};
    use std::path::{Path, PathBuf};

    pub fn connect() -> Option<std::fs::File> {
        crate::win::connect_run()
    }

    /// Ctrl+C reaches the command (it shares our console): we stay, wait for
    /// it and return its code. A handler, not "ignore": ignoring is inherited
    /// by the command, a handler is not.
    pub fn keep_running_on_ctrl_c() {
        use windows::Win32::System::Console::SetConsoleCtrlHandler;
        unsafe extern "system" fn handler(_kind: u32) -> windows::core::BOOL {
            windows::core::BOOL(1)
        }
        // SAFETY: a plain function that only answers "handled".
        unsafe {
            let _ = SetConsoleCtrlHandler(Some(handler), true);
        }
    }

    /// Windows' consoles show colour codes once asked to.
    pub fn enable_colours() {
        use windows::Win32::System::Console::{
            GetConsoleMode, GetStdHandle, SetConsoleMode, CONSOLE_MODE, ENABLE_VIRTUAL_TERMINAL_PROCESSING, STD_ERROR_HANDLE,
            STD_OUTPUT_HANDLE,
        };
        for which in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: our own standard handles; the mode only gains a flag.
            unsafe {
                let Ok(h) = GetStdHandle(which) else { continue };
                let mut mode = CONSOLE_MODE::default();
                if GetConsoleMode(h, &mut mode).is_ok() {
                    let _ = SetConsoleMode(h, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
                }
            }
        }
    }

    pub fn width() -> Option<u16> {
        use windows::Win32::System::Console::{
            GetConsoleScreenBufferInfo, GetStdHandle, CONSOLE_SCREEN_BUFFER_INFO, STD_ERROR_HANDLE,
        };
        // SAFETY: our own handle and out-param.
        unsafe {
            let h = GetStdHandle(STD_ERROR_HANDLE).ok()?;
            let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
            GetConsoleScreenBufferInfo(h, &mut info).ok()?;
            let w = info.srWindow.Right - info.srWindow.Left + 1;
            (w > 20).then_some(w as u16)
        }
    }

    /// The program as a terminal would find it: `npm` is `npm.cmd`
    /// (PATHEXT, along PATH). std's Command only looks for `.exe`.
    pub fn resolve(program: &OsStr) -> OsString {
        let p = Path::new(program);
        if p.components().count() > 1 || p.extension().is_some() {
            return program.to_os_string();
        }
        let exts: Vec<String> = std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .filter(|e| !e.is_empty())
            .map(str::to_string)
            .collect();
        let dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        for dir in dirs {
            for ext in &exts {
                let mut name = program.to_os_string();
                name.push(ext);
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return candidate.into_os_string();
                }
            }
        }
        program.to_os_string()
    }

    /// The command's code: a Windows exit code is 32 bits, kept as they are.
    pub fn code(status: std::process::ExitStatus) -> Option<i64> {
        status.code().map(|c| i64::from(c as u32))
    }
}

#[cfg(unix)]
mod sys {
    use std::ffi::{OsStr, OsString};

    pub fn connect() -> Option<std::os::unix::net::UnixStream> {
        crate::connect_socket("astra-run.sock")
    }

    extern "C" fn noop(_: libc::c_int) {}

    /// Ctrl+C goes to the whole foreground group, the command included: we
    /// stay and wait for it. A handler, not SIG_IGN, which the command would
    /// inherit across exec.
    pub fn keep_running_on_ctrl_c() {
        // SAFETY: installing a handler that does nothing.
        unsafe {
            libc::signal(libc::SIGINT, noop as *const () as libc::sighandler_t);
            libc::signal(libc::SIGQUIT, noop as *const () as libc::sighandler_t);
        }
    }

    pub fn enable_colours() {}

    pub fn width() -> Option<u16> {
        // SAFETY: TIOCGWINSZ fills the struct we own.
        unsafe {
            let mut ws: libc::winsize = std::mem::zeroed();
            (libc::ioctl(2, libc::TIOCGWINSZ, &mut ws) == 0 && ws.ws_col > 20).then_some(ws.ws_col)
        }
    }

    pub fn resolve(program: &OsStr) -> OsString {
        program.to_os_string()
    }

    /// The command's code, or a shell's 128 + the signal that ended it.
    pub fn code(status: std::process::ExitStatus) -> Option<i64> {
        use std::os::unix::process::ExitStatusExt;
        status
            .code()
            .map(i64::from)
            .or_else(|| status.signal().map(|s| 128 + i64::from(s)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines ASTRA reads (astra_core::dev::run's tests read the same).
    #[test]
    fn lines_for_astra() {
        assert_eq!(
            start_line(&["cargo".into(), "build".into()], r"C:\dev\astra", 1234),
            "{\"t\":\"start\",\"argv\":[\"cargo\",\"build\"],\"cwd\":\"C:\\\\dev\\\\astra\",\"pid\":1234}\n"
        );
        assert_eq!(
            json_line(&Message::Out("error: x\n".into())),
            "{\"t\":\"out\",\"s\":\"error: x\\n\"}\n"
        );
        assert_eq!(json_line(&Message::Dropped(3)), "{\"t\":\"dropped\",\"n\":3}\n");
        assert_eq!(json_line(&Message::End(Some(101))), "{\"t\":\"end\",\"code\":101}\n");
        assert_eq!(json_line(&Message::End(None)), "{\"t\":\"end\",\"code\":null}\n");
    }

    #[test]
    fn a_character_cut_by_a_read_waits_for_the_rest() {
        let mut buf = "año".as_bytes()[..2].to_vec();
        assert_eq!(take_utf8(&mut buf), "a");
        buf.extend_from_slice(&"año".as_bytes()[2..]);
        assert_eq!(take_utf8(&mut buf), "ño");
        assert!(buf.is_empty());
        let mut bad = vec![b'a', 0xff, b'b'];
        assert_eq!(take_utf8(&mut bad), "a\u{fffd}b");
    }

    #[test]
    fn colours_are_asked_for_and_progress_only_on_a_terminal() {
        let env = colour_env(Some(120), true);
        assert!(env.contains(&("CARGO_TERM_COLOR", "always".to_string())));
        assert!(env.contains(&("CARGO_TERM_PROGRESS_WIDTH", "120".to_string())));
        assert!(!colour_env(None, false)
            .iter()
            .any(|(k, _)| k.starts_with("CARGO_TERM_PROGRESS")));
    }

    #[test]
    fn the_output_reaches_the_terminal_and_astra() {
        let (tx, rx) = sync_channel(QUEUE);
        let mut terminal = Vec::new();
        pump(&b"   Compiling a v0.1.0\nerror[E0425]: x\n"[..], &mut terminal, tx);
        assert_eq!(terminal, b"   Compiling a v0.1.0\nerror[E0425]: x\n");
        let sent: Vec<String> = rx
            .iter()
            .filter_map(|m| if let Message::Out(s) = m { Some(s) } else { None })
            .collect();
        assert_eq!(sent.concat(), "   Compiling a v0.1.0\nerror[E0425]: x\n");
    }

    #[test]
    fn a_busy_astra_never_slows_the_command() {
        // Nobody reads: the queue fills, the rest is dropped for ASTRA only.
        let (tx, _rx) = sync_channel(1);
        let mut terminal = Vec::new();
        let big = "x".repeat(8192 * 4);
        pump(big.as_bytes(), &mut terminal, tx);
        assert_eq!(terminal.len(), big.len());
    }
}
