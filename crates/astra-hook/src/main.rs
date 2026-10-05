//! astra-hook — the relay coding agents (Claude Code, Codex, Cursor…) run on
//! every hook event.
//!
//! Portions adapted from Coucou (https://github.com/Louis-CFM/coucou),
//! `windows/hook/src/main.rs`, Copyright (c) 2026 Louis Raillé, MIT License
//! (see THIRD_PARTY_NOTICES.md).
//!
//! Reads the hook JSON on stdin, adds a little terminal context, and hands it to
//! ASTRA over the named pipe `\\.\pipe\astra-<sid>` (Windows) or the socket
//! `$XDG_RUNTIME_DIR/astra.sock` (Linux).
//!
//! Hard rule: **never block Claude Code.**
//! * If the pipe does not exist — ASTRA is closed — we exit 0 immediately with
//!   nothing on stdout, and the session carries on untouched.
//! * Every step runs under a deadline enforced by the main thread, so a pipe that
//!   accepts the connection and then stops reading cannot wedge the session
//!   either: we abandon the worker and exit.
//! * Only `PermissionRequest` and, with `--ask`, Claude's AskUserQuestion wait
//!   for an answer, because answering from the drop is the whole point. No
//!   answer means empty stdout, and the agent asks in the terminal exactly as
//!   if ASTRA were not installed.
//! * Cursor's `beforeSubmitPrompt` is answered "continue" before anything else.
//!
//! Usage: `astra-hook [--agent <name>] [--ask] <EventName>` (the event name is
//! also read from the JSON).

use std::io::{Read, Write};
use std::sync::mpsc;
use std::time::Duration;

/// Budget for getting a pipe connection. Beyond this Claude Code wins, always.
const CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
/// Whole-run budget for an event nobody waits on: connect and write, no more.
const FIRE_AND_FORGET_BUDGET: Duration = Duration::from_secs(2);
/// How long a permission prompt may stay on screen before the terminal takes over.
const DECISION_BUDGET: Duration = Duration::from_secs(110);
/// The same for Claude's questions (the hook's own timeout is 130 s).
const QUESTION_BUDGET: Duration = Duration::from_secs(125);
/// Claude Code's multiple-choice question tool.
const ASK_TOOL: &str = "AskUserQuestion";

/// Fields that are pointless to forward and can be enormous (a whole file read,
/// a full command output). ASTRA never shows them.
const DROPPED_FIELDS: &[&str] = &["tool_response", "transcript_path"];
/// Longest string forwarded for any single field.
const MAX_FIELD_LEN: usize = 2_000;

#[cfg(windows)]
mod win;
#[cfg(windows)]
use win::connect;

/// Linux (and other Unixes): ASTRA's per-user socket, if ASTRA is running —
/// and only in a private runtime folder of ours (same rule as ASTRA's
/// `socket_path`): a socket anyone else could have made is never trusted.
#[cfg(unix)]
fn connect() -> Option<std::os::unix::net::UnixStream> {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: getuid has no preconditions and cannot fail.
    let uid = unsafe { libc::getuid() };
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| std::path::PathBuf::from(format!("/run/user/{uid}")));
    let private =
        std::fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_dir() && m.uid() == uid && m.mode() & 0o077 == 0);
    if !private {
        return None;
    }
    let stream = std::os::unix::net::UnixStream::connect(dir.join("astra.sock")).ok()?;
    let _ = stream.set_write_timeout(Some(CONNECT_TIMEOUT));
    Some(stream)
}

fn print(line: &str) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn main() {
    let Some(ev) = read_event() else { std::process::exit(0) };

    // Cursor blocks a prompt whose hook says nothing valid: say "go on" first,
    // whatever happens next.
    if ev.agent == "cursor" && ev.event == "beforeSubmitPrompt" {
        print(r#"{"continue":true}"#);
    }

    let waits_for_answer = ev.ask || (ev.event == "PermissionRequest" && ev.agent != "cursor");
    let budget = if ev.ask {
        QUESTION_BUDGET
    } else if waits_for_answer {
        DECISION_BUDGET
    } else {
        FIRE_AND_FORGET_BUDGET
    };

    // The worker owns every blocking call. If it overruns the budget we simply
    // stop listening and exit: the process dying takes the pipe handle with it.
    // If it panics, the channel closes and we exit the same way, silently.
    let (tx, rx) = mpsc::channel::<Option<String>>();
    let line = ev.line.clone();
    std::thread::spawn(move || {
        let _ = tx.send(talk(&line, waits_for_answer));
    });

    if let Ok(Some(reply)) = rx.recv_timeout(budget) {
        let json = if ev.ask {
            answers_json(&ev.tool_input, &reply)
        } else {
            decision_json(&reply)
        };
        if let Some(json) = json {
            print(&json);
        }
    }
    // Nothing printed: the agent asks in the terminal, as if we were not here.
    std::process::exit(0);
}

/// What the relay read and what it forwards.
struct Event {
    /// The JSON line for ASTRA (long fields cut).
    line: String,
    event: String,
    agent: String,
    /// `--ask`: an AskUserQuestion waiting for answers.
    ask: bool,
    /// The question's input as the agent sent it, uncut: the answer must name
    /// the questions and labels exactly.
    tool_input: serde_json::Value,
}

/// The documented PreToolUse output that answers an AskUserQuestion: the
/// original questions plus `answers` (question text → chosen label, or labels
/// for a multi-select, or the user's own words). ASTRA replies with indices
/// (`{"picks":[[0],[1,2]],"other":[null,"text"]}`) so a question shortened on
/// the way can never produce a wrong key. Anything odd prints nothing.
/// See https://code.claude.com/docs/en/agent-sdk/user-input
fn answers_json(input: &serde_json::Value, reply: &str) -> Option<String> {
    let reply: serde_json::Value = serde_json::from_str(reply.trim()).ok()?;
    let questions = input.get("questions")?.as_array()?;
    let picks = reply.get("picks")?.as_array()?;
    let other = reply.get("other").and_then(|o| o.as_array());
    if picks.len() != questions.len() {
        return None;
    }
    let mut answers = serde_json::Map::new();
    for (i, q) in questions.iter().enumerate() {
        let text = q.get("question")?.as_str()?;
        let own = other
            .and_then(|o| o.get(i))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|t| !t.is_empty());
        let value = if let Some(own) = own {
            serde_json::Value::String(own.to_string())
        } else {
            let options = q.get("options")?.as_array()?;
            let labels = picks[i]
                .as_array()?
                .iter()
                .map(|n| {
                    let n = usize::try_from(n.as_u64()?).ok()?;
                    options.get(n)?.get("label")?.as_str().map(str::to_string)
                })
                .collect::<Option<Vec<String>>>()?;
            let multi = q.get("multiSelect").and_then(|m| m.as_bool()).unwrap_or(false);
            match (multi, labels.as_slice()) {
                (_, []) => return None,
                (false, [one]) => serde_json::Value::String(one.clone()),
                (false, _) => return None,
                (true, _) => serde_json::Value::from(labels),
            }
        };
        answers.insert(text.to_string(), value);
    }
    let out = serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "allow",
            "updatedInput": { "questions": questions, "answers": answers }
        }
    });
    Some(out.to_string())
}

/// The documented PermissionRequest output. Anything we do not recognise prints
/// nothing at all rather than guessing — silence is the safe answer.
/// See https://code.claude.com/docs/en/hooks
fn decision_json(decision: &str) -> Option<String> {
    let behavior = match decision.trim() {
        "allow" => r#"{"behavior":"allow"}"#.to_string(),
        "deny" => r#"{"behavior":"deny","message":"Denied from ASTRA"}"#.to_string(),
        _ => return None,
    };
    Some(format!(
        r#"{{"hookSpecificOutput":{{"hookEventName":"PermissionRequest","decision":{behavior}}}}}"#
    ))
}

/// Reads stdin and returns what to forward.
fn read_event() -> Option<Event> {
    let mut raw = Vec::new();
    if std::io::stdin().read_to_end(&mut raw).is_err() || raw.is_empty() {
        return None;
    }
    // Some shells hand us a UTF-8 BOM; serde_json would choke on it.
    if raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
        raw.drain(..3);
    }

    let mut payload = serde_json::from_slice::<serde_json::Value>(&raw).ok()?;
    let map = payload.as_object_mut()?;

    // argv: "astra-hook [--agent <name>] [--ask] [<EventName>]". --agent tags
    // the payload so ASTRA can tell other agents apart (ASTRA validates the
    // name); --ask is the AskUserQuestion hook.
    let mut agent = String::new();
    let mut arg_event = String::new();
    let mut ask = false;
    {
        let mut it = std::env::args().skip(1);
        while let Some(arg) = it.next() {
            if arg == "--agent" {
                agent = it.next().unwrap_or_default();
            } else if arg == "--ask" {
                ask = true;
            } else if arg_event.is_empty() {
                arg_event = arg;
            }
        }
    }
    if ask {
        // Only Claude's questions; any other tool goes on untouched.
        if map.get("tool_name").and_then(|v| v.as_str()) != Some(ASK_TOOL) {
            return None;
        }
        map.insert("astra_kind".into(), serde_json::Value::String("question".into()));
    }
    let tool_input = map.get("tool_input").cloned().unwrap_or(serde_json::Value::Null);
    if !agent.is_empty() {
        map.insert("astra_agent".into(), serde_json::Value::String(agent.clone()));
    }
    let event = map
        .get("hook_event_name")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .filter(|s| !s.is_empty())
        .unwrap_or(arg_event);
    map.insert("hook_event_name".into(), serde_json::Value::String(event.clone()));

    for field in DROPPED_FIELDS {
        map.remove(*field);
    }

    let cwd_missing = map.get("cwd").and_then(|v| v.as_str()).map(str::is_empty).unwrap_or(true);
    // Cursor runs user hooks from ~/.cursor: its project is the workspace root.
    let root = map
        .get("workspace_roots")
        .and_then(|r| r.get(0))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    if cwd_missing && root.is_some() {
        map.insert("cwd".into(), serde_json::Value::String(root.unwrap_or_default()));
    } else if cwd_missing {
        if let Ok(cwd) = std::env::current_dir() {
            map.insert("cwd".into(), serde_json::Value::String(cwd.to_string_lossy().to_string()));
        }
    }

    // Which terminal the session runs in: context for "open the terminal", never a filter.
    for (key, var) in [
        ("term_program", "TERM_PROGRAM"),
        ("wt_session", "WT_SESSION"),
        ("vscode_pid", "VSCODE_PID"),
    ] {
        if !map.contains_key(key) {
            let value = std::env::var(var).unwrap_or_default();
            map.insert(key.into(), serde_json::Value::String(value));
        }
    }
    // The process that ran us belongs to the session: ASTRA can find its window.
    if !map.contains_key("relay_ppid") {
        if let Some(ppid) = parent_pid() {
            map.insert("relay_ppid".into(), serde_json::Value::from(ppid));
        }
    }

    // A field cut short is marked, so ASTRA never offers "Allow" on a command
    // the user cannot see in full.
    if truncate_strings(&mut payload) {
        payload["astra_truncated"] = serde_json::Value::Bool(true);
    }

    let mut line = payload.to_string();
    line.push('\n');
    Some(Event {
        line,
        event,
        agent,
        ask,
        tool_input,
    })
}

#[cfg(windows)]
fn parent_pid() -> Option<u32> {
    win::parent_pid()
}

#[cfg(not(windows))]
fn parent_pid() -> Option<u32> {
    None
}

/// Caps every string in the payload (a single Write can carry a whole file).
/// True when anything was cut.
fn truncate_strings(value: &mut serde_json::Value) -> bool {
    match value {
        serde_json::Value::String(s) => {
            let cut = s.len() > MAX_FIELD_LEN;
            if cut {
                // Cut on a char boundary; a lone byte index can split UTF-8.
                let mut end = MAX_FIELD_LEN;
                while end > 0 && !s.is_char_boundary(end) {
                    end -= 1;
                }
                s.truncate(end);
                s.push('…');
            }
            cut
        }
        // Every field is cut, so no short-circuiting here.
        serde_json::Value::Array(items) => {
            let mut any = false;
            for v in items.iter_mut() {
                any |= truncate_strings(v);
            }
            any
        }
        serde_json::Value::Object(map) => {
            let mut any = false;
            for v in map.values_mut() {
                any |= truncate_strings(v);
            }
            any
        }
        _ => false,
    }
}

/// Connect, send, and — for a permission request — wait for ASTRA's word.
fn talk(payload: &str, waits_for_answer: bool) -> Option<String> {
    let mut pipe = connect()?;

    if pipe.write_all(payload.as_bytes()).is_err() {
        return None;
    }
    let _ = pipe.flush();

    if !waits_for_answer {
        return None;
    }

    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        match pipe.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.contains(&b'\n') {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let answer = String::from_utf8_lossy(&buf).trim().to_string();
    (!answer.is_empty()).then_some(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_json_matches_the_documented_shape() {
        assert_eq!(
            decision_json("allow").unwrap(),
            r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#
        );
        assert_eq!(
            decision_json("deny").unwrap(),
            r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"deny","message":"Denied from ASTRA"}}}"#
        );
    }

    #[test]
    fn anything_unrecognised_prints_nothing() {
        assert!(decision_json("").is_none());
        assert!(decision_json("maybe").is_none());
        assert!(decision_json(r#"{"permissionDecision":"allow"}"#).is_none());
    }

    fn questions() -> serde_json::Value {
        serde_json::json!({ "questions": [
            { "question": "Which database?", "header": "DB", "multiSelect": false,
              "options": [{ "label": "Postgres" }, { "label": "SQLite" }] },
            { "question": "Which extras?", "header": "Extras", "multiSelect": true,
              "options": [{ "label": "Auth" }, { "label": "Search" }, { "label": "Cache" }] }
        ]})
    }

    #[test]
    fn answers_name_the_original_questions_and_labels() {
        let out = answers_json(&questions(), r#"{"picks":[[1],[0,2]]}"#).unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let hso = &v["hookSpecificOutput"];
        assert_eq!(hso["hookEventName"], "PreToolUse");
        assert_eq!(hso["permissionDecision"], "allow");
        assert_eq!(hso["updatedInput"]["answers"]["Which database?"], "SQLite");
        assert_eq!(
            hso["updatedInput"]["answers"]["Which extras?"],
            serde_json::json!(["Auth", "Cache"])
        );
        assert_eq!(hso["updatedInput"]["questions"], questions()["questions"]);
        // The user's own words win over a pick.
        let out = answers_json(&questions(), r#"{"picks":[[],[1]],"other":["MariaDB",null]}"#).unwrap();
        assert!(out.contains(r#""Which database?":"MariaDB""#));
    }

    #[test]
    fn odd_answers_print_nothing() {
        for bad in [
            "",
            "allow",
            r#"{"picks":[[0]]}"#,
            r#"{"picks":[[5],[0]]}"#,
            r#"{"picks":[[0,1],[0]]}"#,
            r#"{"picks":[[],[0]]}"#,
        ] {
            assert!(answers_json(&questions(), bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn long_strings_are_cut_on_a_char_boundary() {
        let mut v = serde_json::json!({ "tool_input": { "content": "é".repeat(4000) } });
        assert!(truncate_strings(&mut v));
        let s = v["tool_input"]["content"].as_str().unwrap();
        assert!(s.len() <= MAX_FIELD_LEN + 4);
        assert!(s.ends_with('…'));
    }
}
