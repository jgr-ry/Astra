//! The errors in a build's output, with where they are, for `astra run`.
//!
//! One parser reads every tool's format, line by line (escape sequences
//! taken out first), each recognised by its own shape:
//!
//! * rustc / cargo / clippy: `error[E0425]: msg` then ` --> src/main.rs:3:20`;
//!   a test's `thread '…' panicked at src/lib.rs:10:5:`; cargo's progress
//!   `Building [====>   ] 47/120: …` and "could not compile … due to N
//!   previous errors";
//! * tsc: `src/app.ts(1,7): error TS2322: msg` (and `--pretty`'s
//!   `src/app.ts:1:7 - error TS2322: msg`), "Found N errors";
//! * dotnet / MSBuild: `Program.cs(9,13): error CS0103: msg [App.csproj]`,
//!   "N Error(s)" (MSBuild's canonical format:
//!   <https://learn.microsoft.com/en-us/visualstudio/msbuild/msbuild-diagnostic-format-for-tasks>);
//! * eslint (stylish): the file on a line of its own, then
//!   `  1:7  error  msg  rule`, "✖ N problems (E errors, W warnings)";
//! * vite / esbuild: `/app/src/main.ts:2:10: ERROR: msg`, `file: path[:l:c]`;
//! * pytest: `tests/test_calc.py:4: AssertionError` under the failing test's
//!   header, with its first `E` line; "N failed";
//! * gcc / clang / make: `c.c:1:21: error: msg`; go: `./main.go:5:14: msg`.
//!
//! The samples in `fixtures/dev` are those tools' real output.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::ansi;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    Error,
    Warning,
}

/// One error (or warning) and where it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    /// As the tool printed it (relative to where it ran, or absolute).
    pub file: String,
    pub line: Option<u32>,
    pub col: Option<u32>,
    pub message: String,
    /// E0425, TS2322, CS0103, no-unused-vars…
    pub code: Option<String>,
    pub severity: Severity,
}

/// Diagnostics kept per run.
pub const MAX_KEPT: usize = 200;
/// Longest message kept.
const MAX_MESSAGE: usize = 300;

/// Reads a build's output, line by line.
#[derive(Debug, Default)]
pub struct Parser {
    go: bool,
    rust_pending: Option<(Severity, Option<String>, String)>,
    panic_at: Option<(String, Option<u32>, Option<u32>)>,
    esbuild_pending: Option<String>,
    eslint_file: Option<String>,
    pytest_test: Option<String>,
    pytest_message: Option<String>,
    last_text: Option<String>,
    diagnostics: Vec<Diagnostic>,
    progress: Option<(u32, u32)>,
    summary_errors: u32,
    summary_warnings: u32,
}

/// `47/120` → (47, 120).
fn fraction(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.split_once('/')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// The first number in `s` ("2 previous errors" → 2).
fn first_number(s: &str) -> Option<u32> {
    let start = s.find(|c: char| c.is_ascii_digit())?;
    let digits: String = s[start..].chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// The number just before `word` ("3 errors" with "error" → 3).
fn count_before(s: &str, word: &str) -> Option<u32> {
    let i = s.find(word)?;
    s[..i].split_whitespace().last()?.trim_start_matches('(').parse().ok()
}

/// `path:line:col` (col optional) at the end of `s`, the path possibly a
/// Windows one (`C:\a.rs:3:20`).
fn path_line_col(s: &str) -> Option<(String, u32, Option<u32>)> {
    let s = s.trim();
    let (head, last) = s.rsplit_once(':')?;
    let last: u32 = last.trim().parse().ok()?;
    match head.rsplit_once(':') {
        Some((path, line)) if line.trim().chars().all(|c| c.is_ascii_digit()) && !line.trim().is_empty() => {
            let line: u32 = line.trim().parse().ok()?;
            valid_path(path).then(|| (path.to_string(), line, Some(last)))
        }
        _ => valid_path(head).then(|| (head.to_string(), last, None)),
    }
}

/// Looks like a file path: no spaces at its ends, something with a dot or a
/// separator in it, and not a URL.
fn valid_path(p: &str) -> bool {
    !p.is_empty()
        && p.trim() == p
        && !p.contains("://")
        && (p.contains('.') || p.contains('/') || p.contains('\\'))
        && p.len() < 1024
}

fn clip(s: &str) -> String {
    let s = s.trim();
    if s.chars().count() <= MAX_MESSAGE {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(MAX_MESSAGE).collect();
        out.push('…');
        out
    }
}

impl Parser {
    /// For the command `argv0` (go's errors have no "error" word: only for go).
    pub fn new(argv0: &str) -> Parser {
        Parser {
            go: super::cmdline::stem(argv0) == "go",
            ..Parser::default()
        }
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// cargo's "47/120", while its progress bar shows.
    pub fn progress(&self) -> Option<(u32, u32)> {
        self.progress
    }

    /// Errors: those read, or the tool's own count if it says more.
    pub fn errors(&self) -> u32 {
        let read = self.diagnostics.iter().filter(|d| d.severity == Severity::Error).count() as u32;
        read.max(self.summary_errors)
    }

    pub fn warnings(&self) -> u32 {
        let read = self.diagnostics.iter().filter(|d| d.severity == Severity::Warning).count() as u32;
        read.max(self.summary_warnings)
    }

    /// The errors first, then the warnings, in the order they came.
    pub fn sorted(&self) -> Vec<Diagnostic> {
        let mut out: Vec<Diagnostic> = self
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .cloned()
            .collect();
        out.extend(self.diagnostics.iter().filter(|d| d.severity == Severity::Warning).cloned());
        out
    }

    fn push(&mut self, d: Diagnostic) {
        if self.diagnostics.len() >= MAX_KEPT {
            return;
        }
        let same = self
            .diagnostics
            .iter()
            .any(|x| x.file == d.file && x.line == d.line && x.col == d.col && x.message == d.message);
        if !same {
            self.diagnostics.push(d);
        }
    }

    fn diag(&mut self, file: &str, line: Option<u32>, col: Option<u32>, severity: Severity, code: Option<String>, message: &str) {
        self.push(Diagnostic {
            file: file.to_string(),
            line,
            col,
            message: clip(message),
            code,
            severity,
        });
    }

    /// One line of output, as printed (colours and all).
    pub fn line(&mut self, raw: &str) {
        let text = ansi::strip(raw);
        let line = text.trim_end();
        let t = line.trim_start();
        if t.is_empty() {
            self.eslint_file = None;
            return;
        }
        // A stack frame ("at failureErrorWithLog (/…/main.js:1467:15)") is never an error.
        if t.starts_with("at ") {
            return;
        }
        if self.cargo(line, t) || self.pytest(line, t) || self.located(line, t) || self.eslint(line, t) || self.summaries(t) {
            return;
        }
        self.last_text = Some(t.to_string());
    }

    /// rustc and cargo.
    fn cargo(&mut self, line: &str, t: &str) -> bool {
        // rustc puts the place on the line right after the header: anything
        // else means that header was not one of its own ("warning: LF will
        // be replaced…").
        if self.rust_pending.is_some() && !t.starts_with("--> ") {
            self.rust_pending = None;
        }
        if let Some(rest) = t.strip_prefix("Building [") {
            if let Some((_, after)) = rest.split_once("] ") {
                self.progress = after.split(':').next().and_then(fraction);
            }
            return true;
        }
        // ` --> src/main.rs:3:20` under a header.
        if let Some(at) = t.strip_prefix("--> ") {
            if let (Some((sev, code, msg)), Some((file, l, c))) = (self.rust_pending.take(), path_line_col(at)) {
                self.diag(&file, Some(l), c, sev, code, &msg);
            }
            return true;
        }
        if let Some(at) = t
            .strip_prefix("thread '")
            .and_then(|r| r.split_once("' panicked at "))
            .map(|(_, at)| at)
        {
            // Rust 1.73+: "panicked at src/lib.rs:10:5:", the message on the next line.
            self.panic_at = path_line_col(at.trim_end_matches(':')).map(|(f, l, c)| (f, Some(l), c));
            return true;
        }
        if let Some((file, l, c)) = self.panic_at.take() {
            self.diag(&file, l, c, Severity::Error, None, t);
            return true;
        }
        // "error[E0425]: msg", "warning: msg" at the start of a line.
        let header = |prefix: &str, sev: Severity| -> Option<(Severity, Option<String>, String)> {
            let rest = line.strip_prefix(prefix)?;
            if let Some(r) = rest.strip_prefix('[') {
                let (code, msg) = r.split_once("]: ")?;
                return Some((sev, Some(code.to_string()), msg.to_string()));
            }
            Some((sev, None, rest.strip_prefix(": ")?.to_string()))
        };
        if let Some((sev, code, msg)) = header("error", Severity::Error).or_else(|| header("warning", Severity::Warning)) {
            // cargo's own summaries.
            if msg.starts_with("could not compile") {
                if let Some(n) = msg.split_once("due to ").and_then(|(_, r)| first_number(r)) {
                    self.summary_errors += n;
                }
                if let Some(n) = count_before(&msg, "warning") {
                    self.summary_warnings += n;
                }
                self.rust_pending = None;
                return true;
            }
            if msg.contains("generated ") && msg.contains("warning") {
                if let Some(n) = msg.split_once("generated ").and_then(|(_, r)| first_number(r)) {
                    self.summary_warnings += n;
                }
                self.rust_pending = None;
                return true;
            }
            self.rust_pending = Some((sev, code, msg));
            return true;
        }
        false
    }

    /// pytest: the failing test's header, its first `E` line, and where.
    fn pytest(&mut self, line: &str, t: &str) -> bool {
        if t.starts_with("___") && t.ends_with("___") {
            let name = t.trim_matches('_').trim();
            self.pytest_test = (!name.is_empty()).then(|| name.to_string());
            self.pytest_message = None;
            return true;
        }
        if self.pytest_test.is_some() {
            if let Some(msg) = line.strip_prefix("E ") {
                if self.pytest_message.is_none() {
                    self.pytest_message = Some(msg.trim().to_string());
                }
                return true;
            }
            // tests/test_calc.py:4: AssertionError
            if let Some((loc, kind)) = t.split_once(": ") {
                if let Some((file, l, None)) = path_line_col(loc) {
                    if file.ends_with(".py") {
                        let test = self.pytest_test.clone().unwrap_or_default();
                        let msg = self.pytest_message.take().unwrap_or_else(|| kind.to_string());
                        self.diag(&file, Some(l), None, Severity::Error, None, &format!("{test}: {msg}"));
                        return true;
                    }
                }
            }
        }
        // "==== 2 failed, 1 passed in 0.04s ====" and "1 error".
        if t.starts_with('=') && t.ends_with('=') && (t.contains(" failed") || t.contains(" error")) && t.contains(" in ") {
            self.summary_errors = self
                .summary_errors
                .max(count_before(t, " failed").unwrap_or(0) + count_before(t, " error").unwrap_or(0));
            return true;
        }
        false
    }

    /// The formats with the place first: tsc, MSBuild, esbuild, gcc, go, vite's `file:`.
    fn located(&mut self, line: &str, t: &str) -> bool {
        // esbuild's own: "✘ [ERROR] msg", the place two lines below.
        if let Some(msg) = t.strip_prefix("✘ [ERROR] ").or_else(|| t.strip_prefix("X [ERROR] ")) {
            self.esbuild_pending = Some(msg.to_string());
            return true;
        }
        if let Some(msg) = self.esbuild_pending.clone() {
            if let Some((file, l, c)) = path_line_col(t.trim_end_matches(':')) {
                self.esbuild_pending = None;
                self.diag(&file, Some(l), c, Severity::Error, None, &msg);
                return true;
            }
        }
        // tsc and MSBuild: "file(line,col): error CODE: msg [project]".
        for (word, sev) in [
            ("): error ", Severity::Error),
            ("): warning ", Severity::Warning),
            ("): fatal error ", Severity::Error),
        ] {
            if let Some((place, rest)) = line.split_once(word) {
                let Some((file, pos)) = place.rsplit_once('(') else { continue };
                let mut nums = pos.split(',').map(|n| n.trim().parse::<u32>().ok());
                let (l, c) = (nums.next().flatten(), nums.next().flatten());
                if l.is_none() || !valid_path(file.trim()) {
                    continue;
                }
                let (code, msg) = match rest.split_once(": ") {
                    Some((code, msg)) if !code.contains(' ') => (Some(code.to_string()), msg),
                    _ => (None, rest),
                };
                // MSBuild names the project at the end: "[C:\src\App\App.csproj]".
                let msg = match msg.rsplit_once(" [") {
                    Some((m, p)) if p.ends_with(']') && (p.contains("proj") || p.contains(".sln")) => m,
                    _ => msg,
                };
                self.diag(file.trim(), l, c, sev, code, msg);
                return true;
            }
        }
        // tsc --pretty: "src/app.ts:1:7 - error TS2322: msg".
        for (word, sev) in [(" - error ", Severity::Error), (" - warning ", Severity::Warning)] {
            if let Some((place, rest)) = t.split_once(word) {
                if let Some((file, l, c)) = path_line_col(place) {
                    let (code, msg) = rest.split_once(": ").map_or((None, rest), |(c, m)| (Some(c.to_string()), m));
                    self.diag(&file, Some(l), c, sev, code, msg);
                    return true;
                }
            }
        }
        // esbuild through vite: "/app/src/main.ts:2:10: ERROR: msg".
        if let Some((place, msg)) = t.split_once(": ERROR: ") {
            if let Some((file, l, c)) = path_line_col(place) {
                self.diag(&file, Some(l), c, Severity::Error, None, msg);
                return true;
            }
        }
        // vite: "file: /app/src/main.ts:2:10 (/app/index.html)" — the message is the line above.
        if let Some(rest) = t.strip_prefix("file: ") {
            let place = rest.split(" (").next().unwrap_or(rest).trim();
            let (file, l, c) = match path_line_col(place) {
                Some((f, l, c)) => (f, Some(l), c),
                None if valid_path(place) => (place.to_string(), None, None),
                None => return false,
            };
            let known = self
                .diagnostics
                .iter()
                .any(|d| d.file == file && (l.is_none() || d.line == l));
            if !known {
                let msg = self.last_text.clone().unwrap_or_else(|| "Error".to_string());
                self.diag(&file, l, c, Severity::Error, None, &msg);
            }
            return true;
        }
        // gcc / clang: "c.c:1:21: error: msg" (notes are not errors).
        for (word, sev) in [
            (": error: ", Severity::Error),
            (": fatal error: ", Severity::Error),
            (": warning: ", Severity::Warning),
        ] {
            if let Some((place, msg)) = t.split_once(word) {
                if let Some((file, l, c)) = path_line_col(place) {
                    self.diag(&file, Some(l), c, sev, None, msg);
                    return true;
                }
            }
        }
        // go: "./main.go:5:14: undefined: y".
        if self.go {
            if let Some((place, msg)) = split_after_location(t) {
                if let Some((file, l, c)) = path_line_col(place) {
                    if file.ends_with(".go") {
                        self.diag(&file, Some(l), c, Severity::Error, None, msg);
                        return true;
                    }
                }
            }
        }
        false
    }

    /// eslint's stylish output: a file, then "  1:7  error  msg  rule" lines.
    fn eslint(&mut self, line: &str, t: &str) -> bool {
        let starts_blank = line.starts_with(' ') || line.starts_with('\t');
        if !starts_blank {
            let source = [
                ".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".mts", ".cts", ".vue", ".svelte", ".astro", ".json", ".md",
            ];
            if (t.contains('/') || t.contains('\\')) && source.iter().any(|e| t.ends_with(e)) && !t.contains(": ") {
                self.eslint_file = Some(t.to_string());
                return true;
            }
            return false;
        }
        let Some(file) = self.eslint_file.clone() else { return false };
        let mut cols = t.splitn(2, char::is_whitespace);
        let (Some(pos), Some(rest)) = (cols.next(), cols.next()) else {
            return false;
        };
        let Some((l, c)) = pos.split_once(':') else { return false };
        let (Ok(l), Ok(c)) = (l.parse::<u32>(), c.parse::<u32>()) else {
            return false;
        };
        let rest = rest.trim_start();
        let (sev, rest) = if let Some(r) = rest.strip_prefix("error") {
            (Severity::Error, r)
        } else if let Some(r) = rest.strip_prefix("warning") {
            (Severity::Warning, r)
        } else {
            return false;
        };
        // The rule is after the last run of two spaces.
        let rest = rest.trim();
        let (msg, rule) = match rest.rsplit_once("  ") {
            Some((m, r)) if !r.trim().contains(' ') => (m.trim(), Some(r.trim().to_string())),
            _ => (rest, None),
        };
        self.diag(&file, Some(l), Some(c), sev, rule, msg);
        true
    }

    /// Totals the tools print at the end.
    fn summaries(&mut self, t: &str) -> bool {
        // tsc: "Found 2 errors in the same file, …", "Found 1 error."
        if let Some(rest) = t.strip_prefix("Found ") {
            if let Some(n) = count_before(rest, "error") {
                self.summary_errors = self.summary_errors.max(n);
                return true;
            }
        }
        // eslint: "✖ 4 problems (3 errors, 1 warning)".
        if t.starts_with('✖') && t.contains("problem") {
            self.summary_errors = self.summary_errors.max(count_before(t, "error").unwrap_or(0));
            self.summary_warnings = self.summary_warnings.max(count_before(t, "warning").unwrap_or(0));
            return true;
        }
        // MSBuild: "    2 Error(s)", "    1 Warning(s)".
        if let Some(n) = t.strip_suffix(" Error(s)").and_then(|n| n.trim().parse().ok()) {
            self.summary_errors = self.summary_errors.max(n);
            return true;
        }
        if let Some(n) = t.strip_suffix(" Warning(s)").and_then(|n| n.trim().parse().ok()) {
            self.summary_warnings = self.summary_warnings.max(n);
            return true;
        }
        false
    }
}

/// "./main.go:5:14: msg" → ("./main.go:5:14", "msg").
fn split_after_location(t: &str) -> Option<(&str, &str)> {
    let mut colons = 0;
    for (i, ch) in t.char_indices() {
        if ch == ':' {
            colons += 1;
            if colons >= 3 && t[i..].starts_with(": ") {
                return Some((&t[..i], &t[i + 2..]));
            }
        }
    }
    None
}

/// Where a reported file is on disk: as given when absolute; else under
/// the folder the command ran in or one of its parents (cargo reports a
/// workspace's files from its root, whichever folder it ran in).
pub fn locate(cwd: &Path, file: &str, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let file = file.trim().trim_start_matches("./").trim_start_matches(".\\");
    let given = Path::new(file);
    if given.is_absolute() || file.starts_with('/') || file.get(1..3) == Some(":\\") || file.get(1..3) == Some(":/") {
        return exists(given).then(|| given.to_path_buf());
    }
    cwd.ancestors().take(6).map(|dir| dir.join(file)).find(|p| exists(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(argv0: &str, text: &str) -> Parser {
        let mut p = Parser::new(argv0);
        let mut lines = ansi::Lines::default();
        for l in lines.push(text) {
            p.line(&l);
        }
        if let Some(l) = lines.finish() {
            p.line(&l);
        }
        p
    }

    fn places(p: &Parser) -> Vec<(String, Option<u32>, Option<u32>)> {
        p.diagnostics().iter().map(|d| (d.file.clone(), d.line, d.col)).collect()
    }

    fn at(f: &str, l: u32, c: Option<u32>) -> (String, Option<u32>, Option<u32>) {
        (f.to_string(), Some(l), c)
    }

    #[test]
    fn cargo_errors_with_and_without_colours() {
        for sample in [
            include_str!("../../fixtures/dev/cargo.txt"),
            include_str!("../../fixtures/dev/cargo-color.txt"),
        ] {
            let p = parse("cargo", sample);
            assert_eq!(
                places(&p),
                vec![at("src/main.rs", 3, Some(20)), at("src/main.rs", 2, Some(18))]
            );
            let d = &p.diagnostics()[0];
            assert_eq!(
                (d.code.as_deref(), d.message.as_str()),
                (Some("E0425"), "cannot find value `y` in this scope")
            );
            assert_eq!(p.errors(), 2);
        }
        // The coloured run showed the progress bar (0/1).
        let p = parse("cargo", include_str!("../../fixtures/dev/cargo-color.txt"));
        assert_eq!(p.progress(), Some((0, 1)));
        let mut p = Parser::new("cargo");
        p.line("    Building [=======================>   ] 47/120: astra-core, astra-platform");
        assert_eq!(p.progress(), Some((47, 120)));
        // A failing test, Rust 1.73+'s panic format.
        p.line("thread 'dev::tests::it_works' panicked at crates/astra-core/src/dev/mod.rs:10:5:");
        p.line("assertion `left == right` failed");
        assert_eq!(p.diagnostics()[0].file, "crates/astra-core/src/dev/mod.rs");
        assert_eq!(p.diagnostics()[0].message, "assertion `left == right` failed");
        // More errors than were shown: cargo's count wins.
        p.line("error: could not compile `astra-core` (lib) due to 3 previous errors; 1 warning emitted");
        assert_eq!((p.errors(), p.warnings()), (3, 1));
    }

    #[test]
    fn tsc_plain_and_pretty() {
        for sample in [
            include_str!("../../fixtures/dev/tsc.txt"),
            include_str!("../../fixtures/dev/tsc-pretty.txt"),
        ] {
            let p = parse("tsc", sample);
            assert_eq!(places(&p), vec![at("src/app.ts", 1, Some(7)), at("src/app.ts", 2, Some(34))]);
            assert_eq!(p.diagnostics()[0].code.as_deref(), Some("TS2322"));
            assert_eq!(p.diagnostics()[1].message, "Property 'foo' does not exist on type 'string'.");
            assert_eq!(p.errors(), 2);
        }
    }

    #[test]
    fn eslint_stylish() {
        let p = parse("eslint", include_str!("../../fixtures/dev/eslint.txt"));
        assert_eq!(
            places(&p),
            vec![
                at("/tmp/devsamples/es/src/app.js", 1, Some(7)),
                at("/tmp/devsamples/es/src/app.js", 2, Some(23)),
                at("/tmp/devsamples/es/src/b.js", 1, Some(1)),
                at("/tmp/devsamples/es/src/b.js", 1, Some(1)),
            ]
        );
        let d = &p.diagnostics()[0];
        assert_eq!(
            (d.message.as_str(), d.code.as_deref()),
            ("'unused' is assigned a value but never used", Some("no-unused-vars"))
        );
        assert_eq!(p.diagnostics()[3].severity, Severity::Warning);
        assert_eq!((p.errors(), p.warnings()), (3, 1));
    }

    #[test]
    fn vite_build_errors_and_no_stack_frames() {
        let p = parse("vite", include_str!("../../fixtures/dev/vite-esbuild.txt"));
        assert_eq!(places(&p), vec![at("/tmp/devsamples/vt/src/main.ts", 2, Some(10))]);
        assert_eq!(p.diagnostics()[0].message, "Unexpected \"=\"");
        let p = parse("vite", include_str!("../../fixtures/dev/vite-rollup.txt"));
        assert_eq!(places(&p), vec![("/tmp/devsamples/vt/src/main.ts".to_string(), None, None)]);
        assert_eq!(
            p.diagnostics()[0].message,
            "Could not resolve \"./missing\" from \"src/main.ts\""
        );
    }

    #[test]
    fn pytest_failures() {
        let p = parse("pytest", include_str!("../../fixtures/dev/pytest.txt"));
        assert_eq!(
            places(&p),
            vec![at("tests/test_calc.py", 4, None), at("tests/test_calc.py", 10, None)]
        );
        assert_eq!(p.diagnostics()[0].message, "test_add: assert -1 == 3");
        assert_eq!(p.diagnostics()[1].message, "test_boom: ValueError: boom");
        assert_eq!(p.errors(), 2);
    }

    #[test]
    fn dotnet_errors_once_each() {
        let p = parse("dotnet", include_str!("../../fixtures/dev/dotnet.txt"));
        let errors: Vec<_> = p.sorted().into_iter().filter(|d| d.severity == Severity::Error).collect();
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].file, r"C:\src\Hello\Program.cs");
        assert_eq!((errors[0].line, errors[0].col), (Some(9), Some(13)));
        assert_eq!(errors[0].code.as_deref(), Some("CS0103"));
        assert_eq!(errors[0].message, "The name 'y' does not exist in the current context");
        assert_eq!((p.errors(), p.warnings()), (2, 1));
    }

    #[test]
    fn gcc_and_go() {
        let p = parse("make", include_str!("../../fixtures/dev/gcc.txt"));
        assert_eq!(places(&p), vec![at("c.c", 1, Some(21)), at("c.c", 1, Some(30))]);
        let p = parse("go", include_str!("../../fixtures/dev/go.txt"));
        assert_eq!(
            places(&p),
            vec![
                at("./main.go", 4, Some(2)),
                at("./main.go", 5, Some(2)),
                at("./main.go", 5, Some(14))
            ]
        );
        assert_eq!(p.diagnostics()[2].message, "undefined: y");
        // Not go: the same shape is not taken for an error.
        assert!(parse("node", include_str!("../../fixtures/dev/go.txt"))
            .diagnostics()
            .is_empty());
    }

    #[test]
    fn files_are_found_from_the_folder_it_ran_in_or_above() {
        let have = |p: &Path| p == Path::new("/home/jose/astra/crates/astra-core/src/lib.rs") || p == Path::new("/abs/x.rs");
        assert_eq!(
            locate(
                Path::new("/home/jose/astra/crates/astra-app"),
                "crates/astra-core/src/lib.rs",
                have
            ),
            Some(PathBuf::from("/home/jose/astra/crates/astra-core/src/lib.rs"))
        );
        assert_eq!(
            locate(Path::new("/elsewhere"), "/abs/x.rs", have),
            Some(PathBuf::from("/abs/x.rs"))
        );
        assert_eq!(locate(Path::new("/elsewhere"), "./missing.rs", have), None);
    }
}
