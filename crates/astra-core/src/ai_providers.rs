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

/// Gemini's documented stand-in for a thought signature it never gave (a
/// tool call another AI made, or one kept from an earlier ASTRA): its
/// validation lets such calls through.
pub const GEMINI_SKIP_SIGNATURE: &str = "skip_thought_signature_validator";

/// The conversation as Chat Completions messages: the system prompt first,
/// text as text, images as `image_url` data URLs (a PDF only Claude can read),
/// tool calls as `tool_calls` and their results as `tool` messages.
pub fn chat_messages(conv: &Conversation, provider: AiProvider, tools: bool) -> Result<Vec<Value>, String> {
    let system = if tools {
        format!("{SYSTEM_PROMPT} {}", crate::actions::PROMPT)
    } else {
        SYSTEM_PROMPT.to_string()
    };
    let mut out = vec![json!({ "role": "system", "content": system })];
    for m in conv.recent_messages() {
        let role = m.get("role").and_then(Value::as_str).unwrap_or("user");
        let blocks = match m.get("content") {
            Some(Value::String(s)) => {
                out.push(json!({ "role": role, "content": s }));
                continue;
            }
            Some(Value::Array(blocks)) => blocks,
            _ => continue,
        };
        if role == "assistant" {
            out.push(assistant_message(blocks, provider));
            continue;
        }
        // Tool results first (they answer the calls just before), then
        // anything else the turn carries (a question, a picture a tool took).
        let mut later: Vec<Value> = Vec::new();
        for b in blocks {
            if b.get("type").and_then(Value::as_str) == Some("tool_result") {
                let id = b.get("tool_use_id").and_then(Value::as_str).unwrap_or_default();
                let (text, extra) = match b.get("content") {
                    Some(Value::String(s)) => (s.clone(), Vec::new()),
                    Some(Value::Array(parts)) => {
                        let text: Vec<&str> = parts.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect();
                        let rest: Vec<Value> = parts
                            .iter()
                            .filter(|p| p.get("type").and_then(Value::as_str) != Some("text"))
                            .cloned()
                            .collect();
                        (text.join("\n"), rest)
                    }
                    _ => (String::new(), Vec::new()),
                };
                out.push(json!({ "role": "tool", "tool_call_id": id, "content": text }));
                // A tool message is text only: what a tool showed goes in a user message after.
                if !extra.is_empty() {
                    later.push(json!({ "type": "text", "text": "(What the tool above returned:)" }));
                    later.extend(extra);
                }
            } else {
                later.push(b.clone());
            }
        }
        if !later.is_empty() {
            out.push(json!({ "role": "user", "content": user_content(&later)? }));
        }
    }
    Ok(out)
}

/// A user turn's blocks as Chat Completions content.
fn user_content(blocks: &[Value]) -> Result<Value, String> {
    let mut parts = Vec::new();
    for b in blocks {
        match b.get("type").and_then(Value::as_str) {
            Some("text") => parts.push(json!({ "type": "text", "text": b.get("text").cloned().unwrap_or_default() })),
            Some("image") => {
                let src = &b["source"];
                let media = src.get("media_type").and_then(Value::as_str).unwrap_or("image/png");
                let data = src.get("data").and_then(Value::as_str).unwrap_or("");
                parts.push(json!({ "type": "image_url", "image_url": { "url": format!("data:{media};base64,{data}") } }));
            }
            Some("document") => return Err("fileUnsupported".into()),
            _ => {}
        }
    }
    // Text only: a plain string suits every server, local ones included.
    Ok(if parts.iter().all(|p| p["type"] == "text") {
        Value::String(
            parts
                .iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n\n"),
        )
    } else {
        Value::Array(parts)
    })
}

/// A stored reply as a Chat Completions assistant message.
fn assistant_message(blocks: &[Value], provider: AiProvider) -> Value {
    let text: Vec<&str> = blocks
        .iter()
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|b| b.get("text").and_then(Value::as_str))
        .collect();
    let mut calls: Vec<Value> = Vec::new();
    for b in blocks
        .iter()
        .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_use"))
    {
        let mut call = json!({
            "id": b.get("id").and_then(Value::as_str).unwrap_or("call"),
            "type": "function",
            "function": {
                "name": b.get("name").and_then(Value::as_str).unwrap_or_default(),
                "arguments": b.get("input").map(Value::to_string).unwrap_or_else(|| "{}".into()),
            },
        });
        if provider == AiProvider::Gemini {
            match b.get("extra") {
                Some(extra) => call["extra_content"] = extra.clone(),
                // Gemini validates the first call of each step only.
                None if calls.is_empty() => {
                    call["extra_content"] = json!({ "google": { "thought_signature": GEMINI_SKIP_SIGNATURE } });
                }
                None => {}
            }
        }
        calls.push(call);
    }
    let joined = text.join("\n\n");
    if calls.is_empty() {
        return json!({ "role": "assistant", "content": joined });
    }
    json!({
        "role": "assistant",
        "content": if joined.is_empty() { Value::Null } else { Value::String(joined) },
        "tool_calls": calls,
    })
}

/// The request; `tools` in Chat Completions' format (none: the AI only talks).
pub fn chat_request(conv: &Conversation, model: &str, provider: AiProvider, tools: &[Value]) -> Result<Value, String> {
    let mut body = json!({
        "model": model,
        "stream": true,
        "messages": chat_messages(conv, provider, !tools.is_empty())?,
    });
    if !tools.is_empty() {
        body["tools"] = Value::Array(tools.to_vec());
    }
    Ok(body)
}

/// A tool call as it streams in, piece by piece.
#[derive(Debug, Default, Clone)]
struct PartialCall {
    index: Option<u64>,
    id: Option<String>,
    name: String,
    arguments: String,
    /// The provider's own data on the call (Gemini's `extra_content`).
    extra: Option<Value>,
}

/// Incremental parser for Chat Completions' server-sent events
/// (`data: {"choices":[{"delta":{"content":"…"}}]}` … `data: [DONE]`).
#[derive(Debug, Default)]
pub struct ChatSseParser {
    buffer: String,
    finished: bool,
    /// `finish_reason: "length"` seen.
    cut: bool,
    /// The reply's text so far, and its tool calls.
    text: String,
    calls: Vec<PartialCall>,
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
                    self.text.push_str(t);
                    out.push(StreamEvent::Text(t.to_string()));
                }
            }
            for tc in choice
                .pointer("/delta/tool_calls")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                self.tool_call_delta(tc);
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

    /// A piece of a tool call: the first names it, the rest add to its
    /// arguments. Matched by `index` (OpenAI), else by `id`, else the last one.
    fn tool_call_delta(&mut self, tc: &Value) {
        let index = tc.get("index").and_then(Value::as_u64);
        let id = tc.get("id").and_then(Value::as_str).filter(|i| !i.is_empty());
        let at = match (index, id) {
            (Some(i), _) => self.calls.iter().position(|c| c.index == Some(i)),
            (None, Some(id)) => self.calls.iter().position(|c| c.id.as_deref() == Some(id)),
            (None, None) => self.calls.len().checked_sub(1),
        };
        let at = match at {
            Some(at) => at,
            None => {
                if self.calls.len() >= 32 {
                    return;
                }
                self.calls.push(PartialCall {
                    index,
                    ..PartialCall::default()
                });
                self.calls.len() - 1
            }
        };
        let call = &mut self.calls[at];
        if let Some(id) = id {
            call.id = Some(id.to_string());
        }
        if let Some(name) = tc.pointer("/function/name").and_then(Value::as_str) {
            if !name.is_empty() {
                call.name = name.to_string();
            }
        }
        match tc.pointer("/function/arguments") {
            Some(Value::String(a)) => call.arguments.push_str(a),
            // Some servers send the arguments as an object, whole.
            Some(v @ Value::Object(_)) => call.arguments = v.to_string(),
            _ => {}
        }
        if let Some(extra) = tc.get("extra_content").filter(|e| !e.is_null()) {
            call.extra = Some(extra.clone());
        }
    }

    /// The reply as content blocks (the conversation's format): its text,
    /// then a `tool_use` per call (`extra` keeps the provider's own data).
    pub fn take_content(&mut self) -> Vec<Value> {
        let mut blocks = Vec::new();
        let text = std::mem::take(&mut self.text);
        if !text.is_empty() {
            blocks.push(json!({ "type": "text", "text": text }));
        }
        for (n, c) in std::mem::take(&mut self.calls).into_iter().enumerate() {
            if c.name.is_empty() {
                continue;
            }
            let input: Value = serde_json::from_str(if c.arguments.trim().is_empty() { "{}" } else { &c.arguments })
                .ok()
                .filter(Value::is_object)
                .unwrap_or_else(|| json!({}));
            let mut b = json!({
                "type": "tool_use",
                "id": c.id.unwrap_or_else(|| format!("call_{n}")),
                "name": c.name,
                "input": input,
            });
            if let Some(extra) = c.extra {
                b["extra"] = extra;
            }
            blocks.push(b);
        }
        blocks
    }
}

/// A failed request as a short code the UI translates (`chat.error.<code>`).
///
/// "Out of quota" means two different things: OpenAI's `insufficient_quota`
/// (no credit left: pay) and Google's `RESOURCE_EXHAUSTED` (the free tier's
/// per-minute or per-day limit: wait). A free-tier limit of 0 means the model
/// is not free at all: another model is the fix, so it reads as "model".
pub fn error_code(status: u16, body: &str) -> &'static str {
    let lower = body.to_ascii_lowercase();
    let no_credit = lower.contains("insufficient_quota")
        || lower.contains("no credits")
        || lower.contains("credit balance")
        || lower.contains("insufficient credits")
        || lower.contains("requires more credits");
    // A model that cannot call tools: OpenRouter ("No endpoints found that
    // support tool use"), Ollama ("… does not support tools"), others alike.
    let no_tools = lower.contains("support tool")
        || lower.contains("does not support tools")
        || lower.contains("tools are not supported")
        || lower.contains("tool use is not supported")
        || lower.contains("function calling is not enabled")
        || lower.contains("tool calling is not supported");
    match status {
        400 | 404 | 422 | 500 if no_tools => "noTools",
        401 | 403 => "unauthorized",
        // Gemini answers a wrong key with 400 INVALID_ARGUMENT.
        400 if lower.contains("api_key_invalid") || lower.contains("api key not valid") => "unauthorized",
        402 => "billing",
        429 if no_credit => "billing",
        429 if lower.contains("limit: 0") => "model",
        429 => "rateLimited",
        404 => "model",
        413 => "tooLong",
        400 if lower.contains("context_length") || lower.contains("too long") || lower.contains("maximum context") => "tooLong",
        500..=599 => "overloaded",
        _ => "api",
    }
}

/// The model a provider suggests instead of a retired one ("… Please update
/// your code to use models/gemini-x-flash …").
pub fn suggested_model(body: &str) -> Option<String> {
    let at = body.find("use models/")? + "use models/".len();
    let id: String = body[at..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
        .collect();
    let id = id.trim_end_matches('.').to_string();
    (id.len() >= 3).then_some(id)
}

/// A chat model (not embeddings, speech, images, video, search tools…).
pub fn chat_model(p: AiProvider, id: &str) -> bool {
    const NOT_CHAT: &[&str] = &[
        "embed",
        "tts",
        "transcribe",
        "audio",
        "realtime",
        "image",
        "dall-e",
        "whisper",
        "moderation",
        "search",
        "computer-use",
        "live",
        "aqa",
        "imagen",
        "veo",
        "learnlm",
        "robotics",
        "native",
    ];
    let lower = id.to_ascii_lowercase();
    if NOT_CHAT.iter().any(|w| lower.contains(w)) {
        return false;
    }
    match p {
        AiProvider::Gemini => lower.starts_with("gemini"),
        AiProvider::Openai => {
            lower.starts_with("gpt-") || (lower.starts_with('o') && lower.chars().nth(1).is_some_and(|c| c.is_ascii_digit()))
        }
        _ => true,
    }
}

/// "gemini-3.8-flash" → [3, 8]; "gpt-5-mini" → [5]: newer first when sorting.
fn version(id: &str) -> Vec<u32> {
    id.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .find(|part| part.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(|v| v.split('.').filter_map(|n| n.parse().ok()).collect())
        .unwrap_or_default()
}

/// A model to use when none is set or the one set was refused: the one the
/// provider suggested, else a sensible default from its own list — Gemini's
/// current Flash (free), OpenAI's newest "mini", a free OpenRouter model, the
/// first local one. `failed` is never chosen again.
pub fn pick_model(p: AiProvider, ids: &[String], failed: &str, hint: Option<&str>) -> Option<String> {
    let usable: Vec<&str> = ids
        .iter()
        .map(String::as_str)
        .filter(|m| *m != failed && chat_model(p, m))
        .collect();
    if let Some(h) = hint.filter(|h| *h != failed) {
        if ids.is_empty() || usable.contains(&h) {
            return Some(h.to_string());
        }
    }
    let newest = |list: Vec<&str>| -> Option<String> {
        list.into_iter()
            .max_by(|a, b| version(a).cmp(&version(b)).then_with(|| b.len().cmp(&a.len())))
            .map(str::to_string)
    };
    let stable = |m: &&str| !["preview", "exp", "lite", "thinking", "nano"].iter().any(|w| m.contains(w));
    let picked = match p {
        AiProvider::Gemini => usable
            .iter()
            .find(|m| **m == "gemini-flash-latest")
            .map(|m| m.to_string())
            .or_else(|| {
                newest(
                    usable
                        .iter()
                        .copied()
                        .filter(|m| m.contains("flash"))
                        .filter(stable)
                        .collect(),
                )
            })
            .or_else(|| newest(usable.iter().copied().filter(|m| m.contains("flash")).collect())),
        AiProvider::Openai => newest(usable.iter().copied().filter(|m| m.contains("mini")).filter(stable).collect()),
        AiProvider::Openrouter => {
            let free: Vec<&str> = usable.iter().copied().filter(|m| m.ends_with(":free")).collect();
            const FAMILIES: &[&str] = &["deepseek/", "meta-llama/", "qwen/", "google/gemma", "mistralai/"];
            FAMILIES
                .iter()
                .find_map(|f| free.iter().find(|m| m.starts_with(f)))
                .or_else(|| free.first())
                .map(|m| m.to_string())
        }
        _ => None,
    };
    picked.or_else(|| usable.first().map(|m| m.to_string()))
}

/// Free on OpenRouter (its own naming: the `:free` variant of a model).
pub fn free_model(id: &str) -> bool {
    id.ends_with(":free")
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
        conv.push_user("Hola", &[]).unwrap();
        conv.push_assistant("¿Qué tal?");
        conv.push_user("Bien", &[]).unwrap();
        let m = chat_messages(&conv, AiProvider::Openai, false).unwrap();
        assert_eq!(m[0]["role"], "system");
        assert_eq!(m[1], json!({ "role": "user", "content": "Hola" }));
        assert_eq!(m[2], json!({ "role": "assistant", "content": "¿Qué tal?" }));
        let req = chat_request(&conv, "gpt-x", AiProvider::Openai, &[]).unwrap();
        assert_eq!(req["stream"], true);
        assert_eq!(req["model"], "gpt-x");
    }

    #[test]
    fn images_become_data_urls_and_pdfs_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.png");
        std::fs::write(&png, [0x89, b'P', b'N', b'G']).unwrap();
        let mut conv = Conversation::default();
        conv.push_user("¿Qué es?", &[png.as_path()]).unwrap();
        let m = chat_messages(&conv, AiProvider::Openai, false).unwrap();
        let parts = m[1]["content"].as_array().unwrap();
        assert!(parts[0]["image_url"]["url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        let pdf = dir.path().join("a.pdf");
        std::fs::write(&pdf, b"%PDF-1.4").unwrap();
        let mut conv = Conversation::default();
        conv.push_user("Resume", &[pdf.as_path()]).unwrap();
        assert_eq!(
            chat_messages(&conv, AiProvider::Openai, false).unwrap_err(),
            "fileUnsupported"
        );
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
        // OpenAI without credit, as it really answers.
        assert_eq!(
            error_code(429, "You have no credits remaining. Add credits to continue using the API"),
            "billing"
        );
        // Gemini's free tier: a limit reached is a wait, not a bill…
        let gemini_limit = r#"[{"error":{"code":429,"message":"You exceeded your current quota, please check your plan and billing details.","status":"RESOURCE_EXHAUSTED"}}]"#;
        assert_eq!(error_code(429, gemini_limit), "rateLimited");
        // …and a limit of 0 is a model that is not free: pick another.
        assert_eq!(
            error_code(
                429,
                "Quota exceeded for metric: generate_content_free_tier_requests, limit: 0, model: gemini-x-pro"
            ),
            "model"
        );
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

    #[test]
    fn a_retired_model_names_its_successor() {
        let body = r#"[{"error":{"code":404,"message":"This model models/gemini-2.5-flash is no longer available to new users. Please update your code to use models/gemini-3.8-flash for the latest features.","status":"NOT_FOUND"}}]"#;
        assert_eq!(suggested_model(body).as_deref(), Some("gemini-3.8-flash"));
        assert_eq!(suggested_model("model not found"), None);
    }

    #[test]
    fn a_sensible_model_is_picked_from_the_providers_own_list() {
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let gemini = ids(&[
            "gemini-2.5-flash",
            "gemini-3.8-flash",
            "gemini-3.8-flash-lite",
            "gemini-3.9-flash-preview",
            "gemini-3.8-pro",
            "text-embedding-004",
            "gemini-3.8-flash-tts",
        ]);
        // The retired one is never picked again; the newest stable Flash is.
        assert_eq!(
            pick_model(AiProvider::Gemini, &gemini, "gemini-2.5-flash", None).as_deref(),
            Some("gemini-3.8-flash")
        );
        // The provider's suggestion wins when it is in the list (or the list is unknown).
        assert_eq!(
            pick_model(AiProvider::Gemini, &gemini, "gemini-2.5-flash", Some("gemini-3.8-pro")).as_deref(),
            Some("gemini-3.8-pro")
        );
        assert_eq!(
            pick_model(AiProvider::Gemini, &[], "x", Some("gemini-4-flash")).as_deref(),
            Some("gemini-4-flash")
        );
        let mut with_alias = gemini.clone();
        with_alias.push("gemini-flash-latest".into());
        assert_eq!(
            pick_model(AiProvider::Gemini, &with_alias, "", None).as_deref(),
            Some("gemini-flash-latest")
        );

        let openai = ids(&[
            "gpt-4o-mini",
            "gpt-5",
            "gpt-5-mini",
            "gpt-5-nano",
            "gpt-image-1",
            "whisper-1",
            "o3",
        ]);
        assert_eq!(
            pick_model(AiProvider::Openai, &openai, "", None).as_deref(),
            Some("gpt-5-mini")
        );

        let router = ids(&[
            "anthropic/claude-x",
            "openai/gpt-5",
            "deepseek/deepseek-chat:free",
            "agentica/coder:free",
        ]);
        assert_eq!(
            pick_model(AiProvider::Openrouter, &router, "", None).as_deref(),
            Some("deepseek/deepseek-chat:free")
        );
        assert!(free_model("deepseek/deepseek-chat:free") && !free_model("openai/gpt-5"));

        let local = ids(&["nomic-embed-text", "llama3.2"]);
        assert_eq!(pick_model(AiProvider::Ollama, &local, "", None).as_deref(), Some("llama3.2"));
        assert_eq!(pick_model(AiProvider::Ollama, &[], "", None), None);
    }

    #[test]
    fn tool_calls_stream_in_pieces_and_keep_geminis_signature() {
        // OpenAI: the call named first, its arguments in pieces, matched by index.
        let stream = "data: {\"choices\":[{\"delta\":{\"content\":\"Voy\"}}]}\n\
data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_a\",\"type\":\"function\",\"function\":{\"name\":\"open_app\",\"arguments\":\"\"}}]}}]}\n\
data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"{\\\"name\\\":\"}}]}}]}\n\
data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"Spotify\\\"}\"}}]}}]}\n\
data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":1,\"id\":\"call_b\",\"function\":{\"name\":\"media\",\"arguments\":\"{\\\"action\\\":\\\"next\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\
data: [DONE]\n";
        for size in [1, 9, 4000] {
            let mut p = ChatSseParser::default();
            let chars: Vec<char> = stream.chars().collect();
            for chunk in chars.chunks(size) {
                p.push(&chunk.iter().collect::<String>());
            }
            p.finish();
            let blocks = p.take_content();
            assert_eq!(blocks[0], json!({ "type": "text", "text": "Voy" }));
            assert_eq!(blocks[1]["input"], json!({ "name": "Spotify" }));
            assert_eq!(blocks[1]["id"], "call_a");
            assert_eq!(blocks[2]["name"], "media");
            assert_eq!(blocks[2]["input"]["action"], "next");
        }
        // Gemini: the whole call at once, no index, with its thought signature.
        let mut p = ChatSseParser::default();
        p.push("data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"tool_calls\":[{\"extra_content\":{\"google\":{\"thought_signature\":\"SIG\"}},\"function\":{\"arguments\":\"{\\\"query\\\":\\\"factura\\\"}\",\"name\":\"search_files\"},\"id\":\"function-call-1\",\"type\":\"function\"}]},\"finish_reason\":\"tool_calls\",\"index\":0}]}\n\ndata: [DONE]\n\n");
        let blocks = p.take_content();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["extra"]["google"]["thought_signature"], "SIG");

        // Sent back: the call with its signature, then its result as a tool message.
        let mut conv = Conversation::default();
        conv.push_user("busca mi factura", &[]).unwrap();
        conv.push_assistant_blocks(blocks);
        conv.push_tool_results(vec![crate::ai::tool_result(
            "function-call-1",
            json!("{\"found\":[]}"),
            false,
        )]);
        let tools = vec![json!({ "type": "function", "function": { "name": "search_files" } })];
        let req = chat_request(&conv, "gemini-x", AiProvider::Gemini, &tools).unwrap();
        let m = req["messages"].as_array().unwrap();
        assert!(m[0]["content"].as_str().unwrap().contains("act on the user's computer"));
        assert_eq!(m[2]["role"], "assistant");
        assert_eq!(m[2]["content"], Value::Null);
        assert_eq!(m[2]["tool_calls"][0]["extra_content"]["google"]["thought_signature"], "SIG");
        assert_eq!(m[2]["tool_calls"][0]["function"]["arguments"], "{\"query\":\"factura\"}");
        assert_eq!(
            m[3],
            json!({ "role": "tool", "tool_call_id": "function-call-1", "content": "{\"found\":[]}" })
        );
        assert_eq!(req["tools"][0]["function"]["name"], "search_files");
    }

    #[test]
    fn calls_without_a_signature_get_geminis_documented_stand_in() {
        let mut conv = Conversation::default();
        conv.push_user("abre spotify", &[]).unwrap();
        conv.push_assistant_blocks(vec![
            json!({ "type": "tool_use", "id": "toolu_1", "name": "open_app", "input": { "name": "Spotify" } }),
            json!({ "type": "tool_use", "id": "toolu_2", "name": "media", "input": { "action": "play" } }),
        ]);
        conv.push_tool_results(vec![
            crate::ai::tool_result("toolu_1", json!("ok"), false),
            crate::ai::tool_result(
                "toolu_2",
                json!([{ "type": "text", "text": "screen" }, { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": "AAAA" } }]),
                false,
            ),
        ]);
        let m = chat_messages(&conv, AiProvider::Gemini, true).unwrap();
        let calls = m[2]["tool_calls"].as_array().unwrap();
        assert_eq!(
            calls[0]["extra_content"]["google"]["thought_signature"],
            GEMINI_SKIP_SIGNATURE
        );
        assert!(calls[1].get("extra_content").is_none());
        assert_eq!(m[3]["role"], "tool");
        assert_eq!(m[4]["content"], "screen");
        // What a tool showed (a picture) follows as a user message.
        assert_eq!(m[5]["role"], "user");
        assert_eq!(m[5]["content"][1]["type"], "image_url");
        // Other providers get no Google data.
        let m = chat_messages(&conv, AiProvider::Openai, true).unwrap();
        assert!(m[2]["tool_calls"][0].get("extra_content").is_none());
    }

    #[test]
    fn a_model_without_tools_says_so() {
        assert_eq!(
            error_code(
                404,
                r#"{"error":{"message":"No endpoints found that support tool use. To learn more about provider routing, visit: https://openrouter.ai/docs/provider-routing","code":404}}"#
            ),
            "noTools"
        );
        assert_eq!(
            error_code(
                400,
                r#"{"error":{"message":"registry.ollama.ai/library/gemma3:4b does not support tools","type":"api_error"}}"#
            ),
            "noTools"
        );
        assert_eq!(error_code(404, "model not found"), "model");
    }
}
