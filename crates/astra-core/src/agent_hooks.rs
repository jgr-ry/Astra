//! Installing ASTRA's relay into a coding agent's hook settings: Claude Code
//! (`~/.claude/settings.json`), Codex (`~/.codex/hooks.json`) and Cursor
//! (`~/.cursor/hooks.json`).
//!
//! The rule is strict: read the file, show the exact
//! diff, and write only after an explicit confirmation of *that* diff (its
//! fingerprint), with a dated backup first, merging without touching anybody
//! else's hooks or settings. Uninstall removes ASTRA's entries and nothing else.
//!
//! Claude Code runs hook commands through Git Bash on Windows, so its command is
//! the quoted relay path in forward slashes. Codex gets the same in `command`
//! plus a plain Windows path in `commandWindows`; Cursor gets a plain path.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// The agents whose hooks ASTRA can install.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tool {
    Claude,
    Codex,
    Cursor,
}

impl Tool {
    /// The `--agent` tag the relay adds (Claude Code has none).
    pub fn agent(self) -> Option<&'static str> {
        match self {
            Tool::Claude => None,
            Tool::Codex => Some("codex"),
            Tool::Cursor => Some("cursor"),
        }
    }
}

/// Claude Code: every event ASTRA reacts to, with its timeout in seconds.
/// PermissionRequest waits for a human: the decision timeout plus margin.
pub const HOOK_EVENTS: &[(&str, u64)] = &[
    ("SessionStart", 10),
    ("SessionEnd", 10),
    ("UserPromptSubmit", 10),
    ("PreToolUse", 10),
    ("PostToolUse", 10),
    ("PostToolUseFailure", 10),
    ("PermissionRequest", 120),
    ("Notification", 10),
    ("Stop", 10),
    ("StopFailure", 10),
    ("SubagentStart", 10),
    ("SubagentStop", 10),
];

/// Claude Code asks its multiple-choice questions with this tool; a dedicated
/// PreToolUse hook (`--ask`) lets them be answered from the drop.
pub const ASK_TOOL: &str = "AskUserQuestion";
/// How long that hook may wait for an answer (the relay gives up at 125 s).
pub const ASK_TIMEOUT_SECS: u64 = 130;

/// Codex: the same protocol as Claude Code (https://developers.openai.com/codex/hooks).
pub const CODEX_EVENTS: &[(&str, u64)] = &[
    ("SessionStart", 10),
    ("SessionEnd", 10),
    ("UserPromptSubmit", 10),
    ("PreToolUse", 10),
    ("PostToolUse", 10),
    ("PermissionRequest", 120),
    ("Stop", 10),
    ("SubagentStart", 10),
    ("SubagentStop", 10),
];

/// Cursor: only hooks that never gate anything (https://cursor.com/docs/agent/hooks).
/// `beforeSubmitPrompt` is the exception and the relay always answers it with
/// "continue"; Cursor's own permissions stay in Cursor.
pub const CURSOR_EVENTS: &[(&str, u64)] = &[
    ("sessionStart", 10),
    ("sessionEnd", 10),
    ("beforeSubmitPrompt", 10),
    ("postToolUse", 10),
    ("postToolUseFailure", 10),
    ("afterFileEdit", 10),
    ("afterAgentResponse", 10),
    ("subagentStop", 10),
    ("stop", 10),
];

/// Identifies an ASTRA entry inside a hooks file.
const MARKER: &str = "astra-hook";
/// Largest LCS table for the preview diff (cells), about 2 MB of usize.
const MAX_DIFF_CELLS: usize = 250_000;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HookStatus {
    pub tool: Tool,
    /// ASTRA's hooks are in the file.
    pub installed: bool,
    /// They point at the relay this ASTRA installed (not an old path) and
    /// include every hook this version needs.
    pub current: bool,
    pub settings_path: String,
    pub hook_path: String,
    /// The relay exists where the hooks point.
    pub hook_ready: bool,
    /// The file could not be read or parsed (shown, never overwritten).
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HookPreview {
    pub tool: Tool,
    pub install: bool,
    pub diff: String,
    pub changed: bool,
    pub backup: String,
    pub settings_path: String,
    /// The bytes this diff was computed from; handed back to [`write`] so only
    /// what the user actually looked at is ever applied.
    pub fingerprint: String,
}

/// `~/.claude/settings.json` under `home`.
pub fn settings_path(home: &Path) -> PathBuf {
    config_path(Tool::Claude, home)
}

/// Where each agent keeps its user-level hooks.
pub fn config_path(tool: Tool, home: &Path) -> PathBuf {
    match tool {
        Tool::Claude => home.join(".claude").join("settings.json"),
        Tool::Codex => home.join(".codex").join("hooks.json"),
        Tool::Cursor => home.join(".cursor").join("hooks.json"),
    }
}

/// Reads the file. Only "the file is not there" means "start from nothing":
/// a lock, a permission problem or JSON we cannot parse is an error, because
/// treating unreadable settings as empty and writing that back would wipe them.
fn read_settings(path: &Path) -> Result<Value, String> {
    match std::fs::read(path) {
        Ok(bytes) => parse_settings(&bytes, &path.display().to_string()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(err) => Err(format!("{}: {err}", path.display())),
    }
}

fn parse_settings(bytes: &[u8], path: &str) -> Result<Value, String> {
    // PowerShell writes a UTF-8 BOM with `Set-Content -Encoding utf8`.
    let text = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if text.iter().all(u8::is_ascii_whitespace) {
        return Ok(json!({}));
    }
    match serde_json::from_slice::<Value>(text) {
        Ok(v) if v.is_object() && v.get("hooks").is_none_or(Value::is_object) => Ok(v),
        Ok(v) if v.is_object() => Err(format!("{path}: \"hooks\" is not an object")),
        Ok(_) => Err(format!("{path}: not a JSON object")),
        Err(err) => Err(format!("{path}: invalid JSON ({err})")),
    }
}

/// Claude Code's (and Codex's portable) command: the quoted relay path in
/// forward slashes, then the arguments.
pub fn hook_command(hook_exe: &Path, args: &str) -> String {
    // Inside bash's double quotes `$`, a backquote and `"` still mean
    // something (a user name like "Jo$e"): escaped.
    let exe = hook_exe
        .to_string_lossy()
        .replace('\\', "/")
        .replace('"', "\\\"")
        .replace('$', "\\$")
        .replace('`', "\\`");
    if args.is_empty() {
        format!("\"{exe}\"")
    } else {
        format!("\"{exe}\" {args}")
    }
}

/// A command for a shell that is cmd or PowerShell on Windows (Codex's
/// `commandWindows`, Cursor): the path always in double quotes, which both
/// shells take, so a user name with `&`, `(`, `)`, `;`, `^` or `%` (all legal
/// in Windows) does not cut the command in two and leave the agent without
/// its hook.
pub fn plain_command(hook_exe: &Path, args: &str) -> String {
    let exe = format!("\"{}\"", hook_exe.to_string_lossy());
    if args.is_empty() {
        exe
    } else {
        format!("{exe} {args}")
    }
}

fn commands(tool: Tool, entry: &Value) -> Vec<&str> {
    match tool {
        Tool::Cursor => entry.get("command").and_then(Value::as_str).into_iter().collect(),
        Tool::Claude | Tool::Codex => entry
            .get("hooks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .flat_map(|h| {
                ["command", "commandWindows"]
                    .into_iter()
                    .filter_map(|k| h.get(k).and_then(Value::as_str))
            })
            .collect(),
    }
}

/// Is this command ASTRA's relay? Its program (the first word, quoted or not)
/// must be a file named `astra-hook` / `astra-hook.exe` — a user's own
/// `~/bin/astra-hooks/notify.sh` or `echo astra-hook` is not ours.
pub fn command_is_ours(command: &str) -> bool {
    let c = command.trim_start();
    let program = match c.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(""),
        None => c.split_whitespace().next().unwrap_or(""),
    };
    let name = program.rsplit(['/', '\\']).next().unwrap_or("");
    name.eq_ignore_ascii_case(MARKER) || name.eq_ignore_ascii_case(&format!("{MARKER}.exe"))
}

fn hook_is_ours(hook: &Value) -> bool {
    ["command", "commandWindows"]
        .iter()
        .filter_map(|k| hook.get(*k).and_then(Value::as_str))
        .any(command_is_ours)
}

fn entry_is_ours(tool: Tool, entry: &Value) -> bool {
    commands(tool, entry).into_iter().any(command_is_ours)
}

/// The entry without ASTRA's hooks: `None` when nothing of the user's is left.
/// A group can hold the user's hooks next to ours (Claude Code's `/hooks` adds
/// to an existing group): only ours go.
fn entry_without_ours(tool: Tool, entry: &Value) -> Option<Value> {
    if !entry_is_ours(tool, entry) {
        return Some(entry.clone());
    }
    match tool {
        Tool::Cursor => None,
        Tool::Claude | Tool::Codex => {
            let mut e = entry.clone();
            let kept: Vec<Value> = e
                .get("hooks")
                .and_then(Value::as_array)
                .map(|hs| hs.iter().filter(|h| !hook_is_ours(h)).cloned().collect())
                .unwrap_or_default();
            if kept.is_empty() {
                return None;
            }
            e["hooks"] = Value::Array(kept);
            Some(e)
        }
    }
}

fn all_entries(settings: &Value) -> impl Iterator<Item = &Value> {
    settings
        .get("hooks")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|h| h.values())
        .filter_map(Value::as_array)
        .flatten()
}

/// ASTRA's entries for `tool`: (event, entry) in the order they are written.
fn our_entries(tool: Tool, hook_exe: &Path, status_message: &str) -> Vec<(&'static str, Value)> {
    match tool {
        Tool::Claude => {
            let mut out: Vec<(&'static str, Value)> = HOOK_EVENTS
                .iter()
                .map(|(event, timeout)| {
                    (
                        *event,
                        json!({ "hooks": [{ "type": "command", "command": hook_command(hook_exe, event), "timeout": timeout }] }),
                    )
                })
                .collect();
            out.push((
                "PreToolUse",
                json!({
                    "matcher": ASK_TOOL,
                    "hooks": [{ "type": "command", "command": hook_command(hook_exe, "--ask PreToolUse"), "timeout": ASK_TIMEOUT_SECS }]
                }),
            ));
            out
        }
        Tool::Codex => CODEX_EVENTS
            .iter()
            .map(|(event, timeout)| {
                let args = format!("--agent codex {event}");
                let mut hook = json!({
                    "type": "command",
                    "command": hook_command(hook_exe, &args),
                    "commandWindows": plain_command(hook_exe, &args),
                    "timeout": timeout,
                });
                if *event == "PermissionRequest" && !status_message.is_empty() {
                    hook["statusMessage"] = json!(status_message);
                }
                (*event, json!({ "hooks": [hook] }))
            })
            .collect(),
        Tool::Cursor => CURSOR_EVENTS
            .iter()
            .map(|(event, timeout)| {
                let command = if cfg!(windows) {
                    plain_command(hook_exe, "--agent cursor")
                } else {
                    hook_command(hook_exe, "--agent cursor")
                };
                (*event, json!({ "command": command, "timeout": timeout }))
            })
            .collect(),
    }
}

/// The file with ASTRA's hooks added (replacing older ones of ours); nothing
/// else touched. `status_message` is what Codex shows while it waits.
pub fn merged(tool: Tool, existing: &Value, hook_exe: &Path, status_message: &str) -> Value {
    let mut root = without_ours(tool, existing).as_object().cloned().unwrap_or_default();
    let mut hooks = root.get("hooks").and_then(Value::as_object).cloned().unwrap_or_else(Map::new);
    for (event, entry) in our_entries(tool, hook_exe, status_message) {
        let list = hooks.entry(event.to_string()).or_insert_with(|| Value::Array(Vec::new()));
        if let Some(list) = list.as_array_mut() {
            list.push(entry);
        }
    }
    root.insert("hooks".into(), Value::Object(hooks));
    if tool == Tool::Cursor && !root.contains_key("version") {
        root.insert("version".into(), json!(1));
    }
    Value::Object(root)
}

/// The file with every ASTRA entry removed, and nothing else changed.
pub fn without_ours(tool: Tool, existing: &Value) -> Value {
    let mut root = existing.as_object().cloned().unwrap_or_default();
    let Some(hooks) = root.get("hooks").and_then(Value::as_object).cloned() else {
        return Value::Object(root);
    };
    let mut out = Map::new();
    for (event, value) in hooks {
        match value.as_array() {
            Some(list) => {
                let kept: Vec<Value> = list.iter().filter_map(|e| entry_without_ours(tool, e)).collect();
                if !kept.is_empty() {
                    out.insert(event, Value::Array(kept));
                }
            }
            None => {
                out.insert(event, value);
            }
        }
    }
    if out.is_empty() {
        // shift_remove: keep the user's keys in their order (remove would swap
        // the last one into this place).
        root.shift_remove("hooks");
    } else {
        root.insert("hooks".into(), Value::Object(out));
    }
    Value::Object(root)
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

/// FNV-1a of the file's bytes: "is this still the file I showed the user?"
pub fn fingerprint(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// `YYYYMMDD-HHMMSS` (UTC) for `unix_secs`, without a date library.
pub fn stamp(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let secs = unix_secs % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}{m:02}{d:02}-{:02}{:02}{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

fn backup_path(path: &Path, unix_secs: u64) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    path.with_file_name(format!("{name}.bak-{}", stamp(unix_secs)))
}

pub fn status(tool: Tool, path: &Path, hook_exe: &Path) -> HookStatus {
    let (current, problem) = match read_settings(path) {
        Ok(v) => (v, None),
        Err(e) => (json!({}), Some(e)),
    };
    let installed = all_entries(&current).any(|e| entry_is_ours(tool, e));
    // Current = exactly what this ASTRA would write (same relay path, every
    // hook it needs). Codex's status message is not compared.
    let expected = merged(tool, &current, hook_exe, "");
    let strip = |v: &Value| {
        let mut v = v.clone();
        strip_status_messages(&mut v);
        v
    };
    HookStatus {
        tool,
        installed,
        current: installed && strip(&expected) == strip(&current),
        settings_path: path.display().to_string(),
        hook_path: hook_exe.display().to_string(),
        hook_ready: hook_exe.exists(),
        problem,
    }
}

fn strip_status_messages(v: &mut Value) {
    match v {
        Value::Object(map) => {
            map.remove("statusMessage");
            map.values_mut().for_each(strip_status_messages);
        }
        Value::Array(items) => items.iter_mut().for_each(strip_status_messages),
        _ => {}
    }
}

fn planned(tool: Tool, current: &Value, hook_exe: &Path, install: bool, status_message: &str) -> Value {
    if install {
        merged(tool, current, hook_exe, status_message)
    } else {
        without_ours(tool, current)
    }
}

pub fn preview(
    tool: Tool,
    path: &Path,
    hook_exe: &Path,
    install: bool,
    status_message: &str,
    unix_secs: u64,
) -> Result<HookPreview, String> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(err) => return Err(format!("{}: {err}", path.display())),
    };
    let current = parse_settings(&bytes, &path.display().to_string())?;
    let next = planned(tool, &current, hook_exe, install, status_message);
    let diff = unified_diff(&pretty(&current), &pretty(&next));
    Ok(HookPreview {
        tool,
        install,
        changed: current != next,
        diff,
        backup: backup_path(path, unix_secs).display().to_string(),
        settings_path: path.display().to_string(),
        fingerprint: fingerprint(&bytes),
    })
}

/// Writes the merged (or cleaned) file after a dated backup, if it is still
/// exactly the one previewed. Returns the backup's path ("" if there was no
/// file to back up).
pub fn write(
    tool: Tool,
    path: &Path,
    hook_exe: &Path,
    install: bool,
    status_message: &str,
    fingerprint: &str,
    unix_secs: u64,
) -> Result<String, String> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;

    // A dotfiles manager may keep the file elsewhere behind a symlink: write
    // the real file, so the link stays a link.
    let is_link = std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    let target = if is_link {
        std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else {
        path.to_path_buf()
    };
    let path = target.as_path();

    // Read once, before the backup: what is checked is what is merged, and an
    // unreadable file aborts before anything is touched.
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(err) => return Err(format!("{}: {err}", path.display())),
    };
    if self::fingerprint(&bytes) != fingerprint {
        return Err("changed".into());
    }
    let current = parse_settings(&bytes, &path.display().to_string())?;

    let backup = if path.exists() {
        let b = backup_path(path, unix_secs);
        std::fs::copy(path, &b).map_err(|e| format!("backup: {e}"))?;
        b.display().to_string()
    } else {
        String::new()
    };

    let next = planned(tool, &current, hook_exe, install, status_message);
    let mut text = pretty(&next);
    text.push('\n');

    // Beside the target, then rename over it: a crash or a full disk leaves the
    // original intact rather than half a file.
    let temp = path.with_extension(format!("json.astra-{}", std::process::id()));
    let written = std::fs::write(&temp, text.as_bytes()).and_then(|_| {
        // The same permissions as the file it replaces (settings.json may hold
        // tokens and be private).
        if let Ok(meta) = std::fs::metadata(path) {
            std::fs::set_permissions(&temp, meta.permissions())?;
        }
        std::fs::rename(&temp, path)
    });
    if let Err(err) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("write: {err}"));
    }
    Ok(backup)
}

/// A short unified-style diff (LCS) with three lines of context. settings.json
/// is small, so the plain O(n·m) algorithm is the honest choice.
pub fn unified_diff(before: &str, after: &str) -> String {
    let all_a: Vec<&str> = before.lines().collect();
    let all_b: Vec<&str> = after.lines().collect();
    // Lines both share at the start and the end need no table: a long
    // settings.json with a small change stays cheap.
    let head = all_a.iter().zip(&all_b).take_while(|(x, y)| x == y).count();
    let tail = all_a[head..]
        .iter()
        .rev()
        .zip(all_b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let a = &all_a[head..all_a.len() - tail];
    let b = &all_b[head..all_b.len() - tail];
    let (n, m) = (a.len(), b.len());
    // Past this the table would be too big to be worth it: all out, all in.
    if n.saturating_mul(m) > MAX_DIFF_CELLS {
        let mut out: Vec<String> = all_a[..head].iter().map(|l| format!("  {l}")).collect();
        out.extend(a.iter().map(|l| format!("- {l}")));
        out.extend(b.iter().map(|l| format!("+ {l}")));
        out.extend(all_a[all_a.len() - tail..].iter().map(|l| format!("  {l}")));
        return with_context(out);
    }
    let mut lcs = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let mut out: Vec<String> = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push(format!("  {}", a[i]));
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            out.push(format!("- {}", a[i]));
            i += 1;
        } else {
            out.push(format!("+ {}", b[j]));
            j += 1;
        }
    }
    out.extend(a[i..].iter().map(|l| format!("- {l}")));
    out.extend(b[j..].iter().map(|l| format!("+ {l}")));
    let mut full: Vec<String> = all_a[..head].iter().map(|l| format!("  {l}")).collect();
    full.extend(out);
    full.extend(all_a[all_a.len() - tail..].iter().map(|l| format!("  {l}")));
    with_context(full)
}

/// Keeps the changed lines and three lines around each; "…" for the rest.
fn with_context(out: Vec<String>) -> String {
    let changed: Vec<usize> = out
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with('+') || l.starts_with('-'))
        .map(|(i, _)| i)
        .collect();
    if changed.is_empty() {
        return String::new();
    }
    let mut keep = vec![false; out.len()];
    for idx in changed {
        let end = (idx + 4).min(out.len());
        keep[idx.saturating_sub(3)..end].fill(true);
    }
    let mut result = String::new();
    let mut gap = false;
    for (idx, line) in out.iter().enumerate() {
        if keep[idx] {
            result.push_str(line);
            result.push('\n');
            gap = false;
        } else if !gap {
            result.push_str("  …\n");
            gap = true;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHERE: &str = "settings.json";

    fn exe() -> PathBuf {
        PathBuf::from(r"C:\Users\me\AppData\Local\ASTRA\bin\astra-hook.exe")
    }

    #[test]
    fn commands_suit_each_shell() {
        assert_eq!(
            hook_command(&exe(), "Stop"),
            "\"C:/Users/me/AppData/Local/ASTRA/bin/astra-hook.exe\" Stop"
        );
        assert_eq!(
            plain_command(&exe(), "--agent cursor"),
            "\"C:\\Users\\me\\AppData\\Local\\ASTRA\\bin\\astra-hook.exe\" --agent cursor"
        );
        let spaced = PathBuf::from(r"C:\Users\Ana María\bin\astra-hook.exe");
        assert_eq!(plain_command(&spaced, "x"), "\"C:\\Users\\Ana María\\bin\\astra-hook.exe\" x");
        // "&" would end the command in cmd and PowerShell; quoted, it is a path.
        let odd = PathBuf::from(r"C:\Users\Ana&Co\bin\astra-hook.exe");
        assert_eq!(plain_command(&odd, ""), "\"C:\\Users\\Ana&Co\\bin\\astra-hook.exe\"");
        assert!(command_is_ours(&plain_command(&odd, "--agent cursor")));
    }

    #[test]
    fn a_bom_is_stripped_and_bad_content_is_an_error_never_empty() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(br#"{"model":"opus"}"#);
        assert_eq!(parse_settings(&bytes, WHERE).unwrap()["model"], "opus");
        for bad in [&b"{ not json"[..], &b"[1,2]"[..], &b"\"s\""[..], &br#"{"hooks":[]}"#[..]] {
            assert!(parse_settings(bad, WHERE).is_err());
        }
        assert_eq!(parse_settings(b"  \n", WHERE).unwrap(), json!({}));
    }

    #[test]
    fn claude_merging_keeps_everything_else_and_removing_restores_it() {
        let existing = json!({
            "model": "claude-opus-5",
            "env": { "X": "1" },
            "hooks": {
                "PreToolUse": [{ "hooks": [{ "type": "command", "command": "someone-elses-tool.exe" }] }],
                "Other": [{ "hooks": [{ "type": "command", "command": "keep-me.exe" }] }]
            }
        });
        let after = merged(Tool::Claude, &existing, &exe(), "");
        assert_eq!(after["model"], "claude-opus-5");
        assert_eq!(after["env"]["X"], "1");
        let pre = after["hooks"]["PreToolUse"].as_array().unwrap();
        assert!(pre.iter().any(|e| e.to_string().contains("someone-elses-tool.exe")));
        assert!(pre.iter().any(|e| entry_is_ours(Tool::Claude, e)));
        // The question hook: only for AskUserQuestion, waiting long enough.
        let ask = pre.iter().find(|e| e["matcher"] == ASK_TOOL).unwrap();
        assert!(ask["hooks"][0]["command"].as_str().unwrap().ends_with("--ask PreToolUse"));
        assert_eq!(after["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"], 120);
        // Installing twice does not duplicate.
        assert_eq!(merged(Tool::Claude, &after, &exe(), ""), after);
        assert_eq!(without_ours(Tool::Claude, &after), existing);
    }

    #[test]
    fn codex_gets_both_commands_and_a_status_message_while_it_waits() {
        let existing = json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "notify.sh" }] }] } });
        let after = merged(Tool::Codex, &existing, &exe(), "Waiting in ASTRA");
        let perm = &after["hooks"]["PermissionRequest"][0]["hooks"][0];
        assert_eq!(perm["timeout"], 120);
        assert_eq!(perm["statusMessage"], "Waiting in ASTRA");
        assert!(perm["command"].as_str().unwrap().contains("--agent codex PermissionRequest"));
        assert!(perm["commandWindows"].as_str().unwrap().starts_with("\"C:\\Users"));
        assert_eq!(after["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(without_ours(Tool::Codex, &after), existing);
    }

    #[test]
    fn cursor_only_gets_hooks_that_never_gate_and_a_version() {
        let after = merged(Tool::Cursor, &json!({}), &exe(), "");
        assert_eq!(after["version"], 1);
        for gate in [
            "beforeShellExecution",
            "beforeMCPExecution",
            "beforeReadFile",
            "preToolUse",
            "subagentStart",
        ] {
            assert!(after["hooks"].get(gate).is_none(), "{gate}");
        }
        let edit = &after["hooks"]["afterFileEdit"][0];
        assert!(edit["command"].as_str().unwrap().contains("--agent cursor"));
        // Someone else's Cursor hooks stay.
        let theirs = json!({ "version": 1, "hooks": { "stop": [{ "command": "./audit.sh" }] } });
        let both = merged(Tool::Cursor, &theirs, &exe(), "");
        assert_eq!(both["hooks"]["stop"].as_array().unwrap().len(), 2);
        assert_eq!(without_ours(Tool::Cursor, &both), theirs);
    }

    #[test]
    fn stamps_are_utc_calendar_dates() {
        assert_eq!(stamp(0), "19700101-000000");
        assert_eq!(stamp(1_791_158_400 + 3_661), "20261005-010101");
        assert_eq!(stamp(951_782_400), "20000229-000000");
    }

    #[test]
    fn install_backs_up_preserves_refuses_a_changed_file_and_uninstalls() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let path = settings_path(home);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = br#"{"model":"opus","hooks":{"PreToolUse":[{"hooks":[{"type":"command","command":"other.exe"}]}]}}"#;
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(original);
        std::fs::write(&path, &bytes).unwrap();
        let relay = home.join("astra-hook.exe");
        std::fs::write(&relay, b"x").unwrap();
        let c = Tool::Claude;

        let st = status(c, &path, &relay);
        assert!(!st.installed && st.hook_ready && st.problem.is_none());

        let plan = preview(c, &path, &relay, true, "", 100).unwrap();
        assert!(plan.changed && plan.diff.contains("astra-hook"));
        let backup = write(c, &path, &relay, true, "", &plan.fingerprint, 100).unwrap();
        assert!(backup.ends_with("settings.json.bak-19700101-000140"));
        assert_eq!(std::fs::read(&backup).unwrap(), bytes);
        let st = status(c, &path, &relay);
        assert!(st.installed && st.current);
        let after: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(after["model"], "opus");

        // An older install without the question hook is installed but not current.
        let mut old = after.clone();
        let pre = old["hooks"]["PreToolUse"].as_array_mut().unwrap();
        pre.retain(|e| e["matcher"] != ASK_TOOL);
        std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
        let st = status(c, &path, &relay);
        assert!(st.installed && !st.current);

        // Changed since the preview: refused, left alone.
        let stale = preview(c, &path, &relay, false, "", 200).unwrap();
        std::fs::write(&path, br#"{"model":"edited"}"#).unwrap();
        assert_eq!(
            write(c, &path, &relay, false, "", &stale.fingerprint, 200).unwrap_err(),
            "changed"
        );
        assert!(std::fs::read_to_string(&path).unwrap().contains("edited"));

        // Unparseable: refused before anything is written.
        std::fs::write(&path, b"{ broken").unwrap();
        assert!(preview(c, &path, &relay, true, "", 300).is_err());
        assert!(status(c, &path, &relay).problem.is_some());
        assert_eq!(std::fs::read(&path).unwrap(), b"{ broken");

        // No file at all: install creates it, no backup.
        std::fs::remove_file(&path).unwrap();
        let plan = preview(c, &path, &relay, true, "", 400).unwrap();
        assert_eq!(write(c, &path, &relay, true, "", &plan.fingerprint, 400).unwrap(), "");
        let plan = preview(c, &path, &relay, false, "", 500).unwrap();
        write(c, &path, &relay, false, "", &plan.fingerprint, 500).unwrap();
        assert!(!status(c, &path, &relay).installed);
    }

    #[test]
    fn codex_and_cursor_files_install_and_report_current() {
        let dir = tempfile::tempdir().unwrap();
        let relay = dir.path().join("astra-hook.exe");
        std::fs::write(&relay, b"x").unwrap();
        for tool in [Tool::Codex, Tool::Cursor] {
            let path = config_path(tool, dir.path());
            let plan = preview(tool, &path, &relay, true, "Waiting", 100).unwrap();
            write(tool, &path, &relay, true, "Waiting", &plan.fingerprint, 100).unwrap();
            let st = status(tool, &path, &relay);
            assert!(st.installed && st.current, "{tool:?}");
        }
    }

    #[test]
    fn only_the_relay_itself_counts_as_ours() {
        for ours in [
            "\"C:/Users/me/AppData/Local/ASTRA/bin/astra-hook.exe\" Stop",
            r"C:\Users\me\bin\ASTRA-HOOK.EXE --agent cursor",
            "/home/ana/.local/share/astra/bin/astra-hook --ask PreToolUse",
        ] {
            assert!(command_is_ours(ours), "{ours}");
        }
        for theirs in [
            "/home/ana/bin/astra-hooks/notify.sh",
            "echo astra-hook",
            "\"C:/tools/my-astra-hook-wrapper.cmd\" x",
            "",
        ] {
            assert!(!command_is_ours(theirs), "{theirs}");
        }
    }

    #[test]
    fn a_users_hook_in_the_same_group_as_ours_survives() {
        let ours = hook_command(&exe(), "Stop");
        let existing = json!({
            "hooks": { "Stop": [{ "hooks": [
                { "type": "command", "command": ours },
                { "type": "command", "command": "notify.sh" }
            ] }] }
        });
        let cleaned = without_ours(Tool::Claude, &existing);
        assert_eq!(
            cleaned["hooks"]["Stop"][0]["hooks"],
            json!([{ "type": "command", "command": "notify.sh" }])
        );
        // Installing again moves ours to a group of its own and keeps theirs.
        let merged = merged(Tool::Claude, &existing, &exe(), "");
        let stop = merged["hooks"]["Stop"].as_array().unwrap();
        assert!(stop.iter().any(|g| g["hooks"][0]["command"] == "notify.sh"));
        assert!(stop.iter().any(|g| g["hooks"][0]["command"] == json!(ours)));
    }

    #[test]
    fn removing_keeps_the_users_key_order() {
        let existing: Value = serde_json::from_str(
            r#"{"a":1,"hooks":{"Stop":[{"hooks":[{"type":"command","command":"astra-hook Stop"}]}]},"b":2,"z":3}"#,
        )
        .unwrap();
        let cleaned = without_ours(Tool::Claude, &existing);
        let keys: Vec<&String> = cleaned.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["a", "b", "z"]);
    }

    #[test]
    fn a_long_file_with_a_small_change_diffs_quickly_and_correctly() {
        let before: String = (0..20_000).map(|i| format!("line {i}\n")).collect();
        let after = before.replace("line 10000\n", "line 10000 changed\n");
        let start = std::time::Instant::now();
        let d = unified_diff(&before, &after);
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
        assert!(d.contains("- line 10000\n") && d.contains("+ line 10000 changed\n"));
        assert!(d.contains("  line 9999") && d.contains("  line 10001"));
        assert!(!d.contains("line 5000\n"));
        assert_eq!(unified_diff("a\nb\n", "a\nb\n"), "");
    }

    #[cfg(unix)]
    #[test]
    fn writing_keeps_a_symlink_a_symlink_and_the_files_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("astra-hooks-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("dotfiles")).unwrap();
        let real = dir.join("dotfiles").join("settings.json");
        std::fs::write(&real, br#"{"env":{"TOKEN":"x"}}"#).unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.join("settings.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let fp = fingerprint(&std::fs::read(&link).unwrap());
        write(Tool::Claude, &link, &exe(), true, "", &fp, 0).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        let text = std::fs::read_to_string(&real).unwrap();
        assert!(text.contains("astra-hook") && text.contains("TOKEN"));
        assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_relay_path_with_shell_characters_stays_one_word_for_bash() {
        let odd = Path::new(r#"C:\Users\Jo$e `x` "q"\AppData\Local\ASTRA\bin\astra-hook.exe"#);
        assert_eq!(
            hook_command(odd, "Stop"),
            r#""C:/Users/Jo\$e \`x\` \"q\"/AppData/Local/ASTRA/bin/astra-hook.exe" Stop"#
        );
        // An ordinary path is written as before (installed hooks still match).
        assert_eq!(
            hook_command(Path::new(r"C:\Users\Jose\astra-hook.exe"), ""),
            "\"C:/Users/Jose/astra-hook.exe\""
        );
    }
}
