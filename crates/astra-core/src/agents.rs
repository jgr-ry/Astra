//! Coding agents (Claude Code and friends): their sessions, what each one is
//! doing, and the permission request waiting for a human.
//!
//! The rules follow Coucou's `island/hooks.ts` (MIT, © 2026 Louis Raillé),
//! moved into the core so they run, and are tested, without any UI: the app
//! feeds hook events in and acts on the [`Outcome`]s.
//!
//! Steps are kept structured (tool + detail), never as finished sentences: the
//! UI words them in the user's language.

use serde::Serialize;
use serde_json::Value;

/// How many steps a session remembers.
const MAX_STEPS: usize = 24;
/// A finished or failed session goes quiet after this long.
pub const FINISHED_LINGER_MS: i64 = 6_000;
/// Idle sessions nobody has heard from in this long are forgotten.
const FORGET_AFTER_MS: i64 = 30 * 60 * 1000;
/// A busy session with no news for this long went away without saying so (Esc
/// in the terminal fires no Stop hook, a closed terminal no SessionEnd): it is
/// shown as idle instead of spinning forever.
pub const STALE_AFTER_MS: i64 = 10 * 60 * 1000;
/// Sessions kept at most; the oldest quiet ones go first.
const MAX_SESSIONS: usize = 12;
/// ASTRA answers a permission request within this long or not at all (the relay
/// gives up at 110 s; the pipe server at 108 s).
pub const APPROVAL_TIMEOUT_MS: i64 = 108_000;
/// The default agent when a hook carries no tag.
pub const CLAUDE: &str = "claude";

/// One hook event, as the relay forwards it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HookEvent {
    pub name: String,
    pub session_id: String,
    pub cwd: String,
    pub prompt: Option<String>,
    pub message: Option<String>,
    pub tool_name: Option<String>,
    pub tool_input: Value,
    pub request_id: Option<String>,
    /// A validated agent tag (`--agent name`); `None` = Claude Code.
    pub agent: Option<String>,
    pub terminal: Terminal,
    /// The relay had to shorten a field: the request is not shown in full.
    pub truncated: bool,
}

/// Where the session runs, to bring its window forward later.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Terminal {
    pub program: String,
    pub windows_terminal: bool,
    pub vscode_pid: Option<u32>,
    /// The shell that ran the relay: its ancestors own the terminal window.
    pub relay_ppid: Option<u32>,
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

/// Agent tags: lowercase letters, digits and hyphens, at most 24, and not
/// "claude" (reserved for Claude Code itself).
pub fn valid_agent(raw: &str) -> Option<String> {
    let ok = !raw.is_empty()
        && raw.len() <= 24
        && raw != CLAUDE
        && raw.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    ok.then(|| raw.to_string())
}

impl HookEvent {
    pub fn from_json(v: &Value) -> Option<HookEvent> {
        let name = text(v, "hook_event_name")?;
        Some(HookEvent {
            name,
            session_id: text(v, "session_id").unwrap_or_default(),
            cwd: text(v, "cwd").unwrap_or_default(),
            prompt: text(v, "prompt"),
            // Stop carries the last answer in newer Claude Code versions.
            message: text(v, "message").or_else(|| text(v, "last_assistant_message")),
            tool_name: text(v, "tool_name"),
            tool_input: v.get("tool_input").cloned().unwrap_or(Value::Null),
            request_id: text(v, "request_id"),
            agent: text(v, "astra_agent").and_then(|a| valid_agent(&a)),
            terminal: Terminal {
                program: text(v, "term_program").unwrap_or_default(),
                windows_terminal: text(v, "wt_session").is_some(),
                vscode_pid: text(v, "vscode_pid").and_then(|p| p.parse().ok()),
                relay_ppid: v.get("relay_ppid").and_then(Value::as_u64).map(|p| p as u32),
            },
            truncated: v.get("astra_truncated").and_then(Value::as_bool).unwrap_or(false),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentState {
    Idle,
    Thinking,
    Working,
    Approval,
    Question,
    Finished,
    Error,
    RateLimited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StepKind {
    /// The user's prompt.
    Prompt,
    /// A tool call: `tool` + `detail`.
    Tool,
    /// A tool call that failed.
    Failure,
    SubagentStart,
    SubagentStop,
    /// Something the agent said (a question, the last message).
    Note,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub kind: StepKind,
    pub tool: Option<String>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    /// Claude Code's session id, or `agent:<name>` for tagged agents.
    pub id: String,
    pub agent: String,
    /// The project folder's name.
    pub project: String,
    pub cwd: String,
    pub state: AgentState,
    pub steps: Vec<Step>,
    /// Every step ever seen, including those no longer kept.
    pub step_count: u32,
    pub started_at_ms: i64,
    pub updated_at_ms: i64,
    pub terminal: Terminal,
}

/// The permission request on screen. Only one at a time.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub request_id: String,
    pub session_id: String,
    pub project: String,
    pub tool: String,
    /// What exactly is being allowed: the command, the file, the URL…
    pub target: String,
    /// The target is not complete (too long to forward): answer in the terminal.
    pub truncated: bool,
    pub received_at_ms: i64,
}

/// Why the panel should open by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Alert {
    Approval,
    Question,
    Finished,
    Error,
}

/// What applying an event asks of the app.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    pub changed: bool,
    pub alert: Option<Alert>,
    /// A permission request nobody here will answer: hand it back to the terminal now.
    pub decline: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Agents {
    pub sessions: Vec<Session>,
    pub approval: Option<Approval>,
}

/// The last component of a Windows or POSIX path.
pub fn folder_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed).to_string()
}

fn shorten(s: &str, max: usize) -> String {
    let one_line = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= max {
        one_line
    } else {
        let mut out: String = one_line.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// What a step shows next to the tool's name.
fn step_detail(input: &Value) -> String {
    let field = |k: &str| input.get(k).and_then(Value::as_str).filter(|s| !s.trim().is_empty());
    if let Some(cmd) = field("command") {
        return shorten(cmd, 80);
    }
    for k in ["file_path", "path", "notebook_path"] {
        if let Some(p) = field(k) {
            return folder_name(p);
        }
    }
    for k in ["query", "url", "pattern", "description"] {
        if let Some(q) = field(k) {
            return shorten(q, 80);
        }
    }
    String::new()
}

/// What the Allow button actually authorises. Approving "Write" says nothing;
/// approving `C:\…\.env` says everything — the reason to approve from ASTRA
/// rather than blind. Ordered by how specific the field is.
pub fn approval_target(input: &Value) -> String {
    for field in ["command", "file_path", "path", "url", "query", "pattern", "prompt"] {
        if let Some(v) = input.get(field).and_then(Value::as_str) {
            if !v.trim().is_empty() {
                return v.trim().to_string();
            }
        }
    }
    String::new()
}

impl Agents {
    fn session_id(ev: &HookEvent) -> String {
        match &ev.agent {
            Some(a) => format!("agent:{a}"),
            None if !ev.session_id.is_empty() => ev.session_id.clone(),
            None => "claude".into(),
        }
    }

    fn upsert(&mut self, ev: &HookEvent, now: i64) -> &mut Session {
        let id = Self::session_id(ev);
        let pos = match self.sessions.iter().position(|s| s.id == id) {
            Some(i) => i,
            None => {
                self.sessions.push(Session {
                    id: id.clone(),
                    agent: ev.agent.clone().unwrap_or_else(|| CLAUDE.into()),
                    project: String::new(),
                    cwd: String::new(),
                    state: AgentState::Idle,
                    steps: Vec::new(),
                    step_count: 0,
                    started_at_ms: now,
                    updated_at_ms: now,
                    terminal: Terminal::default(),
                });
                self.sessions.len() - 1
            }
        };
        let s = &mut self.sessions[pos];
        if !ev.cwd.is_empty() {
            s.cwd.clone_from(&ev.cwd);
            s.project = folder_name(&ev.cwd);
        }
        if ev.terminal != Terminal::default() {
            s.terminal = ev.terminal.clone();
        }
        s.updated_at_ms = now;
        s
    }

    fn push_step(s: &mut Session, step: Step) {
        s.steps.push(step);
        s.step_count += 1;
        if s.steps.len() > MAX_STEPS {
            let extra = s.steps.len() - MAX_STEPS;
            s.steps.drain(..extra);
        }
    }

    /// Applies one hook event. `paused`: ASTRA is not showing agent activity.
    pub fn apply(&mut self, ev: &HookEvent, now: i64, paused: bool) -> Outcome {
        if paused {
            // Silence here would cost Claude Code up to two minutes: say so, and
            // the terminal takes the question at once.
            return Outcome {
                decline: ev.request_id.clone(),
                ..Outcome::default()
            };
        }
        let mut out = Outcome {
            changed: true,
            ..Outcome::default()
        };
        match ev.name.as_str() {
            "SessionStart" => {
                self.upsert(ev, now);
            }
            "UserPromptSubmit" => {
                let s = self.upsert(ev, now);
                s.state = AgentState::Thinking;
                let asked = ev.prompt.as_deref().or(ev.message.as_deref()).unwrap_or_default();
                if !asked.trim().is_empty() {
                    Self::push_step(
                        s,
                        Step {
                            kind: StepKind::Prompt,
                            tool: None,
                            detail: shorten(asked, 120),
                        },
                    );
                }
            }
            "PreToolUse" => {
                let s = self.upsert(ev, now);
                s.state = AgentState::Working;
                Self::push_step(
                    s,
                    Step {
                        kind: StepKind::Tool,
                        tool: Some(ev.tool_name.clone().unwrap_or_else(|| "Tool".into())),
                        detail: step_detail(&ev.tool_input),
                    },
                );
            }
            "PostToolUse" => {
                let s = self.upsert(ev, now);
                if s.state != AgentState::Approval {
                    s.state = AgentState::Working;
                }
            }
            "PostToolUseFailure" => {
                let s = self.upsert(ev, now);
                s.state = AgentState::Working;
                Self::push_step(
                    s,
                    Step {
                        kind: StepKind::Failure,
                        tool: ev.tool_name.clone(),
                        detail: step_detail(&ev.tool_input),
                    },
                );
            }
            "Notification" => {
                let message = ev.message.clone().unwrap_or_default();
                let lower = message.to_lowercase();
                let s = self.upsert(ev, now);
                if lower.contains("rate limit") || lower.contains("usage limit") {
                    s.state = AgentState::RateLimited;
                } else if message.trim_end().ends_with('?') {
                    s.state = AgentState::Question;
                    Self::push_step(
                        s,
                        Step {
                            kind: StepKind::Note,
                            tool: None,
                            detail: shorten(&message, 160),
                        },
                    );
                    out.alert = Some(Alert::Question);
                }
            }
            "Stop" => {
                let s = self.upsert(ev, now);
                s.state = AgentState::Finished;
                if let Some(m) = ev.message.as_deref().filter(|m| !m.trim().is_empty()) {
                    Self::push_step(
                        s,
                        Step {
                            kind: StepKind::Note,
                            tool: None,
                            detail: shorten(m, 160),
                        },
                    );
                }
                out.alert = Some(Alert::Finished);
            }
            "StopFailure" => {
                let s = self.upsert(ev, now);
                s.state = AgentState::Error;
                if let Some(m) = ev.message.as_deref().filter(|m| !m.trim().is_empty()) {
                    Self::push_step(
                        s,
                        Step {
                            kind: StepKind::Note,
                            tool: None,
                            detail: shorten(m, 160),
                        },
                    );
                }
                out.alert = Some(Alert::Error);
            }
            "SessionEnd" => {
                let id = Self::session_id(ev);
                self.sessions.retain(|s| s.id != id);
                if self.approval.as_ref().is_some_and(|a| a.session_id == id) {
                    self.approval = None;
                }
            }
            "SubagentStart" | "SubagentStop" => {
                let s = self.upsert(ev, now);
                let kind = if ev.name == "SubagentStart" {
                    StepKind::SubagentStart
                } else {
                    StepKind::SubagentStop
                };
                Self::push_step(
                    s,
                    Step {
                        kind,
                        tool: None,
                        detail: String::new(),
                    },
                );
            }
            "PermissionRequest" => {
                let Some(request_id) = ev.request_id.clone() else {
                    return Outcome::default();
                };
                // Tagged agents get no card: it would read as a Claude Code
                // request. Back to their terminal at once.
                if ev.agent.is_some() {
                    return Outcome {
                        decline: Some(request_id),
                        ..Outcome::default()
                    };
                }
                // One card, one request. A second must never quietly replace the
                // first — request A would wait for a decision nobody can give.
                if self.approval.as_ref().is_some_and(|a| a.request_id != request_id) {
                    return Outcome {
                        decline: Some(request_id),
                        ..Outcome::default()
                    };
                }
                let tool = ev.tool_name.clone().unwrap_or_else(|| "Tool".into());
                let s = self.upsert(ev, now);
                s.state = AgentState::Approval;
                let (session_id, project) = (s.id.clone(), s.project.clone());
                self.approval = Some(Approval {
                    request_id,
                    session_id,
                    project,
                    target: approval_target(&ev.tool_input),
                    truncated: ev.truncated,
                    tool,
                    received_at_ms: now,
                });
                out.alert = Some(Alert::Approval);
            }
            _ => out.changed = false,
        }
        out
    }

    /// A human (or the relay's timeout) settled the request. True when it was ours.
    pub fn settle(&mut self, request_id: &str, now: i64) -> bool {
        let Some(a) = self.approval.as_ref().filter(|a| a.request_id == request_id) else {
            return false;
        };
        let session_id = a.session_id.clone();
        self.approval = None;
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == session_id) {
            if s.state == AgentState::Approval {
                s.state = AgentState::Working;
            }
            s.updated_at_ms = now;
        }
        true
    }

    /// Lets time pass: finished sessions go quiet, stale ones are forgotten, an
    /// approval past its deadline is dropped. True when anything changed.
    pub fn tick(&mut self, now: i64) -> bool {
        let mut changed = false;
        if let Some(a) = &self.approval {
            if now - a.received_at_ms >= APPROVAL_TIMEOUT_MS {
                let id = a.request_id.clone();
                changed |= self.settle(&id, now);
            }
        }
        let pending = self.approval.as_ref().map(|a| a.session_id.clone());
        for s in &mut self.sessions {
            let quiet = now - s.updated_at_ms;
            let done = matches!(s.state, AgentState::Finished | AgentState::Error) && quiet >= FINISHED_LINGER_MS;
            let stale = !matches!(s.state, AgentState::Idle | AgentState::Finished | AgentState::Error)
                && quiet >= STALE_AFTER_MS
                && pending.as_deref() != Some(s.id.as_str());
            if done || stale {
                s.state = AgentState::Idle;
                changed = true;
            }
        }
        let before = self.sessions.len();
        self.sessions
            .retain(|s| !(s.state == AgentState::Idle && now - s.updated_at_ms >= FORGET_AFTER_MS));
        // Never more than MAX_SESSIONS: the longest-quiet idle ones go first.
        while self.sessions.len() > MAX_SESSIONS {
            let oldest = self
                .sessions
                .iter()
                .enumerate()
                .min_by_key(|(_, s)| (s.state != AgentState::Idle, s.updated_at_ms))
                .map(|(i, _)| i);
            match oldest {
                Some(i) => {
                    self.sessions.remove(i);
                }
                None => break,
            }
        }
        changed || self.sessions.len() != before
    }

    /// When `tick` next has something to do, if ever.
    pub fn next_deadline(&self) -> Option<i64> {
        let approval = self.approval.as_ref().map(|a| a.received_at_ms + APPROVAL_TIMEOUT_MS);
        // Every deadline here is one `tick` acts on, so a deadline is never
        // returned twice (a past one that `tick` ignored would spin the caller).
        let pending = self.approval.as_ref().map(|a| a.session_id.as_str());
        let sessions = self.sessions.iter().filter_map(move |s| match s.state {
            AgentState::Finished | AgentState::Error => Some(s.updated_at_ms + FINISHED_LINGER_MS),
            AgentState::Idle => Some(s.updated_at_ms + FORGET_AFTER_MS),
            _ if pending == Some(s.id.as_str()) => None,
            _ => Some(s.updated_at_ms + STALE_AFTER_MS),
        });
        approval.into_iter().chain(sessions).min()
    }

    /// The session worth showing first: the one asking for something, then the
    /// most recently busy, then the most recent.
    pub fn focus(&self) -> Option<&Session> {
        let rank = |s: &Session| match s.state {
            AgentState::Approval | AgentState::Question => 3,
            AgentState::Thinking | AgentState::Working | AgentState::RateLimited => 2,
            AgentState::Finished | AgentState::Error => 1,
            AgentState::Idle => 0,
        };
        self.sessions.iter().max_by_key(|s| (rank(s), s.updated_at_ms))
    }

    /// Anything worth a view in the panel.
    pub fn active(&self) -> bool {
        self.approval.is_some()
            || self
                .sessions
                .iter()
                .any(|s| s.state != AgentState::Idle || !s.steps.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(v: Value) -> HookEvent {
        HookEvent::from_json(&v).expect("valid hook")
    }

    fn base(name: &str) -> Value {
        json!({ "hook_event_name": name, "session_id": "s1", "cwd": "C:\\dev\\astra" })
    }

    #[test]
    fn a_session_runs_from_prompt_to_finish() {
        let mut a = Agents::default();
        a.apply(&ev(base("SessionStart")), 0, false);
        let mut p = base("UserPromptSubmit");
        p["prompt"] = json!("Add the media view\n please");
        a.apply(&ev(p), 10, false);
        let s = &a.sessions[0];
        assert_eq!(s.project, "astra");
        assert_eq!(s.state, AgentState::Thinking);
        assert_eq!(s.steps[0].detail, "Add the media view please");

        let mut t = base("PreToolUse");
        t["tool_name"] = json!("Bash");
        t["tool_input"] = json!({ "command": "npm test" });
        a.apply(&ev(t), 20, false);
        assert_eq!(a.sessions[0].state, AgentState::Working);
        assert_eq!(a.sessions[0].steps[1].tool.as_deref(), Some("Bash"));
        assert_eq!(a.sessions[0].steps[1].detail, "npm test");

        let out = a.apply(&ev(base("Stop")), 30, false);
        assert_eq!(out.alert, Some(Alert::Finished));
        assert_eq!(a.sessions[0].state, AgentState::Finished);

        assert!(!a.tick(30 + FINISHED_LINGER_MS - 1));
        assert!(a.tick(30 + FINISHED_LINGER_MS));
        assert_eq!(a.sessions[0].state, AgentState::Idle);

        a.apply(&ev(base("SessionEnd")), 40, false);
        assert!(a.sessions.is_empty());
    }

    #[test]
    fn file_tools_show_the_file_name_only() {
        let mut a = Agents::default();
        let mut t = base("PreToolUse");
        t["tool_name"] = json!("Edit");
        t["tool_input"] = json!({ "file_path": "C:\\dev\\astra\\ui\\src\\main.tsx" });
        a.apply(&ev(t), 0, false);
        assert_eq!(a.sessions[0].steps[0].detail, "main.tsx");
    }

    #[test]
    fn one_approval_at_a_time_and_the_second_goes_back_to_the_terminal() {
        let mut a = Agents::default();
        let mut r1 = base("PermissionRequest");
        r1["request_id"] = json!("r1");
        r1["tool_name"] = json!("Bash");
        r1["tool_input"] = json!({ "command": "rm -rf build" });
        let out = a.apply(&ev(r1), 0, false);
        assert_eq!(out.alert, Some(Alert::Approval));
        let ap = a.approval.clone().unwrap();
        assert_eq!((ap.tool.as_str(), ap.target.as_str()), ("Bash", "rm -rf build"));
        assert_eq!(a.sessions[0].state, AgentState::Approval);

        let mut r2 = base("PermissionRequest");
        r2["request_id"] = json!("r2");
        let out = a.apply(&ev(r2), 1, false);
        assert_eq!(out.decline.as_deref(), Some("r2"));
        assert_eq!(a.approval.as_ref().unwrap().request_id, "r1");

        assert!(a.settle("r1", 5));
        assert!(a.approval.is_none());
        assert_eq!(a.sessions[0].state, AgentState::Working);
        assert!(!a.settle("r1", 6));
    }

    #[test]
    fn an_unanswered_approval_expires() {
        let mut a = Agents::default();
        let mut r = base("PermissionRequest");
        r["request_id"] = json!("r1");
        a.apply(&ev(r), 0, false);
        assert_eq!(a.next_deadline(), Some(APPROVAL_TIMEOUT_MS));
        assert!(a.tick(APPROVAL_TIMEOUT_MS));
        assert!(a.approval.is_none());
    }

    #[test]
    fn paused_declines_requests_and_records_nothing() {
        let mut a = Agents::default();
        let mut r = base("PermissionRequest");
        r["request_id"] = json!("r1");
        let out = a.apply(&ev(r), 0, true);
        assert_eq!(out.decline.as_deref(), Some("r1"));
        assert!(!out.changed);
        assert!(a.sessions.is_empty());
    }

    #[test]
    fn tagged_agents_have_their_own_session_and_no_approval_card() {
        let mut a = Agents::default();
        let mut t = base("PreToolUse");
        t["astra_agent"] = json!("codex");
        a.apply(&ev(t), 0, false);
        assert_eq!(a.sessions[0].id, "agent:codex");
        let mut r = base("PermissionRequest");
        r["astra_agent"] = json!("codex");
        r["request_id"] = json!("r9");
        assert_eq!(a.apply(&ev(r), 1, false).decline.as_deref(), Some("r9"));
        // Invalid or reserved tags fall back to Claude Code.
        assert_eq!(valid_agent("claude"), None);
        assert_eq!(valid_agent("Bad Name"), None);
        assert_eq!(valid_agent("my-bot-2").as_deref(), Some("my-bot-2"));
    }

    #[test]
    fn questions_alert_and_rate_limits_do_not() {
        let mut a = Agents::default();
        let mut n = base("Notification");
        n["message"] = json!("Which branch should I use?");
        assert_eq!(a.apply(&ev(n), 0, false).alert, Some(Alert::Question));
        let mut n = base("Notification");
        n["message"] = json!("Claude usage limit reached");
        assert_eq!(a.apply(&ev(n), 1, false).alert, None);
        assert_eq!(a.sessions[0].state, AgentState::RateLimited);
    }

    #[test]
    fn focus_prefers_what_needs_a_human() {
        let mut a = Agents::default();
        let mut w = base("PreToolUse");
        w["session_id"] = json!("busy");
        a.apply(&ev(w), 100, false);
        let mut r = base("PermissionRequest");
        r["session_id"] = json!("asking");
        r["request_id"] = json!("r1");
        a.apply(&ev(r), 50, false);
        assert_eq!(a.focus().unwrap().id, "asking");
    }

    #[test]
    fn steps_are_capped() {
        let mut a = Agents::default();
        for i in 0..40 {
            let mut t = base("PreToolUse");
            t["tool_name"] = json!("Read");
            t["tool_input"] = json!({ "file_path": format!("f{i}.rs") });
            a.apply(&ev(t), i, false);
        }
        assert_eq!(a.sessions[0].steps.len(), MAX_STEPS);
        assert_eq!(a.sessions[0].step_count, 40);
        assert_eq!(a.sessions[0].steps.last().unwrap().detail, "f39.rs");
    }

    #[test]
    fn unknown_events_change_nothing() {
        let mut a = Agents::default();
        assert!(!a.apply(&ev(base("SomethingNew")), 0, false).changed);
        assert!(HookEvent::from_json(&json!({ "cwd": "x" })).is_none());
    }

    #[test]
    fn a_session_that_went_away_quietly_stops_spinning() {
        let mut a = Agents::default();
        a.apply(&ev(base("UserPromptSubmit")), 0, false);
        assert_eq!(a.sessions[0].state, AgentState::Thinking);
        let deadline = a.next_deadline().unwrap();
        assert_eq!(deadline, STALE_AFTER_MS);
        assert!(!a.tick(deadline - 1));
        assert!(a.tick(deadline));
        assert_eq!(a.sessions[0].state, AgentState::Idle);
        // Every deadline it reports is one tick acts on: no deadline stays in the past.
        let next = a.next_deadline().unwrap();
        assert!(next > deadline);
    }

    #[test]
    fn sessions_are_bounded() {
        let mut a = Agents::default();
        for i in 0..20 {
            let e = HookEvent::from_json(
                &json!({ "hook_event_name": "SessionStart", "session_id": format!("s{i}"), "cwd": "C:\\x" }),
            )
            .unwrap();
            a.apply(&e, i, false);
        }
        a.tick(100);
        assert!(a.sessions.len() <= 12);
        assert!(a.sessions.iter().any(|s| s.id == "s19"), "the newest is kept");
    }
}
