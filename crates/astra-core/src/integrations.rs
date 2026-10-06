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

/// GitHub at a glance, as Coucou shows it (adapted from its `GitHubPulse`,
/// MIT): your open pull requests with their CI and review, the ones waiting
/// for your review, the CI of your recently pushed repositories' default
/// branch, and your contribution calendar. One GraphQL query (plus the
/// calendar every half hour) instead of a dozen REST calls.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubSummary {
    pub login: String,
    /// The user's open pull requests (with their CI and review).
    pub prs: Vec<PullRequest>,
    /// Open pull requests waiting for the user's review.
    pub reviews: Vec<PullRequest>,
    /// The default branch's CI of the user's most recently pushed repositories.
    pub repos: Vec<RepoCi>,
    /// The contribution calendar (the last weeks), when it has been read.
    #[serde(default)]
    pub activity: Option<Activity>,
}

/// Checks summed up (GitHub's `statusCheckRollup`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ci {
    Pending,
    Success,
    Failure,
}

impl Ci {
    fn from_rollup(state: Option<&str>) -> Option<Ci> {
        match state?.to_ascii_uppercase().as_str() {
            "PENDING" | "EXPECTED" => Some(Ci::Pending),
            "SUCCESS" => Some(Ci::Success),
            "ERROR" | "FAILURE" => Some(Ci::Failure),
            _ => None,
        }
    }
}

/// Where a pull request's review stands (`reviewDecision`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Review {
    Approved,
    ChangesRequested,
    Required,
}

impl Review {
    fn from_decision(d: Option<&str>) -> Option<Review> {
        match d? {
            "APPROVED" => Some(Review::Approved),
            "CHANGES_REQUESTED" => Some(Review::ChangesRequested),
            "REVIEW_REQUIRED" => Some(Review::Required),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    /// "owner/name#number".
    pub id: String,
    /// "owner/name".
    pub repo: String,
    pub number: i64,
    pub title: String,
    pub url: String,
    pub draft: bool,
    pub ci: Option<Ci>,
    pub review: Option<Review>,
    /// Who opened it (review requests).
    #[serde(default)]
    pub author: Option<String>,
    /// Its last commit: a new commit with CI already finished is news too.
    #[serde(default)]
    pub head: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoCi {
    /// "owner/name".
    pub repo: String,
    pub url: String,
    pub branch: String,
    pub ci: Option<Ci>,
    #[serde(default)]
    pub head: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    /// Contributions in the last year.
    pub total: i64,
    /// The last [`ACTIVITY_WEEKS`] weeks, oldest first, each Sunday to Saturday.
    pub weeks: Vec<Vec<Day>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// "YYYY-MM-DD".
    pub date: String,
    pub count: i64,
    /// 0 (none) to 4 (most), GitHub's own quartiles.
    pub level: u8,
}

/// How many weeks of the calendar the drop keeps.
pub const ACTIVITY_WEEKS: usize = 26;

/// Your pull requests, review requests and repositories (Coucou's query).
pub const GITHUB_PULSE_QUERY: &str = r#"query {
  viewer {
    login
    pullRequests(states: OPEN, first: 20, orderBy: {field: UPDATED_AT, direction: DESC}) {
      nodes {
        number title url isDraft reviewDecision
        repository { nameWithOwner }
        commits(last: 1) { nodes { commit { oid statusCheckRollup { state } } } }
      }
    }
    repositories(first: 10, ownerAffiliations: [OWNER], orderBy: {field: PUSHED_AT, direction: DESC}) {
      nodes {
        nameWithOwner url isArchived
        defaultBranchRef { name target { ... on Commit { oid statusCheckRollup { state } } } }
      }
    }
  }
  reviewRequested: search(query: "is:pr is:open review-requested:@me archived:false", type: ISSUE, first: 20) {
    nodes { ... on PullRequest { number title url isDraft author { login } repository { nameWithOwner } } }
  }
}"#;

/// The contribution calendar (read every half hour).
pub const GITHUB_ACTIVITY_QUERY: &str = r#"query {
  viewer {
    contributionsCollection {
      contributionCalendar {
        totalContributions
        weeks { contributionDays { date contributionCount contributionLevel } }
      }
    }
  }
}"#;

fn str_at<'a>(v: &'a Value, path: &str) -> Option<&'a str> {
    v.pointer(path).and_then(Value::as_str)
}

/// A pull request node from either list; duplicates (the same one twice) dropped.
fn pull_requests(nodes: Option<&Value>, mine: bool) -> Option<Vec<PullRequest>> {
    let nodes = nodes?.as_array()?;
    let mut seen = std::collections::HashSet::new();
    Some(
        nodes
            .iter()
            .filter_map(|n| {
                let repo = str_at(n, "/repository/nameWithOwner")?.to_string();
                let number = n.get("number")?.as_i64()?;
                let id = format!("{repo}#{number}");
                if !seen.insert(id.clone()) {
                    return None;
                }
                let last = n.pointer("/commits/nodes").and_then(Value::as_array).and_then(|c| c.last());
                Some(PullRequest {
                    id,
                    repo,
                    number,
                    title: n.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
                    url: n.get("url").and_then(Value::as_str).unwrap_or("").to_string(),
                    draft: n.get("isDraft").and_then(Value::as_bool).unwrap_or(false),
                    ci: last.and_then(|c| Ci::from_rollup(str_at(c, "/commit/statusCheckRollup/state"))),
                    review: if mine {
                        Review::from_decision(n.get("reviewDecision").and_then(Value::as_str))
                    } else {
                        Some(Review::Required)
                    },
                    author: str_at(n, "/author/login").map(str::to_string),
                    head: last.and_then(|c| str_at(c, "/commit/oid")).map(str::to_string),
                })
            })
            .collect(),
    )
}

/// The pulse query's answer. A section GitHub could not answer this time
/// (`null` beside an `errors` list, a rate limit) keeps the last poll's, so
/// a failed request is never news. None when there is no viewer at all.
pub fn github_pulse(answer: &Value, before: Option<&GithubSummary>) -> Option<GithubSummary> {
    let viewer = answer.pointer("/data/viewer").filter(|v| v.is_object())?;
    let prs = pull_requests(viewer.pointer("/pullRequests/nodes"), true)
        .or_else(|| before.map(|b| b.prs.clone()))
        .unwrap_or_default();
    let reviews = pull_requests(answer.pointer("/data/reviewRequested/nodes"), false)
        .or_else(|| before.map(|b| b.reviews.clone()))
        .unwrap_or_default();
    let repos = viewer
        .pointer("/repositories/nodes")
        .and_then(Value::as_array)
        .map(|nodes| {
            nodes
                .iter()
                .filter(|n| !n.get("isArchived").and_then(Value::as_bool).unwrap_or(false))
                .filter_map(|n| {
                    let branch = n.get("defaultBranchRef").filter(|b| b.is_object())?;
                    Some(RepoCi {
                        repo: n.get("nameWithOwner")?.as_str()?.to_string(),
                        url: n.get("url").and_then(Value::as_str).unwrap_or("").to_string(),
                        branch: branch.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                        ci: Ci::from_rollup(str_at(branch, "/target/statusCheckRollup/state")),
                        head: str_at(branch, "/target/oid").map(str::to_string),
                    })
                })
                .collect()
        })
        .or_else(|| before.map(|b| b.repos.clone()))
        .unwrap_or_default();
    Some(GithubSummary {
        login: viewer.get("login").and_then(Value::as_str).unwrap_or("").to_string(),
        prs,
        reviews,
        repos,
        activity: before.and_then(|b| b.activity.clone()),
    })
}

/// The calendar query's answer, cut to the last [`ACTIVITY_WEEKS`] weeks.
pub fn github_activity(answer: &Value) -> Option<Activity> {
    let cal = answer.pointer("/data/viewer/contributionsCollection/contributionCalendar")?;
    let weeks: Vec<Vec<Day>> = cal
        .get("weeks")?
        .as_array()?
        .iter()
        .filter_map(|w| {
            let days: Vec<Day> = w
                .get("contributionDays")?
                .as_array()?
                .iter()
                .filter_map(|d| {
                    Some(Day {
                        date: d.get("date")?.as_str()?.to_string(),
                        count: d.get("contributionCount")?.as_i64()?,
                        level: match d.get("contributionLevel").and_then(Value::as_str) {
                            Some("FIRST_QUARTILE") => 1,
                            Some("SECOND_QUARTILE") => 2,
                            Some("THIRD_QUARTILE") => 3,
                            Some("FOURTH_QUARTILE") => 4,
                            _ => 0,
                        },
                    })
                })
                .collect();
            (!days.is_empty()).then_some(days)
        })
        .collect();
    let skip = weeks.len().saturating_sub(ACTIVITY_WEEKS);
    Some(Activity {
        total: cal.get("totalContributions").and_then(Value::as_i64).unwrap_or(0),
        weeks: weeks.into_iter().skip(skip).collect(),
    })
}

/// Something worth a heads-up, worst first.
fn github_events(before: &GithubSummary, now: &GithubSummary) -> Vec<(u8, Happening)> {
    let mut out = Vec::new();
    for pr in &now.prs {
        let prev = before.prs.iter().find(|b| b.id == pr.id);
        let same_commit = prev.is_some_and(|p| p.head == pr.head);
        let (failed, passed) = match (prev, same_commit) {
            // Same commit: a change of state.
            (Some(p), true) => (
                pr.ci == Some(Ci::Failure) && p.ci != Some(Ci::Failure),
                pr.ci == Some(Ci::Success) && p.ci == Some(Ci::Pending),
            ),
            // A new pull request or a new commit whose CI already finished
            // between two polls (a fast CI).
            _ => (pr.ci == Some(Ci::Failure), pr.ci == Some(Ci::Success)),
        };
        let detail = Some(format!("{}#{}", pr.repo, pr.number));
        if failed {
            out.push((
                0,
                Happening {
                    success: false,
                    label: pr.title.clone(),
                    detail,
                },
            ));
        } else if passed {
            out.push((
                3,
                Happening {
                    success: true,
                    label: pr.title.clone(),
                    detail,
                },
            ));
        }
    }
    for repo in &now.repos {
        let prev = before.repos.iter().find(|b| b.repo == repo.repo);
        let failed = match prev {
            Some(p) if p.head == repo.head => repo.ci == Some(Ci::Failure) && p.ci != Some(Ci::Failure),
            _ => repo.ci == Some(Ci::Failure),
        };
        if failed {
            out.push((
                1,
                Happening {
                    success: false,
                    label: repo.repo.clone(),
                    detail: Some(repo.branch.clone()),
                },
            ));
        }
    }
    for r in now.reviews.iter().filter(|r| !before.reviews.iter().any(|b| b.id == r.id)) {
        out.push((
            2,
            Happening {
                success: true,
                label: r.title.clone(),
                detail: Some(format!("{}#{}", r.repo, r.number)),
            },
        ));
    }
    out.sort_by_key(|(rank, _)| *rank);
    out
}

/// What changed since the last look, the most important first: a red CI on
/// one of your pull requests, a red default branch, a new review request, a
/// pull request's CI going green. `before` = None on the first look
/// (nothing is news then).
pub fn github_news(before: Option<&GithubSummary>, now: &GithubSummary) -> Option<Happening> {
    github_events(before?, now).into_iter().next().map(|(_, h)| h)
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

    fn pulse_answer(pr_ci: &str, pr_head: &str, main_ci: Value, reviews: Value) -> Value {
        json!({ "data": {
            "viewer": {
                "login": "jgr-ry",
                "pullRequests": { "nodes": [
                    { "number": 7, "title": "Notch mode", "url": "https://github.com/jgr-ry/Astra/pull/7", "isDraft": false,
                      "reviewDecision": "CHANGES_REQUESTED", "repository": { "nameWithOwner": "jgr-ry/Astra" },
                      "commits": { "nodes": [ { "commit": { "oid": pr_head, "statusCheckRollup": { "state": pr_ci } } } ] } },
                    { "number": 7, "title": "Notch mode (twice)", "url": "", "repository": { "nameWithOwner": "jgr-ry/Astra" } },
                    { "number": 2, "title": "No checks", "url": "", "isDraft": true, "reviewDecision": null,
                      "repository": { "nameWithOwner": "jgr-ry/site" }, "commits": { "nodes": [ { "commit": { "oid": "b1", "statusCheckRollup": null } } ] } }
                ]},
                "repositories": { "nodes": [
                    { "nameWithOwner": "jgr-ry/Astra", "url": "https://github.com/jgr-ry/Astra", "isArchived": false,
                      "defaultBranchRef": { "name": "main", "target": { "oid": "m1", "statusCheckRollup": main_ci } } },
                    { "nameWithOwner": "jgr-ry/old", "url": "", "isArchived": true,
                      "defaultBranchRef": { "name": "main", "target": { "oid": "o1" } } },
                    { "nameWithOwner": "jgr-ry/empty", "url": "", "isArchived": false, "defaultBranchRef": null }
                ]}
            },
            "reviewRequested": reviews
        }})
    }

    #[test]
    fn github_reads_pull_requests_reviews_and_repositories() {
        let reviews = json!({ "nodes": [
            { "number": 4, "title": "Fix the relay", "url": "https://github.com/a/b/pull/4", "isDraft": false,
              "author": { "login": "ana" }, "repository": { "nameWithOwner": "a/b" } },
            {}
        ]});
        let g = github_pulse(&pulse_answer("PENDING", "h1", json!({ "state": "SUCCESS" }), reviews), None).unwrap();
        assert_eq!(g.login, "jgr-ry");
        assert_eq!(g.prs.len(), 2, "the same pull request twice counts once");
        assert_eq!(g.prs[0].id, "jgr-ry/Astra#7");
        assert_eq!(
            (g.prs[0].ci, g.prs[0].review),
            (Some(Ci::Pending), Some(Review::ChangesRequested))
        );
        assert_eq!((g.prs[1].ci, g.prs[1].draft, g.prs[1].review), (None, true, None));
        assert_eq!(g.reviews.len(), 1);
        assert_eq!(g.reviews[0].author.as_deref(), Some("ana"));
        // Archived and empty repositories are left out.
        assert_eq!(g.repos.len(), 1);
        assert_eq!((g.repos[0].branch.as_str(), g.repos[0].ci), ("main", Some(Ci::Success)));
        assert_eq!(
            github_pulse(&json!({ "errors": [ { "message": "Bad credentials" } ] }), None),
            None
        );
    }

    #[test]
    fn github_news_is_what_changed_worst_first_and_never_a_failed_section() {
        let rv = || json!({ "nodes": [] });
        let before = github_pulse(&pulse_answer("PENDING", "h1", json!({ "state": "SUCCESS" }), rv()), None).unwrap();
        assert_eq!(github_news(None, &before), None, "the first look is never news");
        assert_eq!(github_news(Some(&before), &before), None);

        // Same commit, CI goes red: news, and before the default branch passing.
        let red = github_pulse(
            &pulse_answer("FAILURE", "h1", json!({ "state": "SUCCESS" }), rv()),
            Some(&before),
        )
        .unwrap();
        let n = github_news(Some(&before), &red).unwrap();
        assert!(!n.success);
        assert_eq!(n.detail.as_deref(), Some("jgr-ry/Astra#7"));
        // A new commit whose CI already passed between two polls still tells.
        let fast = github_pulse(
            &pulse_answer("SUCCESS", "h2", json!({ "state": "SUCCESS" }), rv()),
            Some(&before),
        )
        .unwrap();
        assert!(github_news(Some(&before), &fast).unwrap().success);
        // The default branch turning red.
        let main = github_pulse(
            &pulse_answer("PENDING", "h1", json!({ "state": "FAILURE" }), rv()),
            Some(&before),
        )
        .unwrap();
        let n = github_news(Some(&before), &main).unwrap();
        assert_eq!(
            (n.success, n.label.as_str(), n.detail.as_deref()),
            (false, "jgr-ry/Astra", Some("main"))
        );
        // A new review request.
        let asked = github_pulse(
            &pulse_answer(
                "PENDING",
                "h1",
                json!({ "state": "SUCCESS" }),
                json!({ "nodes": [ { "number": 4, "title": "Fix", "url": "", "repository": { "nameWithOwner": "a/b" } } ] }),
            ),
            Some(&before),
        )
        .unwrap();
        assert!(github_news(Some(&before), &asked).unwrap().success);
        // The review search failing once (null, a rate limit) keeps the last
        // list: nothing is lost, and nothing is "new" when it comes back.
        let gap = github_pulse(
            &pulse_answer("PENDING", "h1", json!({ "state": "SUCCESS" }), Value::Null),
            Some(&asked),
        )
        .unwrap();
        assert_eq!(gap.reviews, asked.reviews);
        assert_eq!(github_news(Some(&gap), &asked), None);
    }

    #[test]
    fn github_activity_keeps_the_last_weeks_with_their_levels() {
        const LEVELS: [&str; 7] = [
            "NONE",
            "FIRST_QUARTILE",
            "SECOND_QUARTILE",
            "THIRD_QUARTILE",
            "FOURTH_QUARTILE",
            "NONE",
            "X",
        ];
        let week = |n: i64| {
            let days: Vec<Value> = (0..7usize)
                .map(|d| json!({ "date": format!("2026-W{n}-{d}"), "contributionCount": d, "contributionLevel": LEVELS[d] }))
                .collect();
            json!({ "contributionDays": days })
        };
        let weeks: Vec<Value> = (0..53).map(week).collect();
        let a = github_activity(
            &json!({ "data": { "viewer": { "contributionsCollection": { "contributionCalendar": {
            "totalContributions": 321, "weeks": weeks } } } } }),
        )
        .unwrap();
        assert_eq!(a.total, 321);
        assert_eq!(a.weeks.len(), ACTIVITY_WEEKS);
        assert_eq!(a.weeks.last().unwrap()[0].date, "2026-W52-0");
        let levels: Vec<u8> = a.weeks[0].iter().map(|d| d.level).collect();
        assert_eq!(levels, vec![0, 1, 2, 3, 4, 0, 0]);
        // A pulse keeps the calendar it had.
        let mut g = github_pulse(&pulse_answer("PENDING", "h1", json!(null), json!({ "nodes": [] })), None).unwrap();
        g.activity = Some(a.clone());
        let next = github_pulse(&pulse_answer("PENDING", "h1", json!(null), json!({ "nodes": [] })), Some(&g)).unwrap();
        assert_eq!(next.activity, Some(a));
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
