//! The relay as an agent runs it: a real process, stdin and stdout, and no
//! ASTRA listening. It must never hold the agent up.

#![cfg(unix)]

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A private runtime folder with no ASTRA socket in it.
fn runtime_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    dir
}

fn relay(args: &[&str], dir: &tempfile::TempDir) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_astra-hook"));
    c.args(args)
        .env("XDG_RUNTIME_DIR", dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    c
}

fn run(args: &[&str], stdin: &[u8]) -> (String, Duration) {
    let dir = runtime_dir();
    let started = Instant::now();
    let mut child = relay(args, &dir).spawn().unwrap();
    child.stdin.take().unwrap().write_all(stdin).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    (String::from_utf8(out.stdout).unwrap(), started.elapsed())
}

#[test]
fn without_astra_every_event_goes_through_silently() {
    for event in ["PreToolUse", "PermissionRequest", "Stop"] {
        let json = format!(r#"{{"hook_event_name":"{event}","session_id":"s","tool_name":"Bash"}}"#);
        let (out, took) = run(&[event], json.as_bytes());
        assert_eq!(out, "", "{event}: nothing printed, the agent decides as usual");
        assert!(took < Duration::from_secs(2), "{event} took {took:?}");
    }
}

#[test]
fn cursor_always_gets_its_go_on() {
    let (out, _) = run(
        &["--agent", "cursor"],
        br#"{"hook_event_name":"beforeSubmitPrompt","prompt":"hi"}"#,
    );
    assert_eq!(out.trim(), r#"{"continue":true}"#);
    // Nothing readable on stdin: it may have been that prompt, so "go on" too.
    for stdin in [&b""[..], b"{ not json"] {
        let (out, _) = run(&["--agent", "cursor"], stdin);
        assert_eq!(out.trim(), r#"{"continue":true}"#);
    }
    // Other agents get nothing for an unreadable event.
    let (out, _) = run(&["--agent", "codex", "Stop"], b"");
    assert_eq!(out, "");
}

#[test]
fn an_agent_that_never_closes_stdin_does_not_hold_the_relay() {
    let dir = runtime_dir();
    let started = Instant::now();
    let mut child = relay(&["--agent", "cursor"], &dir).spawn().unwrap();
    // Write part of an event and keep stdin open.
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(br#"{"hook_event_name":"#).unwrap();
    let out = child.wait_with_output().unwrap();
    drop(stdin);
    assert!(out.status.success());
    assert!(started.elapsed() < Duration::from_secs(5), "took {:?}", started.elapsed());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), r#"{"continue":true}"#);
}

/// A stand-in for ASTRA on the socket: reads one event line, then does `answer`.
fn fake_astra(dir: &tempfile::TempDir, answer: &'static [u8], close: bool) -> std::thread::JoinHandle<String> {
    use std::io::{BufRead, BufReader};
    let listener = std::os::unix::net::UnixListener::bind(dir.path().join("astra.sock")).unwrap();
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let mut stream = stream;
        stream.write_all(answer).unwrap();
        if close {
            drop(stream);
        } else {
            // Holds the connection open without a full answer.
            std::thread::sleep(Duration::from_secs(4));
        }
        line
    })
}

fn run_against(args: &[&str], stdin: &[u8], answer: &'static [u8], close: bool) -> (String, String, Duration) {
    let dir = runtime_dir();
    let server = fake_astra(&dir, answer, close);
    let started = Instant::now();
    let mut child = relay(args, &dir).spawn().unwrap();
    child.stdin.take().unwrap().write_all(stdin).unwrap();
    let out = child.wait_with_output().unwrap();
    let took = started.elapsed();
    assert!(out.status.success());
    let seen = server.join().unwrap();
    (String::from_utf8(out.stdout).unwrap(), seen, took)
}

const PERMISSION: &[u8] = br#"{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"Bash","tool_input":{"command":"ls"},"tool_response":"huge"}"#;

#[test]
fn a_decision_from_astra_becomes_the_documented_output() {
    let (out, seen, _) = run_against(&["PermissionRequest"], PERMISSION, b"allow\n", true);
    assert_eq!(
        out.trim(),
        r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#
    );
    // What ASTRA received: one line, without the fields it never shows.
    assert!(seen.ends_with('\n') && seen.contains(r#""tool_name":"Bash""#));
    assert!(!seen.contains("tool_response"));

    // An answer without its newline still counts once ASTRA closes.
    let (out, _, _) = run_against(&["PermissionRequest"], PERMISSION, b"deny", true);
    assert!(out.contains(r#""behavior":"deny""#));

    // Anything else prints nothing: the terminal asks as usual.
    let (out, _, _) = run_against(&["PermissionRequest"], PERMISSION, b"maybe\n", true);
    assert_eq!(out, "");
}

#[test]
fn an_event_nobody_waits_on_never_waits_for_astra() {
    let stop = br#"{"hook_event_name":"Stop","session_id":"s"}"#;
    let (out, seen, took) = run_against(&["Stop"], stop, b"", false);
    assert_eq!(out, "");
    assert!(seen.contains(r#""hook_event_name":"Stop""#));
    assert!(took < Duration::from_secs(3), "took {took:?}");
}
