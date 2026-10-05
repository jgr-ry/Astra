//! Claude Code in the drop: the relay server `astra-hook` talks to, the agent
//! sessions, and permission requests answered from the panel.
//!
//! The pipe protocol is adapted from Coucou's `src-tauri/src/pipe.rs` (MIT,
//! © 2026 Louis Raillé). Claude Code is never blocked by us:
//!   * `astra-hook` gives the connection 300 ms and exits cleanly if we are closed;
//!   * we only wait for a human once the panel has *confirmed* the card is on
//!     screen (800 ms), so a UI that is not listening costs Claude Code almost
//!     nothing;
//!   * whatever happens we let go after 108 s, before the relay's own 110 s,
//!     and the terminal takes over. If the relay goes away first (the request
//!     was answered in the terminal) the card disappears at once.
//!
//! What we write back is the bare word `allow` or `deny`; turning it into the
//! documented hook JSON is the relay's job, so the wire format Claude Code
//! expects lives in exactly one place.
//!
//! Differences from Coucou: the pipe gets an explicit DACL (current user only),
//! the session rules live in the core (`astra_core::agents`), and events also
//! go on the bus.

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
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, Notify};

use crate::{surface, AppCore};

/// Slightly under the relay's own 110 s wait, so we always answer first.
const DECISION_TIMEOUT: Duration = Duration::from_secs(108);
/// How long the panel gets to say "the card is up".
const ACK_TIMEOUT: Duration = Duration::from_millis(800);
/// A relay that connects and then says nothing gets this long.
const READ_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_PAYLOAD: usize = 1 << 20;
pub const HOOK_EXE: &str = "astra-hook.exe";

/// What the panel can say about a permission request.
enum Reply {
    /// The card is on screen and a human can act on it.
    Ack,
    /// A human clicked.
    Decision(&'static str),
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
        // Game mode: a full-screen game in front counts as do not disturb; so
        // does Windows' own Do not disturb when ASTRA follows it.
        let quiet = self.paused.load(Ordering::Relaxed)
            || (ev.request_id.is_some() && {
                let (game, follow) = {
                    let g = self.core.general.lock();
                    (g.game_mode, g.follow_windows_quiet)
                };
                (game && surface::fullscreen_in_front())
                    || (follow && astra_platform::power::quiet() == Some(astra_platform::power::Quiet::DoNotDisturb))
            });
        let out = self.agents.lock().apply(ev, now_ms(), quiet);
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
        if let Some(alert) = out.alert.filter(|a| !self.paused.load(Ordering::Relaxed) && announce(*a)) {
            // A question or a permission request needs the user, whatever they
            // are doing; "finished" is news and waits out a full-screen game.
            let urgent = matches!(alert, Alert::Approval | Alert::Question);
            if let Some(s) = surface::surface() {
                s.alert(urgent);
            }
        }
        out
    }

    fn settle(&self, request_id: &str) {
        if self.agents.lock().settle(request_id, now_ms()) {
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
fn ensure_hook_exe(core: &AppCore) {
    let dest = hook_exe_path(core);
    let Some(dir) = dest.parent() else { return };
    if let Err(err) = std::fs::create_dir_all(dir) {
        tracing::warn!(target: "agents", %err, "cannot create the relay folder");
        return;
    }
    let candidates: Vec<PathBuf> = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.to_path_buf()))
        .map(|dir| vec![dir.join(HOOK_EXE), dir.join("resources").join(HOOK_EXE)])
        .unwrap_or_default();
    let Some(src) = candidates.iter().find(|p| p.exists()) else {
        tracing::warn!(target: "agents", looked_in = ?candidates, "{HOOK_EXE} not found: Claude Code hooks cannot work");
        return;
    };
    let same = match (std::fs::metadata(src), std::fs::metadata(&dest)) {
        (Ok(a), Ok(b)) => a.len() == b.len() && a.modified().ok() <= b.modified().ok(),
        _ => false,
    };
    if same {
        return;
    }
    // A hook may be running right now and hold the old copy open: keeping it is
    // fine, it is the same relay.
    match std::fs::copy(src, &dest) {
        Ok(_) => tracing::info!(target: "agents", dest = %dest.display(), "relay installed"),
        Err(err) if dest.exists() => tracing::debug!(target: "agents", %err, "relay busy, keeping the current copy"),
        Err(err) => tracing::warn!(target: "agents", %err, "cannot install the relay"),
    }
}

pub fn start(app: &AppHandle, core: Arc<AppCore>) {
    ensure_hook_exe(&core);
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
    if on && server.is_none() {
        #[cfg(windows)]
        {
            *server = Some(tauri::async_runtime::spawn(server::serve(svc.clone())));
        }
        tracing::info!(target: "agents", "Claude Code on");
    } else if !on {
        if let Some(task) = server.take() {
            task.abort();
            tracing::info!(target: "agents", "Claude Code off");
        }
        drop(server);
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

#[cfg(windows)]
mod server {
    use super::*;
    use astra_platform::agents::{agent_pipe_name, PipeSecurity};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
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
        let mut server = match create(&name, security.as_ref(), true) {
            Ok(s) => s,
            Err(err) => {
                tracing::error!(target: "agents", %err, "cannot open the relay pipe: Claude Code hooks are inactive");
                return;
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
            // that would silently switch Claude Code's hooks off).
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
            tauri::async_runtime::spawn(handle(svc.clone(), connected));
        }
    }

    async fn read_line(pipe: &mut NamedPipeServer) -> Option<Vec<u8>> {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        let read = async {
            loop {
                match pipe.read(&mut chunk).await {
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

    async fn handle(svc: Arc<Service>, mut pipe: NamedPipeServer) {
        let Some(line) = read_line(&mut pipe).await else { return };
        let Ok(mut payload) = serde_json::from_slice::<Value>(&line) else {
            return;
        };
        if !payload.is_object() {
            return;
        }
        let permission = payload.get("hook_event_name").and_then(Value::as_str) == Some("PermissionRequest");
        if !permission {
            if let Some(ev) = HookEvent::from_json(&payload) {
                svc.apply(&ev);
            }
            let _ = pipe.disconnect();
            return;
        }

        let id = format!("{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed));
        payload["request_id"] = json!(id);
        let Some(ev) = HookEvent::from_json(&payload) else { return };
        let (tx, mut rx) = mpsc::channel::<Reply>(4);
        svc.pending.lock().insert(id.clone(), tx);
        let out = svc.apply(&ev);
        let decision = if out.decline.as_deref() == Some(id.as_str()) {
            tracing::info!(target: "agents", id, "permission request handed back to the terminal");
            None
        } else {
            wait_for_decision(&id, &mut rx, &mut pipe).await
        };
        svc.pending.lock().remove(&id);
        svc.settle(&id);

        // No decision: say nothing. The relay prints nothing and Claude Code
        // asks in the terminal, exactly as if ASTRA were closed.
        if let Some(d) = decision {
            let _ = pipe.write_all(format!("{d}\n").as_bytes()).await;
            let _ = pipe.flush().await;
        }
        let _ = pipe.disconnect();
    }

    /// Two waits: a short one for "the card is up", then the long one for a
    /// human — cut short if the relay goes away (answered in the terminal).
    async fn wait_for_decision(id: &str, rx: &mut mpsc::Receiver<Reply>, pipe: &mut NamedPipeServer) -> Option<&'static str> {
        match tokio::time::timeout(ACK_TIMEOUT, rx.recv()).await {
            Ok(Some(Reply::Ack)) => {}
            // A click that beats the ack is still a click.
            Ok(Some(Reply::Decision(d))) => {
                tracing::info!(target: "agents", id, decision = d, "permission answered");
                return Some(d);
            }
            Ok(Some(Reply::Decline)) | Ok(None) => return None,
            Err(_) => {
                tracing::info!(target: "agents", id, "panel never acknowledged: the terminal takes over");
                return None;
            }
        }
        let mut probe = [0u8; 1];
        let deadline = tokio::time::sleep(DECISION_TIMEOUT);
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                r = rx.recv() => match r {
                    Some(Reply::Decision(d)) => {
                        tracing::info!(target: "agents", id, decision = d, "permission answered");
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
                _ = pipe.read(&mut probe) => {
                    tracing::info!(target: "agents", id, "relay gone: answered in the terminal");
                    return None;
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

/// The panel has the permission card on screen.
pub fn acknowledge(request_id: &str) {
    if let Some(s) = service() {
        s.send(request_id, Reply::Ack, true);
    }
}

/// Allow / Deny from the panel. Only ever a bare word.
pub fn decide(request_id: &str, decision: &str) {
    let Some(s) = service() else { return };
    let word = if decision == "allow" { "allow" } else { "deny" };
    tracing::info!(target: "agents", request_id, decision = word, "decision from the panel");
    s.send(request_id, Reply::Decision(word), false);
    s.settle(request_id);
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
        Some(t) => astra_platform::agents::focus_terminal(t.relay_ppid, t.vscode_pid),
        None => false,
    }
}

/// Whether VS Code is installed (it registers the `vscode://` protocol).
pub fn editor_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| astra_platform::agents::scheme_registered("vscode"))
}

/// Opens the session's project folder in VS Code (as Coucou does).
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
    // rundll32 url.dll hands the URL to its registered handler, without a shell.
    std::process::Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", &astra_platform::agents::vscode_url(&cwd)])
        .spawn()
        .is_ok()
}

/// Do not disturb: requests go straight back to the terminal, nothing opens by itself.
pub fn set_paused(paused: bool) {
    if let Some(s) = service() {
        s.paused.store(paused, Ordering::Relaxed);
    }
}
