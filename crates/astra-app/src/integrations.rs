//! Integrations service: polls the services the user enabled and keyed, and
//! keeps one small card per service for the panel (`astra://integrations`).
//!
//! Endpoints and cadence from Coucou (MIT, © 2026 Louis Raillé); parsing lives
//! in `astra_core::integrations`. An integration that is off, or has no key,
//! makes no network call at all.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::bus::topics;
use astra_core::integrations::{self as core_int, Happening, Provider, Seen};
use astra_core::Source;
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

use crate::{surface, AppCore};

const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub data: Value,
    /// A short reason ("unauthorized", "network"…) when the last poll failed.
    pub error: Option<String>,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationsPayload {
    pub cards: BTreeMap<&'static str, Card>,
    /// Something that just happened (a payment, a deploy…), once.
    pub happening: Option<(Provider, Happening)>,
}

struct Service {
    app: AppHandle,
    core: Arc<AppCore>,
    http: reqwest::Client,
    cards: Mutex<BTreeMap<&'static str, Card>>,
    seen: Mutex<Seen>,
    /// Poke a provider's loop (enabled, key set, refresh asked).
    wake: Vec<(Provider, Notify)>,
}

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

fn key(p: Provider) -> Option<String> {
    astra_platform::secrets::read_secret(p.secret())
}

impl Service {
    /// The Integrations feature is on, this one is switched on, and the PC is awake.
    fn enabled(&self, p: Provider) -> bool {
        self.core.features.lock().integrations && self.core.integrations.lock().enabled.iter().any(|id| id == p.id())
    }

    fn publish(&self, happening: Option<(Provider, Happening)>) {
        let payload = IntegrationsPayload {
            cards: self.cards.lock().clone(),
            happening,
        };
        let _ = self.app.emit_to(surface::LABEL, "astra://integrations", payload);
    }

    fn set(&self, p: Provider, data: Value, error: Option<String>, happening: Option<Happening>) {
        // Nothing new: no message to the panel (it would only redraw the same card).
        let same = self
            .cards
            .lock()
            .get(p.id())
            .is_some_and(|c| c.data == data && c.error == error);
        self.cards.lock().insert(
            p.id(),
            Card {
                data,
                error,
                updated_at_ms: now_ms(),
            },
        );
        if same && happening.is_none() {
            return;
        }
        let announce = happening.is_some() && {
            let general = self.core.general.lock();
            !general.do_not_disturb && self.core.integrations.lock().announce
        };
        if let Some(h) = &happening {
            tracing::info!(target: "integrations", provider = p.id(), success = h.success, "happening");
            self.core.bus.publish(
                topics::INTEGRATION_HAPPENED,
                Source::Service("integrations".into()),
                json!({ "provider": p.id(), "success": h.success }),
            );
        }
        self.publish(happening.map(|h| (p, h)));
        if announce {
            if let Some(s) = surface::surface() {
                s.alert(false);
            }
        }
    }

    fn fail(&self, p: Provider, reason: &str) {
        // Said once per kind of failure (not at every poll), so the log tells
        // why a tile is empty without filling up.
        let was = self.cards.lock().get(p.id()).and_then(|c| c.error.clone());
        if was.as_deref() != Some(reason) {
            tracing::info!(target: "integrations", provider = p.id(), reason, "poll failed");
        }
        let data = self.cards.lock().get(p.id()).map(|c| c.data.clone()).unwrap_or(Value::Null);
        tracing::debug!(target: "integrations", provider = p.id(), reason, "poll failed");
        self.set(p, data, Some(reason.to_string()), None);
    }

    fn drop_card(&self, p: Provider) {
        if self.cards.lock().remove(p.id()).is_some() {
            self.publish(None);
        }
    }
}

/// What GitHub last said was wrong (logged once).
static GITHUB_ERRORS: Mutex<String> = Mutex::new(String::new());

/// When the contribution calendar was last read, and how often it is.
static GITHUB_ACTIVITY_AT: Mutex<Option<std::time::Instant>> = Mutex::new(None);
const GITHUB_ACTIVITY_EVERY: Duration = Duration::from_secs(30 * 60);

/// A GraphQL answer without a viewer: a token GitHub refused, or one that may
/// not read what the query asks.
fn github_reason(answer: &Value) -> String {
    let text = answer
        .get("errors")
        .map(Value::to_string)
        .unwrap_or_default()
        .to_ascii_lowercase();
    if text.contains("bad credentials") || text.contains("unauthorized") {
        "unauthorized".into()
    } else if text.contains("rate limit") {
        "rate-limited".into()
    } else if text.contains("resource not accessible") || text.contains("forbidden") {
        "forbidden".into()
    } else {
        "bad-response".into()
    }
}

/// GET or POST with a timeout; a non-2xx status becomes its short reason.
async fn fetch(req: reqwest::RequestBuilder) -> Result<Value, String> {
    let r = req.send().await.map_err(|_| "network".to_string())?;
    let status = r.status();
    if !status.is_success() {
        return Err(core_int::status_reason(status.as_u16()).to_string());
    }
    r.json::<Value>().await.map_err(|_| "bad-response".to_string())
}

async fn poll(svc: &Service, p: Provider) {
    // The secret store can block (a locked keyring): not on a runtime worker.
    let secret = tauri::async_runtime::spawn_blocking(move || key(p)).await.ok().flatten();
    let Some(secret) = secret else {
        // Switched on but no key yet: a tile that says so (and opens Settings).
        svc.set(p, Value::Null, Some("no-key".into()), None);
        return;
    };
    let http = &svc.http;
    let bearer = format!("Bearer {secret}");
    let result: Result<(Value, Option<Happening>), String> = async {
        match p {
            Provider::Stripe => {
                let auth = format!(
                    "Basic {}",
                    base64::engine::general_purpose::STANDARD.encode(format!("{secret}:"))
                );
                let balance = fetch(http.get("https://api.stripe.com/v1/balance").header("Authorization", &auth)).await?;
                let charges = fetch(
                    http.get("https://api.stripe.com/v1/charges?limit=3")
                        .header("Authorization", &auth),
                )
                .await?;
                let s = core_int::stripe(&balance, &charges);
                let happening = s
                    .payments
                    .first()
                    .filter(|n| svc.seen.lock().is_new(p, &n.id))
                    .map(|n| Happening {
                        success: n.status == "succeeded",
                        label: n.description.clone().unwrap_or_default(),
                        detail: Some(format!("{}:{}", n.amount, n.currency)),
                    });
                Ok((serde_json::to_value(s).unwrap_or_default(), happening))
            }
            Provider::Github => {
                // One GraphQL query for pull requests, reviews and repositories;
                // the contribution calendar every half hour (Coucou's cadence).
                let graphql = |query: &str| {
                    http.post("https://api.github.com/graphql")
                        .header("Authorization", &bearer)
                        .header("User-Agent", "ASTRA")
                        .json(&json!({ "query": query }))
                };
                let before: Option<core_int::GithubSummary> = svc
                    .cards
                    .lock()
                    .get(p.id())
                    .and_then(|c| serde_json::from_value(c.data.clone()).ok());
                let answer = fetch(graphql(core_int::GITHUB_PULSE_QUERY)).await?;
                if let Some(errors) = answer.get("errors").and_then(Value::as_array) {
                    // GitHub's own words (no secrets), once per kind: a token that may
                    // not read some repository or field says so here.
                    let said: Vec<String> = errors
                        .iter()
                        .take(3)
                        .map(|e| {
                            let path = e.get("path").map(Value::to_string).unwrap_or_default();
                            format!("{} {path}", e.get("message").and_then(Value::as_str).unwrap_or(""))
                        })
                        .collect();
                    let said = said.join(" | ");
                    let mut last = GITHUB_ERRORS.lock();
                    if *last != said {
                        tracing::info!(target: "integrations", count = errors.len(), first = %said, "GitHub answered with errors");
                        last.clone_from(&said);
                    }
                }
                let mut summary = core_int::github_pulse(&answer, before.as_ref()).ok_or_else(|| github_reason(&answer))?;
                let due = GITHUB_ACTIVITY_AT
                    .lock()
                    .is_none_or(|t| t.elapsed() >= GITHUB_ACTIVITY_EVERY || summary.activity.is_none());
                if due {
                    if let Some(a) = fetch(graphql(core_int::GITHUB_ACTIVITY_QUERY))
                        .await
                        .ok()
                        .and_then(|v| core_int::github_activity(&v))
                    {
                        summary.activity = Some(a);
                        *GITHUB_ACTIVITY_AT.lock() = Some(std::time::Instant::now());
                    }
                }
                let happening = core_int::github_news(before.as_ref(), &summary);
                Ok((serde_json::to_value(summary).unwrap_or_default(), happening))
            }
            Provider::Vercel => {
                let list = fetch(
                    http.get("https://api.vercel.com/v6/deployments?limit=5")
                        .header("Authorization", &bearer)
                        .header("Accept", "application/json"),
                )
                .await?;
                let d = core_int::vercel(&list);
                let happening = d.first().filter(|n| svc.seen.lock().is_new(p, &n.id)).map(|n| Happening {
                    success: n.state == "READY",
                    label: n.project.clone(),
                    detail: n.branch.clone(),
                });
                Ok((json!({ "deployments": d }), happening))
            }
            Provider::Resend => {
                let list = fetch(
                    http.get("https://api.resend.com/emails?limit=20")
                        .header("Authorization", &bearer)
                        .header("Accept", "application/json"),
                )
                .await?;
                Ok((serde_json::to_value(core_int::resend(&list)).unwrap_or_default(), None))
            }
            Provider::Notion => {
                let search = fetch(
                    http.post("https://api.notion.com/v1/search")
                        .header("Authorization", &bearer)
                        .header("Notion-Version", "2022-06-28")
                        .json(&json!({ "sort": { "direction": "descending", "timestamp": "last_edited_time" }, "page_size": 3 })),
                )
                .await?;
                Ok((json!({ "pages": core_int::notion(&search) }), None))
            }
            Provider::Calcom => {
                let list = fetch(
                    http.get("https://api.cal.com/v2/bookings?status=upcoming")
                        .header("Authorization", &bearer)
                        .header("cal-api-version", "2024-08-13"),
                )
                .await?;
                Ok((json!({ "bookings": core_int::calcom(&list) }), None))
            }
            Provider::N8n => {
                let base = tauri::async_runtime::spawn_blocking(|| astra_platform::secrets::read_secret(core_int::N8N_URL))
                    .await
                    .ok()
                    .flatten()
                    .ok_or_else(|| "no-url".to_string())?;
                let base = base.trim_end_matches('/');
                if !(base.starts_with("https://") || base.starts_with("http://")) {
                    return Err("bad-url".into());
                }
                let n8n = |url: String| {
                    http.get(url)
                        .header("X-N8N-API-KEY", &secret)
                        .header("Accept", "application/json")
                };
                let mut latest = None;
                let mut failure = None;
                for url in [
                    format!("{base}/api/v1/executions?limit=1&includeData=false"),
                    format!("{base}/rest/executions?limit=1&includeData=false"),
                ] {
                    match fetch(n8n(url)).await {
                        Ok(list) => {
                            latest = core_int::n8n_latest(&list);
                            failure = None;
                            break;
                        }
                        Err(reason) => failure = Some(reason),
                    }
                }
                // Both endpoints failed (wrong key, server down): say so.
                if let Some(reason) = failure {
                    return Err(reason);
                }
                let Some((id, status)) = latest else {
                    return Ok((
                        svc.cards.lock().get(p.id()).map(|c| c.data.clone()).unwrap_or(json!({})),
                        None,
                    ));
                };
                let known = svc
                    .cards
                    .lock()
                    .get(p.id())
                    .and_then(|c| c.data.get("id").and_then(Value::as_str).map(str::to_string));
                if known.as_deref() == Some(id.as_str()) {
                    return Ok((svc.cards.lock()[p.id()].data.clone(), None));
                }
                let mut run = core_int::n8n_run(&id, &status, &Value::Null);
                for url in [
                    format!("{base}/api/v1/executions/{id}?includeData=true"),
                    format!("{base}/rest/executions/{id}?includeData=true"),
                ] {
                    if let Ok(execution) = fetch(n8n(url)).await {
                        run = core_int::n8n_run(&id, &status, &execution);
                        break;
                    }
                }
                let happening = svc.seen.lock().is_new(p, &id).then(|| Happening {
                    success: status == "success",
                    label: run.workflow.clone(),
                    detail: run.detail.clone(),
                });
                Ok((serde_json::to_value(run).unwrap_or_default(), happening))
            }
        }
    }
    .await;
    match result {
        Ok((data, happening)) => svc.set(p, data, None, happening),
        Err(reason) => svc.fail(p, &reason),
    }
}

pub fn start(app: &AppHandle, core: Arc<AppCore>) {
    let http = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent(concat!("ASTRA/", env!("CARGO_PKG_VERSION")))
        .build()
        .unwrap_or_default();
    let svc = Arc::new(Service {
        app: app.clone(),
        core,
        http,
        cards: Mutex::new(BTreeMap::new()),
        seen: Mutex::new(Seen::default()),
        wake: Provider::ALL.iter().map(|p| (*p, Notify::new())).collect(),
    });
    let _ = SERVICE.set(svc.clone());
    for p in Provider::ALL {
        let svc = svc.clone();
        tauri::async_runtime::spawn(async move {
            let (delay, every) = p.schedule();
            let wake = &svc.wake.iter().find(|(q, _)| *q == p).expect("every provider has a bell").1;
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(delay)) => {}
                _ = wake.notified() => {}
            }
            loop {
                if crate::system::suspended() {
                    // Asleep: no network. The resume event wakes this loop.
                } else if svc.enabled(p) {
                    poll(&svc, p).await;
                } else {
                    svc.drop_card(p);
                }
                // Saving battery: four times less often.
                let wait = if crate::power::saving() { every * 4 } else { every };
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
                    _ = wake.notified() => {}
                }
            }
        });
    }
}

/// Poll every provider now (feature switched, PC awake again).
pub fn refresh_all() {
    for p in Provider::ALL {
        refresh(p);
    }
}

/// Poll a provider now (switched on, key saved, refresh asked).
pub fn refresh(provider: Provider) {
    if let Some(svc) = SERVICE.get() {
        if let Some((_, bell)) = svc.wake.iter().find(|(p, _)| *p == provider) {
            bell.notify_one();
        }
    }
}

pub fn snapshot() -> IntegrationsPayload {
    IntegrationsPayload {
        cards: SERVICE.get().map(|s| s.cards.lock().clone()).unwrap_or_default(),
        happening: None,
    }
}

/// Which providers have a key stored (never the keys themselves).
pub fn keys_present() -> BTreeMap<&'static str, bool> {
    Provider::ALL.iter().map(|p| (p.id(), key(*p).is_some())).collect()
}
