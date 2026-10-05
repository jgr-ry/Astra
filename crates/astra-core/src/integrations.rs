//! Integrations: small read-only views of services the user connects (Stripe,
//! GitHub, Vercel, Resend, Notion, Cal.com, n8n).
//!
//! Endpoints, fields and intervals follow Coucou's `integrations.rs` (MIT,
//! © 2026 Louis Raillé). Here they are split in two: this module only turns API
//! responses into small typed summaries (pure, tested); the app does the HTTP.
//! Nothing is polled unless the user enabled the integration and stored its key.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

/// Every integration ASTRA knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Provider {
    Stripe,
    Github,
    Vercel,
    Resend,
    Notion,
    Calcom,
    N8n,
}

impl Provider {
    pub const ALL: [Provider; 7] = [
        Provider::Stripe,
        Provider::Github,
        Provider::Vercel,
        Provider::Resend,
        Provider::Notion,
        Provider::Calcom,
        Provider::N8n,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Provider::Stripe => "stripe",
            Provider::Github => "github",
            Provider::Vercel => "vercel",
            Provider::Resend => "resend",
            Provider::Notion => "notion",
            Provider::Calcom => "calcom",
            Provider::N8n => "n8n",
        }
    }

    pub fn from_id(id: &str) -> Option<Provider> {
        Provider::ALL.into_iter().find(|p| p.id() == id)
    }

    /// The Credential Manager name of its key or token.
    pub fn secret(self) -> &'static str {
        match self {
            Provider::Stripe => "stripe-api-key",
            Provider::Github => "github-token",
            Provider::Vercel => "vercel-token",
            Provider::Resend => "resend-api-key",
            Provider::Notion => "notion-api-key",
            Provider::Calcom => "calcom-api-key",
            Provider::N8n => "n8n-api-key",
        }
    }

    /// First poll after start, then every…, in seconds (Coucou's cadence).
    pub fn schedule(self) -> (u64, u64) {
        match self {
            Provider::N8n => (3, 15),
            Provider::Vercel => (5, 30),
            Provider::Stripe => (6, 30),
            Provider::Resend => (6, 60),
            Provider::Github => (7, 300),
            Provider::Calcom => (8, 300),
            Provider::Notion => (9, 300),
        }
    }
}

/// The n8n instance URL is a secret too (self-hosted URLs can carry credentials).
pub const N8N_URL: &str = "n8n-url";

/// Something worth telling the user about: a payment, a finished deploy, a workflow run.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Happening {
    pub success: bool,
    pub label: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Payment {
    pub id: String,
    pub amount: i64,
    pub currency: String,
    pub description: Option<String>,
    pub created_at_ms: i64,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StripeSummary {
    /// Available + pending, in the smallest unit of `currency`.
    pub balance: i64,
    pub currency: String,
    pub payments: Vec<Payment>,
}

pub fn stripe(balance: &Value, charges: &Value) -> StripeSummary {
    let buckets: Vec<&Value> = ["available", "pending"]
        .iter()
        .filter_map(|k| balance.get(*k).and_then(Value::as_array))
        .flatten()
        .collect();
    let currency = buckets
        .first()
        .and_then(|b| b.get("currency"))
        .and_then(Value::as_str)
        .unwrap_or("eur")
        .to_string();
    let balance = buckets.iter().filter_map(|b| b.get("amount").and_then(Value::as_i64)).sum();
    let payments = charges
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| {
            Some(Payment {
                id: c.get("id")?.as_str()?.to_string(),
                amount: c.get("amount")?.as_i64()?,
                currency: c.get("currency")?.as_str()?.to_string(),
                description: c
                    .get("description")
                    .and_then(Value::as_str)
                    .or_else(|| c.pointer("/billing_details/name").and_then(Value::as_str))
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                created_at_ms: c.get("created").and_then(Value::as_i64).unwrap_or(0) * 1000,
                status: c.get("status").and_then(Value::as_str).unwrap_or("succeeded").to_string(),
            })
        })
        .collect();
    StripeSummary {
        balance,
        currency,
        payments,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubSummary {
    pub login: String,
    pub repos: i64,
    pub stars: i64,
}

pub fn github(user: &Value, repos: &Value) -> GithubSummary {
    let n = |k: &str| user.get(k).and_then(Value::as_i64).unwrap_or(0);
    let private = user
        .get("owned_private_repos")
        .or_else(|| user.get("total_private_repos"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    GithubSummary {
        login: user.get("login").and_then(Value::as_str).unwrap_or("").to_string(),
        repos: n("public_repos") + private,
        stars: repos
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r.get("stargazers_count").and_then(Value::as_i64))
            .sum(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Deployment {
    pub id: String,
    pub project: String,
    pub url: String,
    /// READY, ERROR or CANCELED.
    pub state: String,
    pub created_at_ms: i64,
    pub commit_message: Option<String>,
    pub branch: Option<String>,
}

/// Finished deployments only (READY, ERROR, CANCELED), newest first.
pub fn vercel(list: &Value) -> Vec<Deployment> {
    const DONE: [&str; 3] = ["READY", "ERROR", "CANCELED"];
    list.get("deployments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let state = d.get("state")?.as_str()?;
            if !DONE.contains(&state) {
                return None;
            }
            let pick = |keys: [&str; 3]| {
                d.get("meta")
                    .and_then(|m| keys.iter().find_map(|k| m.get(*k).and_then(Value::as_str)))
                    .map(str::to_string)
            };
            Some(Deployment {
                id: d.get("uid")?.as_str()?.to_string(),
                project: d.get("name")?.as_str()?.to_string(),
                url: d.get("url").and_then(Value::as_str).unwrap_or("").to_string(),
                state: state.to_string(),
                created_at_ms: d.get("createdAt").and_then(Value::as_f64).unwrap_or(0.0) as i64,
                commit_message: pick(["githubCommitMessage", "gitlabCommitMessage", "bitbucketCommitMessage"]),
                branch: pick(["githubCommitRef", "gitlabCommitRef", "bitbucketBranch"]),
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Email {
    pub id: String,
    pub to: Vec<String>,
    pub subject: String,
    pub created_at: String,
    pub last_event: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResendSummary {
    pub total: Option<i64>,
    pub emails: Vec<Email>,
}

pub fn resend(list: &Value) -> ResendSummary {
    ResendSummary {
        total: list.get("total").or_else(|| list.get("count")).and_then(Value::as_i64),
        emails: list
            .get("data")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(5)
            .filter_map(|e| {
                let to = match e.get("to") {
                    Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
                    Some(Value::String(s)) => vec![s.clone()],
                    _ => vec![],
                };
                let s = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                Some(Email {
                    id: e.get("id")?.as_str()?.to_string(),
                    to,
                    subject: s("subject"),
                    created_at: s("created_at"),
                    last_event: s("last_event"),
                })
            })
            .collect(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotionPage {
    pub id: String,
    pub title: String,
    pub emoji: Option<String>,
    pub last_edited_at: String,
    pub url: String,
}

fn first_plain_text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|t| t.get("plain_text"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn notion(search: &Value) -> Vec<NotionPage> {
    search
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|o| {
            let title = if o.get("object").and_then(Value::as_str) == Some("database") {
                first_plain_text(o.get("title"))
            } else {
                o.get("properties").and_then(Value::as_object).and_then(|props| {
                    props
                        .values()
                        .filter(|p| p.get("type").and_then(Value::as_str) == Some("title"))
                        .find_map(|p| first_plain_text(p.get("title")))
                })
            };
            Some(NotionPage {
                id: o.get("id")?.as_str()?.to_string(),
                title: title.unwrap_or_default(),
                emoji: o
                    .get("icon")
                    .filter(|i| i.get("type").and_then(Value::as_str) == Some("emoji"))
                    .and_then(|i| i.get("emoji"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                last_edited_at: o.get("last_edited_time")?.as_str()?.to_string(),
                url: o
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or("https://www.notion.so")
                    .to_string(),
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Booking {
    pub id: String,
    pub title: String,
    pub start: String,
    pub status: String,
    pub attendee: Option<String>,
}

pub fn calcom(list: &Value) -> Vec<Booking> {
    list.get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let start = b.get("start").or_else(|| b.get("startTime")).and_then(Value::as_str)?;
            let attendee = b.get("attendees").and_then(Value::as_array).and_then(|a| a.first());
            Some(Booking {
                id: b
                    .get("id")
                    .map(|v| v.to_string().trim_matches('"').to_string())
                    .unwrap_or_default(),
                title: b.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
                start: start.to_string(),
                status: b.get("status").and_then(Value::as_str).unwrap_or("accepted").to_string(),
                attendee: attendee
                    .and_then(|a| a.get("name").or_else(|| a.get("email")))
                    .and_then(Value::as_str)
                    .map(str::to_string),
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowRun {
    pub id: String,
    pub workflow: String,
    /// success, error, crashed, canceled, failed.
    pub status: String,
    pub detail: Option<String>,
}

/// The newest finished execution in an n8n list (public API or /rest shape).
pub fn n8n_latest(list: &Value) -> Option<(String, String)> {
    let first = match list {
        Value::Object(o) => o.get("data").and_then(Value::as_array)?.first()?,
        Value::Array(a) => a.first()?,
        _ => return None,
    };
    let id = match first.get("id")? {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let status = first.get("status").and_then(Value::as_str)?;
    ["success", "error", "crashed", "canceled", "failed"]
        .contains(&status)
        .then(|| (id, status.to_string()))
}

/// Workflow name and a short detail (the failing node and its message, or the
/// last node's output) from an n8n execution.
pub fn n8n_run(id: &str, status: &str, execution: &Value) -> WorkflowRun {
    let workflow = execution
        .pointer("/workflowData/name")
        .or_else(|| execution.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("Workflow")
        .to_string();
    WorkflowRun {
        id: id.to_string(),
        workflow,
        status: status.to_string(),
        detail: n8n_detail(execution, status == "success"),
    }
}

fn n8n_detail(json: &Value, success: bool) -> Option<String> {
    let result = json.pointer("/data/resultData")?;
    if !success {
        if let Some(error) = result.get("error") {
            let message = error.get("message").and_then(Value::as_str).unwrap_or("");
            return Some(
                match error.pointer("/node/name").and_then(Value::as_str).filter(|n| !n.is_empty()) {
                    Some(node) => format!("{node}: {message}"),
                    None => message.to_string(),
                },
            );
        }
        return result.get("runData")?.as_object()?.iter().find_map(|(node, runs)| {
            runs.pointer("/0/error/message")
                .and_then(Value::as_str)
                .map(|m| format!("{node}: {m}"))
        });
    }
    let last = result.get("lastNodeExecuted")?.as_str()?;
    let items = result.get("runData")?.get(last)?.pointer("/0/data/main/0")?.as_array()?;
    Some(format!("{last} · {}", items.len()))
}

/// Remembers the newest item per integration, so a happening fires once —
/// and never on the first poll, which only fills the card.
#[derive(Debug, Default)]
pub struct Seen(HashMap<Provider, String>);

impl Seen {
    pub fn is_new(&mut self, p: Provider, id: &str) -> bool {
        match self.0.insert(p, id.to_string()) {
            Some(previous) => previous != id,
            None => false,
        }
    }
}

/// HTTP status → a short reason for the card.
pub fn status_reason(code: u16) -> &'static str {
    match code {
        401 => "unauthorized",
        403 => "forbidden",
        404 => "not-found",
        429 => "rate-limited",
        500..=599 => "service-down",
        _ => "error",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stripe_adds_buckets_and_reads_payments() {
        let s = stripe(
            &json!({ "available": [{ "amount": 1200, "currency": "eur" }], "pending": [{ "amount": 300, "currency": "eur" }] }),
            &json!({ "data": [
                { "id": "ch_2", "amount": 990, "currency": "eur", "created": 10, "billing_details": { "name": "Ana" } },
                { "id": "ch_1", "amount": 500, "currency": "eur", "description": "Plan Pro", "status": "failed" }
            ] }),
        );
        assert_eq!((s.balance, s.currency.as_str()), (1500, "eur"));
        assert_eq!(s.payments[0].description.as_deref(), Some("Ana"));
        assert_eq!(s.payments[0].created_at_ms, 10_000);
        assert_eq!(s.payments[1].status, "failed");
    }

    #[test]
    fn github_counts_repos_and_stars() {
        let g = github(
            &json!({ "login": "jgr-ry", "public_repos": 4, "owned_private_repos": 2 }),
            &json!([{ "stargazers_count": 3 }, { "stargazers_count": 7 }]),
        );
        assert_eq!(
            g,
            GithubSummary {
                login: "jgr-ry".into(),
                repos: 6,
                stars: 10
            }
        );
    }

    #[test]
    fn vercel_keeps_finished_deployments() {
        let d = vercel(&json!({ "deployments": [
            { "uid": "a", "name": "site", "state": "BUILDING" },
            { "uid": "b", "name": "site", "state": "READY", "url": "site.vercel.app", "createdAt": 5.0, "meta": { "githubCommitRef": "main", "githubCommitMessage": "fix" } },
            { "uid": "c", "name": "api", "state": "ERROR" }
        ] }));
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].branch.as_deref(), Some("main"));
        assert_eq!(d[1].state, "ERROR");
    }

    #[test]
    fn resend_notion_and_calcom_parse() {
        let r = resend(&json!({ "data": [{ "id": "e1", "to": "a@b.c", "subject": "Hola", "last_event": "delivered" }] }));
        assert_eq!(r.emails[0].to, vec!["a@b.c".to_string()]);
        let n = notion(&json!({ "results": [
            { "object": "page", "id": "p", "last_edited_time": "2026-10-05T10:00:00Z", "icon": { "type": "emoji", "emoji": "📝" },
              "properties": { "Name": { "type": "title", "title": [{ "plain_text": "Roadmap" }] } } },
            { "object": "database", "id": "d", "last_edited_time": "t", "title": [{ "plain_text": "Tasks" }] }
        ] }));
        assert_eq!((n[0].title.as_str(), n[0].emoji.as_deref()), ("Roadmap", Some("📝")));
        assert_eq!(n[1].title, "Tasks");
        let c = calcom(
            &json!({ "data": [{ "id": 42, "title": "Demo", "start": "2026-10-06T09:00:00Z", "attendees": [{ "name": "Luis" }] }] }),
        );
        assert_eq!((c[0].id.as_str(), c[0].attendee.as_deref()), ("42", Some("Luis")));
    }

    #[test]
    fn n8n_reads_the_latest_run_and_its_failure() {
        assert_eq!(
            n8n_latest(&json!({ "data": [{ "id": 7, "status": "error" }] })),
            Some(("7".into(), "error".into()))
        );
        assert_eq!(n8n_latest(&json!([{ "id": "8", "status": "running" }])), None);
        let run = n8n_run(
            "7",
            "error",
            &json!({ "workflowData": { "name": "Leads" }, "data": { "resultData": { "error": { "message": "timeout", "node": { "name": "HTTP" } } } } }),
        );
        assert_eq!(
            (run.workflow.as_str(), run.detail.as_deref()),
            ("Leads", Some("HTTP: timeout"))
        );
    }

    #[test]
    fn a_happening_fires_once_and_not_on_the_first_poll() {
        let mut seen = Seen::default();
        assert!(!seen.is_new(Provider::Stripe, "ch_1"));
        assert!(!seen.is_new(Provider::Stripe, "ch_1"));
        assert!(seen.is_new(Provider::Stripe, "ch_2"));
        assert_eq!(Provider::from_id("n8n"), Some(Provider::N8n));
    }
}
