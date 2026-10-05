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
/// PDFs larger than this are refused (the API's request limit is near).
const MAX_PDF: u64 = 20 * 1024 * 1024;
/// Images larger than this are refused: the Messages API takes 5 MB per image.
const MAX_IMAGE: u64 = 5 * 1024 * 1024;
/// An SSE buffer this large without a frame end is not a stream any more.
pub const MAX_SSE_BUFFER: usize = 4 * 1024 * 1024;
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

/// Most files one message carries.
pub const MAX_FILES: usize = 5;
/// The files of one message together (bytes on disk).
const MAX_MESSAGE_FILES: u64 = 20 * 1024 * 1024;
/// Encoded attachments one request carries (the Messages API takes 32 MB per
/// request): older ones beyond this are left out, named only, newest first.
const MAX_REQUEST_ATTACHMENTS: usize = 24 * 1024 * 1024;
/// What an attachment left out of a request is replaced with.
const LEFT_OUT: &str = "(The contents of the file attached here are no longer included: the conversation grew too large.)";

/// The conversation so far, in the provider's message format.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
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

    /// Adds the user's turn with the files attached to it (any turn).
    pub fn push_user(&mut self, text: &str, files: &[&Path]) -> Result<(), String> {
        if files.len() > MAX_FILES {
            return Err("too-many".into());
        }
        let mut total = 0;
        for f in files {
            total += std::fs::metadata(f).map_err(|_| "unreadable".to_string())?.len();
        }
        if total > MAX_MESSAGE_FILES {
            return Err("too-large".into());
        }
        let mut content: Vec<Value> = Vec::new();
        for f in files {
            content.extend(file_blocks(f)?);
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

    /// The messages worth sending: the last MAX_HISTORY, starting with a user
    /// turn, with the attachments that fit in one request (the newest).
    pub fn recent_messages(&self) -> Vec<Value> {
        let mut start = self.messages.len().saturating_sub(MAX_HISTORY);
        while start < self.messages.len() && self.messages[start].get("role").and_then(Value::as_str) != Some("user") {
            start += 1;
        }
        let mut out = self.messages[start..].to_vec();
        let mut budget = MAX_REQUEST_ATTACHMENTS;
        for m in out.iter_mut().rev() {
            let Some(blocks) = m.get_mut("content").and_then(Value::as_array_mut) else {
                continue;
            };
            for b in blocks.iter_mut().rev() {
                let size = b.pointer("/source/data").and_then(Value::as_str).map_or(0, str::len);
                if size == 0 {
                    continue;
                }
                if size <= budget {
                    budget -= size;
                } else {
                    *b = json!({ "type": "text", "text": LEFT_OUT });
                }
            }
        }
        out
    }

    /// Keeps only what can still be sent (see [`Self::recent_messages`]): what
    /// is kept on disk between sessions stays small.
    pub fn compact(&mut self) {
        self.messages = self.recent_messages();
    }

    pub fn request(&self, model: &str, web_search: bool) -> Value {
        let mut body = json!({
            "model": model,
            "max_tokens": MAX_TOKENS,
            "system": SYSTEM_PROMPT,
            "stream": true,
            "messages": self.recent_messages(),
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
            if len > if kind == "image" { MAX_IMAGE } else { MAX_PDF } {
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
    /// The API reported an error mid-stream: a failure code (as
    /// [`error_code`] gives) and the API's own words, for the log.
    Error { code: String, message: String },
}

/// An error the API reported by its type (Anthropic's `error.type`, OpenAI's
/// `error.code`/`type`) or, failing that, by its words, as a failure code.
pub fn error_kind(kind: &str, message: &str) -> &'static str {
    let lower = message.to_ascii_lowercase();
    match kind {
        "overloaded_error" | "api_error" | "server_error" | "service_unavailable" => "overloaded",
        "rate_limit_error" | "rate_limit_exceeded" => "rateLimited",
        "billing_error" | "insufficient_quota" => "billing",
        "authentication_error" | "permission_error" | "invalid_api_key" => "unauthorized",
        "not_found_error" | "model_not_found" => "model",
        "request_too_large" | "context_length_exceeded" => "tooLong",
        _ if lower.contains("overloaded") || lower.contains("internal server error") => "overloaded",
        _ if lower.contains("rate limit") => "rateLimited",
        _ if lower.contains("quota") || lower.contains("credit") || lower.contains("billing") => "billing",
        _ => "api",
    }
}

/// Does this stop reason mean the reply was cut short (length, not done)?
pub fn truncated(stop_reason: Option<&str>) -> bool {
    matches!(stop_reason, Some("max_tokens" | "length" | "model_context_window_exceeded"))
}

/// Decodes what has arrived of a byte stream: every whole character, with
/// U+FFFD for bytes that are not UTF-8, leaving in `pending` only a character
/// cut off at the end of a network chunk (completed by the next one). A bad
/// byte must not stop the decoding: everything after it would be held back.
pub fn take_utf8(pending: &mut Vec<u8>) -> String {
    let mut out = String::new();
    let mut start = 0;
    loop {
        match std::str::from_utf8(&pending[start..]) {
            Ok(s) => {
                out.push_str(s);
                start = pending.len();
                break;
            }
            Err(e) => {
                let good = start + e.valid_up_to();
                out.push_str(std::str::from_utf8(&pending[start..good]).unwrap_or_default());
                match e.error_len() {
                    // Not UTF-8 at all: replaced, and on.
                    Some(bad) => {
                        out.push(char::REPLACEMENT_CHARACTER);
                        start = good + bad;
                    }
                    // Cut off at the end: wait for the rest.
                    None => {
                        start = good;
                        break;
                    }
                }
            }
        }
    }
    pending.drain(..start);
    out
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
        if self.buffer.len() > MAX_SSE_BUFFER && !self.buffer.contains("\n\n") {
            self.buffer.clear();
            out.push(StreamEvent::Error {
                code: "api".into(),
                message: "stream frame too large".into(),
            });
            return out;
        }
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
                    let kind = v["error"].get("type").and_then(Value::as_str).unwrap_or_default();
                    out.push(StreamEvent::Error {
                        code: error_kind(kind, msg).into(),
                        message: msg.to_string(),
                    });
                }
                _ => {}
            }
        }
        out
    }

    /// The stream ended: a last frame without its blank line still counts.
    pub fn finish(&mut self) -> Vec<StreamEvent> {
        if self.buffer.trim().is_empty() {
            return Vec::new();
        }
        self.push("\n\n")
    }
}

/// The API's own message for a failed request ("invalid x-api-key"…).
/// A failed request as a short code the UI translates (`chat.error.<code>`).
pub fn error_code(status: u16, body: &str) -> &'static str {
    // The API names the error: trust that first.
    let typed = serde_json::from_str::<Value>(body).ok().and_then(|v| {
        let kind = v["error"].get("type").and_then(Value::as_str)?.to_string();
        let message = v["error"]
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        Some((kind, message))
    });
    if let Some((kind, message)) = &typed {
        let code = error_kind(kind, message);
        if code != "api" {
            return code;
        }
    }
    match status {
        401 | 403 => "unauthorized",
        402 => "billing",
        404 => "model",
        413 => "tooLong",
        429 => "rateLimited",
        500..=599 => "overloaded",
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
    fn bytes_become_text_across_chunks_and_bad_bytes_do_not_stall_it() {
        // "é" (C3 A9) cut between two network chunks.
        let mut pending = b"caf\xC3".to_vec();
        assert_eq!(take_utf8(&mut pending), "caf");
        assert_eq!(pending, b"\xC3");
        pending.extend_from_slice(b"\xA9 ok");
        assert_eq!(take_utf8(&mut pending), "é ok");
        assert!(pending.is_empty());
        // An invalid byte in the middle: replaced, and the rest still comes.
        let mut pending = b"a\xFFb\xF0\x9F".to_vec();
        assert_eq!(take_utf8(&mut pending), "a\u{FFFD}b");
        assert_eq!(pending, b"\xF0\x9F");
        pending.extend_from_slice(b"\x98\x80!");
        assert_eq!(take_utf8(&mut pending), "😀!");
    }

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
        assert_eq!(
            ev,
            vec![
                StreamEvent::Searching,
                StreamEvent::Error {
                    code: "overloaded".into(),
                    message: "Overloaded".into()
                }
            ]
        );
    }

    #[test]
    fn the_request_carries_the_conversation() {
        let mut c = Conversation::default();
        c.push_user("hi", &[]).unwrap();
        c.push_assistant("hello");
        c.push_user("and?", &[]).unwrap();
        let r = c.request("claude-opus-5-5", true);
        assert_eq!(r["stream"], true);
        assert_eq!(r["messages"].as_array().unwrap().len(), 3);
        assert_eq!(r["tools"][0]["name"], "web_search");
        c.pop_user();
        assert_eq!(c.request("m", false)["messages"].as_array().unwrap().len(), 2);
        assert!(c.request("m", false).get("tools").is_none());
    }

    #[test]
    fn files_ride_with_any_message() {
        let dir = tempfile::tempdir().unwrap();
        let txt = dir.path().join("notes.md");
        std::fs::write(&txt, "# Notes\nhello").unwrap();
        let png = dir.path().join("pic.png");
        std::fs::write(&png, [0x89, b'P', b'N', b'G']).unwrap();
        let mut c = Conversation::default();
        c.push_user("summarise", &[txt.as_path()]).unwrap();
        let first = c.request("m", false)["messages"][0]["content"].clone();
        assert!(first[0]["text"].as_str().unwrap().contains("hello"));
        assert_eq!(first[2]["text"], "summarise");
        c.push_assistant("ok");
        c.push_user("more", &[]).unwrap();
        assert_eq!(c.request("m", false)["messages"][2]["content"].as_array().unwrap().len(), 1);
        // Any turn may carry files, several at once.
        c.push_assistant("ok");
        c.push_user("and these?", &[txt.as_path(), png.as_path()]).unwrap();
        let last = c.request("m", false)["messages"][4]["content"].clone();
        assert_eq!(last.as_array().unwrap().len(), 5);
        assert_eq!(last[2]["type"], "image");
        let six = [png.as_path(); MAX_FILES + 1];
        assert_eq!(c.push_user("too many", &six).unwrap_err(), "too-many");

        let blocks = file_blocks(&png).unwrap();
        assert_eq!(blocks[0]["type"], "image");
        assert_eq!(blocks[0]["source"]["media_type"], "image/png");
    }

    #[test]
    fn old_attachments_are_left_out_when_a_request_would_be_too_large() {
        let mut c = Conversation::default();
        let big = "A".repeat(MAX_REQUEST_ATTACHMENTS / 2 + 1);
        let image =
            |data: &str| json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": data } });
        for q in ["first", "second", "third"] {
            c.messages
                .push(json!({ "role": "user", "content": [image(&big), { "type": "text", "text": q }] }));
            c.push_assistant("ok");
        }
        let sent = c.recent_messages();
        // The newest file is sent; the two before it no longer fit.
        assert_eq!(sent[4]["content"][0]["type"], "image");
        assert_eq!(sent[2]["content"][0]["text"], LEFT_OUT);
        assert_eq!(sent[0]["content"][0]["text"], LEFT_OUT);
        assert_eq!(sent[0]["content"][1]["text"], "first");
        // What is kept between sessions is what can still be sent.
        c.compact();
        assert_eq!(c.recent_messages(), sent);
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.len() < MAX_REQUEST_ATTACHMENTS);
        assert_eq!(serde_json::from_str::<Conversation>(&json).unwrap(), c);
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
            c.push_user(&format!("q{i}"), &[]).unwrap();
            c.push_assistant(&format!("a{i}"));
        }
        let body = c.request("m", false);
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), MAX_HISTORY);
        assert_eq!(msgs[0]["role"], "user");
        assert_eq!(msgs[MAX_HISTORY - 1]["content"], "a29");
    }

    #[test]
    fn errors_are_classified_by_their_type_then_their_status() {
        let body = |kind: &str, msg: &str| format!(r#"{{"type":"error","error":{{"type":"{kind}","message":"{msg}"}}}}"#);
        assert_eq!(error_code(404, &body("not_found_error", "model: claude-x")), "model");
        assert_eq!(error_code(529, &body("overloaded_error", "Overloaded")), "overloaded");
        assert_eq!(
            error_code(400, &body("invalid_request_error", "Your credit balance is too low")),
            "billing"
        );
        assert_eq!(
            error_code(413, &body("request_too_large", "Request exceeds the maximum size")),
            "tooLong"
        );
        assert_eq!(error_code(504, "<html>Gateway Timeout</html>"), "overloaded");
        assert_eq!(error_code(404, "not found"), "model");
        assert_eq!(
            error_code(400, &body("invalid_request_error", "messages: field required")),
            "api"
        );
        // Mid-stream: an internal error before any text lets the next AI answer.
        let mut p = SseParser::default();
        let ev = p.push("event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"api_error\",\"message\":\"Internal server error\"}}\n\n");
        assert!(matches!(&ev[0], StreamEvent::Error { code, .. } if code == "overloaded"));
    }

    #[test]
    fn a_last_frame_without_its_blank_line_still_counts_and_cut_replies_are_known() {
        let mut p = SseParser::default();
        let mut ev = p.push("event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"max_tokens\"}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}");
        assert!(ev.is_empty());
        ev.extend(p.finish());
        assert_eq!(ev, vec![StreamEvent::Done(Some("max_tokens".into()))]);
        assert!(truncated(Some("max_tokens")) && truncated(Some("length")));
        assert!(!truncated(Some("end_turn")) && !truncated(None));
        assert!(p.finish().is_empty());
    }

    #[test]
    fn a_runaway_frame_is_dropped_not_kept() {
        let mut p = SseParser::default();
        let ev = p.push(&"x".repeat(MAX_SSE_BUFFER + 1));
        assert!(matches!(&ev[0], StreamEvent::Error { .. }));
        assert!(p.push("").is_empty());
    }
}
