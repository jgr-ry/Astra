//! The chat's actions on the computer (ADR 0014): the AI asks for one, the
//! user allows it on a card in the chat (once, or always for that kind), and
//! only then does ASTRA do it — open an app, a Settings page or a link, find
//! and open the user's files, control the music and the volume…
//!
//! What may be asked for, and the checks on it, are in `astra_core::actions`;
//! the system calls in `astra_platform::desktop`. Here: the card, the wait for
//! the user's answer, and running it. A file is opened or read only if a
//! search in this conversation found it, or the user gave it to the chat.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use astra_core::actions::{self, Abilities, ActionKind, ActionView, App, AppMatch, Policy, Request, Status};
use astra_core::ai;
use astra_core::ai_providers::AiProvider;
use astra_core::media::MediaCommand;
use base64::Engine;
use chrono::TimeZone;
use parking_lot::Mutex;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use crate::AppCore;

/// How long a card waits for the user.
const ASK_FOR: Duration = Duration::from_secs(5 * 60);
/// How long the list of apps is reused.
const APPS_FOR: Duration = Duration::from_secs(120);
/// How long a search may take.
const SEARCH_FOR: Duration = Duration::from_millis(2500);
/// Paths the AI may open or read (found or given), newest kept.
const MAX_KNOWN: usize = 600;

/// The user's answer on a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Once,
    Always,
    No,
}

struct Pending {
    id: String,
    kind: ActionKind,
    reply: tokio::sync::oneshot::Sender<Answer>,
}

static PENDING: Mutex<Vec<Pending>> = Mutex::new(Vec::new());
static KNOWN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static APPS: Mutex<Option<(Instant, Arc<Vec<App>>)>> = Mutex::new(None);
static ICONS: Mutex<Vec<(String, Option<String>)>> = Mutex::new(Vec::new());

/// What this computer can do at all.
pub fn abilities(core: &AppCore) -> Abilities {
    Abilities {
        settings_pages: astra_platform::desktop::settings_pages(),
        volume: astra_platform::desktop::volume_available(),
        clipboard: cfg!(windows) || clipboard_tool(),
        screenshot: astra_platform::capture::method() == Some(astra_platform::capture::Method::Exclude),
        media: core.features.lock().media,
    }
}

#[cfg(not(windows))]
fn clipboard_tool() -> bool {
    astra_platform::desktop::clipboard_available()
}
#[cfg(windows)]
fn clipboard_tool() -> bool {
    true
}

/// The kinds Settings shows: possible here.
pub fn possible(core: &AppCore) -> Vec<ActionKind> {
    let can = abilities(core);
    ActionKind::ALL.into_iter().filter(|k| can.has(*k)).collect()
}

/// The kinds offered to the AI now: possible, and not switched off.
pub fn offered(core: &AppCore) -> Vec<ActionKind> {
    let config = core.ai.lock().actions.clone();
    actions::offered(&config, &abilities(core))
}

/// Files the user gave the chat, or a search found: the AI may name them.
pub fn know(paths: &[PathBuf]) {
    let mut k = KNOWN.lock();
    for p in paths {
        k.retain(|x| x != p);
        k.push(p.clone());
    }
    let extra = k.len().saturating_sub(MAX_KNOWN);
    k.drain(..extra);
}

pub fn is_known(path: &Path) -> bool {
    KNOWN.lock().iter().any(|p| p.as_os_str() == path.as_os_str())
}

/// The conversation ended: nothing it found may be opened any more.
pub fn forget() {
    KNOWN.lock().clear();
    // The Files page's files may still be asked about ("Ask the AI").
    crate::recent::know_listed();
    cancel_all();
}

/// Every card still waiting is a "no" (the answer was stopped).
pub fn cancel_all() {
    PENDING.lock().clear();
}

/// The user answered a card in the chat.
#[tauri::command]
pub fn chat_action_answer(app: AppHandle, id: String, answer: String) -> Result<(), String> {
    let answer = match answer.as_str() {
        "once" => Answer::Once,
        "always" => Answer::Always,
        "no" => Answer::No,
        _ => return Err("invalid".into()),
    };
    let pending = {
        let mut p = PENDING.lock();
        let i = p.iter().position(|x| x.id == id).ok_or_else(|| "gone".to_string())?;
        p.remove(i)
    };
    if answer == Answer::Always {
        let core = app.state::<Arc<AppCore>>();
        crate::settings::set_action_policy(&app, &core, pending.kind, Policy::Always);
    }
    tracing::info!(target: "ai", kind = pending.kind.id(), ?answer, "action answered");
    let _ = pending.reply.send(answer);
    Ok(())
}

/// Opens (or shows in its folder) a file a search found, from a click on its
/// card: the click is the user's say-so.
#[tauri::command]
pub async fn chat_open_found(path: String, reveal: bool) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !is_known(&path) {
        return Err("notAllowed".into());
    }
    if !reveal && runs_something(&path) {
        return Err("program".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        if reveal {
            astra_platform::desktop::reveal(&path)
        } else {
            astra_platform::desktop::open_path(&path)
        }
    })
    .await
    .map_err(|_| "system".to_string())?
}

/// Opens a link the AI wrote in its answer, when the user clicks it: web
/// pages and e-mail addresses only (an app's link needs an action card).
#[tauri::command]
pub async fn chat_open_link(url: String) -> Result<(), String> {
    match actions::link_scheme(&url).as_deref() {
        Some("https" | "http" | "mailto") => {}
        _ => return Err("invalid".into()),
    }
    tauri::async_runtime::spawn_blocking(move || astra_platform::desktop::open_uri(&url))
        .await
        .map_err(|_| "system".to_string())?
}

fn runs_something(path: &Path) -> bool {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|e| actions::runs_something(&e))
}

/// The Start menu's apps, listed again at most every two minutes.
pub(crate) async fn apps() -> Arc<Vec<App>> {
    if let Some((at, list)) = APPS.lock().as_ref() {
        if at.elapsed() < APPS_FOR {
            return list.clone();
        }
    }
    let list = tauri::async_runtime::spawn_blocking(astra_platform::desktop::apps)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    tracing::info!(target: "ai", apps = list.len(), "apps listed");
    let list = Arc::new(list);
    *APPS.lock() = Some((Instant::now(), list.clone()));
    list
}

/// An app's icon as a `data:` URL (the last 64 asked are kept, misses too).
pub(crate) async fn icon(app: &App) -> Option<String> {
    if let Some((_, i)) = ICONS.lock().iter().find(|(id, _)| *id == app.id) {
        return i.clone();
    }
    let a = app.clone();
    let png = tauri::async_runtime::spawn_blocking(move || astra_platform::desktop::app_icon(&a, 48))
        .await
        .ok()
        .flatten();
    let url = png.map(|b| {
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(b)
        )
    });
    let mut icons = ICONS.lock();
    icons.push((app.id.clone(), url.clone()));
    let extra = icons.len().saturating_sub(64);
    icons.drain(..extra);
    url
}

/// One tool call: its result for the conversation, and blocks to send after
/// the results (a picture the tool took, a file it read).
pub struct Outcome {
    pub result: Value,
    pub extra: Vec<Value>,
}

/// Who the action is for: the answer being written.
pub struct For<'a> {
    pub app: &'a AppHandle,
    pub turn: u64,
    pub provider: AiProvider,
    /// The question was said to «Oye ASTRA»: what is harmless runs without
    /// a card; the rest asks in the island (`ActionsConfig::asks`).
    pub spoken: bool,
}

fn failure(id: &str, code: &str, message: &str) -> Outcome {
    Outcome {
        result: ai::tool_result(
            id,
            json!(actions::result_text(&json!({ "error": code, "message": message }))),
            true,
        ),
        extra: Vec::new(),
    }
}

/// Runs one tool call the AI made: checks it, asks the user (unless they
/// chose "always"), does it, and says how it went on its card.
pub async fn run(to: &For<'_>, call: &Value) -> Outcome {
    let id = call.get("id").and_then(Value::as_str).unwrap_or("call").to_string();
    let name = call.get("name").and_then(Value::as_str).unwrap_or_default();
    let input = call.get("input").cloned().unwrap_or_else(|| json!({}));
    let request = match actions::parse(name, &input) {
        Ok(r) => r,
        Err(message) => {
            tracing::info!(target: "ai", tool = name, "tool call refused: {message}");
            return failure(&id, "invalid", &message);
        }
    };
    let kind = request.kind();
    let core = to.app.state::<Arc<AppCore>>().inner().clone();
    let mut view = ActionView {
        id: id.clone(),
        kind,
        status: Status::Ask,
        label: request.label(),
        detail: None,
        variant: matches!(request, Request::OpenFile { reveal: true, .. }).then(|| "reveal".to_string()),
        error: None,
        icon: None,
        found: Vec::new(),
        at: 0,
        provider: kind.shares().then(|| to.provider.id().to_string()),
    };
    let fail = |view: &mut ActionView, code: &str, message: &str| {
        view.status = Status::Failed;
        view.error = Some(code.to_string());
        crate::chat::emit_action(to.app, to.turn, view);
        failure(&id, code, message)
    };

    let (policy, asks) = {
        let ai = core.ai.lock();
        (ai.actions.policy(kind), ai.actions.asks(kind, to.spoken))
    };
    if policy == Policy::Never || !abilities(&core).has(kind) {
        return fail(&mut view, "off", "This action is turned off in ASTRA's settings.");
    }

    // What the card must show before asking: the app that will open, the file.
    let mut target_app: Option<App> = None;
    match &request {
        Request::OpenApp { name } => match actions::match_app(&apps().await, name) {
            AppMatch::One(a) => {
                view.label = a.name.clone();
                view.icon = icon(&a).await;
                target_app = Some(a);
            }
            AppMatch::Many(list) => {
                let names: Vec<String> = list.into_iter().map(|a| a.name).collect();
                view.detail = Some(names.join(" · "));
                view.status = Status::Failed;
                view.error = Some("ambiguous".into());
                crate::chat::emit_action(to.app, to.turn, &view);
                return failure(
                    &id,
                    "ambiguous",
                    &format!("Several apps match; ask the user which one: {}", names.join(", ")),
                );
            }
            AppMatch::None => return fail(&mut view, "noApp", "No installed app has that name."),
        },
        Request::OpenFile { path, reveal } => {
            let p = Path::new(path);
            view.detail = Some(path.clone());
            if !is_known(p) {
                return fail(
                    &mut view,
                    "notAllowed",
                    "Only files found with search_files in this conversation, or attached by the user, can be opened.",
                );
            }
            if !p.exists() {
                return fail(&mut view, "notFound", "That file is not there any more.");
            }
            if !reveal && runs_something(p) {
                return fail(
                    &mut view,
                    "program",
                    "Programs, scripts and shortcuts are never opened; use open_app for apps.",
                );
            }
        }
        Request::ReadFile { path } => {
            let p = Path::new(path);
            view.detail = Some(path.clone());
            if !is_known(p) {
                return fail(
                    &mut view,
                    "notAllowed",
                    "Only files found with search_files in this conversation, or attached by the user, can be read.",
                );
            }
            let size = std::fs::metadata(p).map(|m| m.len()).map_err(|_| ());
            let Ok(size) = size else {
                return fail(&mut view, "notFound", "That file is not there any more.");
            };
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if let Some(problem) = ai::attachment_problem(&name, size, p.is_dir()) {
                return fail(
                    &mut view,
                    problem,
                    "This file is too large or not in a format that can be read.",
                );
            }
            if ai::attachment_kind(&name) == "pdf" && to.provider != AiProvider::Anthropic {
                return fail(&mut view, "fileUnsupported", "Only Claude can read PDFs here.");
            }
        }
        Request::OpenSettings { page } => view.detail = Some(format!("ms-settings:{page}")),
        Request::Media { .. } if crate::media::snapshot().info.is_none() => {
            return fail(&mut view, "noMedia", "Nothing is playing or paused on the computer.");
        }
        _ => {}
    }

    // Ask, unless the user said "always" for this kind (or asked aloud for
    // something harmless: «Oye ASTRA, ábreme Spotify»).
    if asks {
        let (tx, rx) = tokio::sync::oneshot::channel();
        PENDING.lock().push(Pending {
            id: id.clone(),
            kind,
            reply: tx,
        });
        crate::chat::emit_action(to.app, to.turn, &view);
        let answer = tokio::time::timeout(ASK_FOR, rx).await;
        PENDING.lock().retain(|p| p.id != id);
        match answer {
            Ok(Ok(Answer::Once | Answer::Always)) => {}
            Ok(Ok(Answer::No)) | Ok(Err(_)) | Err(_) => {
                view.status = Status::Denied;
                crate::chat::emit_action(to.app, to.turn, &view);
                return failure(&id, "denied", "The user did not allow this action.");
            }
        }
    }
    view.status = Status::Running;
    crate::chat::emit_action(to.app, to.turn, &view);
    tracing::info!(target: "ai", kind = kind.id(), "action running");

    let done = perform(to, &core, &request, target_app.as_ref(), &mut view).await;
    match done {
        Ok(outcome) => {
            view.status = Status::Done;
            crate::chat::emit_action(to.app, to.turn, &view);
            Outcome {
                result: ai::tool_result(&id, outcome.result, false),
                extra: outcome.extra,
            }
        }
        Err(code) => {
            tracing::info!(target: "ai", kind = kind.id(), code, "action failed");
            fail(&mut view, &code, &format!("It could not be done ({code})."))
        }
    }
}

/// A finished action's content for its result, and what goes after it.
struct Done {
    result: Value,
    extra: Vec<Value>,
}

fn text(value: Value) -> Done {
    Done {
        result: json!(actions::result_text(&value)),
        extra: Vec::new(),
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| "system".to_string())?
}

async fn perform(
    to: &For<'_>,
    core: &Arc<AppCore>,
    request: &Request,
    app_target: Option<&App>,
    view: &mut ActionView,
) -> Result<Done, String> {
    match request {
        Request::OpenApp { .. } => {
            let a = app_target.cloned().ok_or("noApp")?;
            let name = a.name.clone();
            blocking(move || astra_platform::desktop::launch(&a)).await?;
            Ok(text(json!({ "ok": true, "opened": name })))
        }
        Request::OpenSettings { page } => {
            let uri = format!("ms-settings:{page}");
            let u = uri.clone();
            blocking(move || astra_platform::desktop::open_uri(&u)).await?;
            Ok(text(json!({ "ok": true, "opened": uri })))
        }
        Request::OpenLink { url } => {
            let u = url.clone();
            blocking(move || astra_platform::desktop::open_uri(&u)).await?;
            Ok(text(json!({ "ok": true })))
        }
        Request::SearchFiles {
            query,
            kind,
            days,
            limit,
        } => {
            let roots = search_roots();
            let (q, k, d, l) = (query.clone(), *kind, *days, *limit);
            let now = chrono::Utc::now().timestamp().max(0) as u64;
            let found = blocking(move || Ok(astra_core::files::search(&roots, &q, k, d, l, SEARCH_FOR, now))).await?;
            know(&found.found.iter().map(|f| PathBuf::from(&f.path)).collect::<Vec<_>>());
            tracing::info!(target: "ai", results = found.found.len(), complete = found.complete, "files searched");
            let items: Vec<Value> = found
                .found
                .iter()
                .map(|f| {
                    let date = chrono::DateTime::from_timestamp(f.modified as i64, 0)
                        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
                        .unwrap_or_default();
                    let mut v = json!({ "name": f.name, "path": f.path, "modified": date });
                    if f.dir {
                        v["folder"] = json!(true);
                    } else {
                        v["size_kb"] = json!(f.size.div_ceil(1024));
                    }
                    v
                })
                .collect();
            view.found = found.found;
            let mut out = json!({ "found": items });
            if !found.complete {
                out["note"] = json!("The search stopped before looking everywhere; more specific words may find more.");
            }
            Ok(text(out))
        }
        Request::OpenFile { path, reveal } => {
            let (p, r) = (PathBuf::from(path), *reveal);
            blocking(move || {
                if r {
                    astra_platform::desktop::reveal(&p)
                } else {
                    astra_platform::desktop::open_path(&p)
                }
            })
            .await?;
            Ok(text(json!({ "ok": true })))
        }
        Request::ReadFile { path } => {
            let p = PathBuf::from(path);
            let blocks = blocking(move || ai::file_blocks(&p)).await?;
            Ok(Done {
                result: json!("The file's contents follow this result."),
                extra: blocks,
            })
        }
        Request::Media { action } => {
            let info = crate::media::snapshot().info.ok_or("noMedia")?;
            use astra_core::actions::MediaAction as M;
            let command = match action {
                M::PlayPause => Some(MediaCommand::TogglePlayPause),
                M::Play => (!info.playing).then_some(MediaCommand::TogglePlayPause),
                M::Pause => info.playing.then_some(MediaCommand::TogglePlayPause),
                M::Next => Some(MediaCommand::Next),
                M::Previous => Some(MediaCommand::Previous),
            };
            if let Some(c) = command {
                crate::media::command(c);
            }
            view.detail = Some(format!("{} — {}", info.title, info.artist));
            Ok(text(
                json!({ "ok": true, "player": info.app, "track": info.title, "artist": info.artist }),
            ))
        }
        Request::Volume { level, change, mute } => {
            let (l, c, m) = (*level, *change, *mute);
            let (now, muted) = blocking(move || astra_platform::desktop::set_volume(l, c, m)).await?;
            view.detail = Some(if muted { "muted".into() } else { format!("{now}") });
            Ok(text(json!({ "ok": true, "volume": now, "muted": muted })))
        }
        Request::DoNotDisturb { on } => {
            crate::settings::set_do_not_disturb(to.app, core, *on)?;
            Ok(text(json!({ "ok": true, "doNotDisturb": on })))
        }
        Request::Screenshot => {
            let png = crate::chat::screen_png(to.app).await?;
            let data = base64::engine::general_purpose::STANDARD.encode(png);
            Ok(Done {
                result: json!("The screenshot follows this result."),
                extra: vec![json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": data } })],
            })
        }
        Request::Clipboard { text: t } => {
            if !crate::input::write_text(to.app, t.clone()).await.unwrap_or(false) {
                return Err("clipboard".into());
            }
            Ok(text(json!({ "ok": true })))
        }
        Request::Remind { text: what, when } => {
            // The AI's words are read like the user's own: "in 20 minutes", "at 17:30"…
            // The time alone first; then with the text, in case the day is there.
            let parsed = crate::reminders::parse(when)
                .or_else(|| crate::reminders::parse(&format!("{what} {when}")))
                .ok_or("noTime")?;
            let at = crate::reminders::unix_ms(&parsed).ok_or("noTime")?;
            let r = crate::reminders::add(to.app, core, what, at)?;
            let local = chrono::Local
                .timestamp_millis_opt(at)
                .single()
                .map(|d| d.format("%Y-%m-%d %H:%M").to_string());
            view.detail = local.clone();
            Ok(text(json!({ "ok": true, "text": r.text, "at": local })))
        }
    }
}

/// The user's own folders, where searches look. Where the system does not
/// name one (Linux without `user-dirs.dirs`), the usual folder in the home.
pub(crate) fn search_roots() -> Vec<PathBuf> {
    let home = dirs::home_dir();
    let mut roots: Vec<PathBuf> = [
        (dirs::desktop_dir(), "Desktop"),
        (dirs::document_dir(), "Documents"),
        (dirs::download_dir(), "Downloads"),
        (dirs::picture_dir(), "Pictures"),
        (dirs::audio_dir(), "Music"),
        (dirs::video_dir(), "Videos"),
    ]
    .into_iter()
    .filter_map(|(named, usual)| named.or_else(|| home.as_ref().map(|h| h.join(usual))))
    .filter(|p| p.is_dir())
    // The home itself is never searched whole (other programs' folders live there).
    .filter(|p| Some(p) != home.as_ref())
    .collect();
    roots.dedup();
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_files_may_be_opened() {
        let a = PathBuf::from("/tmp/astra-known/a.pdf");
        assert!(!is_known(&a));
        know(std::slice::from_ref(&a));
        assert!(is_known(&a));
        forget();
        assert!(!is_known(&a));
        assert!(runs_something(Path::new("C:/x/setup.EXE")));
        assert!(!runs_something(Path::new("C:/x/report.pdf")));
    }
}
