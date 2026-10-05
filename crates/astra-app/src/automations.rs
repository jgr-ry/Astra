//! Automations service: tells the rule engine (`astra_core::automations`) what
//! happens and runs what fires.
//!
//! What it listens to is already there (the bus: music, Claude Code,
//! integrations), plus three clocks that only tick while a rule needs them: the
//! minute (time rules), a 2 s look at full-screen apps, and a 60 s battery
//! reading. Every run is logged (`automation` target) and published on the bus.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::automations::{self as auto, Action, AutomationsConfig, Engine, Facts, Happening, Rule};
use astra_core::bus::topics;
use astra_core::config;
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
const BATTERY_EVERY: u32 = 30; // sensor ticks: once a minute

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

    fn needs(&self, f: impl Fn(&Rule) -> bool) -> bool {
        self.core.automations.lock().rules.iter().any(|r| r.enabled && f(r))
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
                        // rundll32 url.dll hands the address to the default browser, no shell.
                        let _ = std::process::Command::new("rundll32.exe")
                            .args(["url.dll,FileProtocolHandler", url])
                            .spawn();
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

    // Full screen and battery, only while some rule asks.
    let s = svc;
    tauri::async_runtime::spawn(async move {
        let mut tick: u32 = 0;
        loop {
            let full = s.needs(Rule::uses_fullscreen);
            let battery = s.needs(Rule::uses_battery);
            if !full && !battery {
                s.rules_changed.notified().await;
                continue;
            }
            if full {
                let now = surface::fullscreen_in_front();
                let was = s.fullscreen.swap(now, Ordering::Relaxed);
                if now != was {
                    s.happen(if now {
                        Happening::FullscreenEntered
                    } else {
                        Happening::FullscreenLeft
                    });
                }
            }
            if battery && tick % BATTERY_EVERY == 0 {
                if let (Some(percent), _) = astra_platform::system::power() {
                    let previous = s.battery.lock().replace(percent);
                    if previous != Some(percent) {
                        s.happen(Happening::Battery { percent, previous });
                    }
                }
            }
            tick = tick.wrapping_add(1);
            tokio::select! {
                _ = tokio::time::sleep(SENSOR_EVERY) => {}
                _ = s.rules_changed.notified() => {}
            }
        }
    });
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
    config::save(&core.paths.config, &next).map_err(|e| e.to_string())?;
    tracing::info!(target: "automation", rules = next.rules.len(), "rules saved");
    *core.automations.lock() = next;
    if let Some(s) = SERVICE.get() {
        s.rules_changed.notify_one();
    }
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
