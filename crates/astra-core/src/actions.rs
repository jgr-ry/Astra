//! What the chat's AI may do on the user's computer — open an app, a page of
//! Windows Settings or an app's own link, find and open the user's files,
//! control the music and the volume — always through ASTRA, and only after the
//! user allows it (once, or always for that kind of action; ADR 0014).
//!
//! Pure: the tools as the AIs see them, the checks on what an AI asks for, and
//! what is shown to the user. The app runs the actions through the platform layer.
//!
//! Tool use follows each provider's documentation: Anthropic's Messages API
//! (`tools` with `input_schema`, `tool_use` / `tool_result` blocks) and the
//! Chat Completions `tools` / `tool_calls` that OpenAI, Gemini, OpenRouter,
//! Ollama and LM Studio speak.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Every kind of action, in the order Settings lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActionKind {
    OpenApp,
    OpenSettings,
    OpenLink,
    SearchFiles,
    OpenFile,
    ReadFile,
    Media,
    Volume,
    DoNotDisturb,
    Screenshot,
    Clipboard,
    /// A reminder with words, at a time or after a delay.
    Remind,
}

impl ActionKind {
    pub const ALL: [ActionKind; 12] = [
        ActionKind::OpenApp,
        ActionKind::OpenSettings,
        ActionKind::OpenLink,
        ActionKind::SearchFiles,
        ActionKind::OpenFile,
        ActionKind::ReadFile,
        ActionKind::Media,
        ActionKind::Volume,
        ActionKind::DoNotDisturb,
        ActionKind::Screenshot,
        ActionKind::Clipboard,
        ActionKind::Remind,
    ];

    /// Its id in settings and in the UI.
    pub fn id(self) -> &'static str {
        match self {
            ActionKind::OpenApp => "openApp",
            ActionKind::OpenSettings => "openSettings",
            ActionKind::OpenLink => "openLink",
            ActionKind::SearchFiles => "searchFiles",
            ActionKind::OpenFile => "openFile",
            ActionKind::ReadFile => "readFile",
            ActionKind::Media => "media",
            ActionKind::Volume => "volume",
            ActionKind::DoNotDisturb => "doNotDisturb",
            ActionKind::Screenshot => "screenshot",
            ActionKind::Clipboard => "clipboard",
            ActionKind::Remind => "remind",
        }
    }

    pub fn parse(id: &str) -> Option<ActionKind> {
        ActionKind::ALL.into_iter().find(|k| k.id() == id)
    }

    /// The tool's name as the AI sees it.
    pub fn tool(self) -> &'static str {
        match self {
            ActionKind::OpenApp => "open_app",
            ActionKind::OpenSettings => "open_settings",
            ActionKind::OpenLink => "open_link",
            ActionKind::SearchFiles => "search_files",
            ActionKind::OpenFile => "open_file",
            ActionKind::ReadFile => "read_file",
            ActionKind::Media => "media",
            ActionKind::Volume => "set_volume",
            ActionKind::DoNotDisturb => "do_not_disturb",
            ActionKind::Screenshot => "screenshot",
            ActionKind::Clipboard => "copy_to_clipboard",
            ActionKind::Remind => "set_reminder",
        }
    }

    pub fn from_tool(name: &str) -> Option<ActionKind> {
        ActionKind::ALL.into_iter().find(|k| k.tool() == name)
    }

    /// Sends something of the user's to the AI (file names, contents, the
    /// screen): the card says so.
    pub fn shares(self) -> bool {
        matches!(self, ActionKind::SearchFiles | ActionKind::ReadFile | ActionKind::Screenshot)
    }

    /// Done at once when the question was said to «Oye ASTRA» (the user
    /// asked aloud for it, and nothing of theirs is shared, opened or
    /// written): an app, a Settings page, the music, the volume, Do not
    /// disturb, a reminder. Links, files, the screen and the clipboard
    /// still ask (in the island).
    pub fn quiet_by_voice(self) -> bool {
        matches!(
            self,
            ActionKind::OpenApp
                | ActionKind::OpenSettings
                | ActionKind::Media
                | ActionKind::Volume
                | ActionKind::DoNotDisturb
                | ActionKind::Remind
        )
    }
}

/// What ASTRA does when the AI asks for a kind of action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Policy {
    /// A card in the chat: allow once, always, or not.
    #[default]
    Ask,
    /// Without asking (the user chose "Always").
    Always,
    /// Not offered to the AI at all.
    Never,
}

/// The chat's actions in Settings › AI (kept in `ai.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ActionsConfig {
    /// The AI may ask to act on the computer at all.
    pub enabled: bool,
    /// Per kind (`openApp`…); a kind not listed asks.
    #[serde(deserialize_with = "lenient_policies")]
    pub policies: BTreeMap<ActionKind, Policy>,
}

impl Default for ActionsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            policies: BTreeMap::new(),
        }
    }
}

impl ActionsConfig {
    pub fn policy(&self, kind: ActionKind) -> Policy {
        if !self.enabled {
            return Policy::Never;
        }
        self.policies.get(&kind).copied().unwrap_or_default()
    }

    /// Whether the user is asked before `kind` runs: its policy says so,
    /// except for what [`ActionKind::quiet_by_voice`] lets go at once when
    /// the question was `spoken`. A kind turned off stays off.
    pub fn asks(&self, kind: ActionKind, spoken: bool) -> bool {
        self.policy(kind) == Policy::Ask && !(spoken && kind.quiet_by_voice())
    }
}

/// Kinds this version does not know (a newer ASTRA, a hand edit) are skipped.
fn lenient_policies<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<ActionKind, Policy>, D::Error> {
    let raw = BTreeMap::<String, Value>::deserialize(d).unwrap_or_default();
    Ok(raw
        .into_iter()
        .filter_map(|(k, v)| Some((ActionKind::parse(&k)?, serde_json::from_value(v).ok()?)))
        .collect())
}

/// What this computer can do (the platform layer and settings decide).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Abilities {
    /// Windows Settings pages (`ms-settings:`).
    pub settings_pages: bool,
    pub volume: bool,
    pub clipboard: bool,
    /// A screen capture that leaves ASTRA out by itself.
    pub screenshot: bool,
    pub media: bool,
}

impl Abilities {
    pub fn has(&self, kind: ActionKind) -> bool {
        match kind {
            ActionKind::OpenSettings => self.settings_pages,
            ActionKind::Volume => self.volume,
            ActionKind::Clipboard => self.clipboard,
            ActionKind::Screenshot => self.screenshot,
            ActionKind::Media => self.media,
            _ => true,
        }
    }
}

/// The kinds offered to the AI: possible here and not switched off.
pub fn offered(config: &ActionsConfig, abilities: &Abilities) -> Vec<ActionKind> {
    ActionKind::ALL
        .into_iter()
        .filter(|k| abilities.has(*k) && config.policy(*k) != Policy::Never)
        .collect()
}

/// App deep links ASTRA opens (each app documents its own): a link with any
/// other scheme is refused, so a page or file read by the AI cannot make it
/// start an arbitrary handler.
pub const APP_SCHEMES: &[&str] = &[
    "spotify",
    "steam",
    "discord",
    "ms-windows-store",
    "mailto",
    "msteams",
    "whatsapp",
    "slack",
    "tg",
    "zoommtg",
];

/// Most results a search gives the AI.
pub const MAX_RESULTS: usize = 25;
const DEFAULT_RESULTS: usize = 10;
/// Tool rounds in one answer, and actions in one answer.
pub const MAX_ROUNDS: usize = 6;
pub const MAX_ACTIONS: usize = 12;
const MAX_CLIPBOARD: usize = 100_000;

/// What kind of files a search looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    #[default]
    Any,
    Document,
    Image,
    Video,
    Audio,
    Folder,
}

impl FileKind {
    fn parse(s: &str) -> Option<FileKind> {
        Some(match s {
            "any" | "" => FileKind::Any,
            "document" | "documents" => FileKind::Document,
            "image" | "images" | "picture" | "photo" => FileKind::Image,
            "video" | "videos" => FileKind::Video,
            "audio" | "music" => FileKind::Audio,
            "folder" | "folders" | "directory" => FileKind::Folder,
            _ => return None,
        })
    }

    /// The kind of a file, from its extension (lower case, no dot).
    pub fn of(ext: &str) -> FileKind {
        const DOCS: &[&str] = &[
            "pdf", "doc", "docx", "odt", "rtf", "txt", "md", "xls", "xlsx", "ods", "csv", "ppt", "pptx", "odp", "pages",
            "numbers", "key", "epub", "json", "xml", "html", "htm",
        ];
        const IMAGES: &[&str] = &[
            "png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "heif", "tif", "tiff", "svg", "avif", "ico", "raw",
        ];
        const VIDEOS: &[&str] = &["mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v", "flv"];
        const AUDIO: &[&str] = &["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma"];
        if DOCS.contains(&ext) {
            FileKind::Document
        } else if IMAGES.contains(&ext) {
            FileKind::Image
        } else if VIDEOS.contains(&ext) {
            FileKind::Video
        } else if AUDIO.contains(&ext) {
            FileKind::Audio
        } else {
            FileKind::Any
        }
    }
}

/// Files that would run something when "opened": never opened by the AI
/// (apps go through `open_app`, which names them on the card).
pub fn runs_something(ext: &str) -> bool {
    const RUN: &[&str] = &[
        "exe",
        "com",
        "bat",
        "cmd",
        "ps1",
        "psm1",
        "vbs",
        "vbe",
        "js",
        "jse",
        "wsf",
        "wsh",
        "msi",
        "msix",
        "msp",
        "appx",
        "appxbundle",
        "appinstaller",
        "scr",
        "pif",
        "hta",
        "cpl",
        "lnk",
        "url",
        "reg",
        "jar",
        "inf",
        "application",
        "gadget",
        "sh",
        "desktop",
        "run",
        "appimage",
        "py",
        "pyw",
        "scf",
        "settingcontent-ms",
        "library-ms",
        "search-ms",
        // Also run something when opened on Windows.
        "msc",
        "chm",
        "appref-ms",
        "website",
        "diagcab",
        "xll",
        "wsc",
        "sct",
        "vb",
        "vbscript",
        "ps1xml",
        "psc1",
        "psd1",
        "msh",
        "msh1",
        "mst",
        "cab",
        "xbap",
        "msixbundle",
        "msu",
        "ws",
        "pyz",
        "pyzw",
        "jnlp",
    ];
    RUN.contains(&ext)
}

/// Media commands the AI may send.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaAction {
    PlayPause,
    Play,
    Pause,
    Next,
    Previous,
}

/// An action asked for, checked.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    OpenApp {
        name: String,
    },
    OpenSettings {
        page: String,
    },
    OpenLink {
        url: String,
    },
    SearchFiles {
        query: String,
        kind: FileKind,
        days: Option<u32>,
        limit: usize,
    },
    OpenFile {
        path: String,
        reveal: bool,
    },
    ReadFile {
        path: String,
    },
    Media {
        action: MediaAction,
    },
    Volume {
        level: Option<u8>,
        change: Option<i32>,
        mute: Option<bool>,
    },
    DoNotDisturb {
        on: bool,
    },
    Screenshot,
    Clipboard {
        text: String,
    },
    Remind {
        text: String,
        /// When, in words ("in 20 minutes", "at 17:30", "tomorrow at 9"): read
        /// by `reminders::parse` against the clock when it runs.
        when: String,
    },
}

impl Request {
    pub fn kind(&self) -> ActionKind {
        match self {
            Request::OpenApp { .. } => ActionKind::OpenApp,
            Request::OpenSettings { .. } => ActionKind::OpenSettings,
            Request::OpenLink { .. } => ActionKind::OpenLink,
            Request::SearchFiles { .. } => ActionKind::SearchFiles,
            Request::OpenFile { .. } => ActionKind::OpenFile,
            Request::ReadFile { .. } => ActionKind::ReadFile,
            Request::Media { .. } => ActionKind::Media,
            Request::Volume { .. } => ActionKind::Volume,
            Request::DoNotDisturb { .. } => ActionKind::DoNotDisturb,
            Request::Screenshot => ActionKind::Screenshot,
            Request::Clipboard { .. } => ActionKind::Clipboard,
            Request::Remind { .. } => ActionKind::Remind,
        }
    }

    /// What the card names: the app, the page, the link, the words searched…
    pub fn label(&self) -> String {
        match self {
            Request::OpenApp { name } => name.clone(),
            Request::OpenSettings { page } => page.clone(),
            Request::OpenLink { url } => url.clone(),
            Request::SearchFiles { query, .. } => query.clone(),
            Request::OpenFile { path, .. } | Request::ReadFile { path } => file_name(path),
            Request::Media { action } => serde_json::to_value(action)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default(),
            Request::Volume { level, change, mute } => match (level, change, mute) {
                (_, _, Some(true)) => "mute".into(),
                (_, _, Some(false)) if level.is_none() && change.is_none() => "unmute".into(),
                (Some(l), _, _) => format!("{l}"),
                (None, Some(c), _) => format!("{c:+}"),
                _ => String::new(),
            },
            Request::DoNotDisturb { on } => if *on { "on" } else { "off" }.into(),
            Request::Screenshot => String::new(),
            Request::Clipboard { text } => text.chars().take(80).collect(),
            Request::Remind { text, .. } => text.chars().take(80).collect(),
        }
    }
}

fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

fn text(input: &Value, key: &str, max: usize) -> Result<String, String> {
    let s = input
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("`{key}` is required"))?;
    if s.chars().count() > max {
        return Err(format!("`{key}` is too long"));
    }
    if s.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return Err(format!("`{key}` has control characters"));
    }
    Ok(s.to_string())
}

/// A tool call checked: what the AI asked for, or why not (said to the AI).
pub fn parse(tool: &str, input: &Value) -> Result<Request, String> {
    let kind = ActionKind::from_tool(tool).ok_or_else(|| format!("unknown tool `{tool}`"))?;
    Ok(match kind {
        ActionKind::OpenApp => Request::OpenApp {
            name: text(input, "name", 120)?,
        },
        ActionKind::OpenSettings => {
            let page = text(input, "page", 80)?;
            let page = page.strip_prefix("ms-settings:").unwrap_or(&page).to_ascii_lowercase();
            if !page.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                return Err("`page` must be an ms-settings page id such as \"bluetooth\"".into());
            }
            Request::OpenSettings { page }
        }
        ActionKind::OpenLink => {
            let url = text(input, "url", 2000)?;
            if link_scheme(&url).is_none() {
                return Err(format!(
                    "only https:// pages and these app links may be opened: {}",
                    APP_SCHEMES.join(", ")
                ));
            }
            Request::OpenLink { url }
        }
        ActionKind::SearchFiles => {
            let query = text(input, "query", 200)?;
            let kind = match input.get("kind").and_then(Value::as_str) {
                Some(k) => FileKind::parse(&k.to_ascii_lowercase()).ok_or("`kind` is not one of the allowed values")?,
                None => FileKind::Any,
            };
            let days = input
                .get("modified_within_days")
                .and_then(Value::as_u64)
                .map(|d| d.clamp(1, 3650) as u32);
            let limit = input
                .get("limit")
                .and_then(Value::as_u64)
                .map_or(DEFAULT_RESULTS, |l| (l as usize).clamp(1, MAX_RESULTS));
            Request::SearchFiles {
                query,
                kind,
                days,
                limit,
            }
        }
        ActionKind::OpenFile => Request::OpenFile {
            path: text(input, "path", 1024)?,
            reveal: input.get("reveal").and_then(Value::as_bool).unwrap_or(false),
        },
        ActionKind::ReadFile => Request::ReadFile {
            path: text(input, "path", 1024)?,
        },
        ActionKind::Media => {
            let action = match input.get("action").and_then(Value::as_str).unwrap_or("") {
                "play_pause" | "toggle" => MediaAction::PlayPause,
                "play" => MediaAction::Play,
                "pause" => MediaAction::Pause,
                "next" => MediaAction::Next,
                "previous" | "prev" => MediaAction::Previous,
                _ => return Err("`action` must be play_pause, play, pause, next or previous".into()),
            };
            Request::Media { action }
        }
        ActionKind::Volume => {
            let level = input
                .get("level")
                .and_then(Value::as_f64)
                .map(|l| l.round().clamp(0.0, 100.0) as u8);
            let change = input
                .get("change")
                .and_then(Value::as_f64)
                .map(|c| c.round().clamp(-100.0, 100.0) as i32);
            let mute = input.get("mute").and_then(Value::as_bool);
            if level.is_none() && change.is_none() && mute.is_none() {
                return Err("give `level`, `change` or `mute`".into());
            }
            Request::Volume { level, change, mute }
        }
        ActionKind::DoNotDisturb => Request::DoNotDisturb {
            on: input.get("on").and_then(Value::as_bool).ok_or("`on` is required")?,
        },
        ActionKind::Screenshot => Request::Screenshot,
        ActionKind::Clipboard => {
            let t = input.get("text").and_then(Value::as_str).ok_or("`text` is required")?;
            if t.is_empty() || t.chars().count() > MAX_CLIPBOARD {
                return Err("`text` is empty or too long".into());
            }
            Request::Clipboard { text: t.to_string() }
        }
        ActionKind::Remind => Request::Remind {
            text: text(input, "text", crate::reminders::MAX_TEXT)?,
            when: text(input, "when", 80)?,
        },
    })
}

/// The scheme of a link ASTRA may open (`https`, `spotify`…), lower case.
pub fn link_scheme(url: &str) -> Option<String> {
    if url.len() > 2000
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\\')
    {
        return None;
    }
    let (scheme, rest) = url.split_once(':')?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme == "https" || scheme == "http" {
        let host = rest.strip_prefix("//")?.split(['/', '?', '#']).next()?;
        // No credentials in the address, and a real host.
        return (!host.is_empty() && !host.contains('@')).then_some(scheme);
    }
    (APP_SCHEMES.contains(&scheme.as_str()) && !rest.is_empty()).then_some(scheme)
}

/// One tool as the AIs see it.
#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: String,
    pub schema: Value,
}

/// Only `type`, `properties`, `required`, `description` and `enum`: the JSON
/// Schema subset every provider accepts (Gemini's function declarations among them).
pub fn specs(kinds: &[ActionKind]) -> Vec<ToolSpec> {
    kinds
        .iter()
        .map(|&k| {
            let (description, schema) = match k {
                ActionKind::OpenApp => (
                    "Open an application installed on the user's computer by the name it has in the Start menu (for example \"Spotify\", \"Calculadora\", \"Visual Studio Code\"). If several apps match, the result lists them so you can ask the user.".to_string(),
                    json!({ "type": "object", "properties": { "name": { "type": "string", "description": "The app's name." } }, "required": ["name"] }),
                ),
                ActionKind::OpenSettings => (
                    "Open a page of Windows Settings by its ms-settings page id as documented by Microsoft, for example \"bluetooth\", \"display\", \"sound\", \"network-wifi\", \"windowsupdate\", \"defaultapps\", \"appsfeatures\", \"notifications\", \"mousetouchpad\", \"dateandtime\", \"privacy-microphone\", \"personalization-background\".".to_string(),
                    json!({ "type": "object", "properties": { "page": { "type": "string", "description": "The ms-settings page id, without \"ms-settings:\"." } }, "required": ["page"] }),
                ),
                ActionKind::OpenLink => (
                    format!(
                        "Open a web page (https://…) in the user's browser, or an installed app's own deep link to go straight to a section of it (for example spotify:search:lofi or steam://open/library). Only https and these app link schemes are allowed: {}.",
                        APP_SCHEMES.join(", ")
                    ),
                    json!({ "type": "object", "properties": { "url": { "type": "string" } }, "required": ["url"] }),
                ),
                ActionKind::SearchFiles => (
                    "Search the user's own folders (Desktop, Documents, Downloads, Pictures, Music, Videos) for files and folders whose name contains all the words given (any order, accents and case ignored). Returns the matches, newest and closest first, with their full path, size and date. Search with the few distinctive words of a name, not a sentence.".to_string(),
                    json!({ "type": "object", "properties": {
                        "query": { "type": "string", "description": "Words of the file or folder name." },
                        "kind": { "type": "string", "enum": ["any", "document", "image", "video", "audio", "folder"] },
                        "modified_within_days": { "type": "integer", "description": "Only items changed in the last N days." },
                        "limit": { "type": "integer", "description": "How many results (1-25, default 10)." }
                    }, "required": ["query"] }),
                ),
                ActionKind::OpenFile => (
                    "Open a file or folder found with search_files (or attached by the user) with its default app, or show it selected in its folder with reveal=true. Programs, scripts and shortcuts are never opened: use open_app for apps.".to_string(),
                    json!({ "type": "object", "properties": {
                        "path": { "type": "string", "description": "The full path, exactly as search_files returned it." },
                        "reveal": { "type": "boolean", "description": "Show it in its folder instead of opening it." }
                    }, "required": ["path"] }),
                ),
                ActionKind::ReadFile => (
                    "Read a file found with search_files so you can answer about what it says: text and code, images, and PDFs (PDFs only for Claude).".to_string(),
                    json!({ "type": "object", "properties": { "path": { "type": "string", "description": "The full path, exactly as search_files returned it." } }, "required": ["path"] }),
                ),
                ActionKind::Media => (
                    "Control the music or video playing on the computer (Spotify, a browser…).".to_string(),
                    json!({ "type": "object", "properties": { "action": { "type": "string", "enum": ["play_pause", "play", "pause", "next", "previous"] } }, "required": ["action"] }),
                ),
                ActionKind::Volume => (
                    "Change the computer's main volume: set it with level (0-100), raise or lower it with change (for example 10 or -10), or mute/unmute it with mute. The result says the volume afterwards.".to_string(),
                    json!({ "type": "object", "properties": {
                        "level": { "type": "integer" },
                        "change": { "type": "integer" },
                        "mute": { "type": "boolean" }
                    } }),
                ),
                ActionKind::DoNotDisturb => (
                    "Turn ASTRA's Do not disturb on or off (nothing opens by itself and sounds are quiet while it is on).".to_string(),
                    json!({ "type": "object", "properties": { "on": { "type": "boolean" } }, "required": ["on"] }),
                ),
                ActionKind::Screenshot => (
                    "Take a picture of the screen the user is on (ASTRA itself is left out) to see what they are looking at.".to_string(),
                    json!({ "type": "object", "properties": {} }),
                ),
                ActionKind::Clipboard => (
                    "Put text on the clipboard so the user can paste it.".to_string(),
                    json!({ "type": "object", "properties": { "text": { "type": "string" } }, "required": ["text"] }),
                ),
                ActionKind::Remind => (
                    "Set a reminder: ASTRA shows the text on the user's screen with a sound when the time comes (it works with ASTRA closed too, but not while the computer is off). Give the time in words: a delay (\"in 20 minutes\", \"in 2 hours\"), a time of day (\"at 17:30\", \"at 5pm\"), with a day if needed (\"tomorrow at 9\", \"on monday at 10am\"). The result says when it was set for.".to_string(),
                    json!({ "type": "object", "properties": {
                        "text": { "type": "string", "description": "What to remind the user of, in their language, short." },
                        "when": { "type": "string", "description": "When, in words: \"in 20 minutes\", \"at 17:30\", \"tomorrow at 9\"." }
                    }, "required": ["text", "when"] }),
                ),
            };
            ToolSpec {
                name: k.tool(),
                description,
                schema,
            }
        })
        .collect()
}

/// Anthropic's `tools` entries.
pub fn anthropic_tools(specs: &[ToolSpec]) -> Vec<Value> {
    specs
        .iter()
        .map(|s| json!({ "name": s.name, "description": s.description, "input_schema": s.schema }))
        .collect()
}

/// Chat Completions' `tools` entries.
pub fn function_tools(specs: &[ToolSpec]) -> Vec<Value> {
    specs
        .iter()
        .map(|s| json!({ "type": "function", "function": { "name": s.name, "description": s.description, "parameters": s.schema } }))
        .collect()
}

/// Added to the system prompt when tools are offered.
pub const PROMPT: &str = "You can act on the user's computer with the tools you are given. \
Use them only when the user asks for something to be done or found on their computer. \
ASTRA asks the user before each action unless they allowed that kind always; if a result says the user did not allow it, \
accept it and do not try again. Never say an action was done unless its result says so. \
When a search returns several files, say which ones and ask before opening or reading one if it is not clear which.";

/// How an action stands, as shown on its card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// Waiting for the user to allow it.
    Ask,
    Running,
    Done,
    Failed,
    /// The user said no (or did not answer in time).
    Denied,
}

/// A file or folder found, for the AI and for the card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub name: String,
    pub path: String,
    pub dir: bool,
    /// Bytes (0 for a folder).
    pub size: u64,
    /// Unix seconds.
    pub modified: u64,
    pub kind: FileKind,
}

/// One action on screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionView {
    /// The tool call's id.
    pub id: String,
    pub kind: ActionKind,
    pub status: Status,
    /// What it is about (the app, the link, the words searched…).
    pub label: String,
    /// More about it: the full path of a file, the app that was matched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// A variant of the kind the card names (`reveal`: show a file in its folder).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    /// Why it failed (a code the UI translates).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The app's icon (`data:` URL).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// What a search found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub found: Vec<Found>,
    /// Where in the reply's text it happened (UTF-16 units, as the page counts).
    pub at: usize,
    /// The AI it was done for (named on the card when it shares something).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
}

/// What a tool call gives back to the AI: `{"ok":…}` or `{"error":…}` as text.
pub fn result_text(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "{}".into())
}

/// Lower case, no accents, letters and digits only (words kept apart):
/// "Configuración" and "configuracion" are the same name.
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        };
        if c == ' ' && (out.is_empty() || out.ends_with(' ')) {
            continue;
        }
        out.push(c);
    }
    out.trim_end().to_string()
}

/// An app in the Start menu (Windows) or the applications menu (Linux).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    pub name: String,
    /// What starts it (an AppUserModelID or parsing name; a desktop file id).
    pub id: String,
}

/// The same apps under the names people use in another language.
const ALIASES: &[(&str, &str)] = &[
    ("calculator", "calculadora"),
    ("settings", "configuracion"),
    ("settings", "configuracio"),
    ("notepad", "bloc de notas"),
    ("file explorer", "explorador de archivos"),
    ("explorer", "explorador de archivos"),
    ("task manager", "administrador de tareas"),
    ("camera", "camara"),
    ("photos", "fotos"),
    ("clock", "reloj"),
    ("calendar", "calendario"),
    ("mail", "correo"),
    ("snipping tool", "recortes"),
    ("control panel", "panel de control"),
    ("store", "microsoft store"),
    ("weather", "el tiempo"),
    ("maps", "mapas"),
    ("vscode", "visual studio code"),
    ("vs code", "visual studio code"),
];

/// Which app the user meant: one, several to choose from, or none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppMatch {
    One(App),
    Many(Vec<App>),
    None,
}

pub fn match_app(apps: &[App], query: &str) -> AppMatch {
    let q = normalize(query);
    if q.is_empty() {
        return AppMatch::None;
    }
    let mut wanted = vec![q.clone()];
    for (a, b) in ALIASES {
        if q == *a {
            wanted.push((*b).to_string());
        } else if q == *b {
            wanted.push((*a).to_string());
        }
    }
    let uninstall = |n: &str| n.contains("uninstall") || n.contains("desinstal");
    let mut scored: Vec<(i32, &App)> = apps
        .iter()
        .filter_map(|a| {
            let n = normalize(&a.name);
            if uninstall(&n) && !uninstall(&q) {
                return None;
            }
            let words: Vec<&str> = n.split(' ').collect();
            let score = wanted
                .iter()
                .map(|w| {
                    let parts: Vec<&str> = w.split(' ').collect();
                    // Fewer words besides the ones asked for: closer to what was meant
                    // ("chrome" is Google Chrome before Chrome Remote Desktop).
                    let extra = 5 * words.len().saturating_sub(parts.len()).min(8) as i32;
                    if n == *w {
                        100
                    } else if parts.iter().all(|p| words.contains(p)) {
                        60 - extra
                    } else if parts.iter().all(|p| words.iter().any(|word| word.starts_with(p))) {
                        40 - extra
                    } else {
                        0
                    }
                })
                .max()
                .unwrap_or(0);
            (score > 0).then_some((score, a))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.len().cmp(&b.1.name.len())));
    match scored.as_slice() {
        [] => AppMatch::None,
        [(_, a)] => AppMatch::One((*a).clone()),
        [(best, a), (next, _), ..] if *best == 100 || best > next => AppMatch::One((*a).clone()),
        _ => AppMatch::Many(scored.iter().take(6).map(|(_, a)| (*a).clone()).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_are_named_and_described_for_every_provider() {
        let all = specs(&ActionKind::ALL);
        assert_eq!(all.len(), ActionKind::ALL.len());
        for s in &all {
            assert!(ActionKind::from_tool(s.name).is_some());
            assert_eq!(s.schema["type"], "object");
            // The subset Gemini accepts.
            let text = s.schema.to_string();
            assert!(!text.contains("additionalProperties") && !text.contains("$schema") && !text.contains("\"default\":"));
        }
        assert_eq!(anthropic_tools(&all)[0]["input_schema"]["required"][0], "name");
        assert_eq!(function_tools(&all)[0]["function"]["name"], "open_app");
    }

    #[test]
    fn policies_offer_and_ask() {
        let mut c = ActionsConfig::default();
        let can = Abilities {
            settings_pages: false,
            volume: true,
            clipboard: true,
            screenshot: false,
            media: true,
        };
        let o = offered(&c, &can);
        assert!(
            o.contains(&ActionKind::OpenApp) && !o.contains(&ActionKind::OpenSettings) && !o.contains(&ActionKind::Screenshot)
        );
        assert_eq!(c.policy(ActionKind::OpenApp), Policy::Ask);
        // Said aloud: an app opens at once; a file, a link or the screen still ask.
        assert!(c.asks(ActionKind::OpenApp, false) && !c.asks(ActionKind::OpenApp, true));
        assert!(!c.asks(ActionKind::OpenSettings, true) && !c.asks(ActionKind::Volume, true));
        for k in [
            ActionKind::OpenLink,
            ActionKind::OpenFile,
            ActionKind::ReadFile,
            ActionKind::SearchFiles,
            ActionKind::Screenshot,
            ActionKind::Clipboard,
        ] {
            assert!(c.asks(k, true), "{k:?}");
        }
        c.policies.insert(ActionKind::Volume, Policy::Never);
        c.policies.insert(ActionKind::OpenApp, Policy::Always);
        assert!(!offered(&c, &can).contains(&ActionKind::Volume));
        assert_eq!(c.policy(ActionKind::OpenApp), Policy::Always);
        assert!(!c.asks(ActionKind::Volume, true), "off is not asked: it is not done");
        c.enabled = false;
        assert!(offered(&c, &can).is_empty());
        // Kinds a newer ASTRA wrote are skipped; the rest is kept.
        let read: ActionsConfig =
            serde_json::from_str(r#"{"enabled":true,"policies":{"openApp":"always","teleport":"always","volume":"sometimes"}}"#)
                .unwrap();
        assert_eq!(read.policies.len(), 1);
        assert_eq!(read.policy(ActionKind::OpenApp), Policy::Always);
        assert_eq!(
            serde_json::to_value(&read).unwrap(),
            json!({ "enabled": true, "policies": { "openApp": "always" } })
        );
    }

    #[test]
    fn calls_are_checked() {
        assert_eq!(
            parse("open_app", &json!({ "name": " Spotify " })),
            Ok(Request::OpenApp { name: "Spotify".into() })
        );
        assert!(parse("open_app", &json!({})).is_err());
        assert!(parse("rm_rf", &json!({})).is_err());
        assert_eq!(
            parse("open_settings", &json!({ "page": "ms-settings:Bluetooth" })),
            Ok(Request::OpenSettings {
                page: "bluetooth".into()
            })
        );
        assert!(parse("open_settings", &json!({ "page": "x&calc" })).is_err());
        let s = parse(
            "search_files",
            &json!({ "query": "factura", "kind": "document", "limit": 400, "modified_within_days": 7 }),
        )
        .unwrap();
        assert_eq!(
            s,
            Request::SearchFiles {
                query: "factura".into(),
                kind: FileKind::Document,
                days: Some(7),
                limit: MAX_RESULTS
            }
        );
        assert!(parse("search_files", &json!({ "query": "x", "kind": "secrets" })).is_err());
        assert_eq!(
            parse("set_volume", &json!({ "level": 130 })),
            Ok(Request::Volume {
                level: Some(100),
                change: None,
                mute: None
            })
        );
        assert!(parse("set_volume", &json!({})).is_err());
        assert_eq!(
            parse("media", &json!({ "action": "next" })),
            Ok(Request::Media {
                action: MediaAction::Next
            })
        );
        assert!(parse("copy_to_clipboard", &json!({ "text": "" })).is_err());
        assert_eq!(
            parse("open_file", &json!({ "path": "C:\\a\\b.pdf" })).unwrap().label(),
            "b.pdf"
        );
    }

    #[test]
    fn only_web_pages_and_known_app_links_open() {
        assert_eq!(link_scheme("https://example.com/a?b").as_deref(), Some("https"));
        assert_eq!(link_scheme("spotify:search:lofi").as_deref(), Some("spotify"));
        assert_eq!(link_scheme("STEAM://open/library").as_deref(), Some("steam"));
        for bad in [
            "file:///C:/Windows/System32/calc.exe",
            "ms-msdt:/id PCWDiagnostic",
            "search-ms:query=x&crumb=location:\\\\evil\\share",
            "javascript:alert(1)",
            "https://user:pw@example.com",
            "https://",
            "https://a.com/ b",
            "ms-settings:display",
            "spotify:",
            "vbscript:x",
        ] {
            assert_eq!(link_scheme(bad), None, "{bad}");
        }
    }

    #[test]
    fn apps_are_found_by_the_name_people_use() {
        let apps: Vec<App> = [
            ("Spotify", "spotify"),
            ("Calculadora", "calc"),
            ("Configuración", "settings"),
            ("Configuración del sistema", "msconfig"),
            ("Visual Studio Code", "code"),
            ("Zen", "zen"),
            ("Zen Private Browsing", "zenp"),
            ("Steam", "steam"),
            ("Steam Support Center", "steam-help"),
            ("Uninstall Steam", "steam-un"),
            ("Google Chrome", "chrome"),
            ("Chrome Remote Desktop", "crd"),
        ]
        .iter()
        .map(|(n, id)| App {
            name: (*n).into(),
            id: (*id).into(),
        })
        .collect();
        let one = |q: &str| match match_app(&apps, q) {
            AppMatch::One(a) => a.id,
            other => panic!("{q}: {other:?}"),
        };
        assert_eq!(one("spotify"), "spotify");
        assert_eq!(one("Calculator"), "calc");
        assert_eq!(one("configuracion"), "settings");
        assert_eq!(one("Settings"), "settings");
        assert_eq!(one("vs code"), "code");
        assert_eq!(one("code"), "code");
        assert_eq!(one("zen"), "zen");
        assert_eq!(one("steam"), "steam");
        assert_eq!(one("google chrome"), "chrome");
        assert_eq!(one("chrome"), "chrome");
        assert_eq!(one("calc"), "calc");
        assert_eq!(match_app(&apps, "photoshop"), AppMatch::None);
        assert_eq!(normalize("  Configuración   del Sistema!"), "configuracion del sistema");
    }

    #[test]
    fn programs_are_never_opened_as_files() {
        for ext in [
            "exe",
            "bat",
            "ps1",
            "lnk",
            "msi",
            "vbs",
            "js",
            "reg",
            "appimage",
            "desktop",
            "msc",
            "chm",
            "appref-ms",
            "xll",
            "website",
            "cab",
            // Installed or run just the same as msix, js or py.
            "msixbundle",
            "msu",
            "ws",
            "pyz",
            "pyzw",
            "jnlp",
        ] {
            assert!(runs_something(ext), "{ext}");
        }
        for ext in ["pdf", "png", "docx", "mp3", "txt"] {
            assert!(!runs_something(ext), "{ext}");
        }
        assert_eq!(FileKind::of("jpeg"), FileKind::Image);
        assert_eq!(FileKind::of("docx"), FileKind::Document);
        assert_eq!(FileKind::of("zip"), FileKind::Any);
    }
}
