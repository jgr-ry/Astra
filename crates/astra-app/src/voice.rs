//! «Oye ASTRA» (Settings › Dictado y voz): ASTRA woken by voice, on the PC.
//!
//! Off until the user turns it on. Then the microphone stays open and what
//! it hears is looked at here, in memory, and nowhere else: a cheap gate
//! (`astra_voice::WakeGate`) lets through only short stretches of voice, at
//! most a few a minute (`astra_voice::Budget`, by sensitivity), and the
//! dictation model (Whisper, on the CPU) reads each one for the wake phrase
//! (`astra_core::voice::find_wake`). Nothing is recorded to disk and nothing
//! leaves the PC before the phrase; after it, the command is written down on
//! the PC as well, and only a question for the AI goes to the AI the user
//! chose (with the screen too when they ask about it). Listening pauses with
//! the battery saver and while a full-screen app is in front (both optional),
//! while dictating, and while ASTRA itself speaks.
//!
//! After the phrase: the island opens on «Te escucho…» with the level of the
//! voice (and the microphone dot), what is said is heard until a pause (10 s
//! at most), written down, and done (`astra_core::voice::parse`), without
//! any AI: the music, a timer, a reminder, a mode, an app (the palette's own
//! list; several that fit are shown to tap), a search (the palette, with the
//! words), a page of Windows Settings or of ASTRA, Do not disturb, the
//! volume, locking the PC, a capture or a recording of the screen, the time
//! and the date, the home (`set_home_handler`). Only the screen and what is
//! none of these go to the chat (with "Preguntar a la IA" on), whose answer
//! is read aloud; the actions it asks for on the way that are harmless run
//! at once, the rest ask in the island (`ActionsConfig::asks`).

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{sync_channel, TrySendError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use astra_core::actions::App;
use astra_core::voice::{self as words, HomeCommand, Intent, MediaVerb, Sensitivity, VolumeChange};
use astra_voice::{Budget, Listener, Model, WakeGate};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{dictation, surface, AppCore};

/// The longest command.
const COMMAND_MAX: Duration = Duration::from_secs(10);
/// A command being handled holds the wake phrase back at most this long
/// (the chat's answer and its reading call `voice_done` sooner).
const BUSY_FOR_MS: u64 = 90_000;
const LEVEL_EVERY: Duration = Duration::from_millis(60);
/// The microphone's stream is opened anew this often (a device changed).
const STREAM_FOR: Duration = Duration::from_secs(15 * 60);
/// How often the pauses (battery saver, full screen) are looked at.
const PAUSE_EVERY: Duration = Duration::from_secs(2);
/// After the microphone failed: tried again this much later.
const RETRY: Duration = Duration::from_secs(30);

/// What the island is told (`astra://voice`).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum VoiceEvent {
    /// The phrase was heard: the command is being listened to.
    Listening,
    Level {
        level: f32,
    },
    /// The command is being written down (`heard`: the words, once known).
    Thinking {
        heard: Option<String>,
    },
    /// Done here: `what` names it (`voice.done.<what>`), `detail` fills it in.
    Done {
        what: String,
        detail: Option<String>,
    },
    /// Several apps fit what was said: the island shows them to tap
    /// (started with `palette_launch`).
    Choose {
        apps: Vec<App>,
    },
    /// For the island, which does it: `palette` (with `detail` as its
    /// words), one of its pages (`chat`, `media`, `notifications`, `timer`,
    /// `note`, `files`), ASTRA's `settings`, a `snip`, `record`, `recordStop`.
    Show {
        target: String,
        detail: Option<String>,
    },
    /// For the chat: ask the AI (and read the answer aloud).
    Ask {
        question: String,
    },
    /// For the chat: the screen under the pointer with this question.
    Screen {
        question: String,
    },
    /// Could not (`voice.error.<code>`).
    Error {
        code: String,
        detail: Option<String>,
    },
    Speaking {
        on: bool,
    },
}

/// For Settings and the island (`astra://voice-status`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceStatus {
    /// The microphone is open, waiting for the phrase.
    pub listening: bool,
    /// Why not with the switch on: `noModel`, `dictationOff`, `noMic`,
    /// `denied`, `model`, `paused`.
    pub reason: Option<String>,
    pub speaking: bool,
    /// The system can speak here.
    pub can_speak: bool,
}

/// The loop running now: its stop flag and the model it uses.
static RUNNING: Mutex<Option<(Arc<AtomicBool>, Model)>> = Mutex::new(None);
/// Threads of the loop still alive (stop waits for the model to be let go).
static ALIVE: AtomicU8 = AtomicU8::new(0);
static LISTENING: AtomicBool = AtomicBool::new(false);
static REASON: Mutex<Option<String>> = Mutex::new(None);
static SPEAKING: AtomicBool = AtomicBool::new(false);
static SPEAK_STOP: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
/// Unix ms until which a command is being handled.
static BUSY_UNTIL: AtomicU64 = AtomicU64::new(0);
/// The model found the phrase: 1 (the window was whole), 2 (cut: the
/// command came in the same breath).
static HIT: AtomicU8 = AtomicU8::new(0);
/// Listen for a command now, without the phrase (Settings' "Probar").
static FORCE: AtomicBool = AtomicBool::new(false);
/// Drop the command being heard (Esc, a click on the island).
static CANCEL: AtomicBool = AtomicBool::new(false);

/// What the home feature does with "enciende la luz del salón": a short
/// confirmation, or an error code (`voice.error.<code>`).
pub type HomeHandler = Box<dyn Fn(&HomeCommand) -> Result<String, String> + Send + Sync>;
static HOME: OnceLock<HomeHandler> = OnceLock::new();

/// The hook for the home (Home Assistant, set at start by lib.rs): set once;
/// every command for the home is also sent as `astra://home-intent`.
pub fn set_home_handler(handler: HomeHandler) -> bool {
    HOME.set(handler).is_ok()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn busy() -> bool {
    now_ms() < BUSY_UNTIL.load(Ordering::SeqCst) || SPEAKING.load(Ordering::SeqCst) || dictation::busy()
}

fn hold(on: bool) {
    BUSY_UNTIL.store(if on { now_ms() + BUSY_FOR_MS } else { 0 }, Ordering::SeqCst);
}

fn emit(app: &AppHandle, e: VoiceEvent) {
    let _ = app.emit_to(surface::LABEL, "astra://voice", e);
}

pub fn status() -> VoiceStatus {
    VoiceStatus {
        listening: LISTENING.load(Ordering::SeqCst),
        reason: REASON.lock().clone(),
        speaking: SPEAKING.load(Ordering::SeqCst),
        can_speak: can_speak(),
    }
}

fn can_speak() -> bool {
    static CAN: OnceLock<bool> = OnceLock::new();
    *CAN.get_or_init(astra_platform::speech::available)
}

fn publish(app: &AppHandle) {
    let _ = app.emit("astra://voice-status", status());
}

fn set_reason(app: &AppHandle, reason: Option<&str>) {
    let changed = {
        let mut r = REASON.lock();
        let next = reason.map(str::to_string);
        let changed = *r != next;
        *r = next;
        changed
    };
    if changed {
        publish(app);
    }
}

/// Starts or stops listening as the settings, the model and the system say.
/// Cheap when nothing changes (it is called on every dictation update).
pub fn apply(app: &AppHandle, core: &AppCore) {
    let (on, dictation_on) = {
        let f = core.features.lock();
        (f.wake_word, f.dictation)
    };
    let model = dictation::installed(core);
    let why = if !on {
        None
    } else if !dictation_on {
        Some("dictationOff")
    } else if !dictation::can_record() {
        Some("noMic")
    } else if model.is_none() {
        Some("noModel")
    } else {
        None
    };
    let want = (on && why.is_none() && !crate::setup::gated()).then_some(model).flatten();
    let mut running = RUNNING.lock();
    let same = match (&*running, want) {
        (Some((_, m)), Some(w)) => *m == w,
        (None, None) => true,
        _ => false,
    };
    if same {
        drop(running);
        if want.is_none() {
            set_reason(app, why);
        }
        return;
    }
    if let Some((stop, _)) = running.take() {
        stop.store(true, Ordering::SeqCst);
    }
    if let Some(model) = want {
        let stop = Arc::new(AtomicBool::new(false));
        let core = app.state::<Arc<AppCore>>().inner().clone();
        if start(app.clone(), core, model, stop.clone()) {
            *running = Some((stop, model));
        }
    }
    drop(running);
    set_reason(app, why);
    publish(app);
}

/// Settings changed (sensitivity, pauses): listening starts again with them.
pub fn restart(app: &AppHandle, core: &AppCore) {
    if let Some((stop, _)) = RUNNING.lock().take() {
        stop.store(true, Ordering::SeqCst);
    }
    apply(app, core);
}

/// Stops listening and waits (a moment at most) for the model to be let go:
/// the model's files are about to change.
pub fn release() {
    if let Some((stop, _)) = RUNNING.lock().take() {
        stop.store(true, Ordering::SeqCst);
    }
    let until = Instant::now() + Duration::from_secs(3);
    while ALIVE.load(Ordering::SeqCst) > 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The quietest voice the gate takes, by sensitivity.
fn min_rms(s: Sensitivity) -> f32 {
    match s {
        Sensitivity::Low => 0.03,
        Sensitivity::Normal => 0.015,
        Sensitivity::High => 0.009,
    }
}

enum Job {
    Wake { pcm: Vec<f32>, cut: bool },
    Command { pcm: Vec<f32> },
}

struct Alive;
impl Alive {
    fn new() -> Alive {
        ALIVE.fetch_add(1, Ordering::SeqCst);
        Alive
    }
}
impl Drop for Alive {
    fn drop(&mut self) {
        ALIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

fn start(app: AppHandle, core: Arc<AppCore>, model: Model, stop: Arc<AtomicBool>) -> bool {
    let (jobs, inbox) = sync_channel::<Job>(1);
    let settings = core.general.lock().voice.clone();
    let lang = dictation::language(&core);
    // The model: one window or one command at a time.
    let (a, c, s) = (app.clone(), core.clone(), stop.clone());
    let sensitivity = settings.sensitivity;
    let worker = std::thread::Builder::new().name("astra-wake-model".into()).spawn(move || {
        let _alive = Alive::new();
        // The same copy dictation uses (dictation.rs): never two in memory.
        let model = match dictation::shared_model(&c, model) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!(target: "voice", error = %e, "cannot load the model");
                s.store(true, Ordering::SeqCst);
                set_reason(&a, Some("model"));
                return;
            }
        };
        tracing::info!(target: "voice", "waiting for the wake phrase");
        while let Ok(job) = inbox.recv() {
            if s.load(Ordering::SeqCst) {
                break;
            }
            match job {
                Job::Wake { pcm, cut } => {
                    let started = Instant::now();
                    let text = model.lock().transcribe(&pcm, &lang).unwrap_or_default();
                    let hit = words::find_wake(&text, sensitivity).is_some();
                    tracing::debug!(target: "voice", ms = started.elapsed().as_millis() as u64, hit, "window read");
                    if hit {
                        HIT.store(if cut { 2 } else { 1 }, Ordering::SeqCst);
                    }
                }
                Job::Command { pcm } => {
                    emit(&a, VoiceEvent::Thinking { heard: None });
                    let written = model.lock().transcribe(&pcm, &lang);
                    match written {
                        Ok(text) if !text.trim().is_empty() => {
                            let (app, core) = (a.clone(), c.clone());
                            tauri::async_runtime::spawn(async move { route(&app, &core, text).await });
                        }
                        Ok(_) => fail(&a, "nothing", None),
                        Err(e) => {
                            tracing::warn!(target: "voice", error = %e, "cannot write the command down");
                            fail(&a, "system", None);
                        }
                    }
                }
            }
        }
        drop(model);
        // Gone now unless dictation used it in the last minutes.
        dictation::let_go_if_idle();
        tracing::info!(target: "voice", "model let go");
    });
    if worker.is_err() {
        return false;
    }
    let mic = std::thread::Builder::new().name("astra-wake".into()).spawn(move || {
        let _alive = Alive::new();
        LISTENING.store(true, Ordering::SeqCst);
        publish(&app);
        while !stop.load(Ordering::SeqCst) {
            let r = listen(&app, &settings, &jobs, &stop);
            if let Err(e) = r {
                tracing::warn!(target: "voice", error = %e, "the microphone failed");
                LISTENING.store(false, Ordering::SeqCst);
                set_reason(&app, Some(if e == "denied" { "denied" } else { "noMic" }));
                let until = Instant::now() + RETRY;
                while Instant::now() < until && !stop.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(200));
                }
                LISTENING.store(true, Ordering::SeqCst);
                set_reason(&app, None);
            }
        }
        // The worker ends with its channel.
        drop(jobs);
        LISTENING.store(false, Ordering::SeqCst);
        publish(&app);
    });
    mic.is_ok()
}

enum Mode {
    Waiting,
    Command {
        pcm: Vec<f32>,
        listener: Listener,
        started: Instant,
    },
}

/// One run of the microphone's stream.
fn listen(
    app: &AppHandle,
    settings: &astra_core::config::VoiceSettings,
    jobs: &std::sync::mpsc::SyncSender<Job>,
    stop: &AtomicBool,
) -> Result<(), String> {
    let mut gate = WakeGate::new(min_rms(settings.sensitivity));
    let mut budget = Budget::new(settings.sensitivity.decodes_per_minute());
    let mut mode = Mode::Waiting;
    // What has been heard since the last window went to the model: the
    // command, should that window turn out to be the phrase.
    let mut recent: Option<Vec<f32>> = None;
    let max_recent = astra_voice::MAX_UTTERANCE_MS as usize * astra_voice::SAMPLE_RATE / 1000;
    let mut looked = Instant::now() - PAUSE_EVERY;
    let mut paused = false;
    let mut last_level = Instant::now();
    astra_platform::mic::record(stop, STREAM_FOR, &mut |samples| {
        if stop.load(Ordering::SeqCst) {
            return false;
        }
        match &mut mode {
            Mode::Waiting => {
                if looked.elapsed() >= PAUSE_EVERY {
                    looked = Instant::now();
                    let now_paused = (settings.pause_on_battery_saver && crate::power::saving())
                        || (settings.pause_in_fullscreen && crate::surface::fullscreen_in_front());
                    if now_paused != paused {
                        paused = now_paused;
                        set_reason(app, paused.then_some("paused"));
                        tracing::info!(target: "voice", paused, "wake phrase paused");
                    }
                }
                let forced = FORCE.swap(false, Ordering::SeqCst);
                let hit = HIT.swap(0, Ordering::SeqCst);
                if (hit != 0 && !busy() && !paused) || forced {
                    let seed = recent.take().unwrap_or_default();
                    let mut listener = Listener::new();
                    listener.feed(&seed);
                    gate.reset();
                    CANCEL.store(false, Ordering::SeqCst);
                    hold(true);
                    tracing::info!(target: "voice", forced, "wake phrase heard");
                    emit(app, VoiceEvent::Listening);
                    if let Some(s) = surface::surface() {
                        s.reveal();
                    }
                    mode = Mode::Command {
                        pcm: seed,
                        listener,
                        started: Instant::now(),
                    };
                    return true;
                }
                if busy() || paused {
                    gate.reset();
                    recent = None;
                    return true;
                }
                if let Some(r) = recent.as_mut() {
                    if r.len() < max_recent {
                        r.extend_from_slice(samples);
                    }
                }
                if let Some(w) = gate.feed(samples) {
                    if !budget.take(now_ms()) {
                        return true;
                    }
                    let cut = w.cut;
                    match jobs.try_send(Job::Wake { pcm: w.pcm, cut }) {
                        Ok(()) => recent = Some(if cut { gate.utterance().to_vec() } else { Vec::new() }),
                        Err(TrySendError::Full(_)) => {}
                        Err(TrySendError::Disconnected(_)) => return false,
                    }
                }
                true
            }
            Mode::Command { pcm, listener, started } => {
                if CANCEL.swap(false, Ordering::SeqCst) {
                    hold(false);
                    mode = Mode::Waiting;
                    recent = None;
                    return true;
                }
                pcm.extend_from_slice(samples);
                let heard = listener.feed(samples);
                if last_level.elapsed() >= LEVEL_EVERY {
                    last_level = Instant::now();
                    emit(app, VoiceEvent::Level { level: heard.level });
                }
                if heard.done || started.elapsed() >= COMMAND_MAX {
                    if heard.speech {
                        let pcm = std::mem::take(pcm);
                        if jobs.send(Job::Command { pcm }).is_err() {
                            return false;
                        }
                    } else {
                        fail(app, "nothing", None);
                    }
                    mode = Mode::Waiting;
                    recent = None;
                }
                true
            }
        }
    })
}

/// Said in the island; the phrase may be heard again.
fn fail(app: &AppHandle, code: &str, detail: Option<String>) {
    hold(false);
    emit(
        app,
        VoiceEvent::Error {
            code: code.into(),
            detail,
        },
    );
}

fn done(app: &AppHandle, what: &str, detail: Option<String>) {
    hold(false);
    emit(
        app,
        VoiceEvent::Done {
            what: what.into(),
            detail,
        },
    );
}

/// Does what the command says.
async fn route(app: &AppHandle, core: &Arc<AppCore>, text: String) {
    let intent = words::parse(&text);
    // What was said shows in the island; it is never logged.
    tracing::info!(target: "voice", intent = intent_name(&intent), "command");
    emit(
        app,
        VoiceEvent::Thinking {
            heard: Some(text.trim().to_string()),
        },
    );
    let (chat_on, screen_on) = {
        let f = core.features.lock();
        (f.chat, f.chat && f.screen_look)
    };
    let ask_ai = core.general.lock().voice.ask_ai;
    match intent {
        Intent::Nothing => fail(app, "nothing", None),
        Intent::Ask { question } if chat_on && ask_ai => emit(app, VoiceEvent::Ask { question }),
        // Not a command, and no AI to ask: what can be said instead.
        Intent::Ask { .. } => fail(app, "notUnderstood", None),
        Intent::Screen { question } if screen_on => emit(app, VoiceEvent::Screen { question }),
        Intent::Screen { .. } => fail(app, "noScreen", None),
        Intent::Media { verb } => {
            let Some(info) = crate::media::snapshot().info else {
                return fail(app, "noMedia", None);
            };
            use astra_core::media::MediaCommand as C;
            let command = match verb {
                MediaVerb::Play => (!info.playing).then_some(C::TogglePlayPause),
                MediaVerb::Pause => info.playing.then_some(C::TogglePlayPause),
                MediaVerb::Next => Some(C::Next),
                MediaVerb::Previous => Some(C::Previous),
            };
            if let Some(c) = command {
                crate::media::command(c);
            }
            let what = match verb {
                MediaVerb::Play => "play",
                MediaVerb::Pause => "pause",
                MediaVerb::Next => "next",
                MediaVerb::Previous => "previous",
            };
            done(app, what, Some(info.title));
        }
        Intent::Timer { seconds } => {
            crate::timer::start(app, core, seconds);
            done(app, "timer", Some(seconds.to_string()));
        }
        Intent::TimerStop => {
            crate::timer::stop(app, core);
            done(app, "timerStop", None);
        }
        Intent::Remind { phrase } => match crate::reminders::add_phrase(app, core, &phrase) {
            Ok(r) => {
                use chrono::TimeZone;
                let at = chrono::Local
                    .timestamp_millis_opt(r.at)
                    .single()
                    .map(|d| d.format("%H:%M").to_string());
                done(app, "remind", at);
            }
            Err(e) => fail(app, if e == "noTime" { "noTime" } else { "system" }, None),
        },
        Intent::Mode { mode } => {
            let Some(m) = astra_core::personality::Mode::from_id(&mode) else {
                return fail(app, "system", None);
            };
            match crate::personality::switch_mode(app, core, m) {
                Ok(()) => done(app, "mode", Some(mode)),
                Err(_) => fail(app, "modesOff", None),
            }
        }
        Intent::DoNotDisturb { on } => match crate::settings::set_do_not_disturb(app, core, on) {
            Ok(()) => done(app, if on { "dndOn" } else { "dndOff" }, None),
            Err(_) => fail(app, "system", None),
        },
        Intent::Volume { change } => {
            let (level, step, mute) = match change {
                VolumeChange::Up => (None, Some(10), None),
                VolumeChange::Down => (None, Some(-10), None),
                VolumeChange::Mute => (None, None, Some(true)),
                VolumeChange::Unmute => (None, None, Some(false)),
                VolumeChange::Set(n) => (Some(n), None, None),
            };
            let r = tauri::async_runtime::spawn_blocking(move || astra_platform::desktop::set_volume(level, step, mute)).await;
            match r {
                Ok(Ok((now, muted))) => done(app, if muted { "muted" } else { "volume" }, Some(now.to_string())),
                _ => fail(app, "noVolume", None),
            }
        }
        Intent::OpenApp { name } => {
            let list = crate::actions::apps().await;
            match astra_core::actions::match_app(&list, &name) {
                astra_core::actions::AppMatch::One(a) => {
                    let shown = a.name.clone();
                    let r = tauri::async_runtime::spawn_blocking(move || astra_platform::desktop::launch(&a)).await;
                    match r {
                        Ok(Ok(())) => done(app, "open", Some(shown)),
                        _ => fail(app, "system", None),
                    }
                }
                astra_core::actions::AppMatch::Many(list) => {
                    // Only what the palette can start (it starts the one tapped).
                    let apps: Vec<App> = list.into_iter().filter(astra_core::palette::listed_app).take(4).collect();
                    if apps.is_empty() {
                        return fail(app, "noApp", Some(name));
                    }
                    hold(false);
                    emit(app, VoiceEvent::Choose { apps });
                }
                astra_core::actions::AppMatch::None => fail(app, "noApp", Some(name)),
            }
        }
        Intent::Find { query } => show(app, "palette", Some(query)),
        Intent::Show { view } => show(app, &view, None),
        Intent::AstraSettings => show(app, "settings", None),
        Intent::Screenshot => show(app, "snip", None),
        Intent::Record { on } => show(app, if on { "record" } else { "recordStop" }, None),
        Intent::WindowsSettings { page } => {
            let Some(uri) = astra_core::palette::windows_settings_uri(&page) else {
                return fail(app, "system", None);
            };
            if !astra_platform::desktop::settings_pages() {
                return fail(app, "noSettings", None);
            }
            match tauri::async_runtime::spawn_blocking(move || astra_platform::desktop::open_uri(uri)).await {
                Ok(Ok(())) => done(app, "winSettings", Some(page)),
                _ => fail(app, "system", None),
            }
        }
        Intent::Lock => match tauri::async_runtime::spawn_blocking(astra_platform::phone_presence::lock_session).await {
            Ok(Ok(())) => done(app, "lock", None),
            _ => fail(app, "noLock", None),
        },
        // The island writes them in the user's language (and reads them aloud).
        Intent::Time => done(app, "time", Some(chrono::Local::now().format("%H:%M").to_string())),
        Intent::Date => done(app, "date", Some(chrono::Local::now().format("%Y-%m-%d").to_string())),
        Intent::Home(command) => {
            let _ = app.emit("astra://home-intent", &command);
            match HOME.get() {
                Some(handler) => match handler(&command) {
                    Ok(said) => done(app, "home", Some(said)),
                    Err(code) => fail(app, &code, Some(command.target)),
                },
                None => fail(app, "noHome", Some(command.target)),
            }
        }
    }
}

/// Something the island does itself (a page, the palette, a capture).
fn show(app: &AppHandle, target: &str, detail: Option<String>) {
    hold(false);
    emit(
        app,
        VoiceEvent::Show {
            target: target.into(),
            detail,
        },
    );
}

fn intent_name(i: &Intent) -> &'static str {
    match i {
        Intent::Media { .. } => "media",
        Intent::Timer { .. } => "timer",
        Intent::TimerStop => "timerStop",
        Intent::Remind { .. } => "remind",
        Intent::Mode { .. } => "mode",
        Intent::OpenApp { .. } => "openApp",
        Intent::Find { .. } => "find",
        Intent::WindowsSettings { .. } => "windowsSettings",
        Intent::AstraSettings => "astraSettings",
        Intent::Show { .. } => "show",
        Intent::Lock => "lock",
        Intent::Screenshot => "screenshot",
        Intent::Record { .. } => "record",
        Intent::Time => "time",
        Intent::Date => "date",
        Intent::DoNotDisturb { .. } => "dnd",
        Intent::Volume { .. } => "volume",
        Intent::Home(_) => "home",
        Intent::Screen { .. } => "screen",
        Intent::Ask { .. } => "ask",
        Intent::Nothing => "nothing",
    }
}

// --- Speaking -----------------------------------------------------------------

fn speak(app: &AppHandle, core: &Arc<AppCore>, text: String) -> bool {
    let text = words::plain(&text);
    if text.is_empty() || !can_speak() {
        return false;
    }
    let stop = Arc::new(AtomicBool::new(false));
    if let Some(old) = SPEAK_STOP.lock().replace(stop.clone()) {
        old.store(true, Ordering::SeqCst);
    }
    let lang = core.catalog.lock().tag.clone();
    let voice = core.general.lock().voice.tts_voice.clone();
    let app = app.clone();
    std::thread::Builder::new()
        .name("astra-speak".into())
        .spawn(move || {
            SPEAKING.store(true, Ordering::SeqCst);
            emit(&app, VoiceEvent::Speaking { on: true });
            publish(&app);
            let _ = astra_platform::speech::speak(&text, &lang, &voice, &stop);
            // Only the latest reading says it has finished.
            let latest = SPEAK_STOP.lock().as_ref().is_some_and(|s| Arc::ptr_eq(s, &stop));
            if latest {
                SPEAKING.store(false, Ordering::SeqCst);
                emit(&app, VoiceEvent::Speaking { on: false });
                publish(&app);
            }
        })
        .is_ok()
}

/// Stops reading aloud (Esc, a click on the island).
pub fn stop_speaking() {
    if let Some(s) = SPEAK_STOP.lock().as_ref() {
        s.store(true, Ordering::SeqCst);
    }
}

/// The feature went off: nothing more is heard or said.
pub fn stop_all(app: &AppHandle, core: &AppCore) {
    stop_speaking();
    CANCEL.store(true, Ordering::SeqCst);
    hold(false);
    apply(app, core);
}

// --- Commands -----------------------------------------------------------------

#[tauri::command]
pub fn voice_status() -> VoiceStatus {
    status()
}

/// Reads an answer aloud: only an answer to a question asked by voice (the
/// island asks), and only with "Responder en voz alta" on.
#[tauri::command]
pub fn voice_speak(app: AppHandle, core: State<'_, Arc<AppCore>>, text: String) -> bool {
    if text.len() > 200_000 || !core.features.lock().wake_word || !core.general.lock().voice.speak {
        return false;
    }
    hold(true);
    speak(&app, core.inner(), text)
}

#[tauri::command]
pub fn voice_stop_speaking() {
    stop_speaking();
}

/// The island closed (or the chat's answer is done): the phrase may be heard again.
#[tauri::command]
pub fn voice_done() {
    if !SPEAKING.load(Ordering::SeqCst) {
        hold(false);
    }
}

/// Drops the command being heard and stops reading aloud.
#[tauri::command]
pub fn voice_cancel() {
    CANCEL.store(true, Ordering::SeqCst);
    stop_speaking();
    hold(false);
}

/// Listen for a command now, as if the phrase had been said (Settings'
/// "Probar"). False when ASTRA is not listening.
#[tauri::command]
pub fn voice_listen_now() -> bool {
    if !LISTENING.load(Ordering::SeqCst) {
        return false;
    }
    FORCE.store(true, Ordering::SeqCst);
    true
}

/// The system's voices, for Settings.
#[tauri::command(async)]
pub fn voice_voices() -> Vec<astra_platform::speech::Voice> {
    astra_platform::speech::voices()
}

/// Settings › "Probar la voz": a sentence in the chosen voice.
#[tauri::command]
pub fn voice_try(app: AppHandle, core: State<'_, Arc<AppCore>>) -> bool {
    let sample = core.catalog.lock().t("settings.dictation.voiceSample", &[]);
    speak(&app, core.inner(), sample)
}
