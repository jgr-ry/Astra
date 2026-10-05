//! Installing ASTRA's relay into Claude Code's `~/.claude/settings.json`.
//!
//! Adapted from Coucou's `src-tauri/src/hooks.rs` (MIT, © 2026 Louis Raillé).
//! The rule is strict: read the file, show the exact diff, and write only after
//! an explicit confirmation of *that* diff (its fingerprint), with a dated
//! backup first, merging without touching anybody else's hooks or settings.
//! Uninstall removes ASTRA's entries and nothing else.
//!
//! The hook command is only the quoted relay path in forward slashes plus the
//! event name: on Windows Claude Code runs hook commands through Git Bash, and
//! anything with PowerShell or cmd syntax in it breaks.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Map, Value};

/// Every event ASTRA reacts to, with the timeout written to settings.json.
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

/// Identifies an ASTRA entry inside settings.json.
const MARKER: &str = "astra-hook";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HookStatus {
    /// ASTRA's hooks are in settings.json.
    pub installed: bool,
    /// They point at the relay this ASTRA installed (not an old path).
    pub current: bool,
    pub settings_path: String,
    pub hook_path: String,
    /// The relay exists where the hooks point.
    pub hook_ready: bool,
    /// settings.json could not be read or parsed (shown, never overwritten).
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HookPreview {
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
    home.join(".claude").join("settings.json")
}

/// Reads settings.json. Only "the file is not there" means "start from nothing":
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
        Ok(v) if v.is_object() => Ok(v),
        Ok(_) => Err(format!("{path}: not a JSON object")),
        Err(err) => Err(format!("{path}: invalid JSON ({err})")),
    }
}

pub fn hook_command(hook_exe: &Path, event: &str) -> String {
    let exe = hook_exe.to_string_lossy().replace('\\', "/");
    format!("\"{exe}\" {event}")
}

fn commands(entry: &Value) -> impl Iterator<Item = &str> {
    entry
        .get("hooks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|h| h.get("command").and_then(Value::as_str))
}

fn entry_is_ours(entry: &Value) -> bool {
    commands(entry).any(|c| c.contains(MARKER))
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

/// Settings with ASTRA's hooks added (replacing older ones of ours); nothing
/// else touched.
pub fn merged(existing: &Value, hook_exe: &Path) -> Value {
    let mut root = existing.as_object().cloned().unwrap_or_default();
    let mut hooks = root.get("hooks").and_then(Value::as_object).cloned().unwrap_or_else(Map::new);
    for (event, timeout) in HOOK_EVENTS {
        let mut list = hooks.get(*event).and_then(Value::as_array).cloned().unwrap_or_default();
        list.retain(|entry| !entry_is_ours(entry));
        list.push(json!({
            "hooks": [{
                "type": "command",
                "command": hook_command(hook_exe, event),
                "timeout": timeout,
            }]
        }));
        hooks.insert((*event).to_string(), Value::Array(list));
    }
    root.insert("hooks".into(), Value::Object(hooks));
    Value::Object(root)
}

/// Settings with every ASTRA entry removed, and nothing else changed.
pub fn without_ours(existing: &Value) -> Value {
    let mut root = existing.as_object().cloned().unwrap_or_default();
    let Some(hooks) = root.get("hooks").and_then(Value::as_object).cloned() else {
        return Value::Object(root);
    };
    let mut out = Map::new();
    for (event, value) in hooks {
        match value.as_array() {
            Some(list) => {
                let kept: Vec<Value> = list.iter().filter(|e| !entry_is_ours(e)).cloned().collect();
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
        root.remove("hooks");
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

fn current_fingerprint(path: &Path) -> String {
    fingerprint(&std::fs::read(path).unwrap_or_default())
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
    path.with_file_name(format!("settings.json.bak-{}", stamp(unix_secs)))
}

pub fn status(path: &Path, hook_exe: &Path) -> HookStatus {
    let (current, problem) = match read_settings(path) {
        Ok(v) => (v, None),
        Err(e) => (json!({}), Some(e)),
    };
    let ours: Vec<&str> = all_entries(&current)
        .filter(|e| entry_is_ours(e))
        .flat_map(commands)
        .collect();
    let wanted = hook_command(hook_exe, "");
    HookStatus {
        installed: !ours.is_empty(),
        current: !ours.is_empty() && ours.iter().all(|c| c.starts_with(wanted.trim_end())),
        settings_path: path.display().to_string(),
        hook_path: hook_exe.display().to_string(),
        hook_ready: hook_exe.exists(),
        problem,
    }
}

pub fn preview(path: &Path, hook_exe: &Path, install: bool, unix_secs: u64) -> Result<HookPreview, String> {
    let current = read_settings(path)?;
    let next = if install {
        merged(&current, hook_exe)
    } else {
        without_ours(&current)
    };
    let diff = unified_diff(&pretty(&current), &pretty(&next));
    Ok(HookPreview {
        install,
        changed: current != next,
        diff,
        backup: backup_path(path, unix_secs).display().to_string(),
        settings_path: path.display().to_string(),
        fingerprint: current_fingerprint(path),
    })
}

/// Writes the merged (or cleaned) settings after a dated backup, if the file is
/// still exactly the one previewed. Returns the backup's path ("" if there was
/// no file to back up).
pub fn write(path: &Path, hook_exe: &Path, install: bool, fingerprint: &str, unix_secs: u64) -> Result<String, String> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;

    // Read before the backup: an unreadable file aborts before anything is touched.
    let current = read_settings(path)?;
    if current_fingerprint(path) != fingerprint {
        return Err("changed".into());
    }

    let backup = if path.exists() {
        let b = backup_path(path, unix_secs);
        std::fs::copy(path, &b).map_err(|e| format!("backup: {e}"))?;
        b.display().to_string()
    } else {
        String::new()
    };

    let next = if install {
        merged(&current, hook_exe)
    } else {
        without_ours(&current)
    };
    let mut text = pretty(&next);
    text.push('\n');

    // Beside the target, then rename over it: a crash or a full disk leaves the
    // original intact rather than half a file.
    let temp = path.with_extension(format!("json.astra-{}", std::process::id()));
    if let Err(err) = std::fs::write(&temp, text.as_bytes()).and_then(|_| std::fs::rename(&temp, path)) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("write: {err}"));
    }
    Ok(backup)
}

/// A short unified-style diff (LCS) with three lines of context. settings.json
/// is small, so the plain O(n·m) algorithm is the honest choice.
pub fn unified_diff(before: &str, after: &str) -> String {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();
    let (n, m) = (a.len(), b.len());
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
    fn the_command_is_a_quoted_forward_slash_path_and_the_event() {
        assert_eq!(
            hook_command(&exe(), "Stop"),
            "\"C:/Users/me/AppData/Local/ASTRA/bin/astra-hook.exe\" Stop"
        );
    }

    #[test]
    fn a_bom_is_stripped_and_bad_content_is_an_error_never_empty() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(br#"{"model":"opus"}"#);
        assert_eq!(parse_settings(&bytes, WHERE).unwrap()["model"], "opus");
        for bad in [&b"{ not json"[..], &b"[1,2]"[..], &b"\"s\""[..]] {
            assert!(parse_settings(bad, WHERE).is_err());
        }
        assert_eq!(parse_settings(b"  \n", WHERE).unwrap(), json!({}));
    }

    #[test]
    fn merging_keeps_everything_else_and_removing_restores_it() {
        let existing = json!({
            "model": "claude-opus-5",
            "env": { "X": "1" },
            "hooks": {
                "PreToolUse": [{ "hooks": [{ "type": "command", "command": "someone-elses-tool.exe" }] }],
                "Other": [{ "hooks": [{ "type": "command", "command": "keep-me.exe" }] }]
            }
        });
        let after = merged(&existing, &exe());
        assert_eq!(after["model"], "claude-opus-5");
        assert_eq!(after["env"]["X"], "1");
        let pre = after["hooks"]["PreToolUse"].as_array().unwrap();
        assert!(pre.iter().any(|e| e.to_string().contains("someone-elses-tool.exe")));
        assert!(pre.iter().any(entry_is_ours));
        assert_eq!(after["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"], 120);
        // Installing twice does not duplicate.
        assert_eq!(merged(&after, &exe()), after);
        assert_eq!(without_ours(&after), existing);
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

        let st = status(&path, &relay);
        assert!(!st.installed && st.hook_ready && st.problem.is_none());

        let plan = preview(&path, &relay, true, 100).unwrap();
        assert!(plan.changed && plan.diff.contains("astra-hook"));
        let backup = write(&path, &relay, true, &plan.fingerprint, 100).unwrap();
        assert_eq!(std::fs::read(&backup).unwrap(), bytes);
        let st = status(&path, &relay);
        assert!(st.installed && st.current);
        let after: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(after["model"], "opus");

        // Changed since the preview: refused, left alone.
        let stale = preview(&path, &relay, false, 200).unwrap();
        std::fs::write(&path, br#"{"model":"edited"}"#).unwrap();
        assert_eq!(write(&path, &relay, false, &stale.fingerprint, 200).unwrap_err(), "changed");
        assert!(std::fs::read_to_string(&path).unwrap().contains("edited"));

        // Unparseable: refused before anything is written.
        std::fs::write(&path, b"{ broken").unwrap();
        assert!(preview(&path, &relay, true, 300).is_err());
        assert!(status(&path, &relay).problem.is_some());
        assert_eq!(std::fs::read(&path).unwrap(), b"{ broken");

        // No file at all: install creates it, no backup.
        std::fs::remove_file(&path).unwrap();
        let plan = preview(&path, &relay, true, 400).unwrap();
        assert_eq!(write(&path, &relay, true, &plan.fingerprint, 400).unwrap(), "");
        let plan = preview(&path, &relay, false, 500).unwrap();
        write(&path, &relay, false, &plan.fingerprint, 500).unwrap();
        assert!(!status(&path, &relay).installed);
    }
}
