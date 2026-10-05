//! What an agent changed in a file, read from its hook payload: the file, how
//! many lines went in and out, and the lines themselves (with a little context)
//! so the drop can show the diff live.
//!
//! Sources: Claude Code's `Edit` / `MultiEdit` / `Write`, Codex's `apply_patch`
//! (its patch format: `*** Update File: …` then `+` / `-` / ` ` lines) and
//! Cursor's `afterFileEdit` (`edits: [{ old_string, new_string }]`).

use serde::Serialize;
use serde_json::Value;

/// Lines kept per file change (the counts stay exact).
const MAX_LINES: usize = 160;
/// Characters kept per line.
const MAX_LINE_CHARS: usize = 240;
/// Context lines around each change.
const CONTEXT: usize = 2;
/// Beyond this many cells the line diff is not attempted: everything old is
/// "removed" and everything new "added" (still exact as a count of what was
/// replaced).
const MAX_CELLS: usize = 400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LineKind {
    Add,
    Del,
    Context,
    /// Unchanged lines left out.
    Gap,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiffLine {
    pub kind: LineKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    /// As the agent gave it.
    pub path: String,
    /// The file's name, for the ticker.
    pub file: String,
    pub added: u32,
    pub removed: u32,
    /// A whole file written (its previous content, if any, is not known).
    pub written: bool,
    /// The file was deleted (Codex `*** Delete File:`).
    pub deleted: bool,
    pub lines: Vec<DiffLine>,
    /// Lines were left out, or the agent's payload itself was cut short.
    pub truncated: bool,
}

fn file_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed).to_string()
}

fn clip(line: &str) -> String {
    if line.chars().count() <= MAX_LINE_CHARS {
        line.to_string()
    } else {
        let mut s: String = line.chars().take(MAX_LINE_CHARS - 1).collect();
        s.push('…');
        s
    }
}

/// Line operations turning `a` into `b` (longest common subsequence). Lines
/// both share at the start and the end are taken out first, so a long edit
/// with a small change in it stays a small change.
fn ops<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<(LineKind, &'a str)> {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let mut out: Vec<(LineKind, &str)> = a[..head].iter().map(|l| (LineKind::Context, *l)).collect();
    out.extend(middle_ops(&a[head..a.len() - tail], &b[head..b.len() - tail]));
    out.extend(a[a.len() - tail..].iter().map(|l| (LineKind::Context, *l)));
    out
}

fn middle_ops<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<(LineKind, &'a str)> {
    let (n, m) = (a.len(), b.len());
    if n.saturating_mul(m) > MAX_CELLS {
        let mut out: Vec<(LineKind, &str)> = a.iter().map(|l| (LineKind::Del, *l)).collect();
        out.extend(b.iter().map(|l| (LineKind::Add, *l)));
        return out;
    }
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let mut out = Vec::with_capacity(n + m);
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push((LineKind::Context, a[i]));
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            out.push((LineKind::Del, a[i]));
            i += 1;
        } else {
            out.push((LineKind::Add, b[j]));
            j += 1;
        }
    }
    out.extend(a[i..].iter().map(|l| (LineKind::Del, *l)));
    out.extend(b[j..].iter().map(|l| (LineKind::Add, *l)));
    out
}

/// Keeps the changed lines and `CONTEXT` lines around them; long unchanged
/// stretches become one `Gap`.
fn with_context(all: &[(LineKind, &str)]) -> Vec<DiffLine> {
    let mut keep = vec![false; all.len()];
    for (i, (k, _)) in all.iter().enumerate() {
        if *k != LineKind::Context {
            let end = (i + CONTEXT + 1).min(all.len());
            keep[i.saturating_sub(CONTEXT)..end].fill(true);
        }
    }
    let mut out = Vec::new();
    let mut gap = false;
    for (i, (k, text)) in all.iter().enumerate() {
        if keep[i] {
            out.push(DiffLine {
                kind: *k,
                text: clip(text),
            });
            gap = false;
        } else if !gap {
            out.push(DiffLine {
                kind: LineKind::Gap,
                text: String::new(),
            });
            gap = true;
        }
    }
    out
}

#[derive(Default)]
struct Builder {
    path: String,
    added: u32,
    removed: u32,
    written: bool,
    deleted: bool,
    lines: Vec<DiffLine>,
    truncated: bool,
}

impl Builder {
    fn new(path: &str) -> Builder {
        Builder {
            path: path.to_string(),
            ..Builder::default()
        }
    }

    /// One replacement inside the file.
    fn replace(&mut self, old: &str, new: &str) {
        let a: Vec<&str> = old.lines().collect();
        let b: Vec<&str> = new.lines().collect();
        let all = ops(&a, &b);
        for (k, _) in &all {
            match k {
                LineKind::Add => self.added += 1,
                LineKind::Del => self.removed += 1,
                _ => {}
            }
        }
        if !self.lines.is_empty() {
            self.lines.push(DiffLine {
                kind: LineKind::Gap,
                text: String::new(),
            });
        }
        self.lines.extend(with_context(&all));
    }

    fn line(&mut self, kind: LineKind, text: &str) {
        match kind {
            LineKind::Add => self.added += 1,
            LineKind::Del => self.removed += 1,
            _ => {}
        }
        self.lines.push(DiffLine { kind, text: clip(text) });
    }

    fn finish(mut self, cut: bool) -> Option<FileChange> {
        if self.path.is_empty() || (self.added == 0 && self.removed == 0 && !self.written && !self.deleted) {
            return None;
        }
        if self.lines.len() > MAX_LINES {
            self.lines.truncate(MAX_LINES);
            self.truncated = true;
        }
        Some(FileChange {
            file: file_name(&self.path),
            path: self.path,
            added: self.added,
            removed: self.removed,
            written: self.written,
            deleted: self.deleted,
            lines: self.lines,
            truncated: self.truncated || cut,
        })
    }
}

fn str_field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

/// The patch text of a Codex `apply_patch` call, wherever it put it.
fn patch_text(input: &Value) -> Option<String> {
    let candidate = match input
        .get("command")
        .or_else(|| input.get("patch"))
        .or_else(|| input.get("input"))
    {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"),
        _ => return None,
    };
    candidate.contains("*** Begin Patch").then_some(candidate)
}

/// Codex's patch format: one section per file.
fn parse_patch(patch: &str) -> Vec<Builder> {
    let mut files: Vec<Builder> = Vec::new();
    for raw in patch.lines() {
        if let Some(path) = raw
            .strip_prefix("*** Update File: ")
            .or_else(|| raw.strip_prefix("*** Add File: "))
            .or_else(|| raw.strip_prefix("*** Delete File: "))
        {
            let mut b = Builder::new(path.trim());
            b.written = raw.starts_with("*** Add File: ");
            b.deleted = raw.starts_with("*** Delete File: ");
            files.push(b);
            continue;
        }
        let Some(b) = files.last_mut() else { continue };
        if let Some(to) = raw.strip_prefix("*** Move to: ") {
            // Renamed: the change is shown under the name it now has.
            b.path = to.trim().to_string();
            continue;
        }
        if raw.starts_with("*** ") {
            // "*** End Patch", "*** End of File".
            continue;
        }
        if raw.starts_with("@@") {
            if !b.lines.is_empty() {
                b.lines.push(DiffLine {
                    kind: LineKind::Gap,
                    text: String::new(),
                });
            }
        } else if let Some(t) = raw.strip_prefix('+') {
            b.line(LineKind::Add, t);
        } else if let Some(t) = raw.strip_prefix('-') {
            b.line(LineKind::Del, t);
        } else if let Some(t) = raw.strip_prefix(' ') {
            b.line(LineKind::Context, t);
        }
    }
    files
}

/// The file changes a tool call made, if it is one that edits files.
/// `cut`: the relay had to shorten the payload.
pub fn changes(tool: &str, input: &Value, cut: bool) -> Vec<FileChange> {
    let path = str_field(input, "file_path")
        .or_else(|| str_field(input, "path"))
        .unwrap_or_default();
    let mut out = Vec::new();
    match tool {
        "Edit" | "MultiEdit" | "Write" | "apply_patch" => {}
        _ if patch_text(input).is_some() => {}
        _ => return out,
    }
    if let Some(patch) = patch_text(input) {
        out.extend(parse_patch(&patch).into_iter().filter_map(|b| b.finish(cut)));
        return out;
    }
    let mut b = Builder::new(path);
    if let Some(edits) = input.get("edits").and_then(Value::as_array) {
        for e in edits {
            b.replace(
                str_field(e, "old_string").unwrap_or_default(),
                str_field(e, "new_string").unwrap_or_default(),
            );
        }
    } else if let (Some(old), Some(new)) = (str_field(input, "old_string"), str_field(input, "new_string")) {
        b.replace(old, new);
    } else if let Some(content) = str_field(input, "content") {
        b.written = true;
        for l in content.lines() {
            b.line(LineKind::Add, l);
        }
    }
    out.extend(b.finish(cut));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_edit_counts_only_what_changed_and_keeps_context() {
        let c = changes(
            "Edit",
            &json!({ "file_path": "C:\\dev\\astra\\src\\main.rs", "old_string": "a\nb\nc\nd", "new_string": "a\nB\nc\nd\ne" }),
            false,
        );
        assert_eq!(c.len(), 1);
        let f = &c[0];
        assert_eq!(f.file, "main.rs");
        assert_eq!((f.added, f.removed), (2, 1));
        let kinds: Vec<LineKind> = f.lines.iter().map(|l| l.kind).collect();
        assert!(kinds.contains(&LineKind::Context));
        assert_eq!(f.lines.iter().find(|l| l.kind == LineKind::Del).unwrap().text, "b");
    }

    #[test]
    fn multi_edits_and_cursor_edits_add_up() {
        let input = json!({ "file_path": "/p/app.ts", "edits": [
            { "old_string": "x", "new_string": "y" },
            { "old_string": "", "new_string": "one\ntwo" }
        ]});
        let f = &changes("MultiEdit", &input, false)[0];
        assert_eq!((f.added, f.removed), (3, 1));
        assert!(f.lines.iter().any(|l| l.kind == LineKind::Gap));
    }

    #[test]
    fn a_written_file_is_all_new_lines() {
        let f = &changes("Write", &json!({ "file_path": "/p/new.md", "content": "# T\n\nhi" }), true)[0];
        assert!(f.written && f.truncated);
        assert_eq!((f.added, f.removed), (3, 0));
    }

    #[test]
    fn a_codex_patch_splits_by_file() {
        let patch = "*** Begin Patch\n*** Update File: src/a.rs\n@@ fn main\n-old\n+new\n+more\n context\n*** Add File: b.txt\n+hello\n*** End Patch";
        let c = changes("apply_patch", &json!({ "command": patch }), false);
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].file.as_str(), c[0].added, c[0].removed), ("a.rs", 2, 1));
        assert!(c[1].written && c[1].added == 1);
        // The same patch arriving as an argument list.
        let c = changes("shell", &json!({ "command": ["apply_patch", patch] }), false);
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn other_tools_and_no_ops_are_not_changes() {
        assert!(changes("Bash", &json!({ "command": "ls" }), false).is_empty());
        assert!(changes(
            "Edit",
            &json!({ "file_path": "/p", "old_string": "a", "new_string": "a" }),
            false
        )
        .is_empty());
    }

    #[test]
    fn huge_changes_are_capped_but_counted() {
        let new: String = (0..1000).map(|i| format!("line {i}\n")).collect();
        let f = &changes("Write", &json!({ "file_path": "/p/big", "content": new }), false)[0];
        assert_eq!(f.added, 1000);
        assert_eq!(f.lines.len(), MAX_LINES);
        assert!(f.truncated);
    }

    #[test]
    fn codex_deletes_and_moves_are_changes_too() {
        let patch = "*** Begin Patch\n*** Delete File: src/old.rs\n*** Update File: src/a.rs\n*** Move to: src/b.rs\n@@\n-x\n+y\n*** End Patch";
        let c = changes("apply_patch", &json!({ "command": ["apply_patch", patch] }), false);
        assert_eq!(c.len(), 2);
        assert!(c[0].deleted && c[0].file == "old.rs");
        assert_eq!((c[1].file.as_str(), c[1].added, c[1].removed), ("b.rs", 1, 1));
    }

    #[test]
    fn a_big_edit_with_a_small_change_counts_only_the_change() {
        let old: String = (0..2000).map(|i| format!("line {i}\n")).collect();
        let new = old.replace("line 1000\n", "line 1000!\n");
        let c = changes(
            "Edit",
            &json!({ "file_path": "f.txt", "old_string": old, "new_string": new }),
            false,
        );
        assert_eq!((c[0].added, c[0].removed), (1, 1));
    }
}
