//! «Compilaciones y tests»: which process is a build, a test run or a lint,
//! and its life on the island — «Compilando · cargo (astra) · 0:42» while it
//! runs, «✓ Listo en 1:12» or «✗ Falló» when it ends.
//!
//! Two ways in: any build ASTRA sees start (the process list, every couple of
//! seconds: `BuildTracker::update`), shown only once it has run for a few
//! seconds; and `astra run <command>`, which tells ASTRA itself, with its
//! output read for errors (`run_*`, `diagnostics`), shown at once.

use serde::{Deserialize, Serialize};

use super::cmdline::{file_name, stem};
use super::diagnostics::Diagnostic;
use super::servers::node_package;
use super::{outcome, Ended, Outcome};

/// What a build process does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    /// «Compilando».
    Build,
    /// «Probando».
    Test,
    /// «Revisando».
    Lint,
}

/// A build process, as recognised from its command line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildKind {
    /// "cargo", "npm", "tsc", "dotnet"…
    pub tool: String,
    pub action: Action,
    /// What was run, short: "cargo build", "npm run build", "pytest".
    pub command: String,
}

fn kind(tool: &str, action: Action, command: impl Into<String>) -> Option<BuildKind> {
    Some(BuildKind {
        tool: tool.into(),
        action,
        command: command.into(),
    })
}

/// The words after the program that are not options (`+nightly`, `-v`, and
/// the value of the few options that take one, are skipped).
fn words(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in args.iter().skip(1) {
        if skip {
            skip = false;
            continue;
        }
        if matches!(
            a.as_str(),
            "-Z" | "--config" | "-C" | "--color" | "-p" | "--package" | "--manifest-path" | "-c" | "--filter" | "-F"
        ) {
            skip = true;
            continue;
        }
        if a.starts_with('-') || a.starts_with('+') {
            continue;
        }
        out.push(a.to_ascii_lowercase());
    }
    out
}

fn watching(args: &[String]) -> bool {
    args.iter().any(|a| {
        matches!(
            a.as_str(),
            "-w" | "--watch" | "--watchAll" | "--watch-all" | "watch" | "--serve" | "serve" | "dev"
        )
    })
}

/// A package script's name → what it does; `dev`, `start`, `watch` and
/// `serve` run until stopped (servers, watchers): none.
pub fn script_action(name: &str) -> Option<Action> {
    let n = name.to_ascii_lowercase();
    if ["dev", "start", "watch", "serve", "preview"].iter().any(|w| n.contains(w)) {
        return None;
    }
    if ["test", "spec", "e2e", "coverage"].iter().any(|w| n.contains(w)) {
        Some(Action::Test)
    } else if ["lint", "check", "typecheck", "type-check", "format"]
        .iter()
        .any(|w| n.contains(w))
    {
        Some(Action::Lint)
    } else if ["build", "compile", "bundle", "dist", "tsc", "package", "make"]
        .iter()
        .any(|w| n.contains(w))
    {
        Some(Action::Build)
    } else {
        None
    }
}

/// npm, pnpm, yarn, bun: `run <script>`, `test`, or (pnpm, yarn, bun) the
/// script's name alone.
fn package_manager(tool: &str, w: &[String]) -> Option<BuildKind> {
    match w {
        [t, ..] if matches!(t.as_str(), "test" | "t" | "tst") => {
            let action = if tool == "bun" { Action::Test } else { script_action("test")? };
            kind(tool, action, format!("{tool} test"))
        }
        [r, script, ..] if matches!(r.as_str(), "run" | "run-script" | "rum" | "urn") => {
            kind(tool, script_action(script)?, format!("{tool} run {script}"))
        }
        [b, ..] if tool == "bun" && b == "build" => kind(tool, Action::Build, "bun build"),
        [script, ..]
            if tool != "npm" && !matches!(script.as_str(), "install" | "add" | "i" | "x" | "dlx" | "exec" | "create") =>
        {
            kind(tool, script_action(script)?, format!("{tool} {script}"))
        }
        _ => None,
    }
}

/// A Node tool by its package (`…\node_modules\vite\bin\vite.js build`).
fn node_tool(pkg: &str, args: &[String], w: &[String]) -> Option<BuildKind> {
    let first = w.first().map(String::as_str).unwrap_or("");
    let has = |x: &str| w.iter().any(|a| a == x);
    if watching(args) {
        return None;
    }
    match pkg {
        "npm" => package_manager("npm", w),
        "pnpm" => package_manager("pnpm", w),
        "yarn" | "@yarnpkg" => package_manager("yarn", w),
        "typescript" | "tsc" => kind("tsc", Action::Build, "tsc"),
        "vite" if first == "build" => kind("vite", Action::Build, "vite build"),
        "vitest" if has("run") || args.iter().any(|a| a == "--run") => kind("vitest", Action::Test, "vitest run"),
        "jest" => kind("jest", Action::Test, "jest"),
        "mocha" => kind("mocha", Action::Test, "mocha"),
        "eslint" => kind("eslint", Action::Lint, "eslint"),
        "svelte-check" => kind("svelte-check", Action::Lint, "svelte-check"),
        "prettier" if args.iter().any(|a| a == "--check") => kind("prettier", Action::Lint, "prettier --check"),
        "next" if first == "build" => kind("next", Action::Build, "next build"),
        "nuxi" | "nuxt" if first == "build" || first == "generate" => kind("nuxt", Action::Build, format!("nuxt {first}")),
        "astro" if first == "build" || first == "check" => kind(
            "astro",
            if first == "build" { Action::Build } else { Action::Lint },
            format!("astro {first}"),
        ),
        "@angular" if first == "build" || first == "test" => kind(
            "ng",
            if first == "build" { Action::Build } else { Action::Test },
            format!("ng {first}"),
        ),
        "react-scripts" if first == "build" || first == "test" => kind(
            "react-scripts",
            if first == "build" { Action::Build } else { Action::Test },
            format!("react-scripts {first}"),
        ),
        "webpack" | "webpack-cli" if first != "serve" => kind("webpack", Action::Build, "webpack"),
        "rollup" => kind("rollup", Action::Build, "rollup"),
        "tsup" => kind("tsup", Action::Build, "tsup"),
        "@playwright" if first == "test" => kind("playwright", Action::Test, "playwright test"),
        "cypress" if first == "run" => kind("cypress", Action::Test, "cypress run"),
        _ => None,
    }
}

/// Whether a process is a build, a test run or a lint, from its program
/// (`exe`, full path) and command line (`args`, argv[0] first).
pub fn classify(exe: &str, args: &[String]) -> Option<BuildKind> {
    let name = stem(exe);
    let w = words(args);
    let first = w.first().map(String::as_str).unwrap_or("");
    match name.as_str() {
        "cargo" => {
            let (action, cmd) = match first {
                "build" | "b" => (Action::Build, "build"),
                "check" | "c" => (Action::Build, "check"),
                "clippy" => (Action::Lint, "clippy"),
                "test" | "t" => (Action::Test, "test"),
                "bench" => (Action::Test, "bench"),
                "nextest" => (Action::Test, "nextest"),
                "doc" | "d" => (Action::Build, "doc"),
                "install" => (Action::Build, "install"),
                "rustc" => (Action::Build, "rustc"),
                _ => return None,
            };
            kind("cargo", action, format!("cargo {cmd}"))
        }
        "node" | "nodejs" => {
            // The script node runs: npm's own CLI, or a package's.
            let script = args.iter().skip(1).find(|a| !a.starts_with('-'))?;
            let rest: Vec<String> = args.iter().skip_while(|a| *a != script).cloned().collect();
            let w = words(&rest);
            let pkg = node_package(script).unwrap_or_else(|| stem(script));
            let pkg = match pkg.as_str() {
                "npm-cli" => "npm".to_string(),
                "pnpm" | "pnpm.cjs" => "pnpm".to_string(),
                "yarn" | "yarn.cjs" => "yarn".to_string(),
                _ => pkg,
            };
            node_tool(&pkg, &rest, &w)
        }
        "pnpm" => package_manager("pnpm", &w),
        "bun" => package_manager("bun", &w),
        "deno" => match first {
            "test" => kind("deno", Action::Test, "deno test"),
            "check" | "lint" => kind("deno", Action::Lint, format!("deno {first}")),
            "compile" => kind("deno", Action::Build, "deno compile"),
            _ => None,
        },
        "dotnet" => match first {
            "build" | "publish" | "pack" | "msbuild" => kind("dotnet", Action::Build, format!("dotnet {first}")),
            "test" => kind("dotnet", Action::Test, "dotnet test"),
            _ => None,
        },
        "msbuild" => kind("msbuild", Action::Build, "msbuild"),
        "go" => match first {
            "build" | "install" => kind("go", Action::Build, format!("go {first}")),
            "test" => kind("go", Action::Test, "go test"),
            "vet" => kind("go", Action::Lint, "go vet"),
            _ => None,
        },
        "java" | "javaw" => {
            let line = args.join(" ").to_ascii_lowercase();
            let (tool, main) =
                if line.contains("org.gradle.wrapper.gradlewrappermain") || line.contains("org.gradle.launcher.gradlemain") {
                    (
                        "gradle",
                        ["org.gradle.wrapper.gradlewrappermain", "org.gradle.launcher.gradlemain"],
                    )
                } else if line.contains("org.codehaus.plexus.classworlds.launcher.launcher") {
                    ("mvn", ["org.codehaus.plexus.classworlds.launcher.launcher", ""])
                } else {
                    return None;
                };
            // The tasks or goals: the words after the main class.
            let tasks: Vec<&String> = w.iter().skip_while(|a| !main.contains(&a.as_str())).skip(1).collect();
            if tasks.iter().any(|t| t.contains("run") || t.contains("serve")) {
                return None;
            }
            let action = if tasks
                .iter()
                .any(|t| t.contains("test") || t.contains("verify") || t.as_str() == "check")
            {
                Action::Test
            } else if tasks.iter().any(|t| {
                ["build", "assemble", "compile", "jar", "package", "install", "bootjar"]
                    .iter()
                    .any(|b| t.contains(b))
            }) {
                Action::Build
            } else {
                return None;
            };
            // The last task or goal says the most ("clean package" → package).
            let shown = tasks.last().map_or(String::new(), |t| format!(" {t}"));
            kind(tool, action, format!("{tool}{shown}"))
        }
        n if n == "py" || n.starts_with("python") => {
            let m = args
                .iter()
                .position(|a| a == "-m")
                .and_then(|i| args.get(i + 1))
                .map(|m| m.to_ascii_lowercase());
            let script = args.iter().skip(1).find(|a| !a.starts_with('-')).map(|s| stem(s));
            match (m.as_deref(), script.as_deref()) {
                (Some("pytest"), _) | (_, Some("pytest" | "py.test")) => kind("pytest", Action::Test, "pytest"),
                (Some("unittest"), _) => kind("python", Action::Test, "python -m unittest"),
                (Some("mypy"), _) | (_, Some("mypy")) => kind("mypy", Action::Lint, "mypy"),
                (Some("tox"), _) | (_, Some("tox")) => kind("tox", Action::Test, "tox"),
                _ => None,
            }
        }
        "pytest" | "py.test" => kind("pytest", Action::Test, "pytest"),
        "mypy" => kind("mypy", Action::Lint, "mypy"),
        "make" | "gmake" | "mingw32-make" | "nmake" => {
            let action = if matches!(first, "test" | "check") {
                Action::Test
            } else {
                Action::Build
            };
            kind(
                "make",
                action,
                if first.is_empty() {
                    "make".to_string()
                } else {
                    format!("make {first}")
                },
            )
        }
        "cmake" if args.iter().any(|a| a == "--build") => kind("cmake", Action::Build, "cmake --build"),
        "ctest" => kind("ctest", Action::Test, "ctest"),
        "ninja" => kind("ninja", Action::Build, "ninja"),
        _ => None,
    }
}

/// The project a build works in, from its command line or a child's (cargo
/// gives rustc `--out-dir <project>\target\…`; npm's child runs
/// `<project>\node_modules\…`).
pub fn project_hint(args: &[String]) -> Option<String> {
    super::servers::project_of(args.first().map(String::as_str).unwrap_or(""), args, None).or_else(|| {
        // --manifest-path C:\dev\astra\Cargo.toml, --out-dir C:\dev\astra\target\debug\deps.
        args.iter().find_map(|a| {
            let p = super::cmdline::parts(a);
            let i = p
                .iter()
                .rposition(|s| s.eq_ignore_ascii_case("target") || s.eq_ignore_ascii_case("cargo.toml"))?;
            (i > 0).then(|| p[i - 1].to_string())
        })
    })
}

/// How a build ended (or that it still runs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BuildState {
    Running,
    /// «✓ Listo en 1:12».
    Ok,
    /// «✗ Falló» (or «✗ 3 errores» with `astra run`).
    Failed,
    /// Ctrl+C: «Detenido».
    Stopped,
    /// Ended, how is not known (Linux): «Terminado».
    Ended,
}

/// A build on the island and in the list.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Build {
    pub id: String,
    pub pid: u32,
    #[serde(skip)]
    pub started: u64,
    pub tool: String,
    pub action: Action,
    pub command: String,
    pub project: Option<String>,
    /// When it started (ms since the epoch): the process's own start time.
    pub started_ms: u64,
    pub state: BuildState,
    pub ended_ms: Option<u64>,
    pub code: Option<i64>,
    /// Through `astra run`: its output was read (progress, errors).
    pub detailed: bool,
    /// cargo's "47/120".
    pub progress: Option<(u32, u32)>,
    pub errors: u32,
    pub warnings: u32,
    /// The first errors, with where they are.
    pub diagnostics: Vec<Diagnostic>,
}

impl Build {
    pub fn running(&self) -> bool {
        self.state == BuildState::Running
    }
}

/// One build process in the list of processes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub pid: u32,
    /// The platform's start time (with the pid, one process for good).
    pub started: u64,
    /// The same as ms since the epoch.
    pub started_ms: u64,
    pub kind: BuildKind,
    pub project: Option<String>,
}

/// What to tell when a build ends.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildNews {
    pub build: Build,
}

/// Builds shown on the island from the default: what takes less is not worth it.
pub const DEFAULT_MIN_SECS: u8 = 5;
/// The choices in Settings.
pub const MIN_SECS_CHOICES: [u8; 5] = [3, 5, 10, 20, 30];
/// A build still running after this long is a watcher (`npm test` in watch
/// mode): it leaves the island.
pub const MAX_RUN_MS: u64 = 45 * 60_000;
/// Ended builds kept for the list.
pub const KEEP_ENDED: usize = 5;
/// …and for this long.
pub const KEEP_ENDED_MS: u64 = 30 * 60_000;
/// Diagnostics kept per build.
pub const MAX_DIAGNOSTICS: usize = 50;

/// The builds going on and the last ones that ended.
#[derive(Debug, Default)]
pub struct BuildTracker {
    builds: Vec<Build>,
    /// Running processes that are part of another build, or were let go.
    ignored: Vec<(u32, u64)>,
    next: u64,
}

impl BuildTracker {
    /// Every build known (running and ended), oldest first.
    pub fn all(&self) -> &[Build] {
        &self.builds
    }

    pub fn get(&self, id: &str) -> Option<&Build> {
        self.builds.iter().find(|b| b.id == id)
    }

    pub fn clear(&mut self) {
        *self = BuildTracker::default();
    }

    /// The pids of the builds running now (a process under one of them is part of it).
    pub fn running_pids(&self) -> Vec<u32> {
        self.builds.iter().filter(|b| b.running()).map(|b| b.pid).collect()
    }

    /// What the island and the list show at `now`: detailed builds at once,
    /// the others once they have run `min_ms`; the ones that ended, if they
    /// were shown.
    pub fn visible(&self, now: u64, min_ms: u64) -> Vec<Build> {
        self.builds
            .iter()
            .filter(|b| b.detailed || b.ended_ms.unwrap_or(now).saturating_sub(b.started_ms) >= min_ms)
            .cloned()
            .collect()
    }

    fn id(&mut self) -> String {
        self.next += 1;
        format!("b{}", self.next)
    }

    /// One look at the build processes running now. `ancestors(pid)` names a
    /// process's parents (nearest first): a build under another one (npm →
    /// vite, cargo → cargo) is part of it, its project the parent's if that
    /// has none. `ended` says how a build that is no longer listed ended.
    pub fn update(
        &mut self,
        now: u64,
        seen: &[Seen],
        ancestors: impl Fn(u32) -> Vec<u32>,
        min_ms: u64,
        ended: impl Fn(u32, u64) -> Ended,
    ) -> Vec<BuildNews> {
        let mut news = Vec::new();
        self.ignored.retain(|k| seen.iter().any(|s| (s.pid, s.started) == *k));
        for s in seen {
            let key = (s.pid, s.started);
            if self.ignored.contains(&key) {
                continue;
            }
            if let Some(b) = self.builds.iter_mut().find(|b| (b.pid, b.started) == key) {
                if b.project.is_none() {
                    b.project.clone_from(&s.project);
                }
                continue;
            }
            let parents = ancestors(s.pid);
            if let Some(parent) = self.builds.iter_mut().find(|b| b.running() && parents.contains(&b.pid)) {
                if parent.project.is_none() {
                    parent.project.clone_from(&s.project);
                }
                self.ignored.push(key);
                continue;
            }
            let id = self.id();
            self.builds.push(Build {
                id,
                pid: s.pid,
                started: s.started,
                tool: s.kind.tool.clone(),
                action: s.kind.action,
                command: s.kind.command.clone(),
                project: s.project.clone(),
                started_ms: s.started_ms.min(now),
                state: BuildState::Running,
                ended_ms: None,
                code: None,
                detailed: false,
                progress: None,
                errors: 0,
                warnings: 0,
                diagnostics: Vec::new(),
            });
        }

        let mut i = 0;
        while i < self.builds.len() {
            let b = &self.builds[i];
            if !b.running() || b.detailed {
                i += 1;
                continue;
            }
            let listed = seen.iter().any(|s| (s.pid, s.started) == (b.pid, b.started));
            let end = if listed {
                ended(b.pid, b.started)
            } else {
                ended(b.pid, b.started).or_unknown()
            };
            let ran = now.saturating_sub(b.started_ms);
            if end == Ended::Running {
                if ran > MAX_RUN_MS {
                    // A watcher, not a build: let it go for good.
                    self.ignored.push((b.pid, b.started));
                    self.builds.remove(i);
                    continue;
                }
                i += 1;
                continue;
            }
            if ran < min_ms {
                // Over before it was worth showing.
                self.builds.remove(i);
                continue;
            }
            let b = &mut self.builds[i];
            finish(b, end, now);
            news.push(BuildNews { build: b.clone() });
            i += 1;
        }
        self.prune(now);
        news
    }

    /// A process under a running build named its project (rustc's
    /// `--out-dir`): the build takes it if it has none.
    pub fn hint_project(&mut self, ancestors: &[u32], project: String) {
        if let Some(b) = self
            .builds
            .iter_mut()
            .find(|b| b.running() && b.project.is_none() && ancestors.contains(&b.pid))
        {
            b.project = Some(project);
        }
    }

    /// Whether a running build lacks its project and is among `ancestors`.
    pub fn wants_project(&self, ancestors: &[u32]) -> bool {
        self.builds
            .iter()
            .any(|b| b.running() && b.project.is_none() && ancestors.contains(&b.pid))
    }

    /// `astra run` started a command (`pid`: the `astra` helper; its
    /// children are the command, part of this build).
    pub fn run_started(&mut self, pid: u32, kind: BuildKind, project: Option<String>, now: u64) -> String {
        let id = self.id();
        self.builds.push(Build {
            id: id.clone(),
            pid,
            started: 0,
            tool: kind.tool,
            action: kind.action,
            command: kind.command,
            project,
            started_ms: now,
            state: BuildState::Running,
            ended_ms: None,
            code: None,
            detailed: true,
            progress: None,
            errors: 0,
            warnings: 0,
            diagnostics: Vec::new(),
        });
        // Builds already seen under it become part of it.
        id
    }

    /// What the output said so far.
    pub fn run_progress(
        &mut self,
        id: &str,
        progress: Option<(u32, u32)>,
        errors: u32,
        warnings: u32,
        diagnostics: &[Diagnostic],
    ) {
        if let Some(b) = self.builds.iter_mut().find(|b| b.id == id && b.running()) {
            b.progress = progress;
            b.errors = errors;
            b.warnings = warnings;
            b.diagnostics = diagnostics.iter().take(MAX_DIAGNOSTICS).cloned().collect();
        }
    }

    /// The command ended with `code`, or (`None`) the helper went away
    /// without saying.
    pub fn run_ended(&mut self, id: &str, code: Option<i64>, now: u64) -> Option<BuildNews> {
        let b = self.builds.iter_mut().find(|b| b.id == id && b.running())?;
        let end = code.map_or(Ended::Unknown, Ended::Exited);
        finish(b, end, now);
        // An error code with no error read: still one failure to tell.
        let news = BuildNews { build: b.clone() };
        self.prune(now);
        Some(news)
    }

    fn prune(&mut self, now: u64) {
        let ended: Vec<String> = self.builds.iter().filter(|b| !b.running()).map(|b| b.id.clone()).collect();
        let surplus = ended.len().saturating_sub(KEEP_ENDED);
        let drop: Vec<&String> = ended.iter().take(surplus).collect();
        self.builds
            .retain(|b| b.running() || (!drop.contains(&&b.id) && now.saturating_sub(b.ended_ms.unwrap_or(now)) < KEEP_ENDED_MS));
    }
}

impl Ended {
    /// A process no longer listed has ended, whatever the handle says.
    fn or_unknown(self) -> Ended {
        if self == Ended::Running {
            Ended::Unknown
        } else {
            self
        }
    }
}

fn finish(b: &mut Build, end: Ended, now: u64) {
    b.state = match outcome(end) {
        Some(Outcome::Ok) => BuildState::Ok,
        Some(Outcome::Failed) => BuildState::Failed,
        Some(Outcome::Stopped) => BuildState::Stopped,
        Some(Outcome::Unknown) | None => BuildState::Ended,
    };
    b.code = match end {
        Ended::Exited(c) => Some(c),
        _ => None,
    };
    b.ended_ms = Some(now);
    b.progress = None;
}

/// The words a build's line on the island starts with, and its label:
/// «cargo (astra)», or the command when no project is known.
pub fn label_of(b: &Build) -> String {
    match &b.project {
        Some(p) if !p.is_empty() => format!("{} ({p})", b.tool),
        _ => b.command.clone(),
    }
}

/// `astra run`'s command as a build: what it runs if ASTRA knows it,
/// otherwise a build all the same (the user asked) named by its program.
pub fn run_kind(argv: &[String]) -> BuildKind {
    let exe = argv.first().map(String::as_str).unwrap_or("");
    // npm/npx on Windows are .cmd scripts: classify as the tool they start.
    let tool = stem(exe);
    let as_node = |script: &str| {
        let mut a = vec!["node".to_string(), script.to_string()];
        a.extend(argv.iter().skip(1).cloned());
        classify("node", &a)
    };
    let found = match tool.as_str() {
        "npm" => as_node("npm-cli.js"),
        "yarn" => as_node("yarn.js"),
        "tsc" | "vite" | "vitest" | "jest" | "eslint" | "next" | "webpack" | "mocha" => {
            as_node(&format!("node_modules/{tool}/bin/{tool}.js"))
        }
        _ => classify(exe, argv),
    };
    found.unwrap_or_else(|| {
        let shown: Vec<&str> = std::iter::once(file_name(exe))
            .chain(argv.iter().skip(1).take(2).map(String::as_str))
            .collect();
        let action = script_action(&argv.join(" ")).unwrap_or(Action::Build);
        BuildKind {
            tool: tool.clone(),
            action,
            command: shown.join(" ").trim_end_matches(".exe").to_string(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev::cmdline::split_windows;

    fn c(exe: &str, line: &str) -> Option<(String, Action, String)> {
        classify(exe, &split_windows(line)).map(|k| (k.tool, k.action, k.command))
    }

    fn is(tool: &str, action: Action, command: &str) -> Option<(String, Action, String)> {
        Some((tool.into(), action, command.into()))
    }

    /// Command lines as Windows reports them for the real tools.
    #[test]
    fn builds_tests_and_lints_are_recognised() {
        let node = r"C:\Program Files\nodejs\node.exe";
        assert_eq!(
            c(r"C:\Users\jose\.cargo\bin\cargo.exe", "cargo build --release"),
            is("cargo", Action::Build, "cargo build")
        );
        assert_eq!(
            c("cargo.exe", "cargo +nightly -Z unstable-options test -p astra-core"),
            is("cargo", Action::Test, "cargo test")
        );
        assert_eq!(
            c("cargo.exe", "cargo clippy --workspace --all-targets -- -D warnings"),
            is("cargo", Action::Lint, "cargo clippy")
        );
        assert_eq!(c("cargo.exe", "cargo run"), None);
        assert_eq!(c("cargo.exe", "cargo watch -x check"), None);
        assert_eq!(
            c(
                node,
                r#""C:\Program Files\nodejs\node.exe" "C:\Program Files\nodejs\node_modules\npm\bin\npm-cli.js" run build"#
            ),
            is("npm", Action::Build, "npm run build")
        );
        assert_eq!(
            c(node, r#"node "C:\Program Files\nodejs\node_modules\npm\bin\npm-cli.js" test"#),
            is("npm", Action::Test, "npm test")
        );
        assert_eq!(
            c(
                node,
                r#"node "C:\Program Files\nodejs\node_modules\npm\bin\npm-cli.js" run dev"#
            ),
            None
        );
        assert_eq!(
            c(
                node,
                r#"node "C:\Users\jose\AppData\Roaming\npm\node_modules\pnpm\bin\pnpm.cjs" lint"#
            ),
            is("pnpm", Action::Lint, "pnpm lint")
        );
        assert_eq!(
            c(
                node,
                r#"node C:\Users\jose\AppData\Roaming\npm\node_modules\yarn\bin\yarn.js build"#
            ),
            is("yarn", Action::Build, "yarn build")
        );
        assert_eq!(
            c(node, r#"node C:\dev\tienda\node_modules\typescript\bin\tsc --noEmit"#),
            is("tsc", Action::Build, "tsc")
        );
        assert_eq!(c(node, r#"node C:\dev\tienda\node_modules\typescript\bin\tsc -w"#), None);
        assert_eq!(
            c(node, r#"node "C:\dev\tienda\node_modules\.bin\..\vite\bin\vite.js" build"#),
            is("vite", Action::Build, "vite build")
        );
        assert_eq!(c(node, r#"node "C:\dev\tienda\node_modules\.bin\..\vite\bin\vite.js""#), None);
        assert_eq!(
            c(node, r#"node C:\dev\tienda\node_modules\vitest\vitest.mjs run"#),
            is("vitest", Action::Test, "vitest run")
        );
        assert_eq!(
            c(
                r"C:\Program Files\dotnet\dotnet.exe",
                r#""C:\Program Files\dotnet\dotnet.exe" test"#
            ),
            is("dotnet", Action::Test, "dotnet test")
        );
        assert_eq!(c("dotnet.exe", "dotnet run"), None);
        assert_eq!(
            c(
                r"C:\Program Files\Microsoft Visual Studio\2022\Community\MSBuild\Current\Bin\amd64\MSBuild.exe",
                "MSBuild.exe App.sln /p:Configuration=Release"
            ),
            is("msbuild", Action::Build, "msbuild")
        );
        assert_eq!(
            c(r"C:\Program Files\Go\bin\go.exe", "go test ./..."),
            is("go", Action::Test, "go test")
        );
        assert_eq!(
            c(
                r"C:\Java\bin\java.exe",
                r#""C:\Java\bin\java.exe" -Xmx64m "-Dorg.gradle.appname=gradlew" -classpath "C:\dev\app\gradle\wrapper\gradle-wrapper.jar" org.gradle.wrapper.GradleWrapperMain build"#
            ),
            is("gradle", Action::Build, "gradle build")
        );
        assert_eq!(
            c(
                r"C:\Java\bin\java.exe",
                r#"java -classpath C:\gradle\lib\gradle-launcher.jar org.gradle.wrapper.GradleWrapperMain bootRun"#
            ),
            None
        );
        assert_eq!(
            c(
                r"C:\Java\bin\java.exe",
                r#"java.exe -classpath C:\maven\boot\plexus-classworlds-2.7.0.jar "-Dmaven.multiModuleProjectDirectory=C:\dev\api" org.codehaus.plexus.classworlds.launcher.Launcher clean package"#
            ),
            is("mvn", Action::Build, "mvn package")
        );
        assert_eq!(
            c(r"C:\Python312\python.exe", "python -m pytest -x"),
            is("pytest", Action::Test, "pytest")
        );
        assert_eq!(
            c("/usr/bin/python3", "/usr/bin/python3 /home/jose/.local/bin/pytest tests"),
            is("pytest", Action::Test, "pytest")
        );
        assert_eq!(c("/usr/bin/make", "make -j8"), is("make", Action::Build, "make"));
        assert_eq!(c("/usr/bin/make", "make test"), is("make", Action::Test, "make test"));
        assert_eq!(c(r"C:\Windows\System32\notepad.exe", "notepad"), None);
    }

    #[test]
    fn scripts_say_what_they_do() {
        assert_eq!(script_action("build:prod"), Some(Action::Build));
        assert_eq!(script_action("test:unit"), Some(Action::Test));
        assert_eq!(script_action("typecheck"), Some(Action::Lint));
        assert_eq!(script_action("dev"), None);
        assert_eq!(script_action("build:watch"), None);
        assert_eq!(script_action("deploy"), None);
    }

    #[test]
    fn a_projects_name_from_the_command_or_a_child() {
        let rustc = split_windows(
            r"rustc --crate-name astra_core --edition=2021 crates\astra-core\src\lib.rs --out-dir C:\dev\astra\target\debug\deps",
        );
        assert_eq!(project_hint(&rustc).as_deref(), Some("astra"));
        let vite = split_windows(r#"node "C:\dev\tienda\node_modules\vite\bin\vite.js" build"#);
        assert_eq!(project_hint(&vite).as_deref(), Some("tienda"));
        assert_eq!(project_hint(&split_windows("cargo build")), None);
    }

    fn seen(pid: u32, started_ms: u64, k: BuildKind) -> Seen {
        Seen {
            pid,
            started: pid as u64,
            started_ms,
            kind: k,
            project: None,
        }
    }

    fn cargo() -> BuildKind {
        BuildKind {
            tool: "cargo".into(),
            action: Action::Build,
            command: "cargo build".into(),
        }
    }

    #[test]
    fn a_long_build_shows_and_ends_with_its_exit_code() {
        let mut t = BuildTracker::default();
        let none = |_: u32| Vec::new();
        let run = |_: u32, _: u64| Ended::Running;
        let mut s = seen(10, 1_000, cargo());
        t.update(1_500, std::slice::from_ref(&s), none, 5_000, run);
        assert!(t.visible(3_000, 5_000).is_empty(), "not yet: quick commands do not show");
        assert_eq!(t.visible(6_000, 5_000).len(), 1);
        // rustc's command line names the project: through a child build? No —
        // the platform gives the project with the process when it knows it.
        s.project = Some("astra".into());
        t.update(7_000, std::slice::from_ref(&s), none, 5_000, run);
        assert_eq!(label_of(&t.visible(7_000, 5_000)[0]), "cargo (astra)");
        // It ends with 101 (cargo's "could not compile").
        let news = t.update(73_000, &[], none, 5_000, |_, _| Ended::Exited(101));
        assert_eq!(news.len(), 1);
        let b = &news[0].build;
        assert_eq!((b.state, b.code, b.ended_ms), (BuildState::Failed, Some(101), Some(73_000)));
        assert_eq!(crate::dev::elapsed_text(b.ended_ms.unwrap() - b.started_ms), "1:12");
        // Still in the list afterwards (the last few).
        assert_eq!(t.visible(80_000, 5_000).len(), 1);
    }

    #[test]
    fn quick_and_nested_builds_do_not_show() {
        let mut t = BuildTracker::default();
        let run = |_: u32, _: u64| Ended::Running;
        let npm = seen(
            1,
            0,
            BuildKind {
                tool: "npm".into(),
                action: Action::Build,
                command: "npm run build".into(),
            },
        );
        let mut vite = seen(
            2,
            100,
            BuildKind {
                tool: "vite".into(),
                action: Action::Build,
                command: "vite build".into(),
            },
        );
        vite.project = Some("tienda".into());
        // vite runs under npm (through cmd.exe, pid 99): part of npm's build.
        t.update(
            200,
            &[npm.clone(), vite.clone()],
            |pid| if pid == 2 { vec![99, 1] } else { vec![] },
            5_000,
            run,
        );
        assert_eq!(t.all().len(), 1);
        assert_eq!(t.all()[0].project.as_deref(), Some("tienda"));
        // A quick check that ends in 2 s: never shown, nothing told.
        let quick = seen(3, 1_000, cargo());
        t.update(1_100, &[npm.clone(), quick], |_| vec![], 5_000, run);
        let quick_ends = |pid: u32, _: u64| if pid == 3 { Ended::Exited(0) } else { Ended::Running };
        assert!(t
            .update(3_000, std::slice::from_ref(&npm), |_| vec![], 5_000, quick_ends)
            .is_empty());
        assert_eq!(t.all().len(), 1);
        // Linux: how it ended is not known.
        let news = t.update(9_000, &[], |_| vec![], 5_000, |_, _| Ended::Unknown);
        assert_eq!(news[0].build.state, BuildState::Ended);
        // Ctrl+C.
        t.update(10_000, &[seen(4, 1_000, cargo())], |_| vec![], 5_000, run);
        let news = t.update(20_000, &[], |_| vec![], 5_000, |_, _| Ended::Exited(-1_073_741_510));
        assert_eq!(news[0].build.state, BuildState::Stopped);
    }

    #[test]
    fn a_watcher_leaves_and_old_results_go() {
        let mut t = BuildTracker::default();
        let run = |_: u32, _: u64| Ended::Running;
        let s = seen(1, 0, cargo());
        t.update(1, std::slice::from_ref(&s), |_| vec![], 5_000, run);
        t.update(MAX_RUN_MS + 1, std::slice::from_ref(&s), |_| vec![], 5_000, run);
        assert!(t.all().is_empty());
        // Ignored while it runs: not picked up again.
        t.update(MAX_RUN_MS + 2, std::slice::from_ref(&s), |_| vec![], 5_000, run);
        assert!(t.all().is_empty());
        for i in 0..8 {
            let id = t.run_started(100 + i, cargo(), None, 1_000);
            t.run_ended(&id, Some(0), 2_000);
        }
        assert_eq!(t.all().len(), KEEP_ENDED);
        t.update(2_000 + KEEP_ENDED_MS, &[], |_| vec![], 5_000, run);
        assert!(t.all().is_empty());
    }

    #[test]
    fn astra_run_builds_show_at_once_with_their_errors() {
        let mut t = BuildTracker::default();
        let kind = run_kind(&["cargo".into(), "build".into()]);
        assert_eq!(kind.command, "cargo build");
        let id = t.run_started(500, kind, None, 1_000);
        assert!(t.wants_project(&[700, 500]));
        t.hint_project(&[700, 500], "astra".into());
        assert_eq!(t.get(&id).unwrap().project.as_deref(), Some("astra"));
        assert_eq!(t.visible(1_100, 5_000).len(), 1);
        // The cargo it started is seen too: part of the run (its parent is the helper).
        t.update(
            1_200,
            &[seen(501, 1_100, cargo())],
            |_| vec![500],
            5_000,
            |_, _| Ended::Running,
        );
        assert_eq!(t.all().len(), 1);
        let d = Diagnostic {
            file: "src/main.rs".into(),
            line: Some(3),
            col: Some(20),
            message: "cannot find value `y` in this scope".into(),
            code: Some("E0425".into()),
            severity: crate::dev::diagnostics::Severity::Error,
        };
        t.run_progress(&id, Some((47, 120)), 1, 0, &[d]);
        assert_eq!(t.get(&id).unwrap().progress, Some((47, 120)));
        let news = t.run_ended(&id, Some(101), 9_000).unwrap();
        assert_eq!(
            (news.build.state, news.build.errors, news.build.progress),
            (BuildState::Failed, 1, None)
        );
        // Not a known tool: still a build, named by its program.
        let k = run_kind(&["C:\\tools\\build.cmd".into(), "release".into()]);
        assert_eq!((k.tool.as_str(), k.command.as_str()), ("build", "build.cmd release"));
        assert_eq!(run_kind(&["npm".into(), "test".into()]).command, "npm test");
        assert_eq!(run_kind(&["tsc".into(), "--noEmit".into()]).command, "tsc");
    }
}
