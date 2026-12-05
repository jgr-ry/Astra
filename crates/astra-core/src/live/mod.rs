//! Live integrations ("Integraciones en vivo"): what GitHub Actions, Vercel,
//! Stripe and Cal.com are doing right now, for the island.
//!
//! Pure: API answers in, island items out. The app signs in ([`oauth`]),
//! polls politely (ETags, back-off) and sends the items to the page, which
//! words them (`bubble.live.<source>.<kind>`). Amounts and booking times
//! are formatted here, in the user's language.
//!
//! An item is either *ongoing* (a workflow running, a deploy building: it
//! stays while it lasts) or *news* (a run finished, a payment: it shows for
//! a few seconds). The first look at a feed is never news.

pub mod keys;
pub mod oauth;

use std::collections::HashMap;

use chrono::{DateTime, Datelike, TimeZone, Timelike};
use serde::Serialize;
use serde_json::Value;

/// Where an item comes from (one switch each in Settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// GitHub Actions.
    Ci,
    /// Vercel.
    Deploy,
    /// Stripe.
    Money,
    /// Cal.com.
    Booking,
}

/// How the island colours it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Tone {
    /// Going on (a spinner).
    Running,
    /// Green: passed, ready, paid, booked.
    Ok,
    /// Red: failed, an error, a dispute.
    Fail,
    /// Orange: cancelled, a refund, a cancellation.
    Warn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveItem {
    /// Unique and stable ("ci:30433642", "money:evt_1").
    pub id: String,
    pub source: Source,
    /// What happened, for the words: running/success/failure/cancelled,
    /// building/ready/error/canceled, paid/failed/refund/dispute/subscribed/
    /// unsubscribed, booked/cancelled/rescheduled.
    pub kind: &'static str,
    pub tone: Tone,
    /// "jgr-ry/Astra · CI", "astra-web", "+29,00 €", "Marta".
    pub title: String,
    /// "main", "astra-web.vercel.app", "Juan Pérez", "vie 10:30".
    pub detail: Option<String>,
    /// What a tap opens (only pages of the four platforms; see [`openable`]).
    #[serde(skip)]
    pub url: Option<String>,
    pub at_ms: i64,
    /// A one-off to show for a moment (else: ongoing while it lasts).
    pub news: bool,
}

/// What one poll changed: what is going on now, and what is news.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Update {
    pub ongoing: Vec<LiveItem>,
    pub news: Vec<LiveItem>,
}

/// Only the platforms' own pages are opened from the island.
pub fn openable(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') {
        return false;
    }
    matches!(host, "github.com" | "vercel.com" | "dashboard.stripe.com" | "app.cal.com") || host.ends_with(".vercel.app")
}

/// How long to wait before the next poll: `base`, doubled for each failure
/// in a row (at most 15 minutes), never less than what the platform asked
/// (`Retry-After`, a rate limit's reset).
pub fn next_wait(base_s: u64, failures: u32, retry_after_s: Option<u64>) -> u64 {
    let backed = base_s.saturating_mul(1u64 << failures.min(10)).min(900);
    backed.max(retry_after_s.unwrap_or(0).min(3600)).max(base_s.min(900))
}

fn ms(rfc3339: Option<&str>) -> i64 {
    rfc3339
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.timestamp_millis())
        .unwrap_or(0)
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// Remembers what was seen, so a change is told once (bounded).
#[derive(Debug, Default)]
struct Memory {
    known: HashMap<String, String>,
    order: Vec<String>,
    primed: bool,
}

impl Memory {
    const MAX: usize = 400;

    /// The state seen before (None: never seen), and remembers `now`.
    fn swap(&mut self, id: &str, now: &str) -> Option<String> {
        let before = self.known.insert(id.to_string(), now.to_string());
        if before.is_none() {
            self.order.push(id.to_string());
            if self.order.len() > Self::MAX {
                let old = self.order.remove(0);
                self.known.remove(&old);
            }
        }
        before
    }
}

// ---------------------------------------------------------------- GitHub

/// A repository the user can follow (Settings lists them after sign-in).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoChoice {
    pub full_name: String,
    pub private: bool,
}

/// `GET /user/repos`: archived ones left out.
pub fn github_repos(list: &Value) -> Vec<RepoChoice> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter(|r| !r.get("archived").and_then(Value::as_bool).unwrap_or(false))
        .filter_map(|r| {
            Some(RepoChoice {
                full_name: valid_repo(str_of(r, "full_name")?)?.to_string(),
                private: r.get("private").and_then(Value::as_bool).unwrap_or(false),
            })
        })
        .collect()
}

/// "owner/name" with nothing odd in it (it goes into a URL path).
pub fn valid_repo(s: &str) -> Option<&str> {
    let (owner, name) = s.split_once('/')?;
    let ok = |p: &str| {
        !p.is_empty()
            && p.len() <= 100
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
            && p != "."
            && p != ".."
    };
    (ok(owner) && ok(name)).then_some(s)
}

/// `GET /repos/{repo}/actions/workflows`: the active ones' names.
pub fn github_workflows(list: &Value) -> Vec<String> {
    list.get("workflows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|w| str_of(w, "state") == Some("active"))
        .filter_map(|w| str_of(w, "name").map(str::to_string))
        .collect()
}

/// A follow entry is "owner/repo" (every workflow) or "owner/repo:Workflow".
pub fn follows(list: &[String], repo: &str, workflow: &str) -> bool {
    list.iter().any(|f| match f.split_once(':') {
        Some((r, w)) => r == repo && w == workflow,
        None => f == repo,
    })
}

/// The repositories to poll, once each, in the user's order.
pub fn followed_repos(list: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in list {
        let repo = f.split_once(':').map(|(r, _)| r).unwrap_or(f);
        if valid_repo(repo).is_some() && !out.iter().any(|r| r == repo) {
            out.push(repo.to_string());
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub id: u64,
    pub repo: String,
    pub workflow: String,
    pub branch: Option<String>,
    /// queued, in_progress, waiting, requested, pending, completed.
    pub status: String,
    pub conclusion: Option<String>,
    pub url: Option<String>,
    pub updated_ms: i64,
}

impl Run {
    fn running(&self) -> bool {
        self.status != "completed"
    }
}

/// `GET /repos/{repo}/actions/runs`.
pub fn github_runs(list: &Value, repo: &str) -> Vec<Run> {
    list.get("workflow_runs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| {
            Some(Run {
                id: r.get("id")?.as_u64()?,
                repo: r
                    .pointer("/repository/full_name")
                    .and_then(Value::as_str)
                    .unwrap_or(repo)
                    .to_string(),
                workflow: str_of(r, "name").unwrap_or("CI").to_string(),
                branch: str_of(r, "head_branch").map(str::to_string),
                status: str_of(r, "status")?.to_string(),
                conclusion: str_of(r, "conclusion").map(str::to_string),
                url: str_of(r, "html_url")
                    .filter(|u| u.starts_with("https://github.com/"))
                    .map(str::to_string),
                updated_ms: ms(str_of(r, "updated_at")),
            })
        })
        .collect()
}

/// A finished run older than this is history, not news (seen for the first
/// time after a long gap).
const FRESH_MS: i64 = 15 * 60_000;

/// Follows the runs of the followed workflows between polls.
#[derive(Debug, Default)]
pub struct CiTracker(Memory);

impl CiTracker {
    pub fn update(&mut self, runs: &[Run], follow: &[String], now_ms: i64) -> Update {
        let mut out = Update::default();
        for run in runs.iter().filter(|r| follows(follow, &r.repo, &r.workflow)) {
            let state = if run.running() {
                "running".to_string()
            } else {
                run.conclusion.clone().unwrap_or_default()
            };
            let before = self.0.swap(&run.id.to_string(), &state);
            let title = format!("{} · {}", run.repo, run.workflow);
            let item = |kind: &'static str, tone: Tone, news: bool| LiveItem {
                id: format!("ci:{}", run.id),
                source: Source::Ci,
                kind,
                tone,
                title: title.clone(),
                detail: run.branch.clone(),
                url: run.url.clone(),
                at_ms: if news { now_ms } else { run.updated_ms },
                news,
            };
            if run.running() {
                out.ongoing.push(item("running", Tone::Running, false));
                continue;
            }
            let fresh = match before.as_deref() {
                Some("running") => true,
                Some(_) => false,
                None => self.0.primed && now_ms - run.updated_ms <= FRESH_MS,
            };
            if !fresh {
                continue;
            }
            let (kind, tone) = match run.conclusion.as_deref() {
                Some("success") => ("success", Tone::Ok),
                Some("failure") | Some("timed_out") | Some("startup_failure") | Some("action_required") => {
                    ("failure", Tone::Fail)
                }
                _ => ("cancelled", Tone::Warn),
            };
            out.news.push(item(kind, tone, true));
        }
        self.0.primed = true;
        out
    }
}

// ---------------------------------------------------------------- Vercel

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deploy {
    pub id: String,
    pub project: String,
    /// QUEUED, INITIALIZING, BUILDING, READY, ERROR, CANCELED.
    pub state: String,
    pub url: Option<String>,
    pub inspector: Option<String>,
    pub branch: Option<String>,
}

/// `GET /v6/deployments`.
pub fn vercel_deploys(list: &Value) -> Vec<Deploy> {
    list.get("deployments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let host = str_of(d, "url").filter(|h| h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-'));
            Some(Deploy {
                id: str_of(d, "uid")?.to_string(),
                project: str_of(d, "name")?.to_string(),
                state: str_of(d, "state").or_else(|| str_of(d, "readyState"))?.to_ascii_uppercase(),
                url: host.map(|h| format!("https://{h}")),
                inspector: str_of(d, "inspectorUrl")
                    .filter(|u| u.starts_with("https://vercel.com/"))
                    .map(str::to_string),
                branch: d.pointer("/meta/githubCommitRef").and_then(Value::as_str).map(str::to_string),
            })
        })
        .collect()
}

#[derive(Debug, Default)]
pub struct DeployTracker(Memory);

impl DeployTracker {
    pub fn update(&mut self, deploys: &[Deploy], now_ms: i64) -> Update {
        let mut out = Update::default();
        for d in deploys {
            let before = self.0.swap(&d.id, &d.state);
            let building = matches!(d.state.as_str(), "QUEUED" | "INITIALIZING" | "BUILDING");
            let item = |kind: &'static str, tone: Tone, detail: Option<String>, url: Option<String>, news: bool| LiveItem {
                id: format!("deploy:{}", d.id),
                source: Source::Deploy,
                kind,
                tone,
                title: d.project.clone(),
                detail,
                url,
                at_ms: now_ms,
                news,
            };
            if building {
                out.ongoing.push(item(
                    "building",
                    Tone::Running,
                    d.branch.clone(),
                    d.inspector.clone().or(d.url.clone()),
                    false,
                ));
                continue;
            }
            let was_building = matches!(before.as_deref(), Some("QUEUED" | "INITIALIZING" | "BUILDING"));
            // A deploy first seen already done (a fast build between two
            // polls) is news too, once the feed has been looked at.
            if !(was_building || (before.is_none() && self.0.primed)) {
                continue;
            }
            let host = d.url.as_deref().map(|u| u.trim_start_matches("https://").to_string());
            match d.state.as_str() {
                "READY" => out.news.push(item("ready", Tone::Ok, host, d.url.clone(), true)),
                "ERROR" => out.news.push(item(
                    "error",
                    Tone::Fail,
                    d.branch.clone(),
                    d.inspector.clone().or(d.url.clone()),
                    true,
                )),
                "CANCELED" if was_building => {
                    out.news
                        .push(item("canceled", Tone::Warn, d.branch.clone(), d.inspector.clone(), true))
                }
                _ => {}
            }
        }
        self.0.primed = true;
        out
    }
}

// ---------------------------------------------------------------- Stripe

/// The events ASTRA asks Stripe for (`types[]=`).
pub const STRIPE_TYPES: [&str; 7] = [
    "charge.succeeded",
    "charge.failed",
    "charge.refunded",
    "charge.dispute.created",
    "customer.subscription.created",
    "customer.subscription.deleted",
    "invoice.payment_failed",
];

/// `/v1/events` since `after` (the newest event already seen): newer ones
/// only (`ending_before`). With none seen yet: those since `since_s` (when
/// ASTRA started looking), or, on the very first look, just the newest one
/// to start from (nothing before signing in is news).
pub fn stripe_events_query(after: Option<&str>, since_s: Option<i64>) -> String {
    let mut q = String::from("https://api.stripe.com/v1/events?");
    for t in STRIPE_TYPES {
        q.push_str("types[]=");
        q.push_str(t);
        q.push('&');
    }
    match after.filter(|a| a.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) {
        Some(a) => q.push_str(&format!("limit=20&ending_before={a}")),
        None => match since_s {
            Some(t) => q.push_str(&format!("limit=20&created[gt]={t}")),
            None => q.push_str("limit=1"),
        },
    }
    q
}

/// The events' items, oldest first (the order they happened), and the
/// newest event's id (the next cursor).
pub fn stripe_items(list: &Value, locale: &str, now_ms: i64) -> (Vec<LiveItem>, Option<String>) {
    let events: Vec<&Value> = list.get("data").and_then(Value::as_array).into_iter().flatten().collect();
    let cursor = events.first().and_then(|e| str_of(e, "id")).map(str::to_string);
    let mut items: Vec<LiveItem> = events.iter().rev().filter_map(|e| stripe_item(e, locale, now_ms)).collect();
    items.dedup_by(|a, b| a.id == b.id);
    (items, cursor)
}

fn stripe_item(e: &Value, locale: &str, now_ms: i64) -> Option<LiveItem> {
    let id = str_of(e, "id")?;
    let o = e.pointer("/data/object")?;
    let currency = str_of(o, "currency").unwrap_or("eur");
    let test = !e.get("livemode").and_then(Value::as_bool).unwrap_or(true);
    let dash = |path: &str| {
        let id = str_of(o, "id").filter(|i| i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))?;
        Some(format!(
            "https://dashboard.stripe.com/{}{path}/{id}",
            if test { "test/" } else { "" }
        ))
    };
    let who = || {
        o.pointer("/billing_details/name")
            .and_then(Value::as_str)
            .or_else(|| o.pointer("/billing_details/email").and_then(Value::as_str))
            .or_else(|| str_of(o, "receipt_email"))
            .or_else(|| str_of(o, "customer_name"))
            .or_else(|| str_of(o, "customer_email"))
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let amount = |key: &str| o.get(key).and_then(Value::as_i64);
    let price = || {
        let p = o.pointer("/items/data/0/price")?;
        Some((
            p.get("unit_amount")?.as_i64()?,
            str_of(p, "currency").unwrap_or(currency).to_string(),
            str_of(p, "nickname").map(str::to_string),
        ))
    };
    let (kind, tone, title, detail, url) = match str_of(e, "type")? {
        "charge.succeeded" => (
            "paid",
            Tone::Ok,
            format_money(amount("amount")?, currency, locale, Sign::Plus),
            who(),
            dash("payments"),
        ),
        "charge.failed" => (
            "failed",
            Tone::Fail,
            format_money(amount("amount")?, currency, locale, Sign::None),
            who(),
            dash("payments"),
        ),
        "charge.refunded" => (
            "refund",
            Tone::Warn,
            format_money(amount("amount_refunded").or(amount("amount"))?, currency, locale, Sign::Minus),
            who(),
            dash("payments"),
        ),
        "charge.dispute.created" => {
            let charge = str_of(o, "charge").filter(|c| c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
            (
                "dispute",
                Tone::Fail,
                format_money(amount("amount")?, currency, locale, Sign::None),
                None,
                dash("disputes").or(charge.map(|c| format!("https://dashboard.stripe.com/payments/{c}"))),
            )
        }
        "customer.subscription.created" | "customer.subscription.deleted" => {
            let (unit, cur, plan) = price().unwrap_or((0, currency.to_string(), None));
            let created = str_of(e, "type") == Some("customer.subscription.created");
            (
                if created { "subscribed" } else { "unsubscribed" },
                if created { Tone::Ok } else { Tone::Warn },
                format_money(unit, &cur, locale, Sign::None),
                plan,
                dash("subscriptions"),
            )
        }
        "invoice.payment_failed" => (
            "failed",
            Tone::Fail,
            format_money(amount("amount_due")?, currency, locale, Sign::None),
            who(),
            dash("invoices"),
        ),
        _ => return None,
    };
    Some(LiveItem {
        id: format!("money:{id}"),
        source: Source::Money,
        kind,
        tone,
        title,
        detail,
        url,
        at_ms: now_ms,
        news: true,
    })
}

/// A sign before an amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    None,
    Plus,
    Minus,
}

/// Currencies without minor units (Stripe's list), and with three.
const ZERO_DECIMAL: [&str; 16] = [
    "bif", "clp", "djf", "gnf", "jpy", "kmf", "krw", "mga", "pyg", "rwf", "ugx", "vnd", "vuv", "xaf", "xof", "xpf",
];
const THREE_DECIMAL: [&str; 5] = ["bhd", "jod", "kwd", "omr", "tnd"];

/// An amount in a currency's smallest unit as the user reads it:
/// "+29,00 €" (es, ca), "+€29.00" (en), "1.234,56 €", "12.000 ¥"…
/// Spanish leaves four-digit amounts ungrouped ("1234,56 €"), like CLDR.
pub fn format_money(minor: i64, currency: &str, locale: &str, sign: Sign) -> String {
    let cur = currency.to_ascii_lowercase();
    let decimals: u32 = if ZERO_DECIMAL.contains(&cur.as_str()) {
        0
    } else if THREE_DECIMAL.contains(&cur.as_str()) {
        3
    } else {
        2
    };
    let lang = locale.split(['-', '_']).next().unwrap_or("en").to_ascii_lowercase();
    let english = !(lang == "es" || lang == "ca");
    let (group, point) = if english { (',', '.') } else { ('.', ',') };
    let abs = minor.unsigned_abs();
    let unit = 10u64.pow(decimals);
    let whole = (abs / unit).to_string();
    let min_group = if lang == "es" { 5 } else { 4 };
    let mut int = String::new();
    if whole.len() >= min_group {
        for (i, c) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i).is_multiple_of(3) {
                int.push(group);
            }
            int.push(c);
        }
    } else {
        int = whole;
    }
    let number = if decimals > 0 {
        format!("{int}{point}{:0width$}", abs % unit, width = decimals as usize)
    } else {
        int
    };
    let symbol = match cur.as_str() {
        "eur" => "€".to_string(),
        "usd" => "$".to_string(),
        "gbp" => "£".to_string(),
        "jpy" => "¥".to_string(),
        other => other.to_ascii_uppercase(),
    };
    let signed = match (sign, minor < 0) {
        (Sign::Plus, false) => "+",
        (Sign::Minus, _) | (_, true) => "−",
        _ => "",
    };
    if english {
        let gap = if symbol.chars().count() > 1 { " " } else { "" };
        format!("{signed}{symbol}{gap}{number}")
    } else {
        format!("{signed}{number}\u{a0}{symbol}")
    }
}

// ---------------------------------------------------------------- Cal.com

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Booking {
    pub uid: String,
    pub status: String,
    pub start: String,
    pub who: Option<String>,
    /// The booking this one moved (a reschedule).
    pub from: Option<String>,
    /// This one was moved elsewhere (its cancellation is the reschedule's other half).
    pub moved: bool,
}

/// `GET /v2/bookings`.
pub fn cal_bookings(list: &Value) -> Vec<Booking> {
    list.get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let uid = str_of(b, "uid")?;
            if !uid.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
                return None;
            }
            let a = b.pointer("/attendees/0");
            Some(Booking {
                uid: uid.to_string(),
                status: str_of(b, "status").unwrap_or("accepted").to_ascii_lowercase(),
                start: str_of(b, "start").or_else(|| str_of(b, "startTime"))?.to_string(),
                who: a
                    .and_then(|a| str_of(a, "name").or_else(|| str_of(a, "email")))
                    .map(str::to_string),
                from: str_of(b, "rescheduledFromUid")
                    .or_else(|| str_of(b, "fromReschedule"))
                    .map(str::to_string),
                moved: b.get("rescheduled").and_then(Value::as_bool).unwrap_or(false) || str_of(b, "rescheduledToUid").is_some(),
            })
        })
        .collect()
}

/// "vie 10:30" (es), "dv. 10:30" (ca), "Fri 10:30 AM" (en), in `tz`.
pub fn booking_when<Tz: TimeZone>(start: &str, tz: &Tz, locale: &str) -> Option<String> {
    let at = DateTime::parse_from_rfc3339(start).ok()?.with_timezone(tz);
    let day = at.weekday().num_days_from_monday() as usize;
    let lang = locale.split(['-', '_']).next().unwrap_or("en").to_ascii_lowercase();
    Some(match lang.as_str() {
        "es" => format!(
            "{} {}:{:02}",
            ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"][day],
            at.hour(),
            at.minute()
        ),
        "ca" => format!(
            "{} {}:{:02}",
            ["dl.", "dt.", "dc.", "dj.", "dv.", "ds.", "dg."][day],
            at.hour(),
            at.minute()
        ),
        _ => {
            let (pm, h) = at.hour12();
            format!(
                "{} {h}:{:02} {}",
                ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][day],
                at.minute(),
                if pm { "PM" } else { "AM" }
            )
        }
    })
}

#[derive(Debug, Default)]
pub struct CalTracker(Memory);

impl CalTracker {
    pub fn update<Tz: TimeZone>(&mut self, bookings: &[Booking], tz: &Tz, locale: &str, now_ms: i64) -> Update {
        let mut out = Update::default();
        let primed = self.0.primed;
        for b in bookings {
            let before = self.0.swap(&b.uid, &format!("{}|{}", b.status, b.start));
            let (kind, tone) = match before.as_deref() {
                None if !primed => continue,
                None if b.status == "cancelled" || b.status == "rejected" => continue,
                None if b.from.is_some() => ("rescheduled", Tone::Warn),
                None => ("booked", Tone::Ok),
                Some(prev) => {
                    let (prev_status, prev_start) = prev.split_once('|').unwrap_or((prev, ""));
                    if b.status == "cancelled" && prev_status != "cancelled" {
                        if b.moved {
                            continue;
                        }
                        ("cancelled", Tone::Warn)
                    } else if b.status != "cancelled" && prev_start != b.start {
                        ("rescheduled", Tone::Warn)
                    } else {
                        continue;
                    }
                }
            };
            out.news.push(LiveItem {
                id: format!("booking:{}:{kind}", b.uid),
                source: Source::Booking,
                kind,
                tone,
                title: b.who.clone().unwrap_or_default(),
                detail: booking_when(&b.start, tz, locale),
                url: Some(format!("https://app.cal.com/booking/{}", b.uid)),
                at_ms: now_ms,
                news: true,
            });
        }
        self.0.primed = true;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(name: &str) -> Value {
        let text = match name {
            "runs" => include_str!("samples/github_runs.json"),
            "repos" => include_str!("samples/github_repos.json"),
            "workflows" => include_str!("samples/github_workflows.json"),
            "deploys" => include_str!("samples/vercel_deployments.json"),
            "stripe" => include_str!("samples/stripe_events.json"),
            "cal" => include_str!("samples/calcom_bookings.json"),
            _ => unreachable!(),
        };
        serde_json::from_str(text).unwrap()
    }

    const NOW: i64 = 1_764_842_520_000; // 2026-12-04T10:02:00Z

    #[test]
    fn repos_and_workflows_to_choose_from() {
        let repos = github_repos(&sample("repos"));
        let names: Vec<&str> = repos.iter().map(|r| r.full_name.as_str()).collect();
        assert_eq!(names, ["jgr-ry/Astra", "jgr-ry/Cal-Miguelon-WEB"]);
        assert!(repos[0].private);
        assert_eq!(github_workflows(&sample("workflows")), ["CI", "Release"]);
        assert_eq!(valid_repo("a/../b"), None);
        assert_eq!(valid_repo("a/b?x"), None);
        let follow = vec![
            "jgr-ry/Astra:CI".to_string(),
            "jgr-ry/site".to_string(),
            "jgr-ry/Astra:Release".to_string(),
        ];
        assert!(follows(&follow, "jgr-ry/Astra", "CI"));
        assert!(!follows(&follow, "jgr-ry/Astra", "Pages"));
        assert!(follows(&follow, "jgr-ry/site", "anything"));
        assert_eq!(followed_repos(&follow), ["jgr-ry/Astra", "jgr-ry/site"]);
    }

    #[test]
    fn ci_runs_become_a_spinner_then_a_result_once() {
        let follow = vec!["jgr-ry/Astra".to_string()];
        let runs = github_runs(&sample("runs"), "jgr-ry/Astra");
        assert_eq!(runs.len(), 4);
        assert_eq!(runs[3].url, None, "only GitHub's pages open");
        let mut t = CiTracker::default();
        let first = t.update(&runs, &follow, NOW);
        assert!(first.news.is_empty(), "the first look is never news");
        let titles: Vec<&str> = first.ongoing.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, ["jgr-ry/Astra · CI", "jgr-ry/Astra · Pages"]);
        assert_eq!(first.ongoing[0].detail.as_deref(), Some("main"));
        // CI finishes green, Pages fails; a new run that already finished
        // between two polls is news too.
        let mut next = runs.clone();
        next[0].status = "completed".into();
        next[0].conclusion = Some("success".into());
        next[3].status = "completed".into();
        next[3].conclusion = Some("failure".into());
        next.push(Run {
            id: 9,
            repo: "jgr-ry/Astra".into(),
            workflow: "CI".into(),
            branch: None,
            status: "completed".into(),
            conclusion: Some("cancelled".into()),
            url: None,
            updated_ms: NOW,
        });
        let u = t.update(&next, &follow, NOW + 20_000);
        assert!(u.ongoing.is_empty());
        let news: Vec<(&str, Tone)> = u.news.iter().map(|i| (i.kind, i.tone)).collect();
        assert_eq!(
            news,
            [("success", Tone::Ok), ("failure", Tone::Fail), ("cancelled", Tone::Warn)]
        );
        assert_eq!(
            u.news[0].url.as_deref(),
            Some("https://github.com/jgr-ry/Astra/actions/runs/30433642")
        );
        assert!(t.update(&next, &follow, NOW + 40_000).news.is_empty(), "told once");
        // A workflow not followed is left out.
        let mut only_ci = CiTracker::default();
        let u = only_ci.update(&runs, &["jgr-ry/Astra:Release".into()], NOW);
        assert!(u.ongoing.is_empty() && u.news.is_empty());
    }

    #[test]
    fn vercel_deploys_build_then_go_ready_or_red() {
        let deploys = vercel_deploys(&sample("deploys"));
        assert_eq!(deploys.len(), 3);
        assert_eq!(deploys[1].state, "READY");
        let mut t = DeployTracker::default();
        let first = t.update(&deploys, NOW);
        assert!(first.news.is_empty());
        assert_eq!(first.ongoing.len(), 1);
        assert_eq!(
            (first.ongoing[0].title.as_str(), first.ongoing[0].kind),
            ("cal-miguelon", "building")
        );
        let mut next = deploys.clone();
        next[0].state = "READY".into();
        next.insert(
            0,
            Deploy {
                id: "dpl_4".into(),
                project: "api".into(),
                state: "ERROR".into(),
                url: None,
                inspector: Some("https://vercel.com/jgr/api/dpl_4".into()),
                branch: None,
            },
        );
        let u = t.update(&next, NOW + 15_000);
        assert!(u.ongoing.is_empty());
        assert_eq!(u.news.len(), 2);
        assert_eq!((u.news[0].kind, u.news[0].tone), ("error", Tone::Fail));
        assert_eq!(u.news[0].url.as_deref(), Some("https://vercel.com/jgr/api/dpl_4"));
        assert_eq!(u.news[1].detail.as_deref(), Some("cal-miguelon-git-main.vercel.app"));
        assert_eq!(u.news[1].url.as_deref(), Some("https://cal-miguelon-git-main.vercel.app"));
    }

    #[test]
    fn stripe_events_become_money_news_in_order() {
        assert!(stripe_events_query(None, None).ends_with("limit=1"));
        assert!(stripe_events_query(None, Some(1_764_842_400)).ends_with("limit=20&created[gt]=1764842400"));
        let q = stripe_events_query(Some("evt_1"), Some(5));
        assert!(q.contains("types[]=charge.succeeded&") && q.ends_with("limit=20&ending_before=evt_1"));
        assert!(
            stripe_events_query(Some("evt&x=1"), None).ends_with("limit=1"),
            "an odd cursor is not sent"
        );
        let (items, cursor) = stripe_items(&sample("stripe"), "es-ES", NOW);
        assert_eq!(cursor.as_deref(), Some("evt_6"));
        let got: Vec<(&str, &str, Option<&str>)> = items
            .iter()
            .map(|i| (i.kind, i.title.as_str(), i.detail.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                ("paid", "+29,00\u{a0}€", Some("Juan Pérez")),
                ("failed", "1200,00\u{a0}€", Some("Luis Gómez")),
                ("subscribed", "19,99\u{a0}$", None),
                ("unsubscribed", "9,00\u{a0}€", Some("Plan Pro")),
                ("refund", "−15,00\u{a0}€", Some("ana@example.com")),
                ("dispute", "49,00\u{a0}€", None),
            ]
        );
        assert_eq!(items[0].url.as_deref(), Some("https://dashboard.stripe.com/payments/ch_1"));
        assert_eq!(
            items[2].url.as_deref(),
            Some("https://dashboard.stripe.com/test/subscriptions/sub_2")
        );
        assert_eq!(items[5].tone, Tone::Fail);
        assert!(items.iter().all(|i| i.news && i.url.as_deref().is_some_and(openable)));
    }

    #[test]
    fn money_reads_like_the_users_language() {
        assert_eq!(format_money(2900, "eur", "es-ES", Sign::Plus), "+29,00\u{a0}€");
        assert_eq!(format_money(123456, "eur", "es-ES", Sign::None), "1234,56\u{a0}€");
        assert_eq!(format_money(1234567, "eur", "es-ES", Sign::None), "12.345,67\u{a0}€");
        assert_eq!(format_money(123456, "eur", "ca-ES", Sign::None), "1.234,56\u{a0}€");
        assert_eq!(format_money(123456, "usd", "en-US", Sign::Plus), "+$1,234.56");
        assert_eq!(format_money(5, "gbp", "en-GB", Sign::Minus), "−£0.05");
        assert_eq!(format_money(12000, "jpy", "es-ES", Sign::None), "12.000\u{a0}¥");
        assert_eq!(format_money(1500, "kwd", "en-US", Sign::None), "KWD 1.500");
        assert_eq!(format_money(-990, "chf", "es", Sign::None), "−9,90\u{a0}CHF");
    }

    #[test]
    fn cal_bookings_new_cancelled_and_moved() {
        let tz = chrono_tz::Europe::Madrid;
        let list = cal_bookings(&sample("cal"));
        assert_eq!(list.len(), 3);
        let mut t = CalTracker::default();
        assert!(
            t.update(&list, &tz, "es-ES", NOW).news.is_empty(),
            "the first look is never news"
        );
        // Marta is cancelled, a new booking arrives, Ana's is moved again.
        let mut next = list.clone();
        next[0].status = "cancelled".into();
        next[2].start = "2026-12-16T08:00:00.000Z".into();
        next.push(Booking {
            uid: "bk_new".into(),
            status: "accepted".into(),
            start: "2026-12-11T09:30:00.000Z".into(),
            who: Some("Marta".into()),
            from: None,
            moved: false,
        });
        let u = t.update(&next, &tz, "es-ES", NOW + 60_000);
        let got: Vec<(&str, &str, Option<&str>)> = u
            .news
            .iter()
            .map(|i| (i.kind, i.title.as_str(), i.detail.as_deref()))
            .collect();
        assert_eq!(
            got,
            [
                ("cancelled", "Marta", Some("vie 10:30")),
                ("rescheduled", "Ana", Some("mié 9:00")),
                ("booked", "Marta", Some("vie 10:30")),
            ]
        );
        assert_eq!(u.news[2].url.as_deref(), Some("https://app.cal.com/booking/bk_new"));
        // A reschedule: the new booking says where it came from; the old
        // one's cancellation is not told twice.
        let mut moved = next.clone();
        moved[3].status = "cancelled".into();
        moved[3].moved = true;
        moved.push(Booking {
            uid: "bk_new2".into(),
            status: "accepted".into(),
            start: "2026-12-12T09:30:00.000Z".into(),
            who: Some("Marta".into()),
            from: Some("bk_new".into()),
            moved: false,
        });
        let u = t.update(&moved, &tz, "en-US", NOW + 120_000);
        assert_eq!(u.news.len(), 1);
        assert_eq!(
            (u.news[0].kind, u.news[0].detail.as_deref()),
            ("rescheduled", Some("Sat 10:30 AM"))
        );
        assert_eq!(
            booking_when("2026-12-11T09:30:00Z", &tz, "ca-ES").as_deref(),
            Some("dv. 10:30")
        );
    }

    #[test]
    fn only_the_platforms_pages_open_and_waits_back_off() {
        for ok in [
            "https://github.com/a/b/actions/runs/1",
            "https://x-y.vercel.app",
            "https://dashboard.stripe.com/payments/ch_1",
            "https://app.cal.com/booking/u",
        ] {
            assert!(openable(ok), "{ok}");
        }
        for bad in [
            "http://github.com/",
            "https://github.com.evil.example/",
            "https://evil.example/?https://github.com",
            "javascript:alert(1)",
            "https://vercel.app@evil/",
        ] {
            assert!(!openable(bad), "{bad}");
        }
        assert_eq!(next_wait(30, 0, None), 30);
        assert_eq!(next_wait(30, 2, None), 120);
        assert_eq!(next_wait(30, 20, None), 900);
        assert_eq!(next_wait(30, 0, Some(600)), 600, "a rate limit's reset is respected");
        assert_eq!(next_wait(30, 0, Some(5)), 30);
        let _ = json!(null);
    }
}
