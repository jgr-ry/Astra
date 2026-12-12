//! astra-hook — the relay coding agents (Claude Code, Codex, Cursor…) run on
//! every hook event.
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
//!
//! The same program is `astra run <command…>` (run.rs): ASTRA keeps a copy
//! named `astra` next to this one, for the user's terminal.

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
/// Largest hook event read from stdin (a Write of a big file); beyond it the
/// event is skipped, not read without end.
const MAX_STDIN: u64 = 8 * 1024 * 1024;
/// Reading stdin is a step like any other: an agent that never closes it must
/// not hold the relay (agents write the event and close it at once).
const STDIN_BUDGET: Duration = Duration::from_secs(2);

mod run;
#[cfg(windows)]
mod win;
#[cfg(windows)]
use win::connect;

#[cfg(unix)]
fn connect() -> Option<std::os::unix::net::UnixStream> {
    let stream = connect_socket("astra.sock")?;
    let _ = stream.set_write_timeout(Some(CONNECT_TIMEOUT));
    Some(stream)
}

/// Linux (and other Unixes): one of ASTRA's per-user sockets, if ASTRA is
/// running — and only in a private runtime folder of ours (same rule as
/// ASTRA's `socket_path`): a socket anyone else could have made is never trusted.
#[cfg(unix)]
fn connect_socket(name: &str) -> Option<std::os::unix::net::UnixStream> {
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
    std::os::unix::net::UnixStream::connect(dir.join(name)).ok()
}

fn print(line: &str) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn main() {
    let mut argv = std::env::args_os().skip(1);
    let first = argv.next();
    if first.as_deref() == Some(std::ffi::OsStr::new("run")) {
        run::main(argv.collect());
    }
    // The copy named `astra` only runs commands.
    let as_astra = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.eq_ignore_ascii_case("astra")))
        .unwrap_or(false);
    if as_astra {
        run::main(Vec::new());
    }
    let args = Args::parse(std::env::args().skip(1));
    let Some(ev) = read_stdin().and_then(|raw| read_event(raw, &args)) else {
        // Cursor blocks a prompt whose hook says nothing valid, and an event
        // that could not be read may have been that one: "go on".
        if args.agent == "cursor" {
            print(CONTINUE);
        }
        std::process::exit(0)
    };

    // Cursor blocks a prompt whose hook says nothing valid: say "go on" first,
    // whatever happens next.
    if ev.agent == "cursor" && ev.event == "beforeSubmitPrompt" {
        print(CONTINUE);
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
            decision_json(&reply, &ev.tool_name, &ev.tool_input)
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
    /// The tool asked about ("Bash"…), for an "always" rule.
    tool_name: String,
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
///
/// "always": allowed, and the exact command added as an allow rule to the
/// project's own `.claude/settings.local.json` (`localSettings`) — taken from
/// the agent's uncut input, never from what came back. Only a one-line Bash
/// command; anything else is allowed once.
fn decision_json(decision: &str, tool: &str, input: &serde_json::Value) -> Option<String> {
    let behavior = match decision.trim() {
        "allow" => r#"{"behavior":"allow"}"#.to_string(),
        "always" => match always_rule(tool, input) {
            Some(command) => serde_json::json!({
                "behavior": "allow",
                "updatedPermissions": [{
                    "type": "addRules",
                    "rules": [{ "toolName": "Bash", "ruleContent": command }],
                    "behavior": "allow",
                    "destination": "localSettings",
                }],
            })
            .to_string(),
            None => r#"{"behavior":"allow"}"#.to_string(),
        },
        "deny" => r#"{"behavior":"deny","message":"Denied from ASTRA"}"#.to_string(),
        _ => return None,
    };
    Some(format!(
        r#"{{"hookSpecificOutput":{{"hookEventName":"PermissionRequest","decision":{behavior}}}}}"#
    ))
}

/// The command an "always" rule may name: Bash's whole command, one line.
fn always_rule(tool: &str, input: &serde_json::Value) -> Option<String> {
    let command = input.get("command")?.as_str()?.trim();
    (tool == "Bash" && !command.is_empty() && command.len() <= 500 && !command.contains(['\n', '\r', '\0']))
        .then(|| command.to_string())
}

/// Longest answer read back from ASTRA (a decision, or a question's picks).
const MAX_ANSWER: usize = 64 * 1024;

/// Cursor's "go on" for `beforeSubmitPrompt`.
const CONTINUE: &str = r#"{"continue":true}"#;

/// argv: "astra-hook [--agent <name>] [--ask] [<EventName>]". --agent tags
/// the payload so ASTRA can tell other agents apart (ASTRA validates the
/// name); --ask is the AskUserQuestion hook.
#[derive(Debug, Default)]
struct Args {
    agent: String,
    event: String,
    ask: bool,
}

impl Args {
    fn parse(mut it: impl Iterator<Item = String>) -> Self {
        let mut args = Args::default();
        while let Some(arg) = it.next() {
            if arg == "--agent" {
                args.agent = it.next().unwrap_or_default();
            } else if arg == "--ask" {
                args.ask = true;
            } else if args.event.is_empty() {
                args.event = arg;
            }
        }
        args
    }
}

/// The event on stdin: at most `MAX_STDIN` bytes, within `STDIN_BUDGET`.
/// None when empty, too big, unreadable or late.
fn read_stdin() -> Option<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut raw = Vec::new();
        let ok = std::io::stdin().take(MAX_STDIN + 1).read_to_end(&mut raw).is_ok();
        let fits = !raw.is_empty() && raw.len() as u64 <= MAX_STDIN;
        let _ = tx.send((ok && fits).then_some(raw));
    });
    rx.recv_timeout(STDIN_BUDGET).ok().flatten()
}

/// What to forward, from the raw event and the arguments.
fn read_event(mut raw: Vec<u8>, args: &Args) -> Option<Event> {
    // Some shells hand us a UTF-8 BOM; serde_json would choke on it.
    if raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
        raw.drain(..3);
    }

    let mut payload = serde_json::from_slice::<serde_json::Value>(&raw).ok()?;
    let map = payload.as_object_mut()?;

    let agent = args.agent.clone();
    let arg_event = args.event.clone();
    let ask = args.ask;
    if ask {
        // Only Claude's questions; any other tool goes on untouched.
        if map.get("tool_name").and_then(|v| v.as_str()) != Some(ASK_TOOL) {
            return None;
        }
        map.insert("astra_kind".into(), serde_json::Value::String("question".into()));
    }
    let tool_input = map.get("tool_input").cloned().unwrap_or(serde_json::Value::Null);
    let tool_name = map.get("tool_name").and_then(|v| v.as_str()).unwrap_or_default().to_string();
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
    // The process that ran us belongs to the session: ASTRA can find its window
    // through it and its ancestors (with their start times, taken now while
    // they all still exist).
    let ancestors = ancestors();
    if !map.contains_key("relay_ppid") {
        if let Some(ppid) = ancestors.first().map(|(pid, _)| *pid).or_else(parent_pid) {
            map.insert("relay_ppid".into(), serde_json::Value::from(ppid));
        }
    }
    if !ancestors.is_empty() {
        let list = ancestors
            .iter()
            .map(|(pid, started)| serde_json::json!([pid, started]))
            .collect();
        map.insert("relay_ancestors".into(), serde_json::Value::Array(list));
    }
    // The terminal window itself, when we share its console (the surest way
    // to find it: Windows Terminal is not always among the ancestors).
    if let Some((hwnd, pid, started)) = console_window() {
        map.insert("relay_console".into(), serde_json::json!([hwnd, pid, started]));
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
        tool_name,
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

/// At most this many ancestors are sent (shell, agent, shell, terminal… with room).
const MAX_ANCESTORS: usize = 12;

#[cfg(windows)]
fn ancestors() -> Vec<(u32, u64)> {
    win::ancestors(MAX_ANCESTORS)
}

#[cfg(not(windows))]
fn ancestors() -> Vec<(u32, u64)> {
    let _ = MAX_ANCESTORS;
    Vec::new()
}

#[cfg(windows)]
fn console_window() -> Option<(u64, u32, u64)> {
    win::console_window()
}

#[cfg(not(windows))]
fn console_window() -> Option<(u64, u32, u64)> {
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
                // One short line is the whole answer; never more than that.
                if buf.contains(&b'\n') || buf.len() > MAX_ANSWER {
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
    fn always_adds_the_exact_command_to_the_projects_local_rules() {
        let input = serde_json::json!({ "command": "npm test", "description": "Run tests" });
        let out: serde_json::Value = serde_json::from_str(&decision_json("always", "Bash", &input).unwrap()).unwrap();
        let d = &out["hookSpecificOutput"]["decision"];
        assert_eq!(d["behavior"], "allow");
        let p = &d["updatedPermissions"][0];
        assert_eq!(p["type"], "addRules");
        assert_eq!(p["destination"], "localSettings");
        assert_eq!(p["behavior"], "allow");
        assert_eq!(p["rules"][0]["toolName"], "Bash");
        assert_eq!(p["rules"][0]["ruleContent"], "npm test");
        // Anything but one whole Bash line: allowed once, no rule.
        for (tool, input) in [
            ("Write", serde_json::json!({ "file_path": "a.rs" })),
            ("Bash", serde_json::json!({ "command": "echo a\nrm -rf b" })),
            ("Bash", serde_json::json!({})),
        ] {
            assert_eq!(
                decision_json("always", tool, &input).unwrap(),
                r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#
            );
        }
    }

    #[test]
    fn decision_json_matches_the_documented_shape() {
        assert_eq!(
            decision_json("allow", "Bash", &serde_json::Value::Null).unwrap(),
            r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#
        );
        assert_eq!(
            decision_json("deny", "Bash", &serde_json::Value::Null).unwrap(),
            r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"deny","message":"Denied from ASTRA"}}}"#
        );
    }

    #[test]
    fn arguments_and_events_are_read_like_the_installed_hooks_write_them() {
        let args = |list: &[&str]| Args::parse(list.iter().map(|s| s.to_string()));
        let codex = args(&["--agent", "codex", "PermissionRequest"]);
        assert_eq!(
            (codex.agent.as_str(), codex.event.as_str(), codex.ask),
            ("codex", "PermissionRequest", false)
        );
        let ask = args(&["--ask", "PreToolUse"]);
        assert!(ask.ask && ask.agent.is_empty());

        // Cursor's command names no event: it comes from the JSON.
        let cursor = args(&["--agent", "cursor"]);
        let ev = read_event(br#"{"hook_event_name":"beforeSubmitPrompt","prompt":"hi"}"#.to_vec(), &cursor).unwrap();
        assert_eq!((ev.agent.as_str(), ev.event.as_str()), ("cursor", "beforeSubmitPrompt"));
        assert!(ev.line.contains(r#""astra_agent":"cursor""#) && ev.line.ends_with('\n'));

        // A BOM is tolerated; anything that is not a JSON object is not an event.
        let bom = [&[0xEF, 0xBB, 0xBF][..], br#"{"hook_event_name":"Stop"}"#].concat();
        assert_eq!(read_event(bom, &args(&[])).unwrap().event, "Stop");
        assert!(read_event(b"not json".to_vec(), &cursor).is_none());
        assert!(read_event(b"[1,2]".to_vec(), &cursor).is_none());

        // --ask only takes Claude's question tool.
        let other = br#"{"hook_event_name":"PreToolUse","tool_name":"Bash"}"#.to_vec();
        assert!(read_event(other, &ask).is_none());
    }

    #[test]
    fn anything_unrecognised_prints_nothing() {
        assert!(decision_json("", "Bash", &serde_json::Value::Null).is_none());
        assert!(decision_json("maybe", "Bash", &serde_json::Value::Null).is_none());
        assert!(decision_json(r#"{"permissionDecision":"allow"}"#, "Bash", &serde_json::Value::Null).is_none());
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
