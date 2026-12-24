//! "Integraciones en vivo": GitHub Actions, Vercel, Stripe and Cal.com on the
//! island, connected from Settings (ADR: no server of ASTRA's own).
//!
//! - "Conectar" (the main way): the page where the key is made opens, the
//!   user pastes the key, and it is checked with the platform before it is
//!   stored (`live::keys`, [`live_key_connect`]).
//! - Sign-in, optional (only with a client ID): GitHub's device flow; Vercel,
//!   Stripe and Cal.com through the browser and a one-shot loopback listener
//!   (`live::oauth`). Tokens go to the system's credential store under the
//!   same names a key uses, so both work the same; nothing here logs either.
//! - Polling: one loop per source, only while its switch is on, the
//!   Integrations feature is on and there is a token; ETags (GitHub, Vercel),
//!   back-off on errors and rate limits, four times slower when saving
//!   battery, none while the PC sleeps.
//! - The page gets `astra://live`: what is going on and what is news.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use astra_core::integrations::Provider;
use astra_core::live::keys;
use astra_core::live::oauth::{self, DeviceFlow, DeviceStep, Flow, Grant, Pkce, Tokens};
use astra_core::live::{self as core_live, CalTracker, CiTracker, DeployTracker, LiveItem, Source, Update};
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tokio::net::TcpListener;
use tokio::sync::{oneshot, Notify};

use crate::{surface, AppCore};

const TIMEOUT: Duration = Duration::from_secs(15);
/// How long the browser (or the device code) has.
const SIGN_IN_WAIT: Duration = Duration::from_secs(300);
/// News kept for a tap (its URL) after it was shown.
const NEWS_KEPT: usize = 30;

const SOURCES: [Source; 4] = [Source::Ci, Source::Deploy, Source::Money, Source::Booking];

fn provider_of(s: Source) -> Provider {
    match s {
        Source::Ci => Provider::Github,
        Source::Deploy => Provider::Vercel,
        Source::Money => Provider::Stripe,
        Source::Booking => Provider::Calcom,
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

/// The refresh token and expiry of a sign-in (the access token itself is
/// under the provider's usual key name).
fn extra_name(p: Provider) -> String {
    format!("{}-oauth", p.id())
}

/// A platform's client secret typed in Settings › Avanzado (Stripe's app key).
fn client_secret_name(p: Provider) -> String {
    format!("{}-oauth-client-secret", p.id())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tauri::async_runtime::spawn_blocking(f).await.ok()
}

async fn read_secret(name: String) -> Option<String> {
    blocking(move || astra_platform::secrets::read_secret(&name)).await.flatten()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePayload {
    /// What is going on now (a run, a build), every source.
    pub ongoing: Vec<LiveItem>,
    /// What just happened, oldest first (shown once each).
    pub news: Vec<LiveItem>,
}

struct Service {
    app: AppHandle,
    core: Arc<AppCore>,
    http: reqwest::Client,
    ongoing: Mutex<HashMap<Source, Vec<LiveItem>>>,
    /// Recent news, for a tap's URL.
    recent: Mutex<Vec<LiveItem>>,
    /// URL → (ETag, body) for conditional requests.
    etags: Mutex<HashMap<String, (String, Value)>>,
    wake: Vec<(Source, Notify)>,
}

static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();

/// Why a request failed, and how long the platform asked to wait.
struct Failure {
    reason: &'static str,
    retry_after_s: Option<u64>,
}

impl Failure {
    fn new(reason: &'static str) -> Failure {
        Failure {
            reason,
            retry_after_s: None,
        }
    }
}

/// A GET with the platform's auth and headers. The same for a pasted key and
/// a signed-in token: GitHub (classic, fine-grained or OAuth), Vercel and
/// Cal.com take `Bearer`; Stripe takes the key as HTTP Basic's user.
fn authed(http: &reqwest::Client, p: Provider, token: &str, url: &str) -> reqwest::RequestBuilder {
    let req = http.get(url);
    let req = match p {
        Provider::Stripe => req.header(
            "Authorization",
            format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(format!("{token}:"))
            ),
        ),
        _ => req.bearer_auth(token),
    };
    match p {
        Provider::Github => req
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28"),
        Provider::Calcom => req
            .header("Accept", "application/json")
            .header("cal-api-version", "2024-08-13"),
        _ => req.header("Accept", "application/json"),
    }
}

fn header_u64(r: &reqwest::Response, name: &str) -> Option<u64> {
    r.headers().get(name)?.to_str().ok()?.trim().parse().ok()
}

impl Service {
    fn switched_on(&self, s: Source) -> bool {
        if !self.core.features.lock().integrations {
            return false;
        }
        let live = self.core.integrations.lock().live.clone();
        match s {
            Source::Ci => live.ci && !live.follow.is_empty(),
            Source::Deploy => live.deploy,
            Source::Money => live.stripe,
            Source::Booking => live.cal,
        }
    }

    fn payload(&self, news: Vec<LiveItem>) -> LivePayload {
        let ongoing = {
            let map = self.ongoing.lock();
            SOURCES.iter().flat_map(|s| map.get(s).cloned().unwrap_or_default()).collect()
        };
        LivePayload { ongoing, news }
    }

    fn publish(&self, s: Source, u: Update) {
        let changed = {
            let mut map = self.ongoing.lock();
            let before = map.get(&s).cloned().unwrap_or_default();
            let changed = before != u.ongoing;
            map.insert(s, u.ongoing);
            changed
        };
        if !u.news.is_empty() {
            let mut recent = self.recent.lock();
            recent.extend(u.news.iter().cloned());
            let extra = recent.len().saturating_sub(NEWS_KEPT);
            recent.drain(..extra);
        }
        if !changed && u.news.is_empty() {
            return;
        }
        for n in &u.news {
            tracing::info!(target: "integrations", source = ?n.source, kind = n.kind, "live news");
        }
        let _ = self.app.emit_to(surface::LABEL, "astra://live", self.payload(u.news));
    }

    fn clear(&self, s: Source) {
        if self.ongoing.lock().remove(&s).is_some_and(|v| !v.is_empty()) {
            let _ = self.app.emit_to(surface::LABEL, "astra://live", self.payload(Vec::new()));
        }
    }

    /// GET with the platform's auth, an ETag where it has one. A 304 gives
    /// back the body seen before.
    async fn get(&self, p: Provider, token: &str, url: &str) -> Result<Value, Failure> {
        let mut req = authed(&self.http, p, token, url);
        let cached = self.etags.lock().get(url).cloned();
        if let Some((etag, _)) = &cached {
            req = req.header("If-None-Match", etag);
        }
        let r = req.send().await.map_err(|_| Failure::new("network"))?;
        let status = r.status().as_u16();
        if status == 304 {
            return cached.map(|(_, v)| v).ok_or(Failure::new("bad-response"));
        }
        if !(200..300).contains(&status) {
            let limited = status == 429 || (status == 403 && header_u64(&r, "x-ratelimit-remaining") == Some(0));
            // GitHub says when its hour ends on every answer: that is how long
            // to wait only when the hour is used up, not after any hiccup.
            let retry_after_s = header_u64(&r, "retry-after").or_else(|| {
                limited
                    .then(|| header_u64(&r, "x-ratelimit-reset"))
                    .flatten()
                    .map(|reset| reset.saturating_sub((now_ms() / 1000) as u64))
            });
            return Err(Failure {
                reason: if limited {
                    "rate-limited"
                } else {
                    astra_core::integrations::status_reason(status)
                },
                retry_after_s: if limited { retry_after_s.or(Some(60)) } else { retry_after_s },
            });
        }
        let etag = r.headers().get("etag").and_then(|e| e.to_str().ok()).map(str::to_string);
        let body: Value = r.json().await.map_err(|_| Failure::new("bad-response"))?;
        if let Some(etag) = etag {
            let mut cache = self.etags.lock();
            if cache.len() > 64 {
                cache.clear();
            }
            cache.insert(url.to_string(), (etag, body.clone()));
        }
        Ok(body)
    }
}

/// The access token, refreshed first when it is about to expire (or,
/// `force`, when the platform just turned it down).
async fn access_token(svc: &Service, p: Provider, force: bool) -> Option<String> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Extra {
        refresh: Option<String>,
        expires_at_ms: Option<i64>,
    }
    let token = read_secret(p.secret().to_string()).await?;
    let extra = read_secret(extra_name(p))
        .await
        .and_then(|s| serde_json::from_str::<Extra>(&s).ok())
        .map(|e| Tokens {
            access: token.clone(),
            refresh: e.refresh,
            expires_at_ms: e.expires_at_ms,
        });
    if let Some(t) = extra.filter(|t| t.refresh.is_some() && (force || oauth::needs_refresh(t, now_ms()))) {
        if let Some(fresh) = refresh(svc, p, &t).await {
            return Some(fresh);
        }
    }
    Some(token)
}

async fn refresh(svc: &Service, p: Provider, t: &Tokens) -> Option<String> {
    let app = oauth::app(p)?;
    let typed = svc.core.integrations.lock().live.client_ids.get(p.id()).cloned();
    let client = oauth::client_id(&app, typed.as_deref())?;
    let secret = read_secret(client_secret_name(p)).await;
    let body = oauth::token_form(&app, &client, Grant::Refresh(t.refresh.as_deref()?));
    let answer = token_request(&svc.http, &app, secret.as_deref(), body).await.ok()?;
    let fresh = oauth::with_known_expiry(oauth::parse_tokens(&answer, now_ms()).ok()?, p, now_ms());
    let keep = Tokens {
        refresh: fresh.refresh.clone().or(t.refresh.clone()),
        ..fresh
    };
    store_tokens(p, &keep).await.ok()?;
    tracing::info!(target: "integrations", provider = p.id(), "token refreshed");
    Some(keep.access)
}

async fn token_request(
    http: &reqwest::Client,
    app: &oauth::OAuthApp,
    secret: Option<&str>,
    body: String,
) -> Result<Value, String> {
    let secret = secret.filter(|s| !s.is_empty());
    // Stripe: the app developer's key is the client (HTTP Basic). Vercel and
    // Cal.com: a confidential client's secret as a form field.
    let body = match secret {
        Some(s) if app.provider != Provider::Stripe => oauth::with_client_secret(body, s),
        _ => body,
    };
    let mut req = http
        .post(app.token)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .body(body);
    if let (Some(secret), Provider::Stripe) = (secret, app.provider) {
        req = req.header(
            "Authorization",
            format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(format!("{secret}:"))
            ),
        );
    }
    let r = req.send().await.map_err(|_| "network".to_string())?;
    let status = r.status();
    let v: Value = r.json().await.unwrap_or(Value::Null);
    if !status.is_success() && v.get("error").is_none() {
        return Err("api".into());
    }
    Ok(v)
}

/// Access token under the provider's key name; refresh and expiry beside it.
async fn store_tokens(p: Provider, t: &Tokens) -> Result<(), String> {
    let access = t.access.clone();
    let extra = serde_json::json!({ "refresh": t.refresh, "expiresAtMs": t.expires_at_ms }).to_string();
    blocking(move || {
        astra_platform::secrets::write_secret(p.secret(), &access)?;
        if t_has_extra(&extra) {
            astra_platform::secrets::write_secret(&extra_name(p), &extra)
        } else {
            let _ = astra_platform::secrets::delete_secret(&extra_name(p));
            Ok(())
        }
    })
    .await
    .unwrap_or_else(|| Err("join".into()))
    .map_err(|e| {
        tracing::warn!(target: "integrations", "credential store: {e}");
        "keyStore".to_string()
    })
}

fn t_has_extra(extra: &str) -> bool {
    serde_json::from_str::<Value>(extra).is_ok_and(|v| !v["refresh"].is_null() || !v["expiresAtMs"].is_null())
}

// ---------------------------------------------------------------- polling

struct Loop {
    ci: CiTracker,
    deploy: DeployTracker,
    cal: CalTracker,
    stripe_cursor: Option<String>,
    stripe_since: Option<i64>,
    failures: u32,
    /// The last poll was turned down (401): refresh before the next one.
    force_refresh: bool,
}

/// One poll; the next wait in seconds.
async fn poll(svc: &Service, s: Source, st: &mut Loop) -> u64 {
    let p = provider_of(s);
    let base = match s {
        Source::Ci | Source::Deploy if svc.ongoing.lock().get(&s).is_some_and(|v| !v.is_empty()) => 12,
        Source::Ci | Source::Deploy => 60,
        Source::Money => 30,
        Source::Booking => 120,
    };
    let force = std::mem::take(&mut st.force_refresh);
    let Some(token) = access_token(svc, p, force).await else {
        svc.clear(s);
        return 300;
    };
    let locale = svc.core.catalog.lock().tag.clone();
    let now = now_ms();
    let result: Result<Update, Failure> = async {
        match s {
            Source::Ci => {
                let follow = svc.core.integrations.lock().live.follow.clone();
                let mut runs = Vec::new();
                let (mut read, mut gone) = (0, None);
                for repo in core_live::followed_repos(&follow).into_iter().take(10) {
                    let url = format!("https://api.github.com/repos/{repo}/actions/runs?per_page=10");
                    match svc.get(p, &token, &url).await {
                        Ok(list) => {
                            read += 1;
                            runs.extend(core_live::github_runs(&list, &repo));
                        }
                        // Deleted, renamed or no longer ours to see: the
                        // others are still followed.
                        Err(f) if f.reason == "not-found" => gone = Some(f),
                        Err(f) => return Err(f),
                    }
                }
                match gone {
                    Some(f) if read == 0 => Err(f),
                    _ => Ok(st.ci.update(&runs, &follow, now)),
                }
            }
            Source::Deploy => {
                let list = svc.get(p, &token, "https://api.vercel.com/v6/deployments?limit=10").await?;
                Ok(st.deploy.update(&core_live::vercel_deploys(&list), now))
            }
            Source::Money => {
                let url = core_live::stripe_events_query(st.stripe_cursor.as_deref(), st.stripe_since);
                let first = st.stripe_cursor.is_none() && st.stripe_since.is_none();
                let list = svc.get(p, &token, &url).await?;
                let (items, cursor) = core_live::stripe_items(&list, &locale, now);
                if cursor.is_some() {
                    st.stripe_cursor = cursor;
                }
                st.stripe_since.get_or_insert(now / 1000);
                Ok(Update {
                    ongoing: Vec::new(),
                    news: if first { Vec::new() } else { items },
                })
            }
            Source::Booking => {
                let list = svc
                    .get(p, &token, "https://api.cal.com/v2/bookings?sortCreated=desc&take=20")
                    .await?;
                Ok(st.cal.update(&core_live::cal_bookings(&list), &chrono::Local, &locale, now))
            }
        }
    }
    .await;
    match result {
        Ok(u) => {
            st.failures = 0;
            svc.publish(s, u);
            core_live::next_wait(base, 0, None)
        }
        Err(f) => {
            if st.failures == 0 {
                tracing::info!(target: "integrations", source = ?s, reason = f.reason, "live poll failed");
            }
            // A cursor Stripe no longer knows (an event older than 30 days).
            if s == Source::Money && f.reason == "error" {
                st.stripe_cursor = None;
            }
            st.failures = st.failures.saturating_add(1);
            // Turned down: refresh the token first (once), then go slowly.
            let base = if f.reason == "unauthorized" {
                if !force {
                    st.force_refresh = true;
                }
                if force {
                    600
                } else {
                    5
                }
            } else {
                base
            };
            core_live::next_wait(base, st.failures, f.retry_after_s)
        }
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
        ongoing: Mutex::new(HashMap::new()),
        recent: Mutex::new(Vec::new()),
        etags: Mutex::new(HashMap::new()),
        wake: SOURCES.iter().map(|s| (*s, Notify::new())).collect(),
    });
    let _ = SERVICE.set(svc.clone());
    for (i, s) in SOURCES.into_iter().enumerate() {
        let svc = svc.clone();
        tauri::async_runtime::spawn(async move {
            let wake = &svc.wake.iter().find(|(q, _)| *q == s).expect("every source has a bell").1;
            let mut st = Loop {
                ci: CiTracker::default(),
                deploy: DeployTracker::default(),
                cal: CalTracker::default(),
                stripe_cursor: None,
                stripe_since: None,
                failures: 0,
                force_refresh: false,
            };
            let mut wait = 4 + i as u64 * 2;
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
                    _ = wake.notified() => {}
                }
                wait = if crate::system::suspended() {
                    60
                } else if svc.switched_on(s) {
                    let w = poll(&svc, s, &mut st).await;
                    if crate::power::saving() {
                        w * 4
                    } else {
                        w
                    }
                } else {
                    svc.clear(s);
                    // Off: nothing until switched on (a bell) — or a slow look.
                    3600
                };
            }
        });
    }
}

/// Poll every live source now (a switch changed, signed in, awake again).
pub fn refresh_all() {
    if let Some(svc) = SERVICE.get() {
        for (_, bell) in &svc.wake {
            bell.notify_one();
        }
    }
}

fn wake(p: Provider) {
    if let Some(svc) = SERVICE.get() {
        for (s, bell) in &svc.wake {
            if provider_of(*s) == p {
                bell.notify_one();
            }
        }
    }
}

/// A key was stored (or removed) in place of a sign-in (commands::
/// integration_key_set, also behind "Conectar"): the old sign-in's refresh
/// token and account no longer go with it. With a key now stored, who it
/// belongs to is looked up again (best effort) so Settings can show it.
pub fn key_replaced(p: Provider) {
    if oauth::app(p).is_none() {
        return;
    }
    let _ = astra_platform::secrets::delete_secret(&extra_name(p));
    if let Some(svc) = SERVICE.get() {
        let _ = crate::settings::modify(&svc.core, &svc.core.integrations, |c| {
            c.live.accounts.remove(p.id()).is_some()
        });
        let svc = svc.clone();
        tauri::async_runtime::spawn(async move {
            let Some(key) = read_secret(p.secret().to_string()).await else {
                return;
            };
            let Some(who) = whoami(&svc.http, p, &key).await else {
                return;
            };
            // Still the same key (not removed or replaced meanwhile).
            if read_secret(p.secret().to_string()).await.as_deref() != Some(key.as_str()) {
                return;
            }
            let changed = crate::settings::modify(&svc.core, &svc.core.integrations, |c| {
                c.live.accounts.insert(p.id().to_string(), who.clone()).as_deref() != Some(who.as_str())
            });
            if matches!(changed, Ok(Some(_))) {
                crate::settings::broadcast(&svc.app, &svc.core);
            }
        });
    }
    wake(p);
}

// ---------------------------------------------------------------- commands

fn live_provider(id: &str) -> Result<(Provider, oauth::OAuthApp), String> {
    let p = Provider::from_id(id).ok_or("invalid")?;
    Ok((p, oauth::app(p).ok_or("invalid")?))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveStatus {
    pub provider: &'static str,
    /// A key or a signed-in token is stored: connected.
    pub signed_in: bool,
    /// Who it belongs to ("jgr-ry"), once known.
    pub account: Option<String>,
    /// What the page may show of the stored key ("ghp_…a1b2").
    pub key_hint: Option<String>,
    /// A Stripe key of test mode (its payments are not real).
    pub test_mode: bool,
    /// "device" or "browser".
    pub flow: &'static str,
    /// A client ID is available (built in or typed): "Iniciar sesión" works.
    pub has_client_id: bool,
    pub built_in_client_id: bool,
    /// The platform needs a secret for its token exchange (Stripe).
    pub needs_secret: bool,
    pub has_secret: bool,
}

/// Where each live integration stands (Settings).
#[tauri::command(async)]
pub fn live_status(app: AppHandle) -> Vec<LiveStatus> {
    let core: Arc<AppCore> = app.state::<Arc<AppCore>>().inner().clone();
    let live = core.integrations.lock().live.clone();
    [Provider::Github, Provider::Vercel, Provider::Stripe, Provider::Calcom]
        .into_iter()
        .filter_map(|p| {
            let a = oauth::app(p)?;
            let read = |n: &str| astra_platform::secrets::read_secret(n).is_some();
            let key = astra_platform::secrets::read_secret(p.secret());
            Some(LiveStatus {
                provider: p.id(),
                signed_in: key.is_some(),
                account: live.accounts.get(p.id()).filter(|a| !a.is_empty()).cloned(),
                key_hint: key.as_deref().map(astra_core::connect::mask),
                test_mode: p == Provider::Stripe && key.as_deref().is_some_and(keys::stripe_test_key),
                flow: if a.flow == Flow::Device { "device" } else { "browser" },
                has_client_id: oauth::client_id(&a, live.client_ids.get(p.id()).map(String::as_str)).is_some(),
                built_in_client_id: !a.client_id.is_empty(),
                needs_secret: a.needs_secret,
                has_secret: read(&client_secret_name(p)),
            })
        })
        .collect()
}

/// "Conectar": opens the page where the key is made (GitHub's pre-filled;
/// `alternative`: its read-only, fine-grained one).
#[tauri::command]
pub fn live_key_open(provider: String, alternative: bool) -> Result<(), String> {
    crate::setup::not_gated()?;
    let (p, _) = live_provider(&provider)?;
    let page = keys::key_page(p, alternative).ok_or("invalid")?;
    astra_platform::open::open_url(page)
        .then_some(())
        .ok_or_else(|| "open".to_string())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyConnected {
    /// Who the key belongs to, when the platform says.
    pub account: Option<String>,
    /// What the page may show of it ("ghp_…a1b2").
    pub hint: String,
}

/// Asks the platform whether the key works for what ASTRA reads: who it is,
/// and the CI, deployments, balance and events, or bookings.
async fn verify_key(http: &reqwest::Client, p: Provider, key: &str) -> Result<Option<String>, &'static str> {
    let mut account = None;
    for url in keys::probes(p) {
        let r = authed(http, p, key, url).send().await.map_err(|_| "network")?;
        let status = r.status().as_u16();
        let scopes = r
            .headers()
            .get("x-oauth-scopes")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let body: Value = r.json().await.unwrap_or(Value::Null);
        if !(200..300).contains(&status) {
            return Err(keys::failure(p, status, &body));
        }
        if p == Provider::Github && !keys::github_scopes_ok(scopes.as_deref()) {
            return Err("missingScope");
        }
        if keys::whoami_urls(p).contains(url) {
            account = account.or_else(|| keys::account_name(p, &body));
        }
    }
    if account.is_none() {
        account = whoami(http, p, key).await;
    }
    Ok(account)
}

/// "Conectar" › Guardar: checks the pasted key (or, `clipboard`, the one
/// copied) with the platform and, if it works, stores it exactly as any key
/// (commands::integration_key_set: the credential store). The key never
/// comes back to the page or the log: only who it is and a masked hint.
#[tauri::command]
pub async fn live_key_connect(app: AppHandle, provider: String, key: String, clipboard: bool) -> Result<KeyConnected, String> {
    crate::setup::not_gated()?;
    let (p, _) = live_provider(&provider)?;
    let key = if clipboard {
        blocking(astra_platform::clipboard_text).await.flatten().unwrap_or_default()
    } else {
        key
    };
    let key = key.trim().to_string();
    keys::check_shape(p, &key)?;
    let http = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent(concat!("ASTRA/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "network".to_string())?;
    let account = verify_key(&http, p, &key).await.inspect_err(|reason| {
        tracing::info!(target: "integrations", provider = p.id(), reason = *reason, "key turned down");
    })?;
    let hint = astra_core::connect::mask(&key);
    let id = p.id().to_string();
    blocking(move || crate::commands::integration_key_set(id, key))
        .await
        .ok_or("keyStore")??;
    let core: Arc<AppCore> = app.state::<Arc<AppCore>>().inner().clone();
    let _ = crate::settings::modify(&core, &core.integrations, |c| {
        c.live
            .accounts
            .insert(p.id().to_string(), account.clone().unwrap_or_default());
        true
    });
    crate::settings::broadcast(&app, &core);
    tracing::info!(target: "integrations", provider = p.id(), named = account.is_some(), "connected with a key");
    Ok(KeyConnected { account, hint })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInStart {
    /// "device": show `user_code`; "browser": the browser is open.
    pub flow: &'static str,
    pub user_code: Option<String>,
    pub verification_uri: Option<String>,
    pub expires_in_s: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthEvent {
    provider: &'static str,
    /// "done" or "failed".
    state: &'static str,
    reason: Option<String>,
}

/// The sign-in going on: a new one (or Cancel) stops it. And GitHub's code,
/// for "Copiar y abrir".
static PENDING: Mutex<Option<oneshot::Sender<()>>> = Mutex::new(None);
static DEVICE: Mutex<Option<(String, String)>> = Mutex::new(None);

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|_| "random".to_string())?;
    Ok(b)
}

fn announce(app: &AppHandle, p: Provider, result: Result<(), String>) {
    let ev = match result {
        Ok(()) => AuthEvent {
            provider: p.id(),
            state: "done",
            reason: None,
        },
        Err(reason) => {
            tracing::info!(target: "integrations", provider = p.id(), reason = %reason, "live sign-in ended");
            AuthEvent {
                provider: p.id(),
                state: "failed",
                reason: Some(reason),
            }
        }
    };
    let _ = app.emit("astra://live-auth", ev);
}

/// Signs in: GitHub returns its code to show (and polls on its own);
/// the others open the browser. The end comes as `astra://live-auth`.
#[tauri::command]
pub async fn live_sign_in(app: AppHandle, provider: String) -> Result<SignInStart, String> {
    crate::setup::not_gated()?;
    let (p, oa) = live_provider(&provider)?;
    let core: Arc<AppCore> = app.state::<Arc<AppCore>>().inner().clone();
    let typed = core.integrations.lock().live.client_ids.get(p.id()).cloned();
    let client = oauth::client_id(&oa, typed.as_deref()).ok_or("noClientId")?;
    let secret = read_secret(client_secret_name(p)).await;
    if oa.needs_secret && secret.is_none() {
        return Err("noClientSecret".into());
    }
    let (cancel_tx, cancelled) = oneshot::channel();
    if let Some(old) = PENDING.lock().replace(cancel_tx) {
        let _ = old.send(());
    }
    let http = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent(concat!("ASTRA/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "network".to_string())?;
    match oa.flow {
        Flow::Device => {
            let body = oauth::form_body(&[("client_id", &client), ("scope", oa.scope)]);
            let r = http
                .post(oa.authorize)
                .header("Accept", "application/json")
                .header("Content-Type", "application/x-www-form-urlencoded")
                .body(body)
                .send()
                .await
                .map_err(|_| "network".to_string())?;
            let v: Value = r.json().await.map_err(|_| "api".to_string())?;
            let start = oauth::parse_device_start(&v)?;
            *DEVICE.lock() = Some((start.user_code.clone(), start.verification_uri.clone()));
            let out = SignInStart {
                flow: "device",
                user_code: Some(start.user_code.clone()),
                verification_uri: Some(start.verification_uri.clone()),
                expires_in_s: Some(start.expires_in_s),
            };
            tauri::async_runtime::spawn(async move {
                let result = device_poll(&http, &oa, &client, &start, cancelled).await;
                *DEVICE.lock() = None;
                let result = match result {
                    Ok(t) => signed_in(&core, &http, p, t).await,
                    Err(e) => Err(e),
                };
                announce(&app, p, result);
            });
            Ok(out)
        }
        Flow::Browser => {
            // A sign-in just cancelled lets go of the port a moment later.
            let mut bound = None;
            for _ in 0..10 {
                match TcpListener::bind((Ipv4Addr::LOCALHOST, oauth::LOOPBACK_PORT)).await {
                    Ok(l) => {
                        bound = Some(l);
                        break;
                    }
                    Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                }
            }
            let listener = bound.ok_or("portBusy")?;
            let pkce = Pkce::from_random(&random::<32>()?);
            let state = oauth::state_from_random(&random::<16>()?);
            let redirect = oauth::redirect_uri(oauth::LOOPBACK_PORT);
            let url = oauth::authorize_url(&oa, &client, &redirect, &state, Some(&pkce));
            if !astra_platform::open::open_url(&url) {
                return Err("open".into());
            }
            tracing::info!(target: "integrations", provider = p.id(), "waiting for the browser sign-in");
            tauri::async_runtime::spawn(async move {
                let result = browser_wait(
                    &core,
                    &http,
                    &oa,
                    &client,
                    secret.as_deref(),
                    listener,
                    &state,
                    &pkce,
                    &redirect,
                    cancelled,
                )
                .await;
                announce(&app, p, result);
            });
            Ok(SignInStart {
                flow: "browser",
                user_code: None,
                verification_uri: None,
                expires_in_s: Some(SIGN_IN_WAIT.as_secs() as i64),
            })
        }
    }
}

async fn device_poll(
    http: &reqwest::Client,
    oa: &oauth::OAuthApp,
    client: &str,
    start: &oauth::DeviceStart,
    mut cancelled: oneshot::Receiver<()>,
) -> Result<Tokens, String> {
    let mut flow = DeviceFlow::new(start, now_ms());
    let mut wait = flow.interval_s;
    loop {
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
            _ = &mut cancelled => return Err("cancelled".into()),
        }
        let answer = http
            .post(oa.token)
            .header("Accept", "application/json")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(oauth::device_poll_form(client, &start.device_code))
            .send()
            .await
            .ok();
        let answer = match answer {
            Some(r) => r.json::<Value>().await.ok(),
            None => None,
        };
        match flow.step(answer.as_ref(), now_ms()) {
            DeviceStep::Wait(s) => wait = s,
            DeviceStep::Done(t) => return Ok(t),
            DeviceStep::Fail(e) => return Err(e),
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn browser_wait(
    core: &AppCore,
    http: &reqwest::Client,
    oa: &oauth::OAuthApp,
    client: &str,
    secret: Option<&str>,
    listener: TcpListener,
    state: &str,
    pkce: &Pkce,
    redirect: &str,
    mut cancelled: oneshot::Receiver<()>,
) -> Result<(), String> {
    use astra_core::connect::{parse_callback, Callback};
    let deadline = tokio::time::sleep(SIGN_IN_WAIT);
    tokio::pin!(deadline);
    let (code, mut browser) = loop {
        let accepted = tokio::select! {
            r = listener.accept() => r,
            _ = &mut deadline => return Err("timeout".into()),
            _ = &mut cancelled => return Err("cancelled".into()),
        };
        let Ok((mut sock, _)) = accepted else { continue };
        let head = crate::connect::read_head(&mut sock).await;
        match parse_callback(&head, state) {
            Callback::Code(code) => break (code, sock),
            Callback::Denied => {
                crate::connect::respond(&mut sock, "200 OK", &crate::connect::page(core, "connect.pageDenied")).await;
                return Err("denied".into());
            }
            Callback::Other => crate::connect::respond(&mut sock, "404 Not Found", "").await,
        }
    };
    // One-shot: nothing else is answered once the code is in.
    drop(listener);
    let body = oauth::token_form(
        oa,
        client,
        Grant::Code {
            code: &code,
            redirect,
            verifier: Some(&pkce.verifier),
        },
    );
    let result = async {
        let answer = token_request(http, oa, secret, body).await?;
        let tokens = oauth::with_known_expiry(oauth::parse_tokens(&answer, now_ms())?, oa.provider, now_ms());
        signed_in(core, http, oa.provider, tokens).await
    }
    .await;
    let words = if result.is_ok() {
        "connect.pageSignedIn"
    } else {
        "connect.pageSignInFailed"
    };
    crate::connect::respond(&mut browser, "200 OK", &crate::connect::page(core, words)).await;
    result
}

/// Stores the tokens, learns who signed in, and starts following.
async fn signed_in(core: &AppCore, http: &reqwest::Client, p: Provider, t: Tokens) -> Result<(), String> {
    store_tokens(p, &t).await?;
    let account = whoami(http, p, &t.access).await;
    let _ = crate::settings::modify(core, &core.integrations, |c| {
        match &account {
            Some(a) => c.live.accounts.insert(p.id().to_string(), a.clone()),
            None => c.live.accounts.insert(p.id().to_string(), String::new()),
        };
        true
    });
    tracing::info!(target: "integrations", provider = p.id(), "live sign-in done");
    crate::settings::keys_changed();
    crate::integrations::refresh(p);
    wake(p);
    Ok(())
}

/// Who signed in, to show it ("jgr-ry"). Best effort.
async fn whoami(http: &reqwest::Client, p: Provider, token: &str) -> Option<String> {
    for url in keys::whoami_urls(p) {
        let Ok(r) = authed(http, p, token, url).send().await else {
            return None;
        };
        if !r.status().is_success() {
            continue;
        }
        if let Some(name) = r.json::<Value>().await.ok().and_then(|v| keys::account_name(p, &v)) {
            return Some(name);
        }
    }
    None
}

/// Copies GitHub's code and opens github.com/login/device.
#[tauri::command]
pub async fn live_device_open(app: AppHandle) -> Result<(), String> {
    let (code, uri) = DEVICE.lock().clone().ok_or("invalid")?;
    let _ = crate::input::write_text(&app, code).await;
    astra_platform::open::open_url(&uri)
        .then_some(())
        .ok_or_else(|| "open".to_string())
}

/// Stops a sign-in that is waiting (the browser or the code).
#[tauri::command]
pub fn live_cancel() {
    if let Some(tx) = PENDING.lock().take() {
        let _ = tx.send(());
    }
    *DEVICE.lock() = None;
}

/// Signs out: the token, its refresh and who it was are forgotten.
#[tauri::command(async)]
pub fn live_sign_out(app: AppHandle, provider: String) -> Result<(), String> {
    let (p, _) = live_provider(&provider)?;
    let core: Arc<AppCore> = app.state::<Arc<AppCore>>().inner().clone();
    for name in [p.secret().to_string(), extra_name(p)] {
        astra_platform::secrets::delete_secret(&name).map_err(|e| {
            tracing::warn!(target: "integrations", "credential store: {e}");
            "keyStore".to_string()
        })?;
    }
    let _ = crate::settings::modify(&core, &core.integrations, |c| c.live.accounts.remove(p.id()).is_some());
    crate::settings::keys_changed();
    crate::settings::broadcast(&app, &core);
    crate::integrations::refresh(p);
    wake(p);
    tracing::info!(target: "integrations", provider = p.id(), "live sign-out");
    Ok(())
}

/// Settings › Avanzado: a client ID (kept in the settings: it is not a
/// secret) or a client secret (the credential store). Empty removes it.
#[tauri::command(async)]
pub fn live_advanced_set(app: AppHandle, provider: String, field: String, value: String) -> Result<(), String> {
    let (p, _) = live_provider(&provider)?;
    let core: Arc<AppCore> = app.state::<Arc<AppCore>>().inner().clone();
    let value = value.trim().to_string();
    if value.len() > 500 || !value.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("invalid".into());
    }
    match field.as_str() {
        "clientId" => {
            crate::settings::modify(&core, &core.integrations, |c| {
                if value.is_empty() {
                    c.live.client_ids.remove(p.id()).is_some()
                } else {
                    c.live.client_ids.insert(p.id().to_string(), value.clone()) != Some(value.clone())
                }
            })?;
            crate::settings::broadcast(&app, &core);
        }
        "secret" => {
            let name = client_secret_name(p);
            let r = if value.is_empty() {
                astra_platform::secrets::delete_secret(&name)
            } else {
                astra_platform::secrets::write_secret(&name, &value)
            };
            r.map_err(|e| {
                tracing::warn!(target: "integrations", "credential store: {e}");
                "keyStore".to_string()
            })?;
        }
        _ => return Err("invalid".into()),
    }
    Ok(())
}

async fn github_get(url: String) -> Result<Value, String> {
    let svc = SERVICE.get().ok_or("invalid")?;
    let token = access_token(svc, Provider::Github, false).await.ok_or("signedOut")?;
    svc.get(Provider::Github, &token, &url)
        .await
        .map_err(|f| f.reason.to_string())
}

/// The user's repositories to follow (Settings, after sign-in).
#[tauri::command]
pub async fn live_repos() -> Result<Vec<core_live::RepoChoice>, String> {
    let list = github_get(
        "https://api.github.com/user/repos?per_page=100&sort=pushed&affiliation=owner,collaborator,organization_member".into(),
    )
    .await?;
    Ok(core_live::github_repos(&list))
}

/// A repository's active workflows.
#[tauri::command]
pub async fn live_workflows(repo: String) -> Result<Vec<String>, String> {
    let repo = core_live::valid_repo(&repo).ok_or("invalid")?.to_string();
    let list = github_get(format!("https://api.github.com/repos/{repo}/actions/workflows?per_page=100")).await?;
    Ok(core_live::github_workflows(&list))
}

/// What the island shows now (a page that just loaded).
#[tauri::command]
pub fn live_snapshot() -> LivePayload {
    SERVICE.get().map(|s| s.payload(Vec::new())).unwrap_or(LivePayload {
        ongoing: Vec::new(),
        news: Vec::new(),
    })
}

/// Opens what an island item points at (by its id: the page never hands
/// over a URL), only the platforms' own pages.
#[tauri::command]
pub fn live_open(id: String) -> Result<(), String> {
    let svc = SERVICE.get().ok_or("invalid")?;
    let url = {
        let ongoing = svc.ongoing.lock();
        ongoing.values().flatten().find(|i| i.id == id).and_then(|i| i.url.clone())
    }
    .or_else(|| {
        svc.recent
            .lock()
            .iter()
            .rev()
            .find(|i| i.id == id)
            .and_then(|i| i.url.clone())
    })
    .ok_or("invalid")?;
    if !core_live::openable(&url) {
        return Err("invalid".into());
    }
    astra_platform::open::open_url(&url)
        .then_some(())
        .ok_or_else(|| "open".to_string())
}
