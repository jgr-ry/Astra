//! Claude Code in the drop: the relay server `astra-hook` talks to, the agent
//! sessions, and permission requests answered from the panel.
//!
//! Claude Code is never blocked by us:
//!   * `astra-hook` gives the connection 300 ms and exits cleanly if we are closed;
//!   * we only wait for a human once the panel has *confirmed* the card is on
//!     screen (800 ms), so a UI that is not listening costs Claude Code almost
//!     nothing;
//!   * whatever happens we let go after 108 s, before the relay's own 110 s,
//!     and the terminal takes over. If the relay goes away first (the request
//!     was answered in the terminal) the card disappears at once.
//!
//! What we write back is the bare word `allow` or `deny`, or for a question
//! the chosen option numbers (`{"picks":[[0]]}`); turning that into the
//! documented hook JSON is the relay's job, so the wire format the agents
//! expect lives in exactly one place.
//!
//! Windows: a named pipe with a current-user DACL. Linux: a Unix socket in
//! `$XDG_RUNTIME_DIR` (only the user can reach that folder), mode 0600.
//!
//! The pipe gets an explicit DACL (current user only), the session rules live
//! in the core (`astra_core::agents`), and events also go on the bus.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::agents::{Agents, Alert, HookEvent};
use astra_core::bus::topics;
use astra_core::Source;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{mpsc, Notify};

use crate::{surface, AppCore};

/// Slightly under the relay's own 110 s wait, so we always answer first.
const DECISION_TIMEOUT: Duration = Duration::from_secs(108);
/// How long the panel gets to say "the card is up".
const ACK_TIMEOUT: Duration = Duration::from_millis(800);
/// A relay that connects and then says nothing gets this long.
const READ_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_PAYLOAD: usize = 1 << 20;
#[cfg(windows)]
pub const HOOK_EXE: &str = "astra-hook.exe";
#[cfg(not(windows))]
pub const HOOK_EXE: &str = "astra-hook";

/// Slightly under the relay's own 125 s wait for a question.
const QUESTION_TIMEOUT: Duration = Duration::from_secs(123);

/// What the panel can say about a request (permission or question).
enum Reply {
    /// The card is on screen and a human can act on it.
    Ack,
    /// A human answered: `allow`, `deny`, or a question's picks as JSON.
    Decision(String),
    /// Nobody can act on it.
    Decline,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentsPayload {
    #[serde(flatten)]
    agents: Agents,
    /// The session the overview shows first.
    focus: Option<String>,
}

struct Service {
    app: AppHandle,
    core: Arc<AppCore>,
    agents: Mutex<Agents>,
    pending: Mutex<HashMap<String, mpsc::Sender<Reply>>>,
    paused: AtomicBool,
    tick: Notify,
}

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();
/// The relay pipe server, while the Claude Code feature is on.
static SERVER: Mutex<Option<tauri::async_runtime::JoinHandle<()>>> = Mutex::new(None);
/// The tasks serving one relay connection each: stopped with the server, so a
/// connected pipe instance cannot outlive it (and block the next one).
static CONNECTIONS: Mutex<Vec<tauri::async_runtime::JoinHandle<()>>> = Mutex::new(Vec::new());

/// Keeps a connection's task, forgetting the ones already done.
fn track(task: tauri::async_runtime::JoinHandle<()>) {
    let mut all = CONNECTIONS.lock();
    all.retain(|t| !t.inner().is_finished());
    all.push(task);
}
static COUNTER: AtomicU64 = AtomicU64::new(1);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

impl Service {
    fn payload(&self) -> AgentsPayload {
        let agents = self.agents.lock();
        AgentsPayload {
            focus: agents.focus().map(|s| s.id.clone()),
            agents: agents.clone(),
        }
    }

    fn publish(&self) {
        let payload = self.payload();
        self.core.bus.publish(
            topics::AGENTS_CHANGED,
            Source::Service("agents".into()),
            json!({
                "sessions": payload.agents.sessions.len(),
                "approval": payload.agents.approval.is_some(),
            }),
        );
        let _ = self.app.emit_to(surface::LABEL, "astra://agents", payload);
    }

    fn apply(&self, ev: &HookEvent) -> astra_core::agents::Outcome {
        let paused = self.paused.load(Ordering::Relaxed);
        let (game, follow) = {
            let g = self.core.general.lock();
            (g.game_mode, g.follow_windows_quiet)
        };
        // Game mode: with a full-screen game in front a request goes back to
        // the terminal at once, like ASTRA's own Do not disturb.
        let away = paused || (ev.request_id.is_some() && game && surface::fullscreen_in_front());
        let out = self.agents.lock().apply(ev, now_ms(), away);
        tracing::debug!(target: "agents", event = %ev.name, changed = out.changed, alert = ?out.alert, "hook");
        if out.changed {
            self.publish();
            self.tick.notify_one();
        }
        if let Some(alert) = out.alert {
            let kind = match alert {
                Alert::Approval => "approval",
                Alert::Question => "question",
                Alert::Finished => "finished",
                Alert::Error => "error",
            };
            self.core
                .bus
                .publish(topics::AGENT_ALERT, Source::Service("agents".into()), json!({ "kind": kind }));
        }
        let announce = |a: Alert| match a {
            Alert::Finished | Alert::Error => self.core.general.lock().announce_agent_finished,
            Alert::Approval | Alert::Question => true,
        };
        // «Avisos del PC en el iPhone»: a request that waits in ASTRA (not
        // one sent back to the terminal) reaches the phone too.
        if out.alert == Some(Alert::Approval) && !away {
            let who = self
                .agents
                .lock()
                .approval
                .as_ref()
                .map(|a| (a.agent.clone(), a.tool.clone(), a.project.clone()));
            if let Some((agent, tool, project)) = who {
                crate::push::alert_t(
                    &self.core,
                    astra_core::webpush::Kind::Agent,
                    &[("agent", &agent), ("tool", &tool), ("project", &project)],
                );
            }
        }
        if let Some(alert) = out.alert.filter(|a| !paused && announce(*a)) {
            // Windows' Do not disturb (when ASTRA follows it) only keeps things
            // quiet: a request still waits in the drop, which just does not
            // open by itself (as Settings › Notifications says).
            let windows_quiet = follow && astra_platform::power::quiet() == Some(astra_platform::power::Quiet::DoNotDisturb);
            // A question or a permission request needs the user, whatever they
            // are doing; "finished" is news and waits out a full-screen game.
            let urgent = matches!(alert, Alert::Approval | Alert::Question);
            if let (false, Some(s)) = (windows_quiet, surface::surface()) {
                s.alert(urgent);
            }
        }
        out
    }

    fn settle(&self, request_id: &str) {
        let changed = {
            let mut agents = self.agents.lock();
            let now = now_ms();
            agents.settle(request_id, now) | agents.settle_question(request_id, now)
        };
        if changed {
            self.publish();
        }
    }

    fn send(&self, request_id: &str, reply: Reply, keep: bool) -> bool {
        let tx = {
            let mut pending = self.pending.lock();
            if keep {
                pending.get(request_id).cloned()
            } else {
                pending.remove(request_id)
            }
        };
        match tx {
            Some(tx) => tx.try_send(reply).is_ok(),
            None => {
                tracing::debug!(target: "agents", request_id, "reply for a request that is gone");
                false
            }
        }
    }
}

/// Where Claude Code's hook command points: `%LOCALAPPDATA%\ASTRA\bin\astra-hook.exe`.
pub fn hook_exe_path(core: &AppCore) -> PathBuf {
    core.paths.root.join("bin").join(HOOK_EXE)
}

/// Copies the relay next to ASTRA's data, so the path written into Claude
/// Code's settings never changes with an update or a rebuild.
fn ensure_hook_exe(app: &AppHandle, core: &AppCore) {
    let dest = hook_exe_path(core);
    let Some(dir) = dest.parent() else { return };
    if let Err(err) = std::fs::create_dir_all(dir) {
        tracing::warn!(target: "agents", %err, "cannot create the relay folder");
        return;
    }
    // Next to ASTRA (a build, the Windows installer), or among the installed
    // app's resources (Linux packages: /usr/lib/ASTRA, inside the AppImage).
    let mut candidates: Vec<PathBuf> = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.to_path_buf()))
        .map(|dir| vec![dir.join(HOOK_EXE), dir.join("resources").join(HOOK_EXE)])
        .unwrap_or_default();
    if let Ok(dir) = app.path().resource_dir() {
        candidates.push(dir.join(HOOK_EXE));
    }
    let Some(src) = candidates.iter().find(|p| p.exists()) else {
        tracing::warn!(target: "agents", looked_in = ?candidates, "{HOOK_EXE} not found: Claude Code hooks cannot work");
        return;
    };
    // The same program already in place: compared by content (it is small),
    // not by size and date, which let an older build of the same size stay.
    let same = match (std::fs::metadata(src), std::fs::metadata(&dest)) {
        (Ok(a), Ok(b)) if a.len() == b.len() => {
            matches!((std::fs::read(src), std::fs::read(&dest)), (Ok(x), Ok(y)) if x == y)
        }
        _ => false,
    };
    if same {
        return;
    }
    match install_relay(src, &dest) {
        Ok(()) => tracing::info!(target: "agents", dest = %dest.display(), "relay installed"),
        Err(err) => tracing::warn!(target: "agents", %err, "cannot install the relay"),
    }
}

/// Copies the relay next to `dest` and swaps it in. A hook may be running the
/// old copy right now (after an update, a session waiting for a permission):
/// a running program cannot be overwritten, but it can be renamed (Windows)
/// or replaced by a rename (Linux), so the new relay is in place either way.
pub(crate) fn install_relay(src: &std::path::Path, dest: &std::path::Path) -> std::io::Result<()> {
    let fresh = dest.with_extension("new");
    let old = dest.with_extension("old");
    // What a previous swap left behind (its hook has finished by now).
    let _ = std::fs::remove_file(&old);
    std::fs::copy(src, &fresh)?;
    if std::fs::rename(&fresh, dest).is_ok() {
        return Ok(());
    }
    // Windows: the old copy is in use. Move it aside, then put the new one in.
    let swapped = std::fs::rename(dest, &old).and_then(|()| std::fs::rename(&fresh, dest));
    if swapped.is_err() {
        let _ = std::fs::remove_file(&fresh);
    }
    swapped
}

pub fn start(app: &AppHandle, core: Arc<AppCore>) {
    ensure_hook_exe(app, &core);
    let paused = core.general.lock().do_not_disturb;
    let svc = Arc::new(Service {
        app: app.clone(),
        core,
        agents: Mutex::new(Agents::default()),
        pending: Mutex::new(HashMap::new()),
        paused: AtomicBool::new(paused),
        tick: Notify::new(),
    });
    let _ = SERVICE.set(svc.clone());
    tauri::async_runtime::spawn(ticker(svc.clone()));
    set_enabled(svc.core.features.lock().agents);
}

/// The Claude Code feature: on = the relay pipe is served; off = no pipe at all
/// (the relay then exits at once and Claude Code carries on as if ASTRA were
/// not there), sessions forgotten, pending requests handed back.
pub fn set_enabled(on: bool) {
    let Some(svc) = service() else { return };
    let mut server = SERVER.lock();
    // A server that stopped by itself (it could not open the pipe) is no server.
    if server.as_ref().is_some_and(|t| t.inner().is_finished()) {
        *server = None;
    }
    if on && server.is_none() {
        *server = Some(tauri::async_runtime::spawn(server::serve(svc.clone())));
        tracing::info!(target: "agents", "Claude Code on");
    } else if !on {
        if let Some(task) = server.take() {
            task.abort();
            tracing::info!(target: "agents", "Claude Code off");
        }
        drop(server);
        for task in CONNECTIONS.lock().drain(..) {
            task.abort();
        }
        let pending: Vec<String> = svc.pending.lock().keys().cloned().collect();
        for id in pending {
            svc.send(&id, Reply::Decline, false);
        }
        *svc.agents.lock() = Agents::default();
        svc.publish();
    }
}

/// Lets time pass for the sessions: finished ones go quiet, stale approvals drop.
async fn ticker(svc: Arc<Service>) {
    loop {
        let deadline = svc.agents.lock().next_deadline();
        // Never a busy loop, whatever the deadlines say.
        let wait = deadline.map_or(Duration::from_secs(3600), |d| {
            Duration::from_millis((d - now_ms()).max(250) as u64)
        });
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = svc.tick.notified() => continue,
        }
        let changed = svc.agents.lock().tick(now_ms());
        if changed {
            svc.publish();
        }
    }
}

/// Talking to one relay connection, whatever carries it (pipe or socket).
mod conn {
    use super::*;
    use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

    async fn read_line<S: AsyncRead + Unpin>(stream: &mut S) -> Option<Vec<u8>> {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        let read = async {
            loop {
                match stream.read(&mut chunk).await {
                    Ok(0) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        if buf.contains(&b'\n') || buf.len() > MAX_PAYLOAD {
                            break;
                        }
                    }
                    Err(_) => return false,
                }
            }
            true
        };
        if !matches!(tokio::time::timeout(READ_TIMEOUT, read).await, Ok(true)) {
            return None;
        }
        let end = buf.iter().position(|b| *b == b'\n').unwrap_or(buf.len());
        buf.truncate(end);
        Some(buf)
    }

    pub(super) async fn handle<S: AsyncRead + AsyncWrite + Unpin>(svc: Arc<Service>, mut stream: S) {
        let Some(line) = read_line(&mut stream).await else { return };
        let Ok(mut payload) = serde_json::from_slice::<Value>(&line) else {
            return;
        };
        if !payload.is_object() {
            return;
        }
        let question = payload.get("astra_kind").and_then(Value::as_str) == Some("question");
        let permission = payload.get("hook_event_name").and_then(Value::as_str) == Some("PermissionRequest");
        if !permission && !question {
            if let Some(ev) = HookEvent::from_json(&payload) {
                svc.apply(&ev);
            }
            return;
        }

        let id = format!("{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed));
        payload["request_id"] = json!(id);
        let Some(ev) = HookEvent::from_json(&payload) else { return };
        let (tx, mut rx) = mpsc::channel::<Reply>(4);
        svc.pending.lock().insert(id.clone(), tx);
        let out = svc.apply(&ev);
        let timeout = if question { QUESTION_TIMEOUT } else { DECISION_TIMEOUT };
        let decision = if out.decline.as_deref() == Some(id.as_str()) {
            tracing::info!(target: "agents", id, "request handed back to the terminal");
            None
        } else {
            wait_for_decision(&id, &mut rx, &mut stream, timeout).await
        };
        svc.pending.lock().remove(&id);
        svc.settle(&id);

        // No decision: say nothing. The relay prints nothing and the agent
        // asks in the terminal, exactly as if ASTRA were closed.
        if let Some(d) = decision {
            let _ = stream.write_all(format!("{d}\n").as_bytes()).await;
            let _ = stream.flush().await;
        }
    }

    /// Two waits: a short one for "the card is up", then the long one for a
    /// human — cut short if the relay goes away (answered in the terminal).
    async fn wait_for_decision<S: AsyncRead + Unpin>(
        id: &str,
        rx: &mut mpsc::Receiver<Reply>,
        stream: &mut S,
        timeout: Duration,
    ) -> Option<String> {
        match tokio::time::timeout(ACK_TIMEOUT, rx.recv()).await {
            Ok(Some(Reply::Ack)) => {}
            // A click that beats the ack is still a click.
            Ok(Some(Reply::Decision(d))) => {
                tracing::info!(target: "agents", id, "answered");
                return Some(d);
            }
            Ok(Some(Reply::Decline)) | Ok(None) => return None,
            Err(_) => {
                tracing::info!(target: "agents", id, "panel never acknowledged: the terminal takes over");
                return None;
            }
        }
        let mut probe = [0u8; 1];
        let deadline = tokio::time::sleep(timeout);
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                r = rx.recv() => match r {
                    Some(Reply::Decision(d)) => {
                        tracing::info!(target: "agents", id, "answered");
                        return Some(d);
                    }
                    // The card was redrawn and confirmed again: still waiting.
                    Some(Reply::Ack) => continue,
                    Some(Reply::Decline) | None => return None,
                },
                _ = &mut deadline => {
                    tracing::info!(target: "agents", id, "no answer in time: the terminal takes over");
                    return None;
                }
                _ = stream.read(&mut probe) => {
                    tracing::info!(target: "agents", id, "relay gone: answered in the terminal");
                    return None;
                }
            }
        }
    }
}

#[cfg(windows)]
mod server {
    use super::*;
    use astra_platform::agents::{agent_pipe_name, PipeSecurity};
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    fn create(name: &str, security: Option<&PipeSecurity>, first: bool) -> std::io::Result<NamedPipeServer> {
        let mut opts = ServerOptions::new();
        // first_pipe_instance: refuse to serve on a pipe somebody else already owns.
        opts.first_pipe_instance(first).reject_remote_clients(true);
        match security {
            // SAFETY: the attributes outlive the call (owned by `serve`).
            Some(sec) => unsafe { opts.create_with_security_attributes_raw(name, sec.as_raw()) },
            None => opts.create(name),
        }
    }

    pub(super) async fn serve(svc: Arc<Service>) {
        let name = agent_pipe_name();
        let security = PipeSecurity::current_user_only();
        if security.is_none() {
            tracing::warn!(target: "agents", "no per-user DACL for the relay pipe; using the default");
        }
        // Just switched back on, the last instances may still be closing: a
        // few tries before concluding someone else owns the pipe.
        let mut tries = 0;
        let mut server = loop {
            match create(&name, security.as_ref(), true) {
                Ok(s) => break s,
                Err(err) if tries < 15 => {
                    tries += 1;
                    tracing::debug!(target: "agents", %err, "relay pipe busy; retrying");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
                Err(err) => {
                    tracing::error!(target: "agents", %err, "cannot open the relay pipe: agent hooks are inactive");
                    return;
                }
            }
        };
        tracing::info!(target: "agents", "relay pipe ready");
        let mut backoff = Duration::from_millis(200);
        loop {
            if let Err(err) = server.connect().await {
                // A client that connected and left at once (ERROR_NO_DATA) leaves
                // this instance unusable: drop it and listen on a fresh one.
                tracing::debug!(target: "agents", %err, "relay connect failed; reopening");
                let _ = server.disconnect();
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(Duration::from_secs(5));
                match create(&name, security.as_ref(), false) {
                    Ok(s) => server = s,
                    Err(err) => tracing::warn!(target: "agents", %err, "cannot reopen the relay pipe yet"),
                }
                continue;
            }
            backoff = Duration::from_millis(200);
            // Hand the connected instance to a task and listen on a fresh one;
            // if Windows will not give one right now, keep trying (never give up:
            // that would silently switch the agents' hooks off).
            let next = loop {
                match create(&name, security.as_ref(), false) {
                    Ok(s) => break s,
                    Err(err) => {
                        tracing::warn!(target: "agents", %err, "cannot reopen the relay pipe; retrying");
                        tokio::time::sleep(backoff).await;
                        backoff = (backoff * 2).min(Duration::from_secs(5));
                    }
                }
            };
            let connected = std::mem::replace(&mut server, next);
            let svc = svc.clone();
            track(tauri::async_runtime::spawn(async move {
                let mut pipe = connected;
                conn::handle(svc, &mut pipe).await;
                let _ = pipe.disconnect();
            }));
        }
    }
}

#[cfg(unix)]
pub(crate) mod server {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tokio::net::UnixListener;

    /// True when `dir` is a real directory (not a symlink), ours, and closed to
    /// group and others — what `$XDG_RUNTIME_DIR` promises, checked rather than
    /// assumed: the socket in it decides who can answer a permission request.
    /// (Same rule as `astra-hook`.)
    pub fn is_private_dir(dir: &std::path::Path) -> bool {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: getuid has no preconditions and cannot fail.
        let uid = unsafe { libc::getuid() };
        std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_dir() && m.uid() == uid && m.mode() & 0o077 == 0)
    }

    /// `$XDG_RUNTIME_DIR/astra.sock` (or `/run/user/<uid>/astra.sock`), only in
    /// a private folder of ours — never a fallback to a shared place like /tmp.
    pub fn socket_path() -> Option<PathBuf> {
        socket_named("astra.sock")
    }

    /// Another of ASTRA's sockets in the same private folder (`astra-run.sock`).
    pub fn socket_named(name: &str) -> Option<PathBuf> {
        // SAFETY: as above.
        let uid = unsafe { libc::getuid() };
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| PathBuf::from(format!("/run/user/{uid}")));
        is_private_dir(&dir).then(|| dir.join(name))
    }

    pub(super) async fn serve(svc: Arc<Service>) {
        let Some(path) = socket_path() else {
            tracing::error!(target: "agents", "no private runtime folder (XDG_RUNTIME_DIR): agent hooks are inactive");
            return;
        };
        // A socket left by an ASTRA that crashed; a live one answers a connect.
        // Just switched back on, our own last listener may still be closing: a
        // few tries before concluding another ASTRA has it.
        let mut tries = 0;
        while std::os::unix::net::UnixStream::connect(&path).is_ok() {
            if tries == 15 {
                tracing::error!(target: "agents", "another ASTRA is serving the relay socket");
                return;
            }
            tries += 1;
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let _ = std::fs::remove_file(&path);
        let listener = match UnixListener::bind(&path) {
            Ok(l) => l,
            Err(err) => {
                tracing::error!(target: "agents", %err, "cannot open the relay socket: agent hooks are inactive");
                return;
            }
        };
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        tracing::info!(target: "agents", "relay socket ready");
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    track(tauri::async_runtime::spawn(conn::handle(svc.clone(), stream)));
                }
                Err(err) => {
                    tracing::debug!(target: "agents", %err, "relay accept failed");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            }
        }
    }
}

// ── Commands ────────────────────────────────────────────────────────────────

fn service() -> Option<Arc<Service>> {
    SERVICE.get().cloned()
}

pub fn snapshot() -> Option<AgentsPayload> {
    service().map(|s| s.payload())
}

/// A session as the phone's page shows it (`remote`): who, where, how it
/// goes and its latest step — never the files' contents.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSession {
    pub id: String,
    pub agent: String,
    pub project: String,
    pub state: astra_core::agents::AgentState,
    pub step: Option<String>,
    pub updated_at_ms: i64,
}

/// The permission request as the phone shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteApproval {
    pub request_id: String,
    pub agent: String,
    pub project: String,
    pub tool: String,
    pub target: String,
    pub purpose: Option<String>,
    /// Shortened: answer on the PC.
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAgents {
    pub sessions: Vec<RemoteSession>,
    pub approval: Option<RemoteApproval>,
    /// Claude asks a question: answered on the PC.
    pub question: bool,
}

/// The agents for the phone's page (none while the service is off).
pub fn remote_view() -> Option<RemoteAgents> {
    let s = service()?;
    let agents = s.agents.lock();
    let step = |x: &astra_core::agents::Session| {
        x.steps.last().map(|st| match &st.tool {
            Some(t) if !st.detail.is_empty() => format!("{t} · {}", st.detail),
            Some(t) => t.clone(),
            None => st.detail.clone(),
        })
    };
    Some(RemoteAgents {
        sessions: agents
            .sessions
            .iter()
            .map(|x| RemoteSession {
                id: x.id.clone(),
                agent: x.agent.clone(),
                project: x.project.clone(),
                state: x.state,
                step: step(x).map(|t| t.chars().take(160).collect()),
                updated_at_ms: x.updated_at_ms,
            })
            .collect(),
        approval: agents.approval.as_ref().map(|a| RemoteApproval {
            request_id: a.request_id.clone(),
            agent: a.agent.clone(),
            project: a.project.clone(),
            tool: a.tool.clone(),
            target: a.target.chars().take(2_000).collect(),
            purpose: a.purpose.clone(),
            truncated: a.truncated,
        }),
        question: agents.question.is_some(),
    })
}

/// Allow or deny from the phone: only the request on screen now, and never
/// one cut short (that one is answered on the PC). False when it is gone.
pub fn decide_remote(request_id: &str, allow: bool) -> bool {
    let Some(s) = service() else { return false };
    let fits = s
        .agents
        .lock()
        .approval
        .as_ref()
        .is_some_and(|a| a.request_id == request_id && !a.truncated);
    if !fits {
        return false;
    }
    tracing::info!(target: "agents", request_id, allow, "decision from the phone");
    decide(request_id, if allow { "allow" } else { "deny" });
    true
}

/// The panel has the permission card on screen.
pub fn acknowledge(request_id: &str) {
    if let Some(s) = service() {
        s.send(request_id, Reply::Ack, true);
    }
}

/// Allow / Allow always / Deny from the panel. Only ever a bare word;
/// "always" only for the request on screen that offers it (else nothing).
pub fn decide(request_id: &str, decision: &str) {
    let Some(s) = service() else { return };
    let word = match decision {
        "allow" => "allow",
        "always" => {
            let offered = s
                .agents
                .lock()
                .approval
                .as_ref()
                .is_some_and(|a| a.request_id == request_id && a.always);
            if !offered {
                return;
            }
            "always"
        }
        _ => "deny",
    };
    tracing::info!(target: "agents", request_id, decision = word, "decision from the panel");
    s.send(request_id, Reply::Decision(word.to_string()), false);
    s.settle(request_id);
}

/// Answers to Claude's question from the panel: for each question, the chosen
/// option numbers, or the user's own words. Checked against the question on
/// screen; anything that does not fit goes nowhere.
pub fn answer(request_id: &str, picks: Vec<Vec<usize>>, other: Vec<Option<String>>) -> bool {
    let Some(s) = service() else { return false };
    let fits = {
        let agents = s.agents.lock();
        agents
            .question
            .as_ref()
            .filter(|q| q.request_id == request_id)
            .is_some_and(|q| {
                picks.len() == q.questions.len()
                    && other.len() <= q.questions.len()
                    && q.questions.iter().enumerate().all(|(i, item)| {
                        let own = other.get(i).and_then(|o| o.as_deref()).is_some_and(|t| !t.trim().is_empty());
                        let chosen = &picks[i];
                        let valid = chosen.iter().all(|n| *n < item.options.len());
                        own || (valid && !chosen.is_empty() && (item.multi_select || chosen.len() == 1))
                    })
            })
    };
    if !fits {
        tracing::warn!(target: "agents", request_id, "answers that do not fit the question");
        return false;
    }
    let other: Vec<Option<String>> = other
        .into_iter()
        .map(|o| o.map(|t| t.chars().take(2_000).collect::<String>()))
        .collect();
    let reply = json!({ "picks": picks, "other": other }).to_string();
    tracing::info!(target: "agents", request_id, "question answered from the panel");
    let sent = s.send(request_id, Reply::Decision(reply), false);
    s.settle(request_id);
    sent
}

/// Hands a request back to the terminal without answering it.
pub fn decline(request_id: &str) {
    if let Some(s) = service() {
        s.send(request_id, Reply::Decline, false);
        s.settle(request_id);
    }
}

/// Brings the session's terminal window to the front.
pub fn focus_terminal(session_id: &str) -> bool {
    let Some(s) = service() else { return false };
    let terminal = {
        let agents = s.agents.lock();
        agents
            .sessions
            .iter()
            .find(|x| x.id == session_id)
            .map(|x| x.terminal.clone())
    };
    match terminal {
        Some(t) => astra_platform::agents::focus_terminal(t.console, &t.ancestors, t.relay_ppid, t.vscode_pid),
        None => false,
    }
}

/// Whether VS Code is installed (it registers the `vscode://` protocol).
pub fn editor_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| astra_platform::agents::scheme_registered("vscode"))
}

/// Opens the session's project folder in VS Code.
pub fn open_in_editor(session_id: &str) -> bool {
    let Some(s) = service() else { return false };
    let cwd = {
        let agents = s.agents.lock();
        agents.sessions.iter().find(|x| x.id == session_id).map(|x| x.cwd.clone())
    };
    let Some(cwd) = cwd.filter(|c| !c.is_empty() && std::path::Path::new(c).is_dir()) else {
        return false;
    };
    if !editor_available() {
        return false;
    }
    // Handed to VS Code's own URL handler, without a shell.
    astra_platform::open::open_url(&astra_platform::agents::vscode_url(&cwd))
}

/// Do not disturb: requests go straight back to the terminal, nothing opens by itself.
pub fn set_paused(paused: bool) {
    if let Some(s) = service() {
        s.paused.store(paused, Ordering::Relaxed);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::server::is_private_dir;

    /// Only a private folder of ours may hold the relay socket.
    #[test]
    fn only_a_private_directory_of_ours_holds_the_relay_socket() {
        let base = std::env::temp_dir().join(format!("astra-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("runtime");
        std::fs::create_dir_all(&dir).unwrap();
        let set = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();

        set(0o700);
        assert!(is_private_dir(&dir));
        for open in [0o750, 0o705, 0o755, 0o777, 0o1777] {
            set(open);
            assert!(!is_private_dir(&dir), "{open:o} must be refused");
        }
        // A symlink to a private folder: no, the link is what we were given.
        set(0o700);
        let link = base.join("link");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert!(!is_private_dir(&link));
        assert!(!is_private_dir(&base.join("missing")));
        let _ = std::fs::remove_dir_all(&base);
    }
}
