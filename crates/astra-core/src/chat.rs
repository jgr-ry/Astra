//! The chat as the user sees it, kept between sessions: what is on screen
//! (the transcript), the conversation the AI is sent, and when it was last
//! used. It is forgotten when the user ends it or after the minutes they chose
//! without a question or an answer (Settings › AI).

use serde::{Deserialize, Serialize};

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
        }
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
    pub fn ask(&mut self, turn: u64, text: &str, files: Vec<String>) {
        let mut q = Line::new(Role::User, text, Status::Done);
        q.files = files;
        self.lines.push(q);
        self.lines.push(Line::new(Role::Assistant, "", Status::Streaming));
        self.turn = turn;
        let extra = self.lines.len().saturating_sub(MAX_LINES);
        // Whole exchanges go: never a reply without its question.
        self.lines.drain(..extra + extra % 2);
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

    /// Nothing is being written any more (read back from disk, or the answer
    /// was stopped): a reply still marked as coming is finished as it is.
    pub fn settle(&mut self) {
        for l in &mut self.lines {
            if matches!(l.status, Status::Streaming | Status::Searching) {
                l.status = Status::Done;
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
        t.ask(7, "hola", vec!["nota.md".into()]);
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
}
