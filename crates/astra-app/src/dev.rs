//! «Para programar» on the island: the user's local development servers
//! («Tu web está en localhost:5173», a red alert when one stops by itself)
//! and their builds and tests («Compilando · cargo (astra) · 0:42», then
//! «✓ Listo» or «✗ Falló» from the real exit code), each on its own switch
//! (`general.dev`, Settings › Agentes de código › Programación).
//!
//! What it reads: the system's own tables of processes and listening ports
//! (`astra_platform::dev`), a process's program and command line, and — for
//! a server seen for the first time — one `GET /` to `127.0.0.1:<port>` for
//! its page title (localhost only, never the network). Nothing is kept on
//! disk and nothing leaves the PC.
//!
//! `astra run <command>` (the `astra` helper, a copy of `astra-hook`) sends
//! its command's output over the user's own local channel (a named pipe
//! only this Windows user can open; a socket in the user's private runtime
//! folder on Linux): ASTRA reads progress and errors from it
//! (`astra_core::dev::diagnostics`) and a tap on an error opens VS Code at
//! that file and line. That channel is open only while «Compilaciones y
//! tests» is on; otherwise the helper runs the command by itself.
//!
//! «Parar» ends a server only when the user asks (the page confirms first),
//! and only the very process listed (its pid *and* its start time).

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use astra_core::config::DevSettings;
use astra_core::dev::builds::{self, Build, BuildNews, BuildState, BuildTracker, Seen};
use astra_core::dev::diagnostics::{self, Parser};
use astra_core::dev::servers::{self, Bind, Server, ServerNews, ServerTracker};
use astra_core::dev::Ended;
use astra_platform::dev::{Detail, Watch};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncReadExt as _;

use crate::quick::{self, Hud};
use crate::{surface, AppCore};

/// How often the processes are looked at.
const EVERY: Duration = Duration::from_secs(2);
/// The page title probe: short, it is a local server or nothing.
const PROBE_TIMEOUT: Duration = Duration::from_millis(400);
const PROBE_MAX: usize = 16 * 1024;
/// `astra run`'s progress reaches the page at most this often.
const RUN_EMIT_EVERY: Duration = Duration::from_millis(300);

/// Programs worth asking for their command line: runtimes that serve, and
/// the build tools `astra_core::dev::builds::classify` knows.
const ASKED: &[&str] = &[
    "node",
    "nodejs",
    "bun",
    "deno",
    "pnpm",
    "cargo",
    "rustc",
    "dotnet",
    "msbuild",
    "go",
    "java",
    "javaw",
    "py",
    "pythonw",
    "pytest",
    "py.test",
    "mypy",
    "make",
    "gmake",
    "mingw32-make",
    "nmake",
    "cmake",
    "ctest",
    "ninja",
    "ruby",
    "rubyw",
    "puma",
    "rails",
    "rackup",
    "jekyll",
    "php",
    "php-cgi",
    "symfony",
    "frankenphp",
    "hugo",
    "uvicorn",
    "gunicorn",
    "flask",
    "streamlit",
    "hypercorn",
    "fastapi",
    "mkdocs",
    "daphne",
];

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn stem(name: &str) -> String {
    let n = name.to_ascii_lowercase();
    n.strip_suffix(".exe").map(str::to_string).unwrap_or(n)
}

fn asked(name: &str) -> bool {
    let s = stem(name);
    ASKED.contains(&s.as_str()) || s.starts_with("python")
}

/// What the page shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DevNow {
    pub servers: Vec<Server>,
    pub builds: Vec<Build>,
}

#[derive(Default)]
struct State {
    servers: ServerTracker,
    builds: BuildTracker,
    /// Handles kept on the servers and builds, to learn how they end.
    watches: HashMap<(u32, u64), Watch>,
    /// What each process is (asked once per process).
    details: HashMap<(u32, String), Option<Detail>>,
    /// Servers whose page was already asked for its title.
    probed: HashSet<(u32, u64)>,
    /// The folder each `astra run` ran in (to find an error's file).
    run_cwds: HashMap<String, PathBuf>,
    last: Option<DevNow>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));
/// The looking thread, while either switch is on.
static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
/// `astra run`'s channel, while «Compilaciones y tests» is on.
static RUN_SERVER: Mutex<Option<(tauri::async_runtime::JoinHandle<()>, Arc<tokio::sync::Notify>)>> = Mutex::new(None);

fn settings(core: &AppCore) -> DevSettings {
    core.general.lock().dev.clone()
}

/// The switches changed (or ASTRA started): start or stop what they ask for.
pub fn apply(app: &AppHandle, core: &Arc<AppCore>) {
    let s = settings(core);
    if s.builds {
        install_helper(core);
        start_run_server(app, core);
    } else {
        stop_run_server();
    }
    {
        let mut st = STATE.lock();
        if !s.servers {
            st.servers.clear();
            st.probed.clear();
        }
        if !s.builds {
            st.builds.clear();
            st.run_cwds.clear();
        }
    }
    if s.servers || s.builds {
        start(app, core);
        emit(app, core);
    } else {
        if let Some(stop) = RUNNING.lock().take() {
            stop.store(true, Ordering::SeqCst);
        }
        let mut st = STATE.lock();
        st.watches.clear();
        st.details.clear();
        st.last = None;
        drop(st);
        let _ = app.emit_to(surface::LABEL, "astra://dev", DevNow::default());
    }
}

fn start(app: &AppHandle, core: &Arc<AppCore>) {
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut r = RUNNING.lock();
        if r.is_some() {
            return;
        }
        *r = Some(stop.clone());
    }
    let (app, core) = (app.clone(), core.clone());
    let spawned = std::thread::Builder::new().name("astra-dev".into()).spawn(move || {
        // The first look only learns what is already there.
        while !stop.load(Ordering::SeqCst) {
            look(&app, &core);
            std::thread::sleep(EVERY);
        }
    });
    if spawned.is_err() {
        *RUNNING.lock() = None;
    }
}

/// What the page shows now.
fn now_of(st: &State, s: &DevSettings, now: u64) -> DevNow {
    DevNow {
        servers: if s.servers {
            st.servers.servers().to_vec()
        } else {
            Vec::new()
        },
        builds: if s.builds {
            st.builds.visible(now, u64::from(s.build_min_secs) * 1000)
        } else {
            Vec::new()
        },
    }
}

fn emit(app: &AppHandle, core: &AppCore) {
    let s = settings(core);
    let mut st = STATE.lock();
    let now = now_of(&st, &s, now_ms());
    if st.last.as_ref() == Some(&now) {
        return;
    }
    st.last = Some(now.clone());
    drop(st);
    let _ = app.emit_to(surface::LABEL, "astra://dev", now);
}

/// One look at the processes and the listening ports.
fn look(app: &AppHandle, core: &AppCore) {
    let s = settings(core);
    if !s.servers && !s.builds {
        return;
    }
    let procs = astra_platform::dev::processes();
    let parents: HashMap<u32, u32> = procs.iter().map(|p| (p.pid, p.ppid)).collect();
    let ancestors = |pid: u32| {
        let mut out = Vec::new();
        let mut at = pid;
        while let Some(&pp) = parents.get(&at) {
            if pp == 0 || pp == at || out.contains(&pp) || out.len() > 32 {
                break;
            }
            out.push(pp);
            at = pp;
        }
        out
    };
    let now = now_ms();
    let mut st = STATE.lock();
    // What each process is: asked once, forgotten when it is gone.
    let alive: HashSet<(u32, String)> = procs
        .iter()
        .filter(|p| asked(&p.name))
        .map(|p| (p.pid, p.name.clone()))
        .collect();
    st.details.retain(|k, _| alive.contains(k));
    for k in &alive {
        if !st.details.contains_key(k) {
            let d = astra_platform::dev::detail(k.0);
            st.details.insert(k.clone(), d);
        }
    }
    let details: HashMap<u32, Detail> = st
        .details
        .iter()
        .filter_map(|((pid, _), d)| d.clone().map(|d| (*pid, d)))
        .collect();

    let mut server_news = Vec::new();
    if s.servers {
        let dynamic = astra_platform::dev::dynamic_port_start();
        let mut by_pid: HashMap<u32, (Vec<u16>, bool)> = HashMap::new();
        for l in astra_platform::dev::listeners() {
            let e = by_pid.entry(l.pid).or_default();
            e.0.push(l.port);
            e.1 |= l.bind == Bind::Any;
        }
        let mut seen = Vec::new();
        for (pid, (ports, any)) in by_pid {
            let Some(d) = details.get(&pid) else { continue };
            let Some(runtime) = servers::runtime_of(&d.exe, &d.args) else {
                continue;
            };
            if servers::is_tool(&d.args) {
                continue;
            }
            let ports = servers::keep_ports(ports, dynamic);
            let Some(&port) = ports.first() else { continue };
            let mut naming = servers::name_of(runtime, &d.exe, &d.args);
            let key = (pid, d.started);
            let mut title = None;
            if !st.probed.contains(&key) && st.servers.find(pid, d.started).is_none() {
                st.probed.insert(key);
                let probe = probe(port);
                title.clone_from(&probe.title);
                naming = servers::refine(naming, &probe);
            } else if let Some(old) = st.servers.find(pid, d.started) {
                naming.name.clone_from(&old.name);
            }
            if let std::collections::hash_map::Entry::Vacant(e) = st.watches.entry(key) {
                if let Some(w) = Watch::open(pid, d.started) {
                    e.insert(w);
                }
            }
            seen.push(Server {
                pid,
                started: d.started,
                port,
                ports,
                name: naming.name,
                runtime,
                project: servers::project_of(&d.exe, &d.args, d.cwd.as_deref()),
                title,
                on_network: any,
                since_ms: 0,
            });
        }
        let State { servers, watches, .. } = &mut *st;
        server_news = servers.update(now, seen, |pid, started| {
            watches.get(&(pid, started)).map_or(Ended::Unknown, Watch::ended)
        });
    }

    let mut build_news = Vec::new();
    if s.builds {
        let mut seen = Vec::new();
        let mut hints = Vec::new();
        for (pid, d) in &details {
            if let Some(kind) = builds::classify(&d.exe, &d.args) {
                let project = builds::project_hint(&d.args).or_else(|| d.cwd.as_deref().and_then(folder_name));
                seen.push(Seen {
                    pid: *pid,
                    started: d.started,
                    started_ms: d.started_ms,
                    kind,
                    project,
                });
            } else if stem(d.exe.rsplit(['\\', '/']).next().unwrap_or("")) == "rustc" {
                if let Some(p) = builds::project_hint(&d.args) {
                    hints.push((*pid, p));
                }
            }
        }
        for s in &seen {
            let key = (s.pid, s.started);
            if let std::collections::hash_map::Entry::Vacant(e) = st.watches.entry(key) {
                if let Some(w) = Watch::open(s.pid, s.started) {
                    e.insert(w);
                }
            }
        }
        let min_ms = u64::from(s.build_min_secs) * 1000;
        let State { builds, watches, .. } = &mut *st;
        build_news = builds.update(now, &seen, ancestors, min_ms, |pid, started| {
            watches.get(&(pid, started)).map_or(Ended::Unknown, Watch::ended)
        });
        for (pid, project) in hints {
            let a = ancestors(pid);
            if builds.wants_project(&a) {
                builds.hint_project(&a, project);
            }
        }
    }
    // Handles on what is no longer listed anywhere.
    let keep: HashSet<(u32, u64)> = st
        .servers
        .servers()
        .iter()
        .map(|s| (s.pid, s.started))
        .chain(st.builds.all().iter().filter(|b| b.running()).map(|b| (b.pid, b.started)))
        .collect();
    st.watches.retain(|k, _| keep.contains(k));
    st.probed.retain(|k| keep.contains(k));
    let live: HashSet<String> = st.builds.all().iter().map(|b| b.id.clone()).collect();
    st.run_cwds.retain(|id, _| live.contains(id));
    drop(st);

    for n in server_news {
        tell_server(app, core, n);
    }
    for n in build_news {
        tell_build(app, core, &n);
    }
    emit(app, core);
}

fn folder_name(path: &str) -> Option<String> {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
}

/// One `GET /` to this PC only: the page's title, and what the server says it is.
fn probe(port: u16) -> servers::Probe {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, PROBE_TIMEOUT) else {
        return servers::Probe::default();
    };
    let _ = stream.set_read_timeout(Some(PROBE_TIMEOUT));
    let _ = stream.set_write_timeout(Some(PROBE_TIMEOUT));
    if stream.write_all(servers::probe_request(port).as_bytes()).is_err() {
        return servers::Probe::default();
    }
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let deadline = Instant::now() + PROBE_TIMEOUT;
    while buf.len() < PROBE_MAX && Instant::now() < deadline {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n.min(PROBE_MAX - buf.len())]),
        }
    }
    servers::read_probe(&buf)
}

fn tell_server(app: &AppHandle, core: &AppCore, news: ServerNews) {
    let hud = match news {
        ServerNews::Up { server } => Hud::DevServer {
            name: server.name,
            port: server.port,
            project: server.project,
        },
        ServerNews::Crashed { server, code } => Hud::DevServerDown {
            name: server.name,
            port: server.port,
            code,
        },
    };
    quick::show(app, core, hud);
}

fn tell_build(app: &AppHandle, core: &AppCore, news: &BuildNews) {
    let b = &news.build;
    // A build the user stopped (Ctrl+C) is not news.
    if b.state == BuildState::Stopped || b.state == BuildState::Running {
        return;
    }
    quick::show(
        app,
        core,
        Hud::Build {
            label: builds::label_of(b),
            state: b.state,
            elapsed_ms: b.ended_ms.unwrap_or(b.started_ms).saturating_sub(b.started_ms),
            errors: b.errors,
            warnings: b.warnings,
        },
    );
}

// ── `astra run` ─────────────────────────────────────────────────────────────

/// The `astra` helper next to the hook relay (`<data>\bin\astra.exe`), so a
/// terminal with that folder on its PATH can run `astra run cargo build`.
pub fn helper_path(core: &AppCore) -> PathBuf {
    let hook = crate::agents::hook_exe_path(core);
    let name = if cfg!(windows) { "astra.exe" } else { "astra" };
    hook.with_file_name(name)
}

fn install_helper(core: &AppCore) {
    let dest = helper_path(core);
    // The relay itself, put in place by the agents' setup (or ASTRA's own copy).
    let src = crate::agents::hook_exe_path(core);
    let src = if src.exists() {
        src
    } else {
        match std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join(src.file_name().unwrap_or_default())))
        {
            Some(p) if p.exists() => p,
            _ => return,
        }
    };
    let same = match (std::fs::metadata(&src), std::fs::metadata(&dest)) {
        (Ok(a), Ok(b)) if a.len() == b.len() => matches!((std::fs::read(&src), std::fs::read(&dest)), (Ok(x), Ok(y)) if x == y),
        _ => false,
    };
    if same {
        return;
    }
    if let Some(dir) = dest.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(err) = crate::agents::install_relay(&src, &dest) {
        tracing::warn!(target: "dev", %err, "cannot put the astra helper in place");
    }
}

/// One `astra run` going on.
struct Run {
    id: String,
    parser: Parser,
    partial: String,
    last_emit: Instant,
}

fn run_line(app: &AppHandle, core: &AppCore, run: &mut Option<Run>, line: &[u8]) {
    use astra_core::dev::run::{read, RunMessage};
    let Some(msg) = read(line) else { return };
    if !settings(core).builds {
        return;
    }
    match msg {
        RunMessage::Start { argv, cwd, pid } => {
            if run.is_some() {
                return;
            }
            let kind = builds::run_kind(&argv);
            let project = folder_name(&cwd);
            let mut st = STATE.lock();
            let id = st.builds.run_started(pid, kind, project, now_ms());
            st.run_cwds.insert(id.clone(), PathBuf::from(&cwd));
            drop(st);
            *run = Some(Run {
                id,
                parser: Parser::new(argv.first().map(String::as_str).unwrap_or("")),
                partial: String::new(),
                last_emit: Instant::now(),
            });
            emit(app, core);
        }
        RunMessage::Out { s } => {
            let Some(r) = run.as_mut() else { return };
            r.partial.push_str(&s);
            // cargo's progress bar ends its lines with \r, not \n.
            while let Some(i) = r.partial.find(['\n', '\r']) {
                let line: String = r.partial.drain(..=i).collect();
                r.parser.line(&line);
            }
            if r.partial.len() > astra_core::dev::run::MAX_LINE {
                r.partial.clear();
            }
            if r.last_emit.elapsed() >= RUN_EMIT_EVERY {
                r.last_emit = Instant::now();
                let d = r.parser.sorted();
                STATE
                    .lock()
                    .builds
                    .run_progress(&r.id, r.parser.progress(), r.parser.errors(), r.parser.warnings(), &d);
                emit(app, core);
            }
        }
        RunMessage::Dropped { .. } => {}
        RunMessage::End { code } => {
            if let Some(r) = run.take() {
                finish_run(app, core, r, code);
            }
        }
    }
}

fn finish_run(app: &AppHandle, core: &AppCore, mut r: Run, code: Option<i64>) {
    if !r.partial.is_empty() {
        let rest = std::mem::take(&mut r.partial);
        r.parser.line(&rest);
    }
    let d = r.parser.sorted();
    let news = {
        let mut st = STATE.lock();
        st.builds
            .run_progress(&r.id, None, r.parser.errors(), r.parser.warnings(), &d);
        st.builds.run_ended(&r.id, code, now_ms())
    };
    if let Some(n) = news {
        tell_build(app, core, &n);
    }
    emit(app, core);
}

async fn serve_connection<S: tokio::io::AsyncRead + Unpin>(app: AppHandle, core: Arc<AppCore>, stream: S) {
    use tokio::io::{AsyncBufReadExt, BufReader};
    let mut reader = BufReader::new(stream);
    let mut run: Option<Run> = None;
    let mut line = Vec::new();
    loop {
        line.clear();
        // A line longer than the limit ends the conversation.
        let mut limited = (&mut reader).take(astra_core::dev::run::MAX_LINE as u64 + 1);
        match limited.read_until(b'\n', &mut line).await {
            Ok(0) | Err(_) => break,
            Ok(n) if n > astra_core::dev::run::MAX_LINE => break,
            Ok(_) => run_line(&app, &core, &mut run, &line),
        }
    }
    // The helper went away without saying how it ended.
    if let Some(r) = run.take() {
        finish_run(&app, &core, r, None);
    }
}

fn start_run_server(app: &AppHandle, core: &Arc<AppCore>) {
    let mut slot = RUN_SERVER.lock();
    if slot.is_some() {
        return;
    }
    let stop = Arc::new(tokio::sync::Notify::new());
    let (app, core, s) = (app.clone(), core.clone(), stop.clone());
    let handle = tauri::async_runtime::spawn(async move { run_server::serve(app, core, s).await });
    *slot = Some((handle, stop));
}

fn stop_run_server() {
    if let Some((handle, stop)) = RUN_SERVER.lock().take() {
        stop.notify_waiters();
        stop.notify_one();
        handle.abort();
    }
}

#[cfg(windows)]
mod run_server {
    use super::*;
    use astra_platform::agents::{run_pipe_name, PipeSecurity};
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    fn create(name: &str, security: Option<&PipeSecurity>, first: bool) -> std::io::Result<NamedPipeServer> {
        let mut opts = ServerOptions::new();
        opts.first_pipe_instance(first).reject_remote_clients(true);
        match security {
            // SAFETY: the attributes outlive the call (owned by `serve`).
            Some(sec) => unsafe { opts.create_with_security_attributes_raw(name, sec.as_raw()) },
            None => opts.create(name),
        }
    }

    pub(super) async fn serve(app: AppHandle, core: Arc<AppCore>, stop: Arc<tokio::sync::Notify>) {
        let name = run_pipe_name();
        // Only this Windows user may open it; without that, no channel at all.
        let Some(security) = PipeSecurity::current_user_only() else {
            tracing::warn!(target: "dev", "no per-user DACL for astra run's pipe: not opened");
            return;
        };
        let mut tries = 0;
        let mut server = loop {
            match create(&name, Some(&security), true) {
                Ok(s) => break s,
                Err(_) if tries < 15 => {
                    tries += 1;
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
                Err(err) => {
                    tracing::warn!(target: "dev", %err, "cannot open astra run's pipe");
                    return;
                }
            }
        };
        loop {
            tokio::select! {
                _ = stop.notified() => return,
                r = server.connect() => {
                    if r.is_err() {
                        let _ = server.disconnect();
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        if let Ok(s) = create(&name, Some(&security), false) {
                            server = s;
                        }
                        continue;
                    }
                }
            }
            let next = loop {
                match create(&name, Some(&security), false) {
                    Ok(s) => break s,
                    Err(_) => tokio::time::sleep(Duration::from_millis(500)).await,
                }
            };
            let connected = std::mem::replace(&mut server, next);
            let (app, core) = (app.clone(), core.clone());
            tauri::async_runtime::spawn(async move { serve_connection(app, core, connected).await });
        }
    }
}

#[cfg(unix)]
mod run_server {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tokio::net::UnixListener;

    pub(super) async fn serve(app: AppHandle, core: Arc<AppCore>, stop: Arc<tokio::sync::Notify>) {
        // Only in the user's private runtime folder (never /tmp).
        let Some(path) = crate::agents::server::socket_named("astra-run.sock") else {
            return;
        };
        if std::os::unix::net::UnixStream::connect(&path).is_ok() {
            tracing::warn!(target: "dev", "another ASTRA serves astra run's socket");
            return;
        }
        let _ = std::fs::remove_file(&path);
        let Ok(listener) = UnixListener::bind(&path) else { return };
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        loop {
            tokio::select! {
                _ = stop.notified() => {
                    let _ = std::fs::remove_file(&path);
                    return;
                }
                r = listener.accept() => match r {
                    Ok((stream, _)) => {
                        let (app, core) = (app.clone(), core.clone());
                        tauri::async_runtime::spawn(async move { serve_connection(app, core, stream).await });
                    }
                    Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
                }
            }
        }
    }
}

// ── Commands ────────────────────────────────────────────────────────────────

/// What the page shows now (it asks when it starts).
#[tauri::command]
pub fn dev_now(core: tauri::State<'_, Arc<AppCore>>) -> DevNow {
    let s = settings(&core);
    now_of(&STATE.lock(), &s, now_ms())
}

/// Opens a server listed now in the browser (`http://localhost:<port>/`).
#[tauri::command]
pub fn dev_open(port: u16) -> Result<(), String> {
    let known = STATE.lock().servers.servers().iter().any(|s| s.ports.contains(&port));
    if !known {
        return Err("unknown".into());
    }
    if astra_platform::open::open_url(&format!("http://localhost:{port}/")) {
        Ok(())
    } else {
        Err("open".into())
    }
}

/// «Copiar»: a server listed now's address on the clipboard.
#[tauri::command]
pub async fn dev_copy(app: AppHandle, port: u16) -> Result<bool, String> {
    let known = STATE.lock().servers.servers().iter().any(|s| s.ports.contains(&port));
    if !known {
        return Err("unknown".into());
    }
    crate::input::write_text(&app, format!("http://localhost:{port}/")).await
}

/// «Parar» (the page asked «¿Seguro?» first): ends the server listed with
/// this pid on this port — never another process that took its pid since.
#[tauri::command]
pub async fn dev_stop(core: tauri::State<'_, Arc<AppCore>>, pid: u32, port: u16) -> Result<(), String> {
    if !settings(&core).servers {
        return Err("off".into());
    }
    let started = {
        let mut st = STATE.lock();
        let found = st
            .servers
            .servers()
            .iter()
            .find(|s| s.pid == pid && s.ports.contains(&port))
            .map(|s| s.started);
        let Some(started) = found else { return Err("unknown".into()) };
        st.servers.stopping(pid, started, now_ms());
        started
    };
    let ok = tauri::async_runtime::spawn_blocking(move || astra_platform::dev::terminate(pid, started))
        .await
        .unwrap_or(false);
    if ok {
        tracing::info!(target: "dev", pid, port, "server stopped at the user's request");
        Ok(())
    } else {
        Err("stop".into())
    }
}

/// Opens VS Code at an error of a build that `astra run` read (its file must
/// exist under the folder the command ran in, or be an absolute path).
#[tauri::command]
pub fn dev_open_error(id: String, index: usize) -> Result<(), String> {
    let (cwd, d) = {
        let st = STATE.lock();
        let b = st.builds.get(&id).ok_or("unknown")?;
        let d = b.diagnostics.get(index).cloned().ok_or("unknown")?;
        (st.run_cwds.get(&id).cloned().ok_or("unknown")?, d)
    };
    let path = diagnostics::locate(&cwd, &d.file, |p| p.is_file()).ok_or("gone")?;
    let mut at = path.to_string_lossy().into_owned();
    if let Some(line) = d.line {
        at.push_str(&format!(":{line}"));
        if let Some(col) = d.col {
            at.push_str(&format!(":{col}"));
        }
    }
    if astra_platform::open::open_url(&astra_platform::agents::vscode_url(&at)) {
        Ok(())
    } else {
        Err("open".into())
    }
}

/// Whether the `astra` helper is in place and its folder on the user's PATH.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HelperStatus {
    pub installed: bool,
    /// None: the PATH could not be read (or this system has no user PATH to change).
    pub on_path: Option<bool>,
    pub folder: String,
}

#[tauri::command]
pub fn dev_helper_status(core: tauri::State<'_, Arc<AppCore>>) -> HelperStatus {
    let path = helper_path(&core);
    let folder = path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    HelperStatus {
        installed: path.exists(),
        on_path: astra_platform::dev::user_path_has(&folder),
        folder,
    }
}

/// «Añadir a la terminal»: the helper's folder at the end of the user's own
/// PATH (only when the user presses it; new terminals see it).
#[tauri::command]
pub async fn dev_helper_add_to_path(core: tauri::State<'_, Arc<AppCore>>) -> Result<bool, String> {
    install_helper(&core);
    let path = helper_path(&core);
    if !path.exists() {
        return Err("missing".into());
    }
    let folder = path.parent().map(|p| p.to_string_lossy().into_owned()).ok_or("missing")?;
    tauri::async_runtime::spawn_blocking(move || astra_platform::dev::add_to_user_path(&folder))
        .await
        .map_err(|_| "system".to_string())?
}
