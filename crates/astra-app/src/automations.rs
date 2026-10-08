//! Automations service: tells the rule engine (`astra_core::automations`) what
//! happens and runs what fires.
//!
//! What it listens to is already there (the bus: music, Claude Code,
//! integrations, Windows' power notifications), plus two clocks that only tick
//! while a rule needs them: the minute (time rules) and a look at full-screen
//! apps every 2 s (5 s while saving battery). Every run is logged
//! (`automation` target) and published on the bus.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::automations::{self as auto, Action, AutomationsConfig, Engine, Facts, Happening, Rule};
use astra_core::bus::topics;
use astra_core::media::MediaCommand;
use astra_core::Source;
use chrono::{Datelike, Local, Timelike};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Notify;

use crate::{surface, AppCore};

const SENSOR_EVERY: Duration = Duration::from_secs(2);
const SENSOR_SAVING: Duration = Duration::from_secs(5);

struct Service {
    app: AppHandle,
    core: Arc<AppCore>,
    engine: Mutex<Engine>,
    /// The first media report is how things are, not something that happened.
    media_known: AtomicBool,
    media_playing: AtomicBool,
    fullscreen: AtomicBool,
    battery: Mutex<Option<u8>>,
    /// Rules changed: the sensors check whether they are needed now.
    rules_changed: Notify,
}

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

impl Service {
    fn rules(&self) -> Vec<Rule> {
        self.core.automations.lock().rules.clone()
    }

    fn on(&self) -> bool {
        self.core.features.lock().automations
    }

    fn needs(&self, f: impl Fn(&Rule) -> bool) -> bool {
        self.on() && self.core.automations.lock().rules.iter().any(|r| r.enabled && f(r))
    }

    fn facts(&self) -> Facts {
        let now = Local::now();
        Facts {
            minutes: (now.hour() * 60 + now.minute()) as u16,
            weekday: now.weekday().number_from_monday() as u8,
            dnd: self.core.general.lock().do_not_disturb,
            fullscreen: surface::fullscreen_in_front(),
            media_playing: self.media_playing.load(Ordering::Relaxed),
            charging: astra_platform::system::power().1,
        }
    }

    fn happen(&self, h: Happening) {
        if !self.on() {
            return;
        }
        let rules = self.rules();
        if !rules.iter().any(|r| r.enabled) {
            return;
        }
        let facts = self.facts();
        let fired = self.engine.lock().fire(&rules, &h, &facts, now_ms());
        for f in fired {
            tracing::info!(target: "automation", rule = %f.name, happening = ?h, "rule fired");
            self.run(&f.id, &f.name, &f.actions);
        }
    }

    fn run(&self, id: &str, name: &str, actions: &[Action]) {
        let dnd = || self.core.general.lock().do_not_disturb;
        for a in actions {
            match a {
                Action::DoNotDisturb { on } => {
                    if dnd() != *on {
                        crate::tray::set_do_not_disturb(&self.app, *on);
                    }
                }
                Action::Media { command } => {
                    if let Some(c) = MediaCommand::parse(command) {
                        crate::media::command(c);
                    }
                }
                Action::Show { view } => {
                    if !dnd() {
                        let _ = self.app.emit_to(surface::LABEL, "astra://show-view", json!({ "view": view }));
                        if let Some(s) = surface::surface() {
                            s.reveal();
                        }
                    }
                }
                Action::Notify { text } => {
                    // The note waits in the drop; it only opens it by itself
                    // when nothing says not to (do not disturb, full screen).
                    let _ = self.app.emit_to(
                        surface::LABEL,
                        "astra://notice",
                        json!({ "id": format!("{id}-{}", now_ms()), "title": name, "text": text }),
                    );
                    if !dnd() {
                        if let Some(s) = surface::surface() {
                            s.alert(false);
                        }
                    }
                }
                Action::OpenUrl { url } => {
                    if auto::url_ok(url) {
                        // Straight to the default browser, no shell.
                        astra_platform::open::open_url(url);
                    }
                }
            }
        }
        self.core.bus.publish(
            topics::AUTOMATION_RAN,
            Source::Automation(id.to_string()),
            json!({ "id": id, "actions": actions.len() }),
        );
        let _ = self
            .app
            .emit_to(crate::settings::LABEL, "astra://automations-ran", json!({ "id": id }));
    }

    fn on_event(&self, topic: &str, payload: &Value) {
        match topic {
            topics::MEDIA_CHANGED => {
                let playing = payload.get("playing").and_then(Value::as_bool).unwrap_or(false);
                let was = self.media_playing.swap(playing, Ordering::Relaxed);
                if !self.media_known.swap(true, Ordering::Relaxed) {
                    return;
                }
                if playing && !was {
                    self.happen(Happening::MediaStarted);
                } else if !playing && was {
                    self.happen(Happening::MediaStopped);
                }
            }
            topics::AGENT_ALERT => match payload.get("kind").and_then(Value::as_str) {
                Some("finished" | "error") => self.happen(Happening::AgentFinished),
                Some("approval" | "question") => self.happen(Happening::AgentNeedsYou),
                _ => {}
            },
            "power.changed" => {
                if let Some(percent) = payload.get("battery").and_then(Value::as_u64) {
                    let percent = percent.min(100) as u8;
                    let previous = self.battery.lock().replace(percent);
                    if previous != Some(percent) {
                        self.happen(Happening::Battery { percent, previous });
                    }
                }
            }
            topics::INTEGRATION_HAPPENED => {
                if let Some(p) = payload.get("provider").and_then(Value::as_str) {
                    self.happen(Happening::Integration { provider: p.to_string() });
                }
            }
            _ => {}
        }
    }
}

/// Starts listening. Call before the services that publish (media, agents).
pub fn start(app: &AppHandle, core: Arc<AppCore>) {
    let svc = Arc::new(Service {
        app: app.clone(),
        core: core.clone(),
        engine: Mutex::new(Engine::default()),
        media_known: AtomicBool::new(false),
        media_playing: AtomicBool::new(false),
        fullscreen: AtomicBool::new(false),
        battery: Mutex::new(None),
        rules_changed: Notify::new(),
    });
    let _ = SERVICE.set(svc.clone());

    // What happens elsewhere in ASTRA.
    let mut sub = core.bus.subscribe("");
    let s = svc.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(e) = sub.recv().await {
            s.on_event(&e.topic, &e.payload);
        }
    });

    // ASTRA started, then every new minute.
    let s = svc.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(3)).await;
        s.happen(Happening::Started);
        loop {
            let into = Local::now().second() as u64;
            tokio::time::sleep(Duration::from_secs(60 - into.min(59))).await;
            if s.needs(Rule::uses_time) {
                s.happen(Happening::Minute);
            }
        }
    });

    // The battery as it is at start (later readings come from Windows' events).
    if let Some(percent) = astra_platform::power::power_state().battery {
        if svc.needs(Rule::uses_battery) {
            svc.happen(Happening::Battery { percent, previous: None });
        }
        *svc.battery.lock() = Some(percent);
    }

    // Full screen, only while some rule asks.
    let s = svc;
    tauri::async_runtime::spawn(async move {
        loop {
            if !s.needs(Rule::uses_fullscreen) || crate::system::suspended() {
                tokio::select! {
                    _ = s.rules_changed.notified() => {}
                    _ = tokio::time::sleep(Duration::from_secs(60)) => {}
                }
                continue;
            }
            let now = surface::fullscreen_in_front();
            let was = s.fullscreen.swap(now, Ordering::Relaxed);
            if now != was {
                s.happen(if now {
                    Happening::FullscreenEntered
                } else {
                    Happening::FullscreenLeft
                });
            }
            let every = if crate::power::saving() { SENSOR_SAVING } else { SENSOR_EVERY };
            tokio::select! {
                _ = tokio::time::sleep(every) => {}
                _ = s.rules_changed.notified() => {}
            }
        }
    });
}

/// Rules or the feature switch changed: the sensors check whether they are needed.
pub fn rules_changed() {
    if let Some(s) = SERVICE.get() {
        s.rules_changed.notify_one();
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationsPayload {
    rules: Vec<Rule>,
    /// Rule id → when it last ran (ms since the epoch), this session.
    last_runs: std::collections::HashMap<String, i64>,
}

fn payload(core: &AppCore) -> AutomationsPayload {
    let rules = core.automations.lock().rules.clone();
    AutomationsPayload {
        rules,
        last_runs: SERVICE.get().map(|s| s.engine.lock().last_runs()).unwrap_or_default(),
    }
}

#[tauri::command]
pub fn automations_get(core: State<'_, Arc<AppCore>>) -> AutomationsPayload {
    payload(&core)
}

/// Replaces the rules after checking all of them; nothing is saved otherwise.
#[tauri::command]
pub fn automations_set(core: State<'_, Arc<AppCore>>, rules: Vec<Rule>) -> Result<AutomationsPayload, String> {
    let next = AutomationsConfig { rules };
    auto::validate(&next)?;
    let count = next.rules.len();
    {
        // Saved and swapped under one lock: disk and memory never disagree.
        let mut current = core.automations.lock();
        core.save(&next)?;
        *current = next;
    }
    tracing::info!(target: "automation", rules = count, "rules saved");
    rules_changed();
    Ok(payload(&core))
}

/// "Try it": runs a rule's actions now, whatever its trigger and conditions.
#[tauri::command]
pub fn automations_run(core: State<'_, Arc<AppCore>>, id: String) -> Result<(), String> {
    let rule = core
        .automations
        .lock()
        .rules
        .iter()
        .find(|r| r.id == id)
        .cloned()
        .ok_or("no such rule")?;
    if let Some(p) = rule.problem() {
        return Err(p.to_string());
    }
    let svc = SERVICE.get().ok_or("not started")?;
    svc.engine.lock().ran(&rule.id, now_ms());
    tracing::info!(target: "automation", rule = %rule.name, "run by hand");
    svc.run(&rule.id, &rule.name, &rule.then);
    Ok(())
}
