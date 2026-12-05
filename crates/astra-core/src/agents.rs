//! Coding agents (Claude Code and friends): their sessions, what each one is
//! doing, and the permission request waiting for a human.
//!
//! The rules live in the core so they run, and are tested, without any UI: the
//! app feeds hook events in and acts on the [`Outcome`]s.
//!
//! Steps are kept structured (tool + detail), never as finished sentences: the
//! UI words them in the user's language.

use serde::Serialize;
use serde_json::{json, Value};

pub use crate::diff::FileChange;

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
/// Agents whose permission requests ASTRA can answer (same protocol as Claude Code).
const APPROVES: &[&str] = &["codex"];
/// A question (AskUserQuestion) is answered within this long or not at all (the
/// relay gives up at 125 s).
pub const QUESTION_TIMEOUT_MS: i64 = 123_000;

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
    /// The relay is waiting for answers to an AskUserQuestion (`--ask`).
    pub question: bool,
    /// The agent only reports tools once they ran (Cursor): the step is
    /// recorded on PostToolUse.
    pub step_on_post: bool,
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
    /// That shell and its ancestors, nearest first, as (pid, start time) taken
    /// when the event was sent: the shell is gone by the time the user asks for
    /// the terminal, and a pid alone may since belong to another process.
    #[serde(skip)]
    pub ancestors: Vec<(u32, u64)>,
    /// The terminal's window as the relay saw it: (window, its process, that
    /// process's start time).
    #[serde(skip)]
    pub console: Option<(u64, u32, u64)>,
}

/// At most this many ancestors are kept (the relay sends 12).
const MAX_ANCESTORS: usize = 16;

fn ancestors(v: &Value) -> Vec<(u32, u64)> {
    v.get("relay_ancestors")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let pid = u32::try_from(a.get(0)?.as_u64()?).ok()?;
            Some((pid, a.get(1)?.as_u64()?))
        })
        .take(MAX_ANCESTORS)
        .collect()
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
        let agent = text(v, "astra_agent").and_then(|a| valid_agent(&a));
        let mut ev = HookEvent {
            name: text(v, "hook_event_name")?,
            // Cursor names its sessions conversations.
            session_id: text(v, "session_id")
                .or_else(|| text(v, "conversation_id"))
                .unwrap_or_default(),
            cwd: text(v, "cwd")
                .or_else(|| {
                    v.get("workspace_roots")
                        .and_then(|r| r.get(0))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_default(),
            prompt: text(v, "prompt"),
            // Stop carries the last answer in newer Claude Code versions.
            message: text(v, "message").or_else(|| text(v, "last_assistant_message")),
            tool_name: text(v, "tool_name"),
            tool_input: v.get("tool_input").cloned().unwrap_or(Value::Null),
            request_id: text(v, "request_id"),
            agent,
            terminal: Terminal {
                program: text(v, "term_program").unwrap_or_default(),
                windows_terminal: text(v, "wt_session").is_some(),
                vscode_pid: text(v, "vscode_pid").and_then(|p| p.parse().ok()),
                relay_ppid: v
                    .get("relay_ppid")
                    .and_then(Value::as_u64)
                    .and_then(|p| u32::try_from(p).ok()),
                ancestors: ancestors(v),
                console: v.get("relay_console").and_then(|c| {
                    let pid = u32::try_from(c.get(1)?.as_u64()?).ok()?;
                    Some((c.get(0)?.as_u64()?, pid, c.get(2)?.as_u64()?))
                }),
            },
            truncated: v.get("astra_truncated").and_then(Value::as_bool).unwrap_or(false),
            question: text(v, "astra_kind").as_deref() == Some("question"),
            step_on_post: false,
        };
        if ev.agent.as_deref() == Some("cursor") {
            ev.translate_cursor(v)?;
        }
        Some(ev)
    }

    /// Cursor's hooks (https://cursor.com/docs/agent/hooks) in Claude Code's terms.
    fn translate_cursor(&mut self, v: &Value) -> Option<()> {
        let name = match self.name.as_str() {
            "sessionStart" => "SessionStart",
            "sessionEnd" => "SessionEnd",
            "beforeSubmitPrompt" => "UserPromptSubmit",
            "postToolUse" => {
                self.step_on_post = true;
                "PostToolUse"
            }
            "postToolUseFailure" => {
                self.message = text(v, "error_message");
                "PostToolUseFailure"
            }
            "afterFileEdit" => {
                self.step_on_post = true;
                self.tool_name = Some("Edit".into());
                self.tool_input = json!({
                    "file_path": v.get("file_path").cloned().unwrap_or(Value::Null),
                    "edits": v.get("edits").cloned().unwrap_or(Value::Null),
                });
                "PostToolUse"
            }
            "afterAgentResponse" => {
                self.message = text(v, "text");
                "AgentMessage"
            }
            "subagentStop" => "SubagentStop",
            "stop" => match text(v, "status").as_deref() {
                Some("error") => "StopFailure",
                _ => "Stop",
            },
            _ => return None,
        };
        self.name = name.to_string();
        Some(())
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
    /// What the step changed in a file: +N −M and the lines (live diff).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<FileChange>,
}

/// What the current turn has changed so far (reset with each prompt).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditTotals {
    pub files: u32,
    pub added: u32,
    pub removed: u32,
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
    pub edits: EditTotals,
    /// Files changed this turn (to count each once).
    #[serde(skip)]
    pub touched: Vec<String>,
}

/// The permission request on screen. Only one at a time.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub request_id: String,
    pub session_id: String,
    pub agent: String,
    pub project: String,
    pub tool: String,
    /// What exactly is being allowed: the command, the file, the URL…
    pub target: String,
    /// The target is not complete (too long to forward): answer in the terminal.
    pub truncated: bool,
    /// What the agent says it is for (Bash's and Task's `description`):
    /// "Reinstalar dependencias". Shown as the agent's words, never instead
    /// of the target.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// "Allow always" can be offered: Claude Code asking to run one whole,
    /// single-line command (`allows_always`).
    pub always: bool,
    pub received_at_ms: i64,
}

/// Whether "Allow always" fits: Claude Code (its hook can add the rule to
/// the project's `.claude/settings.local.json`), a Bash command shown whole,
/// on one line, of a sane length — the rule is that exact command, nothing
/// wider. Anything else is answered once.
pub fn allows_always(agent: &str, tool: &str, target: &str, truncated: bool) -> bool {
    agent == CLAUDE
        && tool == "Bash"
        && !truncated
        && !target.trim().is_empty()
        && target.len() <= 500
        && !target.contains(['\n', '\r', '\0'])
}

/// One of an AskUserQuestion's questions.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionItem {
    pub question: String,
    /// A short label (at most 12 characters).
    pub header: String,
    pub options: Vec<QuestionOption>,
    pub multi_select: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionOption {
    pub label: String,
    pub description: String,
}

/// Claude's multiple-choice questions, waiting for answers. Only one at a time.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub request_id: String,
    pub session_id: String,
    pub agent: String,
    pub project: String,
    pub questions: Vec<QuestionItem>,
    pub received_at_ms: i64,
}

impl Question {
    /// The tool's input, if it is a well-formed AskUserQuestion (1–4 questions,
    /// 2–4 options each); anything else is left to the terminal.
    pub fn parse(input: &Value) -> Option<Vec<QuestionItem>> {
        let raw = input.get("questions")?.as_array()?;
        if raw.is_empty() || raw.len() > 4 {
            return None;
        }
        raw.iter()
            .map(|q| {
                let question = text(q, "question")?;
                let options = q.get("options")?.as_array()?;
                if options.len() < 2 || options.len() > 4 {
                    return None;
                }
                let options = options
                    .iter()
                    .map(|o| {
                        Some(QuestionOption {
                            label: text(o, "label")?,
                            description: text(o, "description").unwrap_or_default(),
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(QuestionItem {
                    question,
                    header: text(q, "header").unwrap_or_default().chars().take(12).collect(),
                    options,
                    multi_select: q.get("multiSelect").and_then(Value::as_bool).unwrap_or(false),
                })
            })
            .collect()
    }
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
    pub question: Option<Question>,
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

/// What the agent says a request is for: the tool input's `description`
/// (Claude Code's Bash and Task write one), trimmed, on one line, at most
/// 160 characters; None when it says nothing or only repeats the target.
pub fn approval_purpose(input: &Value, target: &str) -> Option<String> {
    let d = input.get("description").and_then(Value::as_str)?;
    let one: String = d.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.is_empty() || one == target.trim() {
        return None;
    }
    Some(if one.chars().count() > 160 {
        format!("{}…", one.chars().take(159).collect::<String>().trim_end())
    } else {
        one
    })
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
        match (&ev.agent, ev.session_id.is_empty()) {
            (Some(a), false) => format!("{a}:{}", ev.session_id),
            (Some(a), true) => format!("agent:{a}"),
            (None, false) => ev.session_id.clone(),
            (None, true) => "claude".into(),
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
                    edits: EditTotals::default(),
                    touched: Vec::new(),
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

    /// Records what a tool changed: on the step that announced it if there is
    /// one, else as a new step; the turn's totals count each file once.
    fn record_changes(s: &mut Session, tool: &str, detail: &str, changes: Vec<FileChange>) {
        for change in changes {
            s.edits.added += change.added;
            s.edits.removed += change.removed;
            if !s.touched.contains(&change.path) {
                s.touched.push(change.path.clone());
                s.edits.files += 1;
            }
            let waiting = s
                .steps
                .iter_mut()
                .rev()
                .take(4)
                .find(|st| st.kind == StepKind::Tool && st.change.is_none() && st.detail == change.file);
            match waiting {
                Some(st) => st.change = Some(change),
                None => Self::push_step(
                    s,
                    Step {
                        kind: StepKind::Tool,
                        tool: Some(tool.to_string()),
                        detail: if detail.is_empty() {
                            change.file.clone()
                        } else {
                            detail.to_string()
                        },
                        change: Some(change),
                    },
                ),
            }
        }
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
        // A permission or a question of this session is on screen: tool events
        // around it (parallel tools, the generic hook that fires next to the
        // question's own) must not make it look merely busy.
        let waiting = {
            let id = Self::session_id(ev);
            self.approval.as_ref().is_some_and(|a| a.session_id == id)
                || self.question.as_ref().is_some_and(|q| q.session_id == id)
        };
        let busy = |state: AgentState| if waiting { state } else { AgentState::Working };
        match ev.name.as_str() {
            "SessionStart" => {
                self.upsert(ev, now);
            }
            "UserPromptSubmit" => {
                let s = self.upsert(ev, now);
                s.state = AgentState::Thinking;
                s.edits = EditTotals::default();
                s.touched.clear();
                let asked = ev.prompt.as_deref().or(ev.message.as_deref()).unwrap_or_default();
                if !asked.trim().is_empty() {
                    Self::push_step(
                        s,
                        Step {
                            kind: StepKind::Prompt,
                            tool: None,
                            detail: shorten(asked, 120),
                            change: None,
                        },
                    );
                }
            }
            "PreToolUse" if ev.question => return self.ask(ev, now),
            "PreToolUse" => {
                let s = self.upsert(ev, now);
                s.state = busy(s.state);
                Self::push_step(
                    s,
                    Step {
                        kind: StepKind::Tool,
                        tool: Some(ev.tool_name.clone().unwrap_or_else(|| "Tool".into())),
                        detail: step_detail(&ev.tool_input),
                        change: None,
                    },
                );
            }
            "PostToolUse" => {
                let tool = ev.tool_name.clone().unwrap_or_else(|| "Tool".into());
                let changes = crate::diff::changes(&tool, &ev.tool_input, ev.truncated);
                let detail = step_detail(&ev.tool_input);
                let s = self.upsert(ev, now);
                s.state = busy(s.state);
                if ev.step_on_post && changes.is_empty() {
                    // Cursor reports a tool once it ran; an edit it reports twice
                    // (postToolUse and afterFileEdit) is one step.
                    let repeat = s.steps.last().is_some_and(|l| l.change.is_some() && l.detail == detail);
                    if !repeat {
                        Self::push_step(
                            s,
                            Step {
                                kind: StepKind::Tool,
                                tool: Some(tool.clone()),
                                detail: detail.clone(),
                                change: None,
                            },
                        );
                    }
                }
                Self::record_changes(s, &tool, &detail, changes);
            }
            "AgentMessage" => {
                let s = self.upsert(ev, now);
                if let Some(m) = ev.message.as_deref().filter(|m| !m.trim().is_empty()) {
                    Self::push_step(
                        s,
                        Step {
                            kind: StepKind::Note,
                            tool: None,
                            detail: shorten(m, 160),
                            change: None,
                        },
                    );
                }
            }
            "PostToolUseFailure" => {
                let s = self.upsert(ev, now);
                s.state = busy(s.state);
                Self::push_step(
                    s,
                    Step {
                        kind: StepKind::Failure,
                        tool: ev.tool_name.clone(),
                        detail: step_detail(&ev.tool_input),
                        change: None,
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
                            change: None,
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
                            change: None,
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
                            change: None,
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
                if self.question.as_ref().is_some_and(|q| q.session_id == id) {
                    self.question = None;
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
                        change: None,
                    },
                );
            }
            "PermissionRequest" => {
                let Some(request_id) = ev.request_id.clone() else {
                    return Outcome::default();
                };
                // Only agents that speak Claude Code's protocol get a card (and it
                // says which agent asks). The rest: back to their terminal at once.
                if ev.agent.as_deref().is_some_and(|a| !APPROVES.contains(&a)) {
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
                let agent = ev.agent.clone().unwrap_or_else(|| CLAUDE.into());
                let target = approval_target(&ev.tool_input);
                self.approval = Some(Approval {
                    request_id,
                    session_id,
                    always: allows_always(&agent, &tool, &target, ev.truncated),
                    agent,
                    project,
                    purpose: approval_purpose(&ev.tool_input, &target),
                    target,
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

    /// An AskUserQuestion waiting for answers from the drop.
    fn ask(&mut self, ev: &HookEvent, now: i64) -> Outcome {
        let Some(request_id) = ev.request_id.clone() else {
            return Outcome::default();
        };
        let decline = Outcome {
            decline: Some(request_id.clone()),
            ..Outcome::default()
        };
        // A question cut short, malformed, or arriving while another waits: the
        // terminal asks it instead.
        let Some(questions) = Question::parse(&ev.tool_input).filter(|_| !ev.truncated) else {
            return decline;
        };
        if self.question.is_some() {
            return decline;
        }
        let s = self.upsert(ev, now);
        s.state = AgentState::Question;
        let (session_id, project) = (s.id.clone(), s.project.clone());
        self.question = Some(Question {
            request_id,
            session_id,
            agent: ev.agent.clone().unwrap_or_else(|| CLAUDE.into()),
            project,
            questions,
            received_at_ms: now,
        });
        Outcome {
            changed: true,
            alert: Some(Alert::Question),
            decline: None,
        }
    }

    /// The question was answered (here or in the terminal) or timed out.
    pub fn settle_question(&mut self, request_id: &str, now: i64) -> bool {
        let Some(q) = self.question.as_ref().filter(|q| q.request_id == request_id) else {
            return false;
        };
        let session_id = q.session_id.clone();
        self.question = None;
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == session_id) {
            if s.state == AgentState::Question {
                s.state = AgentState::Working;
            }
            s.updated_at_ms = now;
        }
        true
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
        // The clock went back (a sync, a time zone fix): times "in the future"
        // become now, so nothing waits an hour to time out.
        if let Some(a) = self.approval.as_mut() {
            a.received_at_ms = a.received_at_ms.min(now);
        }
        if let Some(q) = self.question.as_mut() {
            q.received_at_ms = q.received_at_ms.min(now);
        }
        for s in &mut self.sessions {
            s.updated_at_ms = s.updated_at_ms.min(now);
        }
        if let Some(a) = &self.approval {
            if now - a.received_at_ms >= APPROVAL_TIMEOUT_MS {
                let id = a.request_id.clone();
                changed |= self.settle(&id, now);
            }
        }
        if let Some(q) = &self.question {
            if now - q.received_at_ms >= QUESTION_TIMEOUT_MS {
                let id = q.request_id.clone();
                changed |= self.settle_question(&id, now);
            }
        }
        let pending = self.approval.as_ref().map(|a| a.session_id.clone());
        let asking = self.question.as_ref().map(|q| q.session_id.clone());
        for s in &mut self.sessions {
            let quiet = now - s.updated_at_ms;
            let done = matches!(s.state, AgentState::Finished | AgentState::Error) && quiet >= FINISHED_LINGER_MS;
            let stale = !matches!(s.state, AgentState::Idle | AgentState::Finished | AgentState::Error)
                && quiet >= STALE_AFTER_MS
                && pending.as_deref() != Some(s.id.as_str())
                && asking.as_deref() != Some(s.id.as_str());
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
        let question = self.question.as_ref().map(|q| q.received_at_ms + QUESTION_TIMEOUT_MS);
        // Every deadline here is one `tick` acts on, so a deadline is never
        // returned twice (a past one that `tick` ignored would spin the caller).
        let pending = self.approval.as_ref().map(|a| a.session_id.as_str());
        let asking = self.question.as_ref().map(|q| q.session_id.as_str());
        let sessions = self.sessions.iter().filter_map(move |s| match s.state {
            AgentState::Finished | AgentState::Error => Some(s.updated_at_ms + FINISHED_LINGER_MS),
            AgentState::Idle => Some(s.updated_at_ms + FORGET_AFTER_MS),
            _ if pending == Some(s.id.as_str()) || asking == Some(s.id.as_str()) => None,
            _ => Some(s.updated_at_ms + STALE_AFTER_MS),
        });
        approval.into_iter().chain(question).chain(sessions).min()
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
            || self.question.is_some()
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
    fn allow_always_only_for_one_whole_command_of_claude_code() {
        assert!(allows_always(CLAUDE, "Bash", "npm test", false));
        assert!(!allows_always(CLAUDE, "Bash", "npm test", true));
        assert!(!allows_always(CLAUDE, "Write", "src/main.rs", false));
        assert!(!allows_always("cursor", "Bash", "npm test", false));
        assert!(!allows_always(CLAUDE, "Bash", "echo a\nrm -rf x", false));
        assert!(!allows_always(CLAUDE, "Bash", "  ", false));
        assert!(!allows_always(CLAUDE, "Bash", &"x".repeat(600), false));
    }

    #[test]
    fn an_approval_says_what_the_agent_wants_it_for() {
        let mut a = Agents::default();
        let mut r = base("PermissionRequest");
        r["request_id"] = json!("r1");
        r["tool_name"] = json!("Bash");
        r["tool_input"] = json!({ "command": "rm -rf node_modules && npm ci", "description": "  Reinstalar\n dependencias " });
        a.apply(&ev(r), 0, false);
        let ap = a.approval.as_ref().unwrap();
        assert_eq!(ap.target, "rm -rf node_modules && npm ci");
        assert_eq!(ap.purpose.as_deref(), Some("Reinstalar dependencias"));
        // Nothing said, or only the target again: no purpose; a long one is cut.
        assert_eq!(approval_purpose(&json!({ "command": "ls" }), "ls"), None);
        assert_eq!(approval_purpose(&json!({ "command": "ls", "description": "ls" }), "ls"), None);
        let long = approval_purpose(&json!({ "description": "x".repeat(400) }), "").unwrap();
        assert_eq!(long.chars().count(), 160);
        assert!(long.ends_with('…'));
        // The page reads it as `purpose`, and only when there is one.
        let v = serde_json::to_value(ap).unwrap();
        assert_eq!(v["purpose"], "Reinstalar dependencias");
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
    fn tagged_agents_have_their_own_sessions_and_only_codex_gets_a_card() {
        let mut a = Agents::default();
        let mut t = base("PreToolUse");
        t["astra_agent"] = json!("gemini");
        a.apply(&ev(t), 0, false);
        assert_eq!(a.sessions[0].id, "gemini:s1");
        assert_eq!(a.sessions[0].agent, "gemini");
        let mut r = base("PermissionRequest");
        r["astra_agent"] = json!("gemini");
        r["request_id"] = json!("r9");
        assert_eq!(a.apply(&ev(r), 1, false).decline.as_deref(), Some("r9"));
        // Codex speaks Claude Code's protocol: its request gets a card that says so.
        let mut r = base("PermissionRequest");
        r["astra_agent"] = json!("codex");
        r["request_id"] = json!("r10");
        r["tool_name"] = json!("Bash");
        r["tool_input"] = json!({ "command": "cargo test" });
        let out = a.apply(&ev(r), 2, false);
        assert_eq!(out.alert, Some(Alert::Approval));
        let card = a.approval.as_ref().unwrap();
        assert_eq!((card.agent.as_str(), card.session_id.as_str()), ("codex", "codex:s1"));
        // Invalid or reserved tags fall back to Claude Code.
        assert_eq!(valid_agent("claude"), None);
        assert_eq!(valid_agent("Bad Name"), None);
        assert_eq!(valid_agent("my-bot-2").as_deref(), Some("my-bot-2"));
    }

    fn ask_payload(id: &str) -> Value {
        let mut q = base("PreToolUse");
        q["astra_kind"] = json!("question");
        q["request_id"] = json!(id);
        q["tool_name"] = json!("AskUserQuestion");
        q["tool_input"] = json!({ "questions": [
            { "question": "Which database?", "header": "Database long header", "multiSelect": false,
              "options": [{ "label": "Postgres", "description": "Relational" }, { "label": "SQLite" }] }
        ]});
        q
    }

    #[test]
    fn claude_questions_wait_in_the_drop_one_at_a_time() {
        let mut a = Agents::default();
        let out = a.apply(&ev(ask_payload("q1")), 0, false);
        assert_eq!(out.alert, Some(Alert::Question));
        let q = a.question.as_ref().unwrap();
        assert_eq!(q.questions[0].header, "Database lon");
        assert_eq!(q.questions[0].options[1].description, "");
        assert_eq!(a.sessions[0].state, AgentState::Question);
        // A second one goes to the terminal.
        assert_eq!(a.apply(&ev(ask_payload("q2")), 1, false).decline.as_deref(), Some("q2"));
        assert!(a.settle_question("q1", 2));
        assert!(a.question.is_none());
        assert_eq!(a.sessions[0].state, AgentState::Working);
        // Malformed or cut short: the terminal asks.
        let mut bad = ask_payload("q3");
        bad["tool_input"]["questions"][0]["options"] = json!([{ "label": "only one" }]);
        assert_eq!(a.apply(&ev(bad), 3, false).decline.as_deref(), Some("q3"));
        let mut cut = ask_payload("q4");
        cut["astra_truncated"] = json!(true);
        assert_eq!(a.apply(&ev(cut), 4, false).decline.as_deref(), Some("q4"));
        // Unanswered: it goes away on its own.
        a.apply(&ev(ask_payload("q5")), 10, false);
        assert!(!a.tick(10 + QUESTION_TIMEOUT_MS - 1));
        assert!(a.tick(10 + QUESTION_TIMEOUT_MS));
        assert!(a.question.is_none());
    }

    #[test]
    fn edits_show_up_as_live_diffs_with_turn_totals() {
        let mut a = Agents::default();
        let mut pre = base("PreToolUse");
        pre["tool_name"] = json!("Edit");
        pre["tool_input"] = json!({ "file_path": "C:\\dev\\astra\\lib.rs", "old_string": "a", "new_string": "b\nc" });
        a.apply(&ev(pre.clone()), 0, false);
        let mut post = pre.clone();
        post["hook_event_name"] = json!("PostToolUse");
        a.apply(&ev(post.clone()), 1, false);
        let s = &a.sessions[0];
        assert_eq!(s.steps.len(), 1, "the change lands on the step that announced it");
        let change = s.steps[0].change.as_ref().unwrap();
        assert_eq!((change.file.as_str(), change.added, change.removed), ("lib.rs", 2, 1));
        // The same file again: still one file this turn.
        a.apply(&ev(post), 2, false);
        assert_eq!(
            a.sessions[0].edits,
            EditTotals {
                files: 1,
                added: 4,
                removed: 2
            }
        );
        let mut prompt = base("UserPromptSubmit");
        prompt["prompt"] = json!("next");
        a.apply(&ev(prompt), 3, false);
        assert_eq!(a.sessions[0].edits, EditTotals::default());
    }

    #[test]
    fn cursor_hooks_read_as_a_session() {
        let mut a = Agents::default();
        let cursor = |name: &str| json!({ "hook_event_name": name, "conversation_id": "c7", "workspace_roots": ["/home/me/site"], "astra_agent": "cursor" });
        a.apply(&ev(cursor("sessionStart")), 0, false);
        let mut p = cursor("beforeSubmitPrompt");
        p["prompt"] = json!("Fix the header");
        a.apply(&ev(p), 1, false);
        let s = &a.sessions[0];
        assert_eq!(
            (s.id.as_str(), s.project.as_str(), s.state),
            ("cursor:c7", "site", AgentState::Thinking)
        );
        let mut sh = cursor("postToolUse");
        sh["tool_name"] = json!("Shell");
        sh["tool_input"] = json!({ "command": "npm run build" });
        a.apply(&ev(sh), 2, false);
        let mut edit = cursor("afterFileEdit");
        edit["file_path"] = json!("/home/me/site/header.tsx");
        edit["edits"] = json!([{ "old_string": "<h1>", "new_string": "<h1 class=\"t\">" }]);
        a.apply(&ev(edit), 3, false);
        let mut done = cursor("postToolUse");
        done["tool_name"] = json!("Edit");
        done["tool_input"] = json!({ "file_path": "/home/me/site/header.tsx" });
        a.apply(&ev(done), 4, false);
        let steps = &a.sessions[0].steps;
        let tools: Vec<_> = steps.iter().filter(|s| s.kind == StepKind::Tool).collect();
        assert_eq!(tools.len(), 2, "shell + one edit (not reported twice)");
        assert_eq!(tools[1].change.as_ref().unwrap().added, 1);
        let mut said = cursor("afterAgentResponse");
        said["text"] = json!("Done: the header is fixed.");
        a.apply(&ev(said), 5, false);
        let mut stop = cursor("stop");
        stop["status"] = json!("completed");
        assert_eq!(a.apply(&ev(stop), 6, false).alert, Some(Alert::Finished));
        // Cursor events ASTRA does not know are ignored.
        assert!(HookEvent::from_json(&cursor("beforeTabFileRead")).is_none());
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
    fn the_terminal_is_found_through_ancestors_recorded_with_their_start_times() {
        let e = HookEvent::from_json(&json!({
            "hook_event_name": "Stop", "session_id": "s",
            "relay_ppid": 4321,
            "relay_ancestors": [[4321, 133_000_000_000_000_000u64], [77, 132_999_000_000_000_000u64],
                                ["x", 1], [5_000_000_000u64, 1], [12]]
        }))
        .unwrap();
        assert_eq!(e.terminal.relay_ppid, Some(4321));
        // Malformed entries (and a pid that is not a u32) are dropped.
        assert_eq!(
            e.terminal.ancestors,
            vec![(4321, 133_000_000_000_000_000), (77, 132_999_000_000_000_000)]
        );
        let e = HookEvent::from_json(&json!({
            "hook_event_name": "Stop", "relay_console": [131_072u64, 4242, 133_000_000_000_000_000u64]
        }))
        .unwrap();
        assert_eq!(e.terminal.console, Some((131_072, 4242, 133_000_000_000_000_000)));
        // Out of range: no pid rather than a wrong one.
        let e = HookEvent::from_json(&json!({ "hook_event_name": "Stop", "relay_ppid": 5_000_000_000u64 })).unwrap();
        assert_eq!(e.terminal.relay_ppid, None);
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

    #[test]
    fn tool_events_around_a_question_keep_it_asking() {
        let mut a = Agents::default();
        a.apply(
            &ev(json!({"hook_event_name":"SessionStart","session_id":"q1","cwd":"/p"})),
            0,
            false,
        );
        let mut q = ev(
            json!({"hook_event_name":"PreToolUse","session_id":"q1","tool_name":"AskUserQuestion",
            "tool_input":{"questions":[{"question":"Which?","header":"H","multiSelect":false,"options":[{"label":"a"},{"label":"b"}]}]}}),
        );
        q.question = true;
        q.request_id = Some("r1".into());
        a.apply(&q, 1, false);
        assert_eq!(a.sessions[0].state, AgentState::Question);
        // The generic PreToolUse hook for the same call arrives after it.
        a.apply(
            &ev(json!({"hook_event_name":"PreToolUse","session_id":"q1","tool_name":"AskUserQuestion","tool_input":{}})),
            2,
            false,
        );
        a.apply(
            &ev(json!({"hook_event_name":"PostToolUseFailure","session_id":"q1","tool_name":"Bash","tool_input":{}})),
            3,
            false,
        );
        assert_eq!(a.sessions[0].state, AgentState::Question);
    }

    #[test]
    fn a_clock_that_goes_back_does_not_freeze_timeouts() {
        let mut a = Agents::default();
        let mut p =
            ev(json!({"hook_event_name":"PermissionRequest","session_id":"c1","tool_name":"Bash","tool_input":{"command":"ls"}}));
        p.request_id = Some("r9".into());
        let start = 10_000_000;
        a.apply(&p, start, false);
        assert!(a.approval.is_some());
        // An hour back, then the usual timeout passes: it times out.
        let back = start - 3_600_000;
        a.tick(back);
        a.tick(back + APPROVAL_TIMEOUT_MS + 1);
        assert!(a.approval.is_none());
    }
}
