//! The other AIs the chat can use besides Claude: OpenAI, Google Gemini,
//! OpenRouter, and local models through Ollama or LM Studio. All of them speak
//! OpenAI's Chat Completions API (Gemini through its OpenAI compatibility
//! endpoint), so one request builder and one stream parser serve them all.
//! Pure (no network here), like [`crate::ai`].
//!
//! Endpoints, from each provider's documentation:
//! * OpenAI: https://api.openai.com/v1
//! * Gemini: https://generativelanguage.googleapis.com/v1beta/openai (Bearer key)
//! * OpenRouter: https://openrouter.ai/api/v1
//! * Ollama: http://localhost:11434/v1 · LM Studio: http://localhost:1234/v1

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ai::{Conversation, StreamEvent, SYSTEM_PROMPT};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProvider {
    Anthropic,
    Openai,
    Gemini,
    Openrouter,
    Ollama,
    Lmstudio,
}

impl AiProvider {
    /// Every provider, in the order Settings lists them by default.
    pub const ALL: [AiProvider; 6] = [
        AiProvider::Anthropic,
        AiProvider::Openai,
        AiProvider::Gemini,
        AiProvider::Openrouter,
        AiProvider::Ollama,
        AiProvider::Lmstudio,
    ];

    pub fn id(self) -> &'static str {
        match self {
            AiProvider::Anthropic => "anthropic",
            AiProvider::Openai => "openai",
            AiProvider::Gemini => "gemini",
            AiProvider::Openrouter => "openrouter",
            AiProvider::Ollama => "ollama",
            AiProvider::Lmstudio => "lmstudio",
        }
    }

    pub fn parse(id: &str) -> Option<AiProvider> {
        AiProvider::ALL.into_iter().find(|p| p.id() == id)
    }

    /// Runs on the user's computer (or network): no key, a server address instead.
    pub fn local(self) -> bool {
        matches!(self, AiProvider::Ollama | AiProvider::Lmstudio)
    }

    /// The Credential Manager name of its API key (local servers need none).
    pub fn key_name(self) -> Option<&'static str> {
        match self {
            AiProvider::Anthropic => Some(crate::ai::ANTHROPIC_KEY),
            AiProvider::Openai => Some("openai-api-key"),
            AiProvider::Gemini => Some("gemini-api-key"),
            AiProvider::Openrouter => Some("openrouter-api-key"),
            AiProvider::Ollama | AiProvider::Lmstudio => None,
        }
    }

    /// Where a local server listens unless the user says otherwise.
    pub fn default_url(self) -> &'static str {
        match self {
            AiProvider::Ollama => "http://localhost:11434",
            AiProvider::Lmstudio => "http://localhost:1234",
            _ => "",
        }
    }

    /// The Chat Completions base (`…/v1`), for every provider but Anthropic.
    pub fn base_url(self, url: &str) -> String {
        match self {
            AiProvider::Anthropic => String::new(),
            AiProvider::Openai => "https://api.openai.com/v1".into(),
            AiProvider::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai".into(),
            AiProvider::Openrouter => "https://openrouter.ai/api/v1".into(),
            AiProvider::Ollama | AiProvider::Lmstudio => format!("{}/v1", url.trim_end_matches('/')),
        }
    }
}

/// A server address the user typed for a local provider: http(s), a host, no
/// credentials, no spaces. Anything else is refused (the default stays).
pub fn valid_url(url: &str) -> bool {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .unwrap_or("");
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    url.len() <= 200
        && !host.is_empty()
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '@' | '\\' | '"'))
}

/// The conversation as Chat Completions messages: the system prompt first,
/// text as text, images as `image_url` data URLs. A PDF only Claude can read.
pub fn chat_messages(conv: &Conversation) -> Result<Vec<Value>, String> {
    let mut out = vec![json!({ "role": "system", "content": SYSTEM_PROMPT })];
    for m in conv.recent_messages() {
        let role = m.get("role").and_then(Value::as_str).unwrap_or("user");
        let content = match m.get("content") {
            Some(Value::String(s)) => Value::String(s.clone()),
            Some(Value::Array(blocks)) => {
                let mut parts = Vec::new();
                for b in blocks {
                    match b.get("type").and_then(Value::as_str) {
                        Some("text") => parts.push(json!({ "type": "text", "text": b.get("text").cloned().unwrap_or_default() })),
                        Some("image") => {
                            let src = &b["source"];
                            let media = src.get("media_type").and_then(Value::as_str).unwrap_or("image/png");
                            let data = src.get("data").and_then(Value::as_str).unwrap_or("");
                            parts.push(
                                json!({ "type": "image_url", "image_url": { "url": format!("data:{media};base64,{data}") } }),
                            );
                        }
                        Some("document") => return Err("fileUnsupported".into()),
                        _ => {}
                    }
                }
                // Text only: a plain string suits every server, local ones included.
                if parts.iter().all(|p| p["type"] == "text") {
                    Value::String(
                        parts
                            .iter()
                            .filter_map(|p| p["text"].as_str())
                            .collect::<Vec<_>>()
                            .join("\n\n"),
                    )
                } else {
                    Value::Array(parts)
                }
            }
            _ => continue,
        };
        out.push(json!({ "role": role, "content": content }));
    }
    Ok(out)
}

pub fn chat_request(conv: &Conversation, model: &str) -> Result<Value, String> {
    Ok(json!({
        "model": model,
        "stream": true,
        "messages": chat_messages(conv)?,
    }))
}

/// Incremental parser for Chat Completions' server-sent events
/// (`data: {"choices":[{"delta":{"content":"…"}}]}` … `data: [DONE]`).
#[derive(Debug, Default)]
pub struct ChatSseParser {
    buffer: String,
    finished: bool,
    /// `finish_reason: "length"` seen.
    cut: bool,
}

impl ChatSseParser {
    pub fn push(&mut self, chunk: &str) -> Vec<StreamEvent> {
        self.buffer.push_str(chunk);
        if self.buffer.contains('\r') {
            self.buffer = self.buffer.replace("\r\n", "\n");
        }
        let mut out = Vec::new();
        if self.buffer.len() > crate::ai::MAX_SSE_BUFFER && !self.buffer.contains('\n') {
            self.buffer.clear();
            out.push(StreamEvent::Error {
                code: "api".into(),
                message: "stream line too long".into(),
            });
            return out;
        }
        while let Some(end) = self.buffer.find('\n') {
            let line: String = self.buffer.drain(..end + 1).collect();
            let Some(data) = line.trim_end().strip_prefix("data:").map(str::trim_start) else {
                continue;
            };
            if data == "[DONE]" {
                if !self.finished {
                    self.finished = true;
                    out.push(StreamEvent::Done(None));
                }
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(data) else {
                continue;
            };
            if let Some(err) = v.get("error") {
                let msg = err
                    .get("message")
                    .and_then(Value::as_str)
                    .or_else(|| err.as_str())
                    .unwrap_or("error");
                let kind = err
                    .get("code")
                    .and_then(Value::as_str)
                    .or_else(|| err.get("type").and_then(Value::as_str))
                    .unwrap_or_default();
                out.push(StreamEvent::Error {
                    code: crate::ai::error_kind(kind, msg).into(),
                    message: msg.to_string(),
                });
                continue;
            }
            let Some(choice) = v.get("choices").and_then(|c| c.get(0)) else {
                continue;
            };
            if let Some(t) = choice.pointer("/delta/content").and_then(Value::as_str) {
                if !t.is_empty() {
                    out.push(StreamEvent::Text(t.to_string()));
                }
            }
            if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
                if reason == "content_filter" && !self.finished {
                    out.push(StreamEvent::Done(Some("refusal".into())));
                    self.finished = true;
                } else if reason == "length" {
                    // Said again at [DONE]: the reply was cut short.
                    self.cut = true;
                }
            }
        }
        if self.cut {
            for e in &mut out {
                if *e == StreamEvent::Done(None) {
                    *e = StreamEvent::Done(Some("length".into()));
                }
            }
        }
        out
    }

    /// The stream ended: a last line without its newline still counts, and a
    /// stream that just stops (no `[DONE]`) is done.
    pub fn finish(&mut self) -> Vec<StreamEvent> {
        let mut out = if self.buffer.trim().is_empty() {
            Vec::new()
        } else {
            self.push("\n")
        };
        if !self.finished {
            self.finished = true;
            out.push(StreamEvent::Done(self.cut.then(|| "length".to_string())));
        }
        out
    }
}

/// A failed request as a short code the UI translates (`chat.error.<code>`).
pub fn error_code(status: u16, body: &str) -> &'static str {
    let lower = body.to_ascii_lowercase();
    match status {
        401 | 403 => "unauthorized",
        // Gemini answers a wrong key with 400 INVALID_ARGUMENT.
        400 if lower.contains("api_key_invalid") || lower.contains("api key not valid") => "unauthorized",
        402 => "billing",
        429 if lower.contains("insufficient_quota") || lower.contains("quota") || lower.contains("credit") => "billing",
        429 => "rateLimited",
        404 => "model",
        413 => "tooLong",
        400 if lower.contains("context_length") || lower.contains("too long") || lower.contains("maximum context") => "tooLong",
        500..=599 => "overloaded",
        _ => "api",
    }
}

/// Failures worth trying the next AI for: this one is out of tokens or
/// credit, busy, unreachable, not set up, or cannot read the attachment. A
/// question that is simply too long, or one the model refused, is not.
pub fn can_fall_back(code: &str) -> bool {
    matches!(
        code,
        "billing"
            | "rateLimited"
            | "overloaded"
            | "network"
            | "offline"
            | "noKey"
            | "unauthorized"
            | "model"
            | "noModel"
            | "fileUnsupported"
    )
}

/// Model ids from a `GET …/models` answer (`{"data":[{"id":…}]}`), sorted.
pub fn model_ids(list: &Value) -> Vec<String> {
    let mut ids: Vec<String> = list
        .get("data")
        .or_else(|| list.get("models"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| m.get("id").or_else(|| m.get("name")).and_then(Value::as_str))
        .map(|id| id.strip_prefix("models/").unwrap_or(id).to_string())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_have_their_endpoints_and_keys() {
        assert_eq!(
            AiProvider::Gemini.base_url(""),
            "https://generativelanguage.googleapis.com/v1beta/openai"
        );
        assert_eq!(
            AiProvider::Ollama.base_url("http://localhost:11434/"),
            "http://localhost:11434/v1"
        );
        assert_eq!(AiProvider::Lmstudio.key_name(), None);
        assert_eq!(AiProvider::parse("openrouter"), Some(AiProvider::Openrouter));
        assert!(valid_url("http://192.168.1.20:11434"));
        assert!(!valid_url("ftp://x") && !valid_url("http://user:pw@host") && !valid_url("http://"));
    }

    #[test]
    fn the_conversation_converts_text_and_images() {
        let mut conv = Conversation::default();
        conv.push_user("Hola", None).unwrap();
        conv.push_assistant("¿Qué tal?");
        conv.push_user("Bien", None).unwrap();
        let m = chat_messages(&conv).unwrap();
        assert_eq!(m[0]["role"], "system");
        assert_eq!(m[1], json!({ "role": "user", "content": "Hola" }));
        assert_eq!(m[2], json!({ "role": "assistant", "content": "¿Qué tal?" }));
        let req = chat_request(&conv, "gpt-x").unwrap();
        assert_eq!(req["stream"], true);
        assert_eq!(req["model"], "gpt-x");
    }

    #[test]
    fn images_become_data_urls_and_pdfs_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.png");
        std::fs::write(&png, [0x89, b'P', b'N', b'G']).unwrap();
        let mut conv = Conversation::default();
        conv.push_user(
            "¿Qué es?",
            Some(&crate::ai::ChatContext::File {
                path: png.display().to_string(),
            }),
        )
        .unwrap();
        let m = chat_messages(&conv).unwrap();
        let parts = m[1]["content"].as_array().unwrap();
        assert!(parts[0]["image_url"]["url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        let pdf = dir.path().join("a.pdf");
        std::fs::write(&pdf, b"%PDF-1.4").unwrap();
        let mut conv = Conversation::default();
        conv.push_user(
            "Resume",
            Some(&crate::ai::ChatContext::File {
                path: pdf.display().to_string(),
            }),
        )
        .unwrap();
        assert_eq!(chat_messages(&conv).unwrap_err(), "fileUnsupported");
    }

    #[test]
    fn a_stream_split_anywhere_gives_the_same_text() {
        let stream = "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\n\
data: {\"choices\":[{\"delta\":{\"content\":\"Ho\"}}]}\n\n\
data: {\"choices\":[{\"delta\":{\"content\":\"la\"},\"finish_reason\":null}]}\r\n\r\n\
: keep-alive\n\n\
data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n\
data: [DONE]\n\n";
        for size in [1, 4, 33, 1000] {
            let mut p = ChatSseParser::default();
            let mut text = String::new();
            let mut done = 0;
            let chars: Vec<char> = stream.chars().collect();
            for chunk in chars.chunks(size) {
                for e in p.push(&chunk.iter().collect::<String>()) {
                    match e {
                        StreamEvent::Text(t) => text.push_str(&t),
                        StreamEvent::Done(_) => done += 1,
                        other => panic!("{other:?}"),
                    }
                }
            }
            assert_eq!((text.as_str(), done), ("Hola", 1), "chunk size {size}");
        }
        let mut p = ChatSseParser::default();
        assert_eq!(
            p.push("data: {\"error\":{\"message\":\"Rate limit\"}}\n"),
            vec![StreamEvent::Error {
                code: "rateLimited".into(),
                message: "Rate limit".into()
            }]
        );
    }

    #[test]
    fn errors_say_whether_to_try_the_next_ai() {
        assert_eq!(error_code(429, r#"{"error":{"code":"insufficient_quota"}}"#), "billing");
        assert_eq!(error_code(429, "{}"), "rateLimited");
        assert_eq!(error_code(402, ""), "billing");
        assert_eq!(error_code(404, ""), "model");
        assert_eq!(error_code(400, "maximum context length"), "tooLong");
        assert!(can_fall_back("billing") && can_fall_back("offline") && can_fall_back("noKey"));
        assert!(!can_fall_back("tooLong") && !can_fall_back("refusal") && !can_fall_back("api"));
    }

    #[test]
    fn model_lists_from_any_server() {
        let openai = json!({ "data": [{ "id": "b" }, { "id": "a" }] });
        assert_eq!(model_ids(&openai), vec!["a", "b"]);
        let gemini = json!({ "data": [{ "id": "models/gemini-x" }] });
        assert_eq!(model_ids(&gemini), vec!["gemini-x"]);
    }

    #[test]
    fn gemini_wrong_key_falls_back_and_stream_errors_carry_their_kind() {
        let gemini =
            r#"[{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT"}}]"#;
        assert_eq!(error_code(400, gemini), "unauthorized");
        assert!(can_fall_back(error_code(400, gemini)));
        let mut p = ChatSseParser::default();
        let ev = p.push("data: {\"error\":{\"message\":\"You exceeded your current quota\",\"type\":\"insufficient_quota\",\"code\":\"insufficient_quota\"}}\n");
        assert!(matches!(&ev[0], StreamEvent::Error { code, .. } if code == "billing"));
    }

    #[test]
    fn cut_and_unterminated_streams_end_properly() {
        // Cut by length, then [DONE]: one Done that says so.
        let mut p = ChatSseParser::default();
        let mut ev =
            p.push("data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n");
        ev.extend(p.finish());
        assert_eq!(
            ev,
            vec![StreamEvent::Text("Hi".into()), StreamEvent::Done(Some("length".into()))]
        );
        // A local server that closes without [DONE] and without a last newline.
        let mut p = ChatSseParser::default();
        let mut ev = p
            .push("data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\ndata: {\"choices\":[{\"delta\":{\"content\":\"b\"}}]}");
        ev.extend(p.finish());
        assert_eq!(
            ev,
            vec![
                StreamEvent::Text("a".into()),
                StreamEvent::Text("b".into()),
                StreamEvent::Done(None)
            ]
        );
        // content_filter then [DONE]: one Done only.
        let mut p = ChatSseParser::default();
        let mut ev = p.push("data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"content_filter\"}]}\ndata: [DONE]\n");
        ev.extend(p.finish());
        assert_eq!(ev, vec![StreamEvent::Done(Some("refusal".into()))]);
    }
}
