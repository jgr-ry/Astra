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
            // Pull requests and CI: news within a minute and a half.
            Provider::Github => (7, 90),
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
    // An account can hold several currencies: amounts in different ones are
    // never added up. The tile shows the currency with the most money.
    let mut totals: Vec<(String, i64)> = Vec::new();
    for b in &buckets {
        let (Some(cur), Some(amount)) = (
            b.get("currency").and_then(Value::as_str),
            b.get("amount").and_then(Value::as_i64),
        ) else {
            continue;
        };
        let cur = cur.to_ascii_lowercase();
        match totals.iter_mut().find(|(c, _)| *c == cur) {
            Some((_, total)) => *total = total.saturating_add(amount),
            None => totals.push((cur, amount)),
        }
    }
    let (currency, balance) = totals
        .iter()
        .fold(None::<&(String, i64)>, |best, t| match best {
            Some(b) if b.1.unsigned_abs() >= t.1.unsigned_abs() => Some(b),
            _ => Some(t),
        })
        .cloned()
        .unwrap_or_else(|| ("eur".to_string(), 0));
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
    /// The user's open pull requests (with their CI).
    pub prs: Vec<PullRequest>,
    /// Open pull requests waiting for the user's review.
    pub reviews: Vec<PullRequest>,
}

/// A pull request's checks, summed up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ci {
    Pending,
    Success,
    Failure,
}

#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub id: i64,
    /// "owner/name".
    pub repo: String,
    pub number: i64,
    pub title: String,
    pub url: String,
    pub draft: bool,
    pub ci: Option<Ci>,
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
        prs: Vec::new(),
        reviews: Vec::new(),
    }
}

/// Pull requests from a search (`/search/issues?q=is:pr+…`), at most `max`.
pub fn github_prs(search: &Value, max: usize) -> Vec<PullRequest> {
    search
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|i| i.get("pull_request").is_some())
        .filter_map(|i| {
            let repo = i
                .get("repository_url")
                .and_then(Value::as_str)?
                .rsplitn(3, '/')
                .take(2)
                .collect::<Vec<_>>();
            let [name, owner] = repo.as_slice() else { return None };
            Some(PullRequest {
                id: i.get("id").and_then(Value::as_i64)?,
                repo: format!("{owner}/{name}"),
                number: i.get("number").and_then(Value::as_i64)?,
                title: i.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
                url: i.get("html_url").and_then(Value::as_str).unwrap_or("").to_string(),
                draft: i.get("draft").and_then(Value::as_bool).unwrap_or(false),
                ci: None,
            })
        })
        .take(max)
        .collect()
}

/// A commit's CI from its check runs (GitHub Actions and apps) and its
/// commit statuses (older integrations). None = no checks at all.
pub fn github_ci(check_runs: &Value, status: &Value) -> Option<Ci> {
    let mut any = false;
    let mut pending = false;
    let mut failed = false;
    for run in check_runs.get("check_runs").and_then(Value::as_array).into_iter().flatten() {
        any = true;
        match run.get("status").and_then(Value::as_str) {
            Some("completed") => {
                if matches!(
                    run.get("conclusion").and_then(Value::as_str),
                    Some("failure" | "timed_out" | "action_required" | "startup_failure")
                ) {
                    failed = true;
                }
            }
            _ => pending = true,
        }
    }
    if status.get("total_count").and_then(Value::as_i64).unwrap_or(0) > 0 {
        any = true;
        match status.get("state").and_then(Value::as_str) {
            Some("failure" | "error") => failed = true,
            Some("pending") => pending = true,
            _ => {}
        }
    }
    match (any, failed, pending) {
        (false, _, _) => None,
        (_, true, _) => Some(Ci::Failure),
        (_, _, true) => Some(Ci::Pending),
        _ => Some(Ci::Success),
    }
}

/// What a GitHub poll could not read this time (a rate limit, a timeout).
#[derive(Debug, Default)]
pub struct GithubGaps {
    pub prs: bool,
    pub reviews: bool,
    /// Pull requests (by id) whose checks could not be read.
    pub ci: Vec<i64>,
}

/// Fills what this poll could not read with the last poll's answer, so a
/// failed request is never news: a review list that came back empty once does
/// not make every review "new" on the next poll, and a pull request whose
/// checks did not load keeps its last CI (Pending → Success still tells).
pub fn github_carry_over(before: Option<&GithubSummary>, now: &mut GithubSummary, gaps: &GithubGaps) {
    let Some(before) = before else { return };
    if gaps.prs {
        now.prs = before.prs.clone();
    }
    if gaps.reviews {
        now.reviews = before.reviews.clone();
    }
    for pr in now.prs.iter_mut().filter(|pr| gaps.ci.contains(&pr.id)) {
        pr.ci = before.prs.iter().find(|b| b.id == pr.id).and_then(|b| b.ci);
    }
}

/// What changed since the last look: a pull request's CI finishing, or a new
/// review request. Failures first. `before` = None on the first look (nothing
/// is news then).
pub fn github_news(before: Option<&GithubSummary>, now: &GithubSummary) -> Option<Happening> {
    let before = before?;
    let finished = now.prs.iter().filter_map(|pr| {
        let was = before.prs.iter().find(|b| b.id == pr.id)?.ci;
        match (was, pr.ci) {
            (Some(Ci::Pending), Some(c @ (Ci::Success | Ci::Failure))) => Some((pr, c)),
            _ => None,
        }
    });
    let mut finished: Vec<_> = finished.collect();
    finished.sort_by_key(|(_, c)| *c != Ci::Failure);
    if let Some((pr, c)) = finished.first() {
        return Some(Happening {
            success: *c == Ci::Success,
            label: pr.title.clone(),
            detail: Some(format!("{}#{}", pr.repo, pr.number)),
        });
    }
    now.reviews
        .iter()
        .find(|r| !before.reviews.iter().any(|b| b.id == r.id))
        .map(|r| Happening {
            success: true,
            label: r.title.clone(),
            detail: Some(format!("{}#{}", r.repo, r.number)),
        })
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
    fn github_reads_pull_requests_ci_and_news() {
        let search = json!({ "items": [
            { "id": 11, "number": 7, "title": "Notch mode", "html_url": "https://github.com/jgr-ry/Astra/pull/7",
              "repository_url": "https://api.github.com/repos/jgr-ry/Astra", "pull_request": {}, "draft": false },
            { "id": 12, "number": 3, "title": "An issue, not a PR", "repository_url": "https://api.github.com/repos/a/b" }
        ]});
        let prs = github_prs(&search, 5);
        assert_eq!(prs.len(), 1);
        assert_eq!((prs[0].repo.as_str(), prs[0].number), ("jgr-ry/Astra", 7));

        let runs = |list: Value| json!({ "check_runs": list });
        let none = json!({ "total_count": 0, "state": "pending" });
        assert_eq!(github_ci(&runs(json!([])), &none), None);
        assert_eq!(
            github_ci(
                &runs(json!([{ "status": "in_progress" }, { "status": "completed", "conclusion": "success" }])),
                &none
            ),
            Some(Ci::Pending)
        );
        assert_eq!(
            github_ci(
                &runs(json!([{ "status": "completed", "conclusion": "failure" }, { "status": "queued" }])),
                &none
            ),
            Some(Ci::Failure)
        );
        assert_eq!(
            github_ci(
                &runs(json!([{ "status": "completed", "conclusion": "skipped" }])),
                &json!({ "total_count": 1, "state": "success" })
            ),
            Some(Ci::Success)
        );
        assert_eq!(
            github_ci(&runs(json!([])), &json!({ "total_count": 2, "state": "error" })),
            Some(Ci::Failure)
        );

        let mut before = github(&json!({ "login": "jgr" }), &json!([]));
        before.prs = prs.clone();
        before.prs[0].ci = Some(Ci::Pending);
        let mut now = before.clone();
        assert_eq!(github_news(None, &now), None, "the first look is never news");
        assert_eq!(github_news(Some(&before), &now), None);
        now.prs[0].ci = Some(Ci::Failure);
        let news = github_news(Some(&before), &now).unwrap();
        assert!(!news.success);
        assert_eq!(news.detail.as_deref(), Some("jgr-ry/Astra#7"));
        let mut asked = before.clone();
        asked.reviews = prs;
        assert!(github_news(Some(&before), &asked).unwrap().success);
    }

    #[test]
    fn a_failed_github_request_is_never_news() {
        let search = json!({ "items": [
            { "id": 11, "number": 7, "title": "Notch mode", "html_url": "",
              "repository_url": "https://api.github.com/repos/jgr-ry/Astra", "pull_request": {} }
        ]});
        let mut first = github(&json!({ "login": "jgr" }), &json!([]));
        first.prs = github_prs(&search, 5);
        first.prs[0].ci = Some(Ci::Pending);
        first.reviews = github_prs(&search, 5);

        // Second poll: both searches fail (a rate limit). Nothing is lost…
        let mut second = github(&json!({ "login": "jgr" }), &json!([]));
        let gaps = GithubGaps {
            prs: true,
            reviews: true,
            ..GithubGaps::default()
        };
        github_carry_over(Some(&first), &mut second, &gaps);
        assert_eq!(second, first);
        // …and the third poll (searches back) sees no "new" review.
        let mut third = second.clone();
        third.reviews = github_prs(&search, 5);
        assert_eq!(github_news(Some(&second), &third), None);

        // The checks fail to load once: the CI stays Pending, then finishing tells.
        let mut unread = first.clone();
        unread.prs[0].ci = None;
        github_carry_over(
            Some(&first),
            &mut unread,
            &GithubGaps {
                ci: vec![11],
                ..GithubGaps::default()
            },
        );
        assert_eq!(unread.prs[0].ci, Some(Ci::Pending));
        let mut done = unread.clone();
        done.prs[0].ci = Some(Ci::Success);
        assert!(github_news(Some(&unread), &done).unwrap().success);

        // The very first poll has nothing to carry over.
        let mut fresh = github(&json!({ "login": "jgr" }), &json!([]));
        github_carry_over(None, &mut fresh, &gaps);
        assert!(fresh.prs.is_empty());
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
                stars: 10,
                prs: Vec::new(),
                reviews: Vec::new(),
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

    #[test]
    fn stripe_never_adds_different_currencies() {
        let s = stripe(
            &json!({ "available": [{ "amount": 1000, "currency": "eur" }, { "amount": 5000, "currency": "usd" }],
                     "pending": [{ "amount": 250, "currency": "usd" }, { "amount": 100, "currency": "eur" }] }),
            &json!({ "data": [] }),
        );
        assert_eq!((s.currency.as_str(), s.balance), ("usd", 5250));
        let empty = stripe(&json!({}), &json!({}));
        assert_eq!((empty.currency.as_str(), empty.balance), ("eur", 0));
    }
}
