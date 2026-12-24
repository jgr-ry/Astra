//! «Oye ASTRA» (Settings › Dictado y voz): ASTRA woken by voice, on the PC.
//!
//! Off until the user turns it on. Then the microphone stays open and what
//! it hears is looked at here, in memory, and nowhere else: a cheap gate
//! (`astra_voice::WakeGate`) lets through only short stretches of voice, at
//! most a few a minute (`astra_voice::Budget`, by sensitivity), and the
//! dictation model (Whisper, on the CPU) says how well each fits the wake
//! phrase (`Transcriber::wake_score`). The model is loaded for that and let go
//! `KEEP_MODEL` later: with nobody speaking only the gate runs, and no model is
//! in memory. Nothing is recorded to disk and nothing leaves the PC before the phrase; after it, the command is written down on
//! the PC as well, and only a question for the AI goes to the AI the user
//! chose (with the screen too when they ask about it). Listening pauses with
//! the battery saver and while a full-screen app is in front (both optional),
//! (the microphone is closed), while dictating, and while ASTRA itself speaks.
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
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use astra_core::actions::App;
use astra_core::config::VoiceSettings;
use astra_core::voice::{self as words, HomeCommand, Intent, MediaVerb, Sensitivity, VolumeChange};
use astra_voice::{Budget, Listener, Model, Trails, WakeGate};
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
/// The model stays in memory this long after what it last read.
const KEEP_MODEL: Duration = Duration::from_secs(3);
/// After the microphone failed: tried again this much later at most.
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
    /// The microphone is open, waiting for the phrase (or paused: `reason`).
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
/// Listen for a command now, without the phrase (Settings' "Probar").
static FORCE: AtomicBool = AtomicBool::new(false);
/// The command being heard or written down, by number: one more (another
/// phrase, Esc, a click on the island) and that one is dropped.
static COMMAND: AtomicU64 = AtomicU64::new(0);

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
    /// A stretch of voice that may be the phrase (its id in `Trails`).
    Wake { id: u64, pcm: Vec<f32> },
    /// The command number `id` (`COMMAND`); `with_phrase`: the recording
    /// starts with the wake phrase itself.
    Command { id: u64, pcm: Vec<f32>, with_phrase: bool },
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

/// The command `id` is still wanted (not cancelled, no other came after).
fn wanted(id: u64) -> bool {
    COMMAND.load(Ordering::SeqCst) == id
}

/// The model's side: reads each window and command. The model is in memory
/// only around them: loading it takes 0.1–0.2 s, keeping it 150 or 300 MB.
struct Reader {
    app: AppHandle,
    core: Arc<AppCore>,
    model: Model,
    sensitivity: Sensitivity,
    loaded: Option<dictation::SharedModel>,
    /// What each window was: its id, and whether it was the phrase.
    read: Sender<(u64, bool)>,
}

impl Reader {
    fn model(&mut self) -> Result<dictation::SharedModel, String> {
        if let Some(m) = &self.loaded {
            return Ok(m.clone());
        }
        // The same copy dictation uses (dictation.rs): never two in memory.
        let m = dictation::shared_model(&self.core, self.model)?;
        self.loaded = Some(m.clone());
        Ok(m)
    }

    fn let_go(&mut self) {
        if self.loaded.take().is_some() {
            // Gone now unless dictation used it a moment ago.
            dictation::let_go_if_idle();
        }
    }

    /// False when the model cannot be loaded: there is no going on.
    fn job(&mut self, job: Job) -> bool {
        let model = match self.model() {
            Ok(m) => m,
            Err(e) => {
                tracing::warn!(target: "voice", error = %e, "cannot load the model");
                if let Job::Command { id, .. } = job {
                    if wanted(id) {
                        fail(&self.app, "model", None);
                    }
                }
                return false;
            }
        };
        let lang = dictation::language(&self.core);
        match job {
            Job::Wake { id, pcm } => {
                let started = Instant::now();
                let score = model.lock().wake_score(&pcm, &lang).unwrap_or(f32::NEG_INFINITY);
                let hit = score >= self.sensitivity.wake_score();
                tracing::debug!(target: "voice", ms = started.elapsed().as_millis() as u64, score, hit, "window read");
                let _ = self.read.send((id, hit));
            }
            Job::Command { id, pcm, with_phrase } => {
                if !wanted(id) {
                    return true;
                }
                emit(&self.app, VoiceEvent::Thinking { heard: None });
                let written = if with_phrase {
                    let text = model.lock().transcribe_after_wake(&pcm, &lang);
                    text.map(|t| words::after_wake(&t))
                } else {
                    model.lock().transcribe(&pcm, &lang)
                };
                // Closed while it was being written down: not done.
                if !wanted(id) {
                    return true;
                }
                match written {
                    // Only the phrase, said slowly: the command is still to come.
                    Ok(text) if with_phrase && words::parse(&text) == Intent::Nothing => FORCE.store(true, Ordering::SeqCst),
                    Ok(text) if !text.trim().is_empty() => {
                        let (app, core) = (self.app.clone(), self.core.clone());
                        tauri::async_runtime::spawn(async move { route(&app, &core, text).await });
                    }
                    Ok(_) => fail(&self.app, "nothing", None),
                    Err(e) => {
                        tracing::warn!(target: "voice", error = %e, "cannot write the command down");
                        fail(&self.app, "system", None);
                    }
                }
            }
        }
        true
    }

    /// Reads what comes until the microphone's side is gone, or the model fails.
    fn run(mut self, inbox: &Receiver<Job>, stop: &AtomicBool) {
        loop {
            // Nothing for a moment: the model goes.
            let wait = if self.loaded.is_some() {
                KEEP_MODEL
            } else {
                Duration::from_secs(3600)
            };
            let job = match inbox.recv_timeout(wait) {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => {
                    self.let_go();
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            };
            if stop.load(Ordering::SeqCst) {
                break;
            }
            let (window, command) = match &job {
                Job::Wake { id, .. } => (Some(*id), None),
                Job::Command { id, .. } => (None, Some(*id)),
            };
            // A panic in the model costs this one, not «Oye ASTRA» until a restart.
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.job(job))) {
                Ok(true) => {}
                Ok(false) => {
                    stop.store(true, Ordering::SeqCst);
                    set_reason(&self.app, Some("model"));
                    break;
                }
                Err(_) => {
                    tracing::error!(target: "voice", "the model panicked");
                    if let Some(id) = window {
                        let _ = self.read.send((id, false));
                    }
                    if command.is_some_and(wanted) {
                        fail(&self.app, "system", None);
                    }
                }
            }
        }
        self.let_go();
    }
}

fn start(app: AppHandle, core: Arc<AppCore>, model: Model, stop: Arc<AtomicBool>) -> bool {
    let (jobs, inbox) = sync_channel::<Job>(1);
    let (read, answers) = channel::<(u64, bool)>();
    let settings = core.general.lock().voice.clone();
    let reader = Reader {
        app: app.clone(),
        core,
        model,
        sensitivity: settings.sensitivity,
        loaded: None,
        read,
    };
    let s = stop.clone();
    let worker = std::thread::Builder::new().name("astra-wake-model".into()).spawn(move || {
        let _alive = Alive::new();
        reader.run(&inbox, &s);
    });
    if worker.is_err() {
        return false;
    }
    let mic = std::thread::Builder::new().name("astra-wake".into()).spawn(move || {
        let _alive = Alive::new();
        tracing::info!(target: "voice", "waiting for the wake phrase");
        wait_for_phrase(&app, &settings, &jobs, &answers, &stop);
        // The worker ends with its channel.
        drop(jobs);
        // Started again meanwhile (a setting changed): that one says how it is.
        let last = RUNNING.lock().as_ref().is_none_or(|(s, _)| Arc::ptr_eq(s, &stop));
        if last {
            LISTENING.store(false, Ordering::SeqCst);
            publish(&app);
        }
    });
    mic.is_ok()
}

fn should_pause(settings: &VoiceSettings) -> bool {
    (settings.pause_on_battery_saver && crate::power::saving())
        || (settings.pause_in_fullscreen && crate::surface::fullscreen_in_front())
}

/// Waits up to `time`, less if told to stop or to listen now.
fn rest(time: Duration, stop: &AtomicBool) {
    let until = Instant::now() + time;
    while Instant::now() < until && !stop.load(Ordering::SeqCst) && !FORCE.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The microphone open for as long as it should be: closed while paused,
/// opened again after a failure (soon at first: a headset unplugged leaves
/// another microphone), and now and then anyway.
fn wait_for_phrase(
    app: &AppHandle,
    settings: &VoiceSettings,
    jobs: &SyncSender<Job>,
    answers: &Receiver<(u64, bool)>,
    stop: &AtomicBool,
) {
    let mut paused = false;
    let mut failed = 0u32;
    // (Kept from one stream to the next: a window's number is never used twice.)
    let mut trails = Trails::default();
    while !stop.load(Ordering::SeqCst) {
        let pause = should_pause(settings) && !FORCE.load(Ordering::SeqCst);
        if pause != paused {
            paused = pause;
            tracing::info!(target: "voice", paused, "wake phrase paused");
        }
        if paused {
            LISTENING.store(true, Ordering::SeqCst);
            set_reason(app, Some("paused"));
            rest(PAUSE_EVERY, stop);
            continue;
        }
        let mut heard = false;
        let r = listen(app, settings, jobs, answers, stop, &mut trails, &mut heard);
        if heard {
            failed = 0;
        }
        let Err(e) = r else { continue };
        failed += 1;
        tracing::warn!(target: "voice", error = %e, "the microphone failed");
        // A device that just changed is back in a second: nothing to say yet.
        if (failed > 1 || e == "denied") && !stop.load(Ordering::SeqCst) {
            LISTENING.store(false, Ordering::SeqCst);
            set_reason(app, Some(if e == "denied" { "denied" } else { "noMic" }));
        }
        FORCE.store(false, Ordering::SeqCst);
        rest(RETRY.min(Duration::from_secs(1 << failed.min(5))), stop);
    }
}

enum Mode {
    Waiting,
    Command {
        /// Its number (`COMMAND`).
        id: u64,
        pcm: Vec<f32>,
        /// `pcm` starts with the wake phrase.
        with_phrase: bool,
        listener: Listener,
        started: Instant,
    },
}

/// One run of the microphone's stream; `heard`: it gave sound.
fn listen(
    app: &AppHandle,
    settings: &VoiceSettings,
    jobs: &SyncSender<Job>,
    answers: &Receiver<(u64, bool)>,
    stop: &AtomicBool,
    trails: &mut Trails,
    heard: &mut bool,
) -> Result<(), String> {
    let mut gate = WakeGate::new(min_rms(settings.sensitivity));
    let mut budget = Budget::new(settings.sensitivity.decodes_per_minute());
    let mut mode = Mode::Waiting;
    // What has been heard since each window went to the model: the command,
    // should that window turn out to be the phrase.
    trails.clear();
    let opened = Instant::now();
    let mut device: Option<String> = None;
    let mut looked = Instant::now();
    let mut last_level = Instant::now();
    let result = astra_platform::mic::record(stop, Duration::MAX, &mut |samples| {
        if stop.load(Ordering::SeqCst) {
            return false;
        }
        if !*heard {
            *heard = true;
            device = astra_platform::mic::default_device();
            LISTENING.store(true, Ordering::SeqCst);
            set_reason(app, None);
            publish(app);
        }
        match &mut mode {
            Mode::Waiting => {
                let forced = FORCE.swap(false, Ordering::SeqCst);
                trails.feed(samples);
                let mut phrase = None;
                while let Ok((id, hit)) = answers.try_recv() {
                    phrase = trails.read(id, hit).or(phrase);
                }
                let phrase = phrase.filter(|_| !busy());
                if forced || phrase.is_some() {
                    let (with_phrase, seed) = phrase.unwrap_or_default();
                    let mut listener = Listener::new();
                    listener.feed(&seed);
                    gate.reset();
                    trails.clear();
                    hold(true);
                    tracing::info!(target: "voice", forced, "wake phrase heard");
                    let id = COMMAND.fetch_add(1, Ordering::SeqCst) + 1;
                    emit(app, VoiceEvent::Listening);
                    if let Some(s) = surface::surface() {
                        s.reveal();
                    }
                    mode = Mode::Command {
                        id,
                        pcm: seed,
                        with_phrase,
                        listener,
                        started: Instant::now(),
                    };
                    return true;
                }
                if busy() {
                    gate.reset();
                    trails.clear();
                    return true;
                }
                if looked.elapsed() >= PAUSE_EVERY {
                    looked = Instant::now();
                    if should_pause(settings) {
                        return false;
                    }
                    // Another microphone chosen, or long enough: opened anew,
                    // between two stretches of voice.
                    let quiet = gate.utterance().is_empty() && trails.is_empty();
                    if quiet && (opened.elapsed() >= STREAM_FOR || astra_platform::mic::default_device() != device) {
                        return false;
                    }
                }
                if let Some(w) = gate.feed(samples) {
                    if !budget.take(now_ms()) {
                        return true;
                    }
                    let so_far = if w.cut { gate.utterance() } else { &[] };
                    let id = trails.start(w.cut, so_far);
                    if let Err(e) = jobs.try_send(Job::Wake { id, pcm: w.pcm }) {
                        // The model has two waiting already (or is gone).
                        trails.read(id, false);
                        budget.give_back();
                        return !matches!(e, TrySendError::Disconnected(_));
                    }
                }
                true
            }
            Mode::Command {
                id,
                pcm,
                with_phrase,
                listener,
                started,
            } => {
                FORCE.store(false, Ordering::SeqCst);
                if !wanted(*id) {
                    mode = Mode::Waiting;
                    return true;
                }
                pcm.extend_from_slice(samples);
                let now = listener.feed(samples);
                if last_level.elapsed() >= LEVEL_EVERY {
                    last_level = Instant::now();
                    emit(app, VoiceEvent::Level { level: now.level });
                }
                if now.done || started.elapsed() >= COMMAND_MAX {
                    let job = Job::Command {
                        id: *id,
                        pcm: std::mem::take(pcm),
                        with_phrase: *with_phrase,
                    };
                    mode = Mode::Waiting;
                    if !now.speech {
                        fail(app, "nothing", None);
                    } else if jobs.send(job).is_err() {
                        fail(app, "system", None);
                        return false;
                    }
                }
                true
            }
        }
    });
    // The stream ended in the middle of a command (the microphone went, a
    // setting changed): said, rather than «Te escucho…» for ever.
    if let Mode::Command { id, .. } = mode {
        if wanted(id) {
            fail(app, if result.is_err() { "noMic" } else { "nothing" }, None);
        }
    }
    result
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
            // Whatever happens to it, "speaking" ends.
            let _ = std::panic::catch_unwind(|| astra_platform::speech::speak(&text, &lang, &voice, &stop));
            // Only the latest reading says it has finished.
            let latest = SPEAK_STOP.lock().as_ref().is_some_and(|s| Arc::ptr_eq(s, &stop));
            if latest {
                SPEAKING.store(false, Ordering::SeqCst);
                hold(false);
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
    voice_cancel();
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
    let said = speak(&app, core.inner(), text);
    if !said {
        hold(false);
    }
    said
}

#[tauri::command]
pub fn voice_stop_speaking() {
    stop_speaking();
}

/// The island closed (or the chat's answer is done): the phrase may be heard again.
#[tauri::command]
pub fn voice_done() {
    // (What is still being read aloud holds the phrase back by itself.)
    hold(false);
}

/// Drops the command being heard and stops reading aloud.
#[tauri::command]
pub fn voice_cancel() {
    COMMAND.fetch_add(1, Ordering::SeqCst);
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
