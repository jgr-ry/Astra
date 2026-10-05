//! Talking to an AI provider: the conversation, the request body and the
//! streamed reply. Pure (no network here): the app sends the bytes and feeds
//! the response stream back through [`SseParser`].
//!
//! The Anthropic Messages API shape follows the official documentation
//! (https://platform.claude.com/docs). File blocks (PDF as `document`, images
//! as `image`, text inline) follow Coucou's `claude.rs` (MIT, © 2026 Louis Raillé).

use std::path::Path;

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const ANTHROPIC_ENDPOINT: &str = "https://api.anthropic.com/v1/messages";
pub const ANTHROPIC_VERSION: &str = "2023-06-01";
/// The Credential Manager name of the Anthropic API key.
pub const ANTHROPIC_KEY: &str = "anthropic-api-key";
/// Text files larger than this are not inlined.
const MAX_INLINE_TEXT: u64 = 200_000;
/// Images and PDFs larger than this are refused (the API's own limits are near).
const MAX_BINARY: u64 = 20 * 1024 * 1024;
const MAX_TOKENS: u32 = 4096;
/// Messages sent back as context; older ones are left out (with their
/// attachments) so a long conversation never outgrows the request.
const MAX_HISTORY: usize = 16;

/// Models offered in Settings; the first is the default.
pub const MODELS: &[(&str, &str)] = &[
    ("claude-opus-5-5", "Claude Opus 5.5"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5"),
    ("claude-haiku-4-5-20251001", "Claude Haiku 4.5"),
];

pub const SYSTEM_PROMPT: &str =
    "You are ASTRA's assistant. You live in a small black panel at the top of the user's Windows screen. \
Answer in the user's language. Be direct and brief by default: a few short paragraphs at most, because the panel is small; \
go longer only when the user asks for detail. Write plain text: no headings, no bold, no tables. \
Short lists may use '•'. Code goes in plain lines.";

/// Something attached to the first message of a conversation.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ChatContext {
    File { path: String },
}

/// The conversation so far, in the provider's message format.
#[derive(Debug, Clone, Default)]
pub struct Conversation {
    messages: Vec<Value>,
}

impl Conversation {
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    pub fn clear(&mut self) {
        self.messages.clear();
    }

    /// Adds the user's turn; the context rides with the first message only.
    pub fn push_user(&mut self, text: &str, context: Option<&ChatContext>) -> Result<(), String> {
        let mut content: Vec<Value> = Vec::new();
        if self.messages.is_empty() {
            if let Some(ChatContext::File { path }) = context {
                content.extend(file_blocks(Path::new(path))?);
            }
        }
        content.push(json!({ "type": "text", "text": text }));
        self.messages.push(json!({ "role": "user", "content": content }));
        Ok(())
    }

    /// Keeps the reply (its text) so the next turn has the context.
    pub fn push_assistant(&mut self, text: &str) {
        self.messages.push(json!({ "role": "assistant", "content": text }));
    }

    /// Takes back the last user turn (the request failed or was cancelled).
    pub fn pop_user(&mut self) {
        if self.messages.last().and_then(|m| m.get("role")).and_then(Value::as_str) == Some("user") {
            self.messages.pop();
        }
    }

    /// The messages worth sending: the last MAX_HISTORY, starting with a user turn.
    pub fn recent_messages(&self) -> &[Value] {
        self.recent()
    }

    fn recent(&self) -> &[Value] {
        let mut start = self.messages.len().saturating_sub(MAX_HISTORY);
        while start < self.messages.len() && self.messages[start].get("role").and_then(Value::as_str) != Some("user") {
            start += 1;
        }
        &self.messages[start..]
    }

    pub fn request(&self, model: &str, web_search: bool) -> Value {
        let mut body = json!({
            "model": model,
            "max_tokens": MAX_TOKENS,
            "system": SYSTEM_PROMPT,
            "stream": true,
            "messages": self.recent(),
        });
        if web_search {
            body["tools"] = json!([{ "type": "web_search_20250305", "name": "web_search", "max_uses": 5 }]);
        }
        body
    }
}

/// PDF → `document`, image → `image`, text/code → inline text.
pub fn file_blocks(path: &Path) -> Result<Vec<Value>, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let len = std::fs::metadata(path).map_err(|_| "unreadable".to_string())?.len();
    let binary = match ext.as_str() {
        "pdf" => Some(("document", "application/pdf")),
        "jpg" | "jpeg" => Some(("image", "image/jpeg")),
        "png" => Some(("image", "image/png")),
        "gif" => Some(("image", "image/gif")),
        "webp" => Some(("image", "image/webp")),
        _ => None,
    };
    let block = match binary {
        Some((kind, media)) => {
            if len > MAX_BINARY {
                return Err("too-large".into());
            }
            let bytes = std::fs::read(path).map_err(|_| "unreadable".to_string())?;
            json!({
                "type": kind,
                "source": { "type": "base64", "media_type": media, "data": base64::engine::general_purpose::STANDARD.encode(bytes) },
            })
        }
        None => {
            if len > MAX_INLINE_TEXT {
                return Err("too-large".into());
            }
            let bytes = std::fs::read(path).map_err(|_| "unreadable".to_string())?;
            let text = String::from_utf8(bytes).map_err(|_| "unsupported".to_string())?;
            json!({ "type": "text", "text": format!("Contents of {name}:\n{text}") })
        }
    };
    Ok(vec![
        block,
        json!({ "type": "text", "text": format!("Attached file: {name}") }),
    ])
}

/// What the stream says.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    /// More answer text.
    Text(String),
    /// The model is searching the web.
    Searching,
    /// The reply is complete; `stop_reason` as the API gives it.
    Done(Option<String>),
    /// The API reported an error mid-stream.
    Error(String),
}

/// Incremental parser for the Messages API's server-sent events.
#[derive(Debug, Default)]
pub struct SseParser {
    buffer: String,
    stop_reason: Option<String>,
}

impl SseParser {
    /// Feeds raw bytes (any chunking); returns the events completed so far.
    pub fn push(&mut self, chunk: &str) -> Vec<StreamEvent> {
        // Normalise line ends over the whole buffer: a chunk may end between \r and \n.
        self.buffer.push_str(chunk);
        if self.buffer.contains('\r') {
            self.buffer = self.buffer.replace("\r\n", "\n");
        }
        let mut out = Vec::new();
        while let Some(end) = self.buffer.find("\n\n") {
            let frame: String = self.buffer.drain(..end + 2).collect();
            let data: String = frame
                .lines()
                .filter_map(|l| l.strip_prefix("data:"))
                .map(str::trim_start)
                .collect::<Vec<_>>()
                .join("\n");
            if data.is_empty() {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(&data) else {
                continue;
            };
            match v.get("type").and_then(Value::as_str).unwrap_or_default() {
                "content_block_delta" => {
                    let delta = &v["delta"];
                    if delta.get("type").and_then(Value::as_str) == Some("text_delta") {
                        if let Some(t) = delta.get("text").and_then(Value::as_str) {
                            out.push(StreamEvent::Text(t.to_string()));
                        }
                    }
                }
                "content_block_start" => {
                    if v["content_block"].get("type").and_then(Value::as_str) == Some("server_tool_use") {
                        out.push(StreamEvent::Searching);
                    }
                }
                "message_delta" => {
                    if let Some(r) = v["delta"].get("stop_reason").and_then(Value::as_str) {
                        self.stop_reason = Some(r.to_string());
                    }
                }
                "message_stop" => out.push(StreamEvent::Done(self.stop_reason.take())),
                "error" => {
                    let msg = v["error"].get("message").and_then(Value::as_str).unwrap_or("error");
                    out.push(StreamEvent::Error(msg.to_string()));
                }
                _ => {}
            }
        }
        out
    }
}

/// The API's own message for a failed request ("invalid x-api-key"…).
/// A failed request as a short code the UI translates (`chat.error.<code>`).
pub fn error_code(status: u16, body: &str) -> &'static str {
    match status {
        401 | 403 => "unauthorized",
        429 => "rateLimited",
        500 | 502 | 503 | 529 => "overloaded",
        400 if body.contains("credit balance") => "billing",
        400 if body.contains("prompt is too long") || body.contains("too long") => "tooLong",
        _ => "api",
    }
}

pub fn error_message(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"].get("message").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| body.chars().take(200).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_split_anywhere_gives_the_same_text() {
        let stream = "event: message_start\ndata: {\"type\":\"message_start\"}\n\n\
event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hola\"}}\n\n\
event: content_block_delta\r\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\", mundo\"}}\r\n\r\n\
event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"}}\n\n\
event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";
        for size in [1, 3, 17, 1000] {
            let mut p = SseParser::default();
            let mut text = String::new();
            let mut done = None;
            let bytes: Vec<char> = stream.chars().collect();
            for chunk in bytes.chunks(size) {
                for e in p.push(&chunk.iter().collect::<String>()) {
                    match e {
                        StreamEvent::Text(t) => text.push_str(&t),
                        StreamEvent::Done(r) => done = Some(r),
                        _ => {}
                    }
                }
            }
            assert_eq!(text, "Hola, mundo");
            assert_eq!(done, Some(Some("end_turn".into())));
        }
    }

    #[test]
    fn searches_and_errors_are_reported() {
        let mut p = SseParser::default();
        let ev = p.push(
            "data: {\"type\":\"content_block_start\",\"content_block\":{\"type\":\"server_tool_use\",\"name\":\"web_search\"}}\n\n\
data: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n",
        );
        assert_eq!(ev, vec![StreamEvent::Searching, StreamEvent::Error("Overloaded".into())]);
    }

    #[test]
    fn the_request_carries_the_conversation() {
        let mut c = Conversation::default();
        c.push_user("hi", None).unwrap();
        c.push_assistant("hello");
        c.push_user("and?", None).unwrap();
        let r = c.request("claude-opus-5-5", true);
        assert_eq!(r["stream"], true);
        assert_eq!(r["messages"].as_array().unwrap().len(), 3);
        assert_eq!(r["tools"][0]["name"], "web_search");
        c.pop_user();
        assert_eq!(c.request("m", false)["messages"].as_array().unwrap().len(), 2);
        assert!(c.request("m", false).get("tools").is_none());
    }

    #[test]
    fn files_become_blocks_on_the_first_message_only() {
        let dir = tempfile::tempdir().unwrap();
        let txt = dir.path().join("notes.md");
        std::fs::write(&txt, "# Notes\nhello").unwrap();
        let png = dir.path().join("pic.png");
        std::fs::write(&png, [0x89, b'P', b'N', b'G']).unwrap();
        let mut c = Conversation::default();
        let ctx = ChatContext::File {
            path: txt.display().to_string(),
        };
        c.push_user("summarise", Some(&ctx)).unwrap();
        let first = c.request("m", false)["messages"][0]["content"].clone();
        assert!(first[0]["text"].as_str().unwrap().contains("hello"));
        assert_eq!(first[2]["text"], "summarise");
        c.push_assistant("ok");
        c.push_user("more", Some(&ctx)).unwrap();
        assert_eq!(c.request("m", false)["messages"][2]["content"].as_array().unwrap().len(), 1);

        let blocks = file_blocks(&png).unwrap();
        assert_eq!(blocks[0]["type"], "image");
        assert_eq!(blocks[0]["source"]["media_type"], "image/png");
    }

    #[test]
    fn api_errors_read_well() {
        assert_eq!(
            error_message(r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#),
            "invalid x-api-key"
        );
        assert_eq!(error_message("Bad gateway"), "Bad gateway");
    }

    #[test]
    fn failures_become_codes() {
        assert_eq!(error_code(401, ""), "unauthorized");
        assert_eq!(error_code(429, ""), "rateLimited");
        assert_eq!(error_code(529, "Overloaded"), "overloaded");
        assert_eq!(error_code(400, "Your credit balance is too low"), "billing");
        assert_eq!(error_code(418, ""), "api");
    }

    #[test]
    fn long_conversations_send_only_recent_turns() {
        let mut c = Conversation::default();
        for i in 0..30 {
            c.push_user(&format!("q{i}"), None).unwrap();
            c.push_assistant(&format!("a{i}"));
        }
        let body = c.request("m", false);
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), MAX_HISTORY);
        assert_eq!(msgs[0]["role"], "user");
        assert_eq!(msgs[MAX_HISTORY - 1]["content"], "a29");
    }
}
