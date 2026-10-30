//! The chat as the user sees it, kept between sessions: what is on screen
//! (the transcript), the conversation the AI is sent, and when it was last
//! used. It is forgotten when the user ends it or after the minutes they chose
//! without a question or an answer (Settings › AI).

use serde::{Deserialize, Serialize};

use crate::actions::{ActionView, Status as ActionStatus};
use crate::ai::Conversation;

pub const SCHEMA_VERSION: u32 = 1;
/// Lines kept on screen (and on disk); older ones go first.
const MAX_LINES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Streaming,
    Searching,
    Done,
    Error,
}

/// A file sent with a question, as shown: its name, what it is, and a small
/// picture of an image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chip {
    pub name: String,
    /// `image`, `pdf`, `text`, `screen` or `other`.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

/// An AI that could not answer, and why ("billing"…).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Switch {
    pub from: String,
    pub reason: String,
}

/// One message on screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub role: Role,
    pub text: String,
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub switched: Vec<Switch>,
    #[serde(default)]
    pub cut: bool,
    /// The names of the files sent with a question (never their paths).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// The same files as shown (kind, small picture).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attached: Vec<Chip>,
    /// A question about text selected in another app: the start of that
    /// text, as shown above the question (the whole of it went to the AI).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    /// The selection that question is about (its id in the app), while ASTRA
    /// runs: the answer may be pasted back over it. Never kept on disk.
    #[serde(skip)]
    pub about: Option<u64>,
    /// What the AI did on the computer while answering.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ActionView>,
    /// The model answering cannot use ASTRA's actions.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_actions: bool,
}

impl Line {
    fn new(role: Role, text: &str, status: Status) -> Line {
        Line {
            role,
            text: text.to_string(),
            status,
            error: None,
            provider: None,
            model: None,
            switched: Vec::new(),
            cut: false,
            files: Vec::new(),
            attached: Vec::new(),
            quote: None,
            about: None,
            actions: Vec::new(),
            no_actions: false,
        }
    }

    /// The reply as it was before it started (to be written again).
    fn restart(&mut self) {
        let fresh = Line::new(Role::Assistant, "", Status::Streaming);
        *self = fresh;
    }
}

/// What is on screen, following the streamed reply of one turn at a time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transcript {
    lines: Vec<Line>,
    /// The turn the last (assistant) line belongs to; events of any other
    /// turn are late ones from an answer already stopped.
    #[serde(skip)]
    turn: u64,
}

impl Transcript {
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.turn = 0;
    }

    /// A question, and the reply that starts.
    pub fn ask(&mut self, turn: u64, text: &str, files: Vec<Chip>) {
        let mut q = Line::new(Role::User, text, Status::Done);
        q.files = files.iter().map(|f| f.name.clone()).collect();
        q.attached = files;
        self.lines.push(q);
        self.lines.push(Line::new(Role::Assistant, "", Status::Streaming));
        self.turn = turn;
        let extra = self.lines.len().saturating_sub(MAX_LINES);
        // Whole exchanges go: never a reply without its question.
        self.lines.drain(..extra + extra % 2);
    }

    /// A question about selected text (`quote`: its start, as shown; `about`:
    /// the selection's id), and the reply that starts.
    pub fn ask_about(&mut self, turn: u64, text: &str, quote: &str, about: u64) {
        self.ask(turn, text, Vec::new());
        let n = self.lines.len();
        self.lines[n - 2].quote = Some(quote.to_string());
        self.lines[n - 2].about = Some(about);
    }

    /// The finished answer to the last question, when that question was about
    /// selection `about`: what may be pasted back over it (nothing the page
    /// names).
    pub fn answer_about(&self, about: u64) -> Option<&str> {
        let [.., question, answer] = self.lines.as_slice() else {
            return None;
        };
        (question.role == Role::User
            && question.about == Some(about)
            && answer.role == Role::Assistant
            && answer.status == Status::Done
            && !answer.text.trim().is_empty())
        .then_some(answer.text.as_str())
    }

    /// The last question is about selected text: its answer uses no action
    /// and no web search, whatever that text says (asked again or edited too).
    pub fn last_is_about_selection(&self) -> bool {
        self.lines
            .iter()
            .rev()
            .find(|l| l.role == Role::User)
            .is_some_and(|l| l.quote.is_some())
    }

    /// The reply being written, if `turn` is its turn (0: whichever it is).
    fn reply(&mut self, turn: u64) -> Option<&mut Line> {
        if turn != 0 && turn != self.turn {
            return None;
        }
        self.lines.last_mut().filter(|l| l.role == Role::Assistant)
    }

    pub fn provider(&mut self, turn: u64, provider: &str, model: &str) {
        if let Some(l) = self.reply(turn) {
            l.provider = Some(provider.to_string());
            l.model = Some(model.to_string());
        }
    }

    pub fn switched(&mut self, turn: u64, from: &str, reason: &str) {
        if let Some(l) = self.reply(turn) {
            l.switched.push(Switch {
                from: from.to_string(),
                reason: reason.to_string(),
            });
        }
    }

    pub fn delta(&mut self, turn: u64, text: &str) {
        if let Some(l) = self.reply(turn) {
            l.text.push_str(text);
            l.status = Status::Streaming;
        }
    }

    pub fn searching(&mut self, turn: u64) {
        if let Some(l) = self.reply(turn) {
            l.status = Status::Searching;
        }
    }

    pub fn done(&mut self, turn: u64, cut: bool) {
        if let Some(l) = self.reply(turn) {
            l.status = Status::Done;
            l.cut = cut;
        }
    }

    pub fn error(&mut self, turn: u64, code: &str) {
        if let Some(l) = self.reply(turn) {
            l.status = Status::Error;
            l.error = Some(code.to_string());
        }
    }

    /// An action the reply did (or wants to do), new or changed. A new one
    /// sits where the reply's text has got to.
    pub fn action(&mut self, turn: u64, view: &ActionView) {
        if let Some(l) = self.reply(turn) {
            match l.actions.iter_mut().find(|a| a.id == view.id) {
                Some(a) => {
                    let at = a.at;
                    *a = view.clone();
                    a.at = at;
                }
                None => {
                    let mut v = view.clone();
                    v.at = l.text.encode_utf16().count();
                    l.actions.push(v);
                }
            }
        }
    }

    /// The model answering cannot use actions.
    pub fn no_actions(&mut self, turn: u64) {
        if let Some(l) = self.reply(turn) {
            l.no_actions = true;
        }
    }

    /// The last answer is written again (asked again, maybe of another AI).
    /// False when there is no answered question to ask again.
    pub fn retry(&mut self, turn: u64) -> bool {
        let n = self.lines.len();
        if n < 2 || self.lines[n - 1].role != Role::Assistant || self.lines[n - 2].role != Role::User {
            return false;
        }
        self.lines[n - 1].restart();
        self.turn = turn;
        true
    }

    /// The last question with new words (its files stay), answered again.
    pub fn edit(&mut self, turn: u64, text: &str) -> bool {
        if !self.retry(turn) {
            return false;
        }
        let n = self.lines.len();
        self.lines[n - 2].text = text.to_string();
        true
    }

    /// Nothing is being written any more (read back from disk, or the answer
    /// was stopped): a reply still marked as coming is finished as it is.
    pub fn settle(&mut self) {
        for l in &mut self.lines {
            if matches!(l.status, Status::Streaming | Status::Searching) {
                l.status = Status::Done;
            }
            // Nobody can answer a card any more, and nothing is running.
            for a in &mut l.actions {
                match a.status {
                    ActionStatus::Ask => a.status = ActionStatus::Denied,
                    ActionStatus::Running => {
                        a.status = ActionStatus::Failed;
                        a.error.get_or_insert_with(|| "stopped".into());
                    }
                    _ => {}
                }
            }
        }
    }
}

/// The chat as written to disk.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SavedChat {
    pub schema_version: u32,
    /// Unix seconds of the last question or answer.
    pub last_active: u64,
    pub conversation: Conversation,
    pub transcript: Transcript,
}

impl SavedChat {
    pub fn is_empty(&self) -> bool {
        self.conversation.is_empty() && self.transcript.is_empty()
    }
}

/// Has a chat last used at `last_active` been left alone too long? `keep`
/// minutes; 0 keeps it until the user ends it.
pub fn expired(last_active: u64, now: u64, keep: u32) -> bool {
    keep > 0 && now.saturating_sub(last_active) >= u64::from(keep) * 60
}

/// Seconds until it expires (None: never).
pub fn remaining(last_active: u64, now: u64, keep: u32) -> Option<u64> {
    (keep > 0).then(|| (last_active + u64::from(keep) * 60).saturating_sub(now))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_transcript_follows_its_own_turn_only() {
        let mut t = Transcript::default();
        t.ask(
            7,
            "hola",
            vec![Chip {
                name: "nota.md".into(),
                kind: "text".into(),
                preview: None,
            }],
        );
        t.provider(7, "anthropic", "claude-opus-5-5");
        t.delta(7, "Ho");
        t.delta(6, "late");
        t.delta(7, "la");
        t.switched(7, "openai", "billing");
        t.done(0, true);
        let l = t.lines();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].files, vec!["nota.md".to_string()]);
        assert_eq!(l[1].text, "Hola");
        assert_eq!(l[1].status, Status::Done);
        assert!(l[1].cut);
        assert_eq!(l[1].switched[0].reason, "billing");
        t.ask(8, "¿y?", vec![]);
        t.error(8, "network");
        assert_eq!(t.lines()[3].error.as_deref(), Some("network"));
    }

    #[test]
    fn a_long_chat_drops_whole_exchanges_and_survives_the_disk() {
        let mut t = Transcript::default();
        for i in 0..150 {
            t.ask(i + 1, &format!("q{i}"), vec![]);
            t.done(i + 1, false);
        }
        assert_eq!(t.lines().len(), MAX_LINES);
        assert_eq!(t.lines()[0].role, Role::User);
        assert_eq!(t.lines()[0].text, "q50");
        t.ask(999, "half", vec![]);
        t.delta(999, "wri");
        let saved = SavedChat {
            schema_version: SCHEMA_VERSION,
            last_active: 1,
            conversation: Conversation::default(),
            transcript: t,
        };
        let json = serde_json::to_string(&saved).unwrap();
        let mut back: SavedChat = serde_json::from_str(&json).unwrap();
        back.transcript.settle();
        let last = back.transcript.lines().last().unwrap();
        assert_eq!((last.text.as_str(), last.status), ("wri", Status::Done));
        // A late event after a restart belongs to no turn.
        back.transcript.delta(999, "x");
        assert_eq!(back.transcript.lines().last().unwrap().text, "wri");
    }

    #[test]
    fn a_chat_expires_after_the_chosen_minutes_or_never() {
        assert!(!expired(1000, 1000 + 29 * 60, 30));
        assert!(expired(1000, 1000 + 30 * 60, 30));
        assert!(!expired(1000, u64::MAX, 0));
        assert_eq!(remaining(1000, 1060, 30), Some(29 * 60));
        assert_eq!(remaining(1000, 99_999, 30), Some(0));
        assert_eq!(remaining(1000, 1060, 0), None);
        // A file from a newer ASTRA or a hand edit still reads.
        let s: SavedChat = serde_json::from_str(r#"{"lastActive":5,"future":true}"#).unwrap();
        assert!(s.is_empty());
    }

    #[test]
    fn actions_sit_where_they_happened_and_answers_can_be_written_again() {
        use crate::actions::{ActionKind, ActionView, Status as A};
        let view = |id: &str, status: A| ActionView {
            id: id.into(),
            kind: ActionKind::OpenApp,
            status,
            label: "Spotify".into(),
            detail: None,
            variant: None,
            error: None,
            icon: None,
            found: Vec::new(),
            at: 0,
            provider: None,
        };
        let mut t = Transcript::default();
        t.ask(1, "abre spotify", vec![]);
        t.delta(1, "Voy ñ.");
        t.action(1, &view("a", A::Ask));
        t.action(1, &view("a", A::Done));
        t.delta(1, " Listo.");
        let l = &t.lines()[1];
        assert_eq!(l.actions.len(), 1);
        assert_eq!(l.actions[0].status, A::Done);
        // UTF-16 units, as the page counts them.
        assert_eq!(l.actions[0].at, "Voy ñ.".encode_utf16().count());
        t.no_actions(1);
        t.done(1, false);
        assert!(t.retry(2));
        let l = &t.lines()[1];
        assert!(l.text.is_empty() && l.actions.is_empty() && !l.no_actions);
        assert_eq!(l.status, Status::Streaming);
        // Late events of the old turn are ignored.
        t.delta(1, "x");
        assert!(t.lines()[1].text.is_empty());
        assert!(t.edit(3, "abre steam"));
        assert_eq!(t.lines()[0].text, "abre steam");
        // A card nobody answered after a restart is a "no".
        t.action(3, &view("b", A::Ask));
        t.settle();
        assert_eq!(t.lines()[1].actions[0].status, A::Denied);
        assert!(!Transcript::default().retry(1));
    }

    #[test]
    fn a_question_about_selected_text_shows_it_and_stays_one_through_edits() {
        let mut t = Transcript::default();
        t.ask(1, "hola", vec![]);
        t.done(1, false);
        assert!(!t.last_is_about_selection());
        t.ask_about(2, "Resume este texto.", "El informe trimestral muestra…", 9);
        assert_eq!(t.answer_about(9), None);
        t.delta(2, "Ventas al alza.");
        // Still being written: nothing to paste yet.
        assert_eq!(t.answer_about(9), None);
        assert_eq!(t.lines()[2].quote.as_deref(), Some("El informe trimestral muestra…"));
        assert!(t.lines()[3].quote.is_none());
        assert!(t.last_is_about_selection());
        t.done(2, false);
        assert_eq!(t.answer_about(9), Some("Ventas al alza."));
        // Only the selection it is about.
        assert_eq!(t.answer_about(8), None);
        // Asked again or with other words: still about the same text.
        assert!(t.edit(3, "Tradúcelo."));
        assert!(t.last_is_about_selection());
        assert_eq!(t.lines()[2].quote.as_deref(), Some("El informe trimestral muestra…"));
        // Read back from disk the same; an older file without it reads too.
        let back: Line = serde_json::from_str(&serde_json::to_string(&t.lines()[2]).unwrap()).unwrap();
        assert_eq!(back.quote, t.lines()[2].quote);
        // Which selection it was about is not kept: after a restart nothing pastes back.
        assert_eq!(back.about, None);
        let old: Line = serde_json::from_str(r#"{"role":"user","text":"x","status":"done"}"#).unwrap();
        assert!(old.quote.is_none());
        t.ask(4, "otra cosa", vec![]);
        assert!(!t.last_is_about_selection());
        assert_eq!(t.answer_about(9), None);
    }
}
