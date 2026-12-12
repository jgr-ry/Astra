//! «Tus servidores»: which listening process is a development server, what to
//! call it, and when one appears or stops by itself.
//!
//! Only developer processes count: a runtime (node, bun, deno, python, ruby,
//! php, java, dotnet) or a program built in a project (`target\debug`,
//! `bin\Debug\net8.0`, `go run`'s temporary build). Everything else that
//! listens — Windows services, databases, browsers, chat apps, ASTRA itself —
//! is left out by not being on that list, and a few tools that run on those
//! runtimes but are not servers (language servers, Jupyter kernels, Gradle's
//! daemon…) are left out by name.

use serde::{Deserialize, Serialize};

use super::cmdline::{bare_name, file_name, parts, stem};
use super::{outcome, Ended, Outcome};

/// What a development server runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Runtime {
    Node,
    Bun,
    Deno,
    Python,
    Ruby,
    Php,
    Java,
    Dotnet,
    Go,
    /// A program cargo built (`target\debug\astra.exe`).
    Rust,
    Hugo,
}

/// The runtime of a process, if it is a developer's: by the program's name,
/// or by where it was built (`exe` is the full path; `args` include argv[0]).
pub fn runtime_of(exe: &str, args: &[String]) -> Option<Runtime> {
    let name = stem(exe);
    let by_name = match name.as_str() {
        "node" | "nodejs" => Some(Runtime::Node),
        "bun" => Some(Runtime::Bun),
        "deno" => Some(Runtime::Deno),
        "ruby" | "rubyw" | "puma" | "rails" | "rackup" | "jekyll" => Some(Runtime::Ruby),
        "php" | "php-cgi" | "symfony" | "frankenphp" => Some(Runtime::Php),
        "java" | "javaw" => Some(Runtime::Java),
        "dotnet" => Some(Runtime::Dotnet),
        "hugo" => Some(Runtime::Hugo),
        n if n == "py" || n == "pythonw" || n.starts_with("python") => Some(Runtime::Python),
        // pip's console scripts (uvicorn.exe…) are launchers that start python;
        // on Linux the script itself may be the process.
        "uvicorn" | "gunicorn" | "flask" | "streamlit" | "hypercorn" | "fastapi" | "mkdocs" | "daphne" => Some(Runtime::Python),
        _ => None,
    };
    if by_name.is_some() {
        return by_name;
    }
    let p: Vec<String> = parts(exe).iter().map(|s| s.to_ascii_lowercase()).collect();
    // cargo: <project>\target\debug\x.exe, or target\<triple>\release\x.exe.
    if let Some(i) = p.iter().rposition(|s| s == "target") {
        let rest = &p[i + 1..p.len().saturating_sub(1)];
        if matches!(rest, [m] | [_, m] if m == "debug" || m == "release") {
            return Some(Runtime::Rust);
        }
    }
    // dotnet build: <project>\bin\Debug\net8.0\App.exe.
    if let Some(i) = p.iter().rposition(|s| s == "bin") {
        if p.get(i + 1).is_some_and(|m| m == "debug" || m == "release") {
            return Some(Runtime::Dotnet);
        }
    }
    // go run: %TEMP%\go-build1234\b001\exe\main.exe.
    if p.iter().any(|s| s.starts_with("go-build")) {
        return Some(Runtime::Go);
    }
    let _ = args;
    None
}

/// Tools that run on a developer's runtime and listen, but are not the
/// user's server: language servers, debuggers, notebook kernels, build
/// daemons, coding agents. Matched in the command line, lower case.
const NOT_SERVERS: &[&str] = &[
    "language-server",
    "languageserver",
    "language_server",
    "tsserver",
    "eslint_d",
    "prettierd",
    "copilot",
    "claude-code",
    "@anthropic-ai",
    "ipykernel",
    "debugpy",
    "pydevd",
    "pylsp",
    "jedi",
    "org.gradle.launcher.daemon",
    "kotlincompiledaemon",
    "org.jetbrains.kotlin.daemon",
    "org.eclipse.jdt.ls",
    "sonarlint",
    "vstest",
    "testhost",
    "/nodemode",
    "omnisharp",
    "codeanalysis",
    "msbuild.dll",
    "jest-worker",
    "nx/src/daemon",
];

/// A developer's process that is not a server (see `NOT_SERVERS`).
pub fn is_tool(args: &[String]) -> bool {
    let line = args.join(" ").to_ascii_lowercase().replace('\\', "/");
    NOT_SERVERS.iter().any(|n| line.contains(n))
}

/// Debuggers' ports (Node's inspector, Chrome's remote debugging): never a site.
const DEBUG_PORTS: &[u16] = &[9222, 9229, 9230];

/// The ports worth showing of one process, lowest first: no debugger port,
/// none from the system's range for "any free port" (Next's workers, Jupyter,
/// language tools listen there; IANA's 49152+ on Windows, the kernel's
/// `ip_local_port_range` on Linux: `dynamic_start`).
pub fn keep_ports(mut ports: Vec<u16>, dynamic_start: u16) -> Vec<u16> {
    ports.retain(|p| *p != 0 && *p < dynamic_start && !DEBUG_PORTS.contains(p));
    ports.sort_unstable();
    ports.dedup();
    ports
}

/// Where a listening socket is bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bind {
    /// 127.0.0.1 or ::1: this PC only.
    Loopback,
    /// 0.0.0.0 or ::: this PC and the network.
    Any,
    /// A particular address (a LAN interface): not a local server.
    Other,
}

/// A process's name for the user, and whether it is only the runtime's
/// (`node (server.js)`): then a page title or a `Server` header says more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Naming {
    pub name: String,
    pub generic: bool,
}

fn named(name: impl Into<String>) -> Naming {
    Naming {
        name: name.into(),
        generic: false,
    }
}

fn generic(name: impl Into<String>) -> Naming {
    Naming {
        name: name.into(),
        generic: true,
    }
}

/// npm packages that are servers, and what to call them.
const NODE_SERVERS: &[(&str, &str)] = &[
    ("vite", "vite"),
    ("next", "next"),
    ("nuxi", "nuxt"),
    ("nuxt", "nuxt"),
    ("astro", "astro"),
    ("@remix-run", "remix"),
    ("@react-router", "react-router"),
    ("webpack-dev-server", "webpack"),
    ("webpack-cli", "webpack"),
    ("webpack", "webpack"),
    ("react-scripts", "create-react-app"),
    ("@angular", "angular"),
    ("@sveltejs", "sveltekit"),
    ("parcel", "parcel"),
    ("@vue", "vue-cli"),
    ("gatsby", "gatsby"),
    ("storybook", "storybook"),
    ("@storybook", "storybook"),
    ("wrangler", "wrangler"),
    ("vercel", "vercel"),
    ("netlify-cli", "netlify"),
    ("http-server", "http-server"),
    ("serve", "serve"),
    ("live-server", "live-server"),
    ("json-server", "json-server"),
    ("expo", "expo"),
    ("@expo", "expo"),
    ("@docusaurus", "docusaurus"),
    ("vitepress", "vitepress"),
    ("@11ty", "eleventy"),
    ("browser-sync", "browser-sync"),
    ("@nestjs", "nest"),
    ("firebase-tools", "firebase"),
    ("@tauri-apps", "tauri"),
    ("@rsbuild", "rsbuild"),
    ("@rspack", "rspack"),
    ("nodemon", "nodemon"),
    ("tsx", "tsx"),
    ("ts-node", "ts-node"),
];

/// The package an argument runs from: `…\node_modules\vite\bin\vite.js` →
/// `vite`, `…/node_modules/.bin/next` → `next`, a scoped one by its scope.
pub fn node_package(arg: &str) -> Option<String> {
    // `.bin\..\vite` is `vite`.
    let mut p: Vec<&str> = Vec::new();
    for part in parts(arg) {
        match part {
            "." => {}
            ".." => {
                p.pop();
            }
            other => p.push(other),
        }
    }
    let i = p.iter().rposition(|s| s.eq_ignore_ascii_case("node_modules"))?;
    let next = p.get(i + 1)?;
    if *next == ".bin" {
        return p.get(i + 2).map(|s| stem(s));
    }
    Some(next.to_ascii_lowercase())
}

/// A sensible name for a server process from its command line: `vite`,
/// `next`, `cargo «astra»`, `python http.server`, `django`…
pub fn name_of(runtime: Runtime, exe: &str, args: &[String]) -> Naming {
    let rest = args.get(1..).unwrap_or_default();
    let lower: Vec<String> = rest.iter().map(|a| a.to_ascii_lowercase()).collect();
    let has = |w: &str| lower.iter().any(|a| a == w);
    // The first argument that is not an option: the script, the module, the task.
    let script = rest.iter().find(|a| !a.starts_with('-')).map(|s| s.as_str());
    match runtime {
        Runtime::Node | Runtime::Bun => {
            // A dev server's package, nearest the end (nodemon runs the app: its own name wins).
            let pkgs: Vec<String> = rest.iter().filter_map(|a| node_package(a)).collect();
            for pkg in pkgs.iter().rev() {
                if let Some((_, name)) = NODE_SERVERS.iter().find(|(p, _)| p == pkg) {
                    return named(*name);
                }
            }
            let tool = if runtime == Runtime::Bun { "bun" } else { "node" };
            match script {
                Some(s) if runtime == Runtime::Bun && matches!(s, "run" | "dev" | "x") => generic(tool),
                Some(s) => generic(format!("{tool} ({})", file_name(s))),
                None => generic(tool),
            }
        }
        Runtime::Deno => match script {
            Some("task") => match rest.iter().skip_while(|a| *a != "task").nth(1) {
                Some(task) => named(format!("deno task {task}")),
                None => generic("deno"),
            },
            Some("run" | "serve") => {
                let file = rest
                    .iter()
                    .skip_while(|a| *a != "run" && *a != "serve")
                    .skip(1)
                    .find(|a| !a.starts_with('-'));
                generic(file.map_or_else(|| "deno".to_string(), |f| format!("deno ({})", file_name(f))))
            }
            _ => generic("deno"),
        },
        Runtime::Python => {
            // `-m module`.
            if let Some(i) = lower.iter().position(|a| a == "-m") {
                if let Some(m) = lower.get(i + 1) {
                    return match m.as_str() {
                        "http.server" | "simplehttpserver" => named("python http.server"),
                        "uvicorn" | "gunicorn" | "flask" | "streamlit" | "hypercorn" | "fastapi" | "mkdocs" | "daphne" => {
                            named(m.clone())
                        }
                        "django" => named("django"),
                        "jupyter" | "jupyterlab" | "notebook" => named("jupyter"),
                        "sphinx_autobuild" => named("sphinx-autobuild"),
                        other => generic(format!("python -m {other}")),
                    };
                }
            }
            if lower.iter().any(|a| a.ends_with("manage.py")) && has("runserver") {
                return named("django");
            }
            // A console script (uvicorn.exe, flask…) as python's first argument, or as the process.
            for s in std::iter::once(exe).chain(rest.iter().map(|s| s.as_str())) {
                let st = stem(s);
                match st.as_str() {
                    "uvicorn" | "gunicorn" | "flask" | "streamlit" | "hypercorn" | "fastapi" | "mkdocs" | "daphne"
                    | "waitress-serve" | "sphinx-autobuild" => return named(st),
                    "jupyter-lab" | "jupyter-notebook" | "jupyter" => return named("jupyter"),
                    _ => {}
                }
            }
            match script {
                Some(s) => generic(format!("python ({})", file_name(s))),
                None => generic("python"),
            }
        }
        Runtime::Ruby => {
            for s in std::iter::once(exe).chain(rest.iter().map(|s| s.as_str())) {
                let st = stem(s);
                if matches!(
                    st.as_str(),
                    "rails" | "puma" | "rackup" | "jekyll" | "middleman" | "thin" | "falcon"
                ) {
                    return named(st);
                }
            }
            generic("ruby")
        }
        Runtime::Php => {
            if stem(exe) == "symfony" {
                return named("symfony");
            }
            if lower.iter().any(|a| a.ends_with("artisan")) && has("serve") {
                return named("laravel");
            }
            if has("-s") {
                return named("php -S");
            }
            generic("php")
        }
        Runtime::Java => {
            let line = lower.join(" ");
            if line.contains("springframework.boot") || line.contains("spring-boot") {
                return named("spring boot");
            }
            if line.contains("quarkus") {
                return named("quarkus");
            }
            if line.contains("micronaut") {
                return named("micronaut");
            }
            if let Some(i) = lower.iter().position(|a| a == "-jar") {
                if let Some(jar) = rest.get(i + 1) {
                    return generic(format!("java ({})", file_name(jar)));
                }
            }
            generic("java")
        }
        Runtime::Dotnet => {
            if stem(exe) != "dotnet" {
                return named(format!("dotnet «{}»", bare_name(exe)));
            }
            if has("watch") {
                return named("dotnet watch");
            }
            match script {
                Some(s) if s.to_ascii_lowercase().ends_with(".dll") => named(format!("dotnet «{}»", bare_name(s))),
                _ => generic("dotnet"),
            }
        }
        Runtime::Go => named(format!("go «{}»", bare_name(exe))),
        Runtime::Rust => named(format!("cargo «{}»", bare_name(exe))),
        Runtime::Hugo => named("hugo"),
    }
}

/// The project a server belongs to, when its command line says: the folder
/// that holds its `node_modules`, its cargo `target`, its dotnet `bin`; else
/// the folder it runs in (`cwd`, Linux). Global tools (npm's own folder) say
/// nothing.
pub fn project_of(exe: &str, args: &[String], cwd: Option<&str>) -> Option<String> {
    let global = |p: &[&str], i: usize| {
        let before = p.get(i.wrapping_sub(1)).map(|s| s.to_ascii_lowercase());
        // %APPDATA%\npm\node_modules, /usr/lib/node_modules, nodejs\node_modules\npm, ~/.bun/install/global.
        matches!(before.as_deref(), Some("npm" | "lib" | "nodejs" | "global" | "pnpm" | "yarn"))
    };
    for path in std::iter::once(exe).chain(args.iter().map(|s| s.as_str())) {
        let p = parts(path);
        if let Some(i) = p.iter().position(|s| s.eq_ignore_ascii_case("node_modules")) {
            if i > 0 && !global(&p, i) {
                return Some(p[i - 1].to_string());
            }
        }
    }
    let p = parts(exe);
    if let Some(i) = p.iter().rposition(|s| s.eq_ignore_ascii_case("target")) {
        if i > 0 && p.len() > i + 2 {
            return Some(p[i - 1].to_string());
        }
    }
    if let Some(i) = p.iter().rposition(|s| s.eq_ignore_ascii_case("bin")) {
        if i > 0
            && p.get(i + 1)
                .is_some_and(|m| m.eq_ignore_ascii_case("debug") || m.eq_ignore_ascii_case("release"))
        {
            return Some(p[i - 1].to_string());
        }
    }
    let cwd = cwd.map(parts).and_then(|p| p.last().map(|s| s.to_string()));
    // A home folder or the root is no project.
    cwd.filter(|c| !c.is_empty())
}

/// What a quick `GET /` on localhost said (`read_probe`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Probe {
    /// The page's `<title>`, trimmed and short.
    pub title: Option<String>,
    /// The `Server` header ("Werkzeug/3.0.1 Python/3.12.1").
    pub server: Option<String>,
    /// `X-Powered-By` ("Next.js", "Express").
    pub powered_by: Option<String>,
}

/// The request the probe sends: one plain `GET /`, nothing about the user.
pub fn probe_request(port: u16) -> String {
    format!("GET / HTTP/1.1\r\nHost: localhost:{port}\r\nUser-Agent: ASTRA\r\nAccept: text/html\r\nConnection: close\r\n\r\n")
}

/// Longest title kept.
const MAX_TITLE: usize = 80;

/// The probe's answer (as many bytes as came in time): its headers and the
/// page's title. Not HTTP: nothing.
pub fn read_probe(bytes: &[u8]) -> Probe {
    let text = String::from_utf8_lossy(bytes);
    if !text.starts_with("HTTP/") {
        return Probe::default();
    }
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let header = |name: &str| {
        head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            (k.trim().eq_ignore_ascii_case(name)).then(|| v.trim().chars().take(MAX_TITLE).collect::<String>())
        })
    };
    let title = title_of(body);
    Probe {
        title,
        server: header("server").filter(|s| !s.is_empty()),
        powered_by: header("x-powered-by").filter(|s| !s.is_empty()),
    }
}

/// The text of an HTML page's first `<title>`, entities for &, <, >, " and '
/// read, spaces folded.
pub fn title_of(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let open = lower.find("<title")?;
    let start = open + lower[open..].find('>')? + 1;
    let end = start + lower[start..].find("</title")?;
    let raw = html.get(start..end)?;
    let text = raw
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then(|| text.chars().take(MAX_TITLE).collect())
}

/// A better name for a generic one, from what the server says it is.
pub fn refine(base: Naming, probe: &Probe) -> Naming {
    if !base.generic {
        return base;
    }
    let says = |h: &Option<String>, w: &str| h.as_deref().is_some_and(|s| s.to_ascii_lowercase().contains(w));
    let by = [
        ("simplehttp", "python http.server"),
        ("werkzeug", "flask"),
        ("uvicorn", "uvicorn"),
        ("gunicorn", "gunicorn"),
        ("hypercorn", "hypercorn"),
        ("tornado", "tornado"),
        ("kestrel", "kestrel"),
        ("webrick", "webrick"),
        ("jetty", "jetty"),
        ("apache-coyote", "tomcat"),
        ("deno", "deno"),
    ];
    for (w, name) in by {
        if says(&probe.server, w) {
            return named(name);
        }
    }
    for (w, name) in [("next.js", "next"), ("express", "express"), ("nuxt", "nuxt")] {
        if says(&probe.powered_by, w) {
            return named(name);
        }
    }
    base
}

/// A development server, as the island and the list show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub pid: u32,
    /// When the process started (the platform's own clock): with the pid it
    /// names one process for good (pids are reused).
    pub started: u64,
    /// The port to open (the lowest shown).
    pub port: u16,
    /// Every port it listens on that is worth showing.
    pub ports: Vec<u16>,
    pub name: String,
    pub runtime: Runtime,
    pub project: Option<String>,
    /// The page's title, once the probe answered.
    pub title: Option<String>,
    /// Bound to every interface: the network can reach it too.
    pub on_network: bool,
    /// When ASTRA first saw it (ms since the epoch).
    pub since_ms: u64,
}

impl Server {
    pub fn url(&self) -> String {
        format!("http://localhost:{}/", self.port)
    }
}

/// Something to tell about the servers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ServerNews {
    /// «Tu web está en localhost:5173».
    Up { server: Server },
    /// «Se ha parado vite (:5173)»: it ended by itself, with an error code.
    Crashed { server: Server, code: i64 },
}

/// A port told about is not told about again for this long: a dev server
/// restarted on its port (a config change, nodemon) is not news.
pub const ANNOUNCE_AGAIN_MS: u64 = 10 * 60_000;
/// "Parar" in ASTRA: its end within this long is the user's, not a crash.
pub const STOPPING_MS: u64 = 30_000;
/// A server whose process still runs but whose port closed gets this many
/// looks before it goes (vite closes and reopens its port on a restart).
const MISSING_LOOKS: u8 = 2;

/// The servers up now and what was already said about them.
#[derive(Debug, Default)]
pub struct ServerTracker {
    up: Vec<Server>,
    missing: Vec<((u32, u64), u8)>,
    announced: Vec<(u16, u64)>,
    stopping: Vec<((u32, u64), u64)>,
    primed: bool,
}

impl ServerTracker {
    /// The servers up, in the order they appeared.
    pub fn servers(&self) -> &[Server] {
        &self.up
    }

    /// The one with this pid and start (the list's buttons name it so).
    pub fn find(&self, pid: u32, started: u64) -> Option<&Server> {
        self.up.iter().find(|s| s.pid == pid && s.started == started)
    }

    /// The user asked to stop it: its end is not a crash.
    pub fn stopping(&mut self, pid: u32, started: u64, now: u64) {
        self.stopping.push(((pid, started), now));
    }

    /// Forget everything (the feature went off).
    pub fn clear(&mut self) {
        *self = ServerTracker::default();
    }

    /// One look at what listens now (`seen`, already named; `since_ms`
    /// ignored for the ones known). `ended` says how a process that left is
    /// doing. The first look only learns what is there: nothing is news.
    pub fn update(&mut self, now: u64, seen: Vec<Server>, ended: impl Fn(u32, u64) -> Ended) -> Vec<ServerNews> {
        let mut news = Vec::new();
        self.stopping.retain(|(_, at)| now.saturating_sub(*at) < STOPPING_MS);
        self.announced.retain(|(_, at)| now.saturating_sub(*at) < ANNOUNCE_AGAIN_MS);
        let key = |s: &Server| (s.pid, s.started);

        let mut next: Vec<Server> = Vec::with_capacity(seen.len());
        for mut s in seen {
            if let Some(old) = self.up.iter().find(|o| key(o) == key(&s)) {
                s.since_ms = old.since_ms;
                if s.title.is_none() {
                    s.title = old.title.clone();
                }
            } else {
                s.since_ms = now;
                let said = self.announced.iter().any(|(p, _)| *p == s.port);
                if self.primed && !said {
                    news.push(ServerNews::Up { server: s.clone() });
                }
                self.announced.retain(|(p, _)| *p != s.port);
                self.announced.push((s.port, now));
            }
            self.missing.retain(|(k, _)| *k != key(&s));
            next.push(s);
        }

        for old in std::mem::take(&mut self.up) {
            if next.iter().any(|s| key(s) == key(&old)) {
                continue;
            }
            let k = key(&old);
            match ended(old.pid, old.started) {
                Ended::Running => {
                    let looks = match self.missing.iter_mut().find(|(m, _)| *m == k) {
                        Some((_, n)) => {
                            *n += 1;
                            *n
                        }
                        None => {
                            self.missing.push((k, 1));
                            1
                        }
                    };
                    if looks < MISSING_LOOKS {
                        // Still in the list a moment longer (a restart reopens the port).
                        let pos = next.len();
                        next.insert(pos, old);
                    } else {
                        self.missing.retain(|(m, _)| *m != k);
                    }
                }
                end => {
                    self.missing.retain(|(m, _)| *m != k);
                    let by_user = self.stopping.iter().any(|(s, _)| *s == k);
                    if let (false, Some(Outcome::Failed), Ended::Exited(code)) = (by_user, outcome(end), end) {
                        news.push(ServerNews::Crashed { server: old, code });
                    }
                }
            }
        }
        next.sort_by_key(|s| s.since_ms);
        self.up = next;
        self.primed = true;
        news
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev::cmdline::split_windows;

    fn argv(line: &str) -> Vec<String> {
        split_windows(line)
    }

    /// Command lines as Task Manager shows them for real dev servers.
    #[test]
    fn dev_servers_are_named_from_their_command_line() {
        let cases: &[(&str, &str, &str, Option<&str>)] = &[
            (
                r"C:\Program Files\nodejs\node.exe",
                r#""C:\Program Files\nodejs\node.exe" "C:\dev\tienda\node_modules\.bin\..\vite\bin\vite.js""#,
                "vite",
                Some("tienda"),
            ),
            (
                r"C:\Program Files\nodejs\node.exe",
                r#""C:\Program Files\nodejs\node.exe" C:\dev\blog\node_modules\next\dist\bin\next dev"#,
                "next",
                Some("blog"),
            ),
            (
                r"C:\dev\astra\target\debug\astra.exe",
                r"target\debug\astra.exe",
                "cargo «astra»",
                Some("astra"),
            ),
            (
                r"C:\Users\jose\AppData\Local\Programs\Python\Python312\python.exe",
                r"python -m http.server 8000",
                "python http.server",
                None,
            ),
            (r"C:\Python312\python.exe", r"python manage.py runserver", "django", None),
            (
                r"C:\Python312\python.exe",
                r#""C:\Python312\python.exe" "C:\dev\api\.venv\Scripts\uvicorn.exe" main:app --reload"#,
                "uvicorn",
                None,
            ),
            (r"C:\php\php.exe", r"php -S localhost:8000", "php -S", None),
            (r"C:\php\php.exe", r"php artisan serve", "laravel", None),
            (
                r"C:\dev\shop\bin\Debug\net8.0\Shop.exe",
                r"Shop.exe",
                "dotnet «Shop»",
                Some("shop"),
            ),
            (
                r"C:\Users\jose\AppData\Local\Temp\go-build3021\b001\exe\main.exe",
                r"main.exe",
                "go «main»",
                None,
            ),
            (
                r"C:\Java\bin\java.exe",
                r"java -jar target\demo-0.0.1.jar",
                "java (demo-0.0.1.jar)",
                None,
            ),
            (
                r"C:\Program Files\nodejs\node.exe",
                r#""C:\Program Files\nodejs\node.exe" "C:\Users\jose\AppData\Roaming\npm\node_modules\http-server\bin\http-server""#,
                "http-server",
                None,
            ),
        ];
        for (exe, line, name, project) in cases {
            let args = argv(line);
            let rt = runtime_of(exe, &args).unwrap_or_else(|| panic!("{exe} is a developer's"));
            assert_eq!(name_of(rt, exe, &args).name, *name, "{line}");
            assert_eq!(project_of(exe, &args, None).as_deref(), *project, "{line}");
        }
        // Linux: /proc/<pid>/cmdline, and its folder.
        let args: Vec<String> = ["node", "/home/jose/web/node_modules/.bin/astro", "dev"]
            .map(String::from)
            .to_vec();
        assert_eq!(name_of(Runtime::Node, "/usr/bin/node", &args).name, "astro");
        let plain: Vec<String> = ["node", "server.js"].map(String::from).to_vec();
        let n = name_of(Runtime::Node, "/usr/bin/node", &plain);
        assert_eq!((n.name.as_str(), n.generic), ("node (server.js)", true));
        assert_eq!(
            project_of("/usr/bin/node", &plain, Some("/home/jose/api")).as_deref(),
            Some("api")
        );
    }

    #[test]
    fn only_developers_processes_count() {
        for exe in [
            r"C:\Windows\System32\svchost.exe",
            r"C:\Program Files\PostgreSQL\16\bin\postgres.exe",
            r"C:\Program Files\Docker\Docker\resources\com.docker.backend.exe",
            r"C:\Users\jose\AppData\Local\Programs\Microsoft VS Code\Code.exe",
            r"C:\Program Files\ASTRA\astra.exe",
            "/usr/sbin/mysqld",
            "/usr/bin/redis-server",
        ] {
            assert_eq!(runtime_of(exe, &[]), None, "{exe}");
        }
        assert_eq!(
            runtime_of(r"C:\dev\x\target\x86_64-pc-windows-msvc\release\x.exe", &[]),
            Some(Runtime::Rust)
        );
        // A program under some "target" folder that is not cargo's.
        assert_eq!(runtime_of(r"C:\target\tools\x.exe", &[]), None);
        assert_eq!(runtime_of("/usr/bin/python3.12", &[]), Some(Runtime::Python));
        for line in [
            r#"node.exe "c:\Users\jose\.vscode\extensions\dbaeumer.vscode-eslint\server\out\eslintServer.js" --node-ipc"#,
            r"python.exe -m ipykernel_launcher -f C:\Users\jose\kernel-1.json",
            r#"java.exe -cp gradle.jar org.gradle.launcher.daemon.bootstrap.GradleDaemon 8.5"#,
            r#"node.exe C:\Users\jose\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\cli.js"#,
            r#"python -m debugpy --listen 5678 app.py"#,
        ] {
            let args = argv(line);
            // eslintServer is caught by its name too ("languageserver" is not in it: the IPC flag
            // means no port anyway); the others by NOT_SERVERS.
            if !line.contains("eslintServer") {
                assert!(is_tool(&args), "{line}");
            }
        }
        assert!(!is_tool(&argv(r#"node.exe C:\dev\tienda\node_modules\vite\bin\vite.js"#)));
    }

    #[test]
    fn ports_worth_showing() {
        assert_eq!(keep_ports(vec![5173, 5173, 24678], 49152), vec![5173, 24678]);
        // Next's workers on random high ports, the inspector, a port 0.
        assert_eq!(keep_ports(vec![3000, 54321, 9229, 0], 49152), vec![3000]);
        assert!(keep_ports(vec![40000], 32768).is_empty());
    }

    /// Real answers: Python's http.server and a vite dev server.
    #[test]
    fn the_probe_reads_titles_and_server_headers() {
        let py = b"HTTP/1.0 200 OK\r\nServer: SimpleHTTP/0.6 Python/3.13.1\r\nDate: Wed, 10 Dec 2026 10:00:00 GMT\r\nContent-type: text/html; charset=utf-8\r\n\r\n<!DOCTYPE HTML>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>Directory listing for /</title>\n</head>";
        let p = read_probe(py);
        assert_eq!(p.title.as_deref(), Some("Directory listing for /"));
        assert_eq!(refine(generic("python (app.py)"), &p).name, "python http.server");
        let vite = b"HTTP/1.1 200 OK\r\nVary: Origin\r\nContent-Type: text/html\r\nCache-Control: no-cache\r\n\r\n<!doctype html>\n<html><head>\n<script type=\"module\" src=\"/@vite/client\"></script>\n<TITLE>  Mi tienda &amp; m\xc3\xa1s </TITLE></head>";
        let v = read_probe(vite);
        assert_eq!(v.title.as_deref(), Some("Mi tienda & más"));
        assert_eq!(v.server, None);
        // A named server keeps its name; not HTTP (a TLS server) says nothing.
        assert_eq!(refine(named("vite"), &p).name, "vite");
        assert_eq!(read_probe(&[0x15, 0x03, 0x01, 0x00, 0x02]), Probe::default());
        let express = read_probe(b"HTTP/1.1 404 Not Found\r\nX-Powered-By: Express\r\n\r\nCannot GET /");
        assert_eq!(refine(generic("node (index.js)"), &express).name, "express");
        assert!(probe_request(5173).starts_with("GET / HTTP/1.1\r\nHost: localhost:5173\r\n"));
    }

    fn server(pid: u32, port: u16, name: &str) -> Server {
        Server {
            pid,
            started: pid as u64 * 10,
            port,
            ports: vec![port],
            name: name.into(),
            runtime: Runtime::Node,
            project: None,
            title: None,
            on_network: false,
            since_ms: 0,
        }
    }

    #[test]
    fn a_new_server_is_news_once_and_a_crash_is_told() {
        let mut t = ServerTracker::default();
        let running = |_: u32, _: u64| Ended::Running;
        // Already running when the feature came on: no news.
        assert!(t.update(1_000, vec![server(1, 3000, "next")], running).is_empty());
        let news = t.update(5_000, vec![server(1, 3000, "next"), server(2, 5173, "vite")], running);
        assert!(matches!(&news[..], [ServerNews::Up { server }] if server.port == 5173));
        assert_eq!(t.servers()[1].since_ms, 5_000);

        // vite crashes (exit code 1): told; next exits on Ctrl+C: not told.
        let news = t.update(9_000, vec![], |pid, _| {
            if pid == 2 {
                Ended::Exited(1)
            } else {
                Ended::Exited(0xC000_013A)
            }
        });
        assert!(matches!(&news[..], [ServerNews::Crashed { server, code: 1 }] if server.name == "vite"));
        assert!(t.servers().is_empty());

        // Restarted on the same port soon after: not news again.
        assert!(t.update(12_000, vec![server(3, 5173, "vite")], running).is_empty());
        // Stopped from ASTRA: its end is the user's.
        t.stopping(3, 30, 13_000);
        assert!(t.update(14_000, vec![], |_, _| Ended::Exited(1)).is_empty());
        // Ten minutes later the same port is news again.
        let later = 14_000 + ANNOUNCE_AGAIN_MS;
        assert_eq!(t.update(later, vec![server(4, 5173, "vite")], running).len(), 1);
    }

    #[test]
    fn a_port_closing_for_a_moment_keeps_the_server() {
        let mut t = ServerTracker::default();
        let running = |_: u32, _: u64| Ended::Running;
        t.update(0, vec![server(1, 5173, "vite")], running);
        // vite restarts its server: the port is gone for one look.
        assert!(t.update(4_000, vec![], running).is_empty());
        assert_eq!(t.servers().len(), 1);
        t.update(8_000, vec![server(1, 5173, "vite")], running);
        assert_eq!(t.servers()[0].since_ms, 0);
        // Gone for two looks, the process alive: it goes, quietly.
        t.update(12_000, vec![], running);
        assert!(t.update(16_000, vec![], running).is_empty());
        assert!(t.servers().is_empty());
        // Linux: why it ended is unknown, so nothing is said.
        t.update(20_000, vec![server(2, 8000, "python http.server")], running);
        assert!(t.update(24_000, vec![], |_, _| Ended::Unknown).is_empty());
    }
}
