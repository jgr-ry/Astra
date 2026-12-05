//! Localisation shared by Rust and the UI.
//!
//! Messages live in `locales/<tag>.json` (nested objects, flattened to dotted
//! keys). The language is either chosen by the user or follows Windows' display
//! language; a manual choice always wins (spec §48–49). Fallback chain:
//! exact tag → same language (es-MX → es-ES) → en-US.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

use crate::config::LanguagePref;

pub const FALLBACK: &str = "en-US";

/// Locales that ship with ASTRA: (tag, JSON).
pub const BUNDLED: &[(&str, &str)] = &[
    ("en-US", include_str!("../../../locales/en-US.json")),
    ("es-ES", include_str!("../../../locales/es-ES.json")),
    ("ca-ES", include_str!("../../../locales/ca-ES.json")),
];

pub fn supported() -> Vec<&'static str> {
    BUNDLED.iter().map(|(tag, _)| *tag).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LanguageSource {
    Manual,
    System,
    Fallback,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedLanguage {
    pub tag: String,
    pub source: LanguageSource,
    /// The Windows language that was detected (shown as "Detected: …").
    pub detected: Option<String>,
}

fn primary(tag: &str) -> String {
    tag.split(['-', '_']).next().unwrap_or(tag).to_ascii_lowercase()
}

/// Best supported tag for `wanted`, or None.
pub fn match_tag(wanted: &str, supported: &[&str]) -> Option<String> {
    let wanted = wanted.replace('_', "-");
    if let Some(exact) = supported.iter().find(|s| s.eq_ignore_ascii_case(&wanted)) {
        return Some(exact.to_string());
    }
    let lang = primary(&wanted);
    supported.iter().find(|s| primary(s) == lang).map(|s| s.to_string())
}

pub fn resolve(pref: &LanguagePref, system_languages: &[String], supported: &[&str]) -> ResolvedLanguage {
    let detected = system_languages.first().cloned();
    if let LanguagePref::Manual(tag) = pref {
        if let Some(tag) = match_tag(tag, supported) {
            return ResolvedLanguage {
                tag,
                source: LanguageSource::Manual,
                detected,
            };
        }
    }
    for lang in system_languages {
        if let Some(tag) = match_tag(lang, supported) {
            return ResolvedLanguage {
                tag,
                source: LanguageSource::System,
                detected,
            };
        }
    }
    ResolvedLanguage {
        tag: FALLBACK.to_string(),
        source: LanguageSource::Fallback,
        detected,
    }
}

fn flatten(prefix: &str, value: &Value, out: &mut HashMap<String, String>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                let key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten(&key, v, out);
            }
        }
        Value::String(s) => {
            out.insert(prefix.to_string(), s.clone());
        }
        _ => {}
    }
}

/// Messages for one language, falling back to en-US, then to the key itself.
#[derive(Debug, Clone)]
pub struct Catalog {
    pub tag: String,
    messages: HashMap<String, String>,
    fallback: HashMap<String, String>,
}

fn parse(json: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Ok(v) = serde_json::from_str::<Value>(json) {
        flatten("", &v, &mut out);
    }
    if cfg!(target_os = "linux") {
        for_linux(&mut out);
    }
    out
}

/// The few messages that name Windows have Linux words under `linux.*`
/// ("Start with the session", "system keyring"…): on Linux those win.
fn for_linux(messages: &mut HashMap<String, String>) {
    let linux: Vec<(String, String)> = messages
        .iter()
        .filter_map(|(k, v)| Some((k.strip_prefix("linux.")?.to_string(), v.clone())))
        .collect();
    messages.extend(linux);
}

impl Catalog {
    pub fn bundled(tag: &str) -> Catalog {
        let find = |t: &str| {
            BUNDLED
                .iter()
                .find(|(x, _)| *x == t)
                .map(|(_, j)| parse(j))
                .unwrap_or_default()
        };
        Catalog {
            tag: tag.to_string(),
            messages: find(tag),
            fallback: find(FALLBACK),
        }
    }

    /// Every message under `prefix.` (the fallback's where missing), keyed
    /// by the rest of the key: for a page that carries its own words.
    pub fn section(&self, prefix: &str) -> std::collections::BTreeMap<String, String> {
        let head = format!("{prefix}.");
        let mut out = std::collections::BTreeMap::new();
        for m in [&self.fallback, &self.messages] {
            for (k, v) in m {
                if let Some(rest) = k.strip_prefix(&head) {
                    out.insert(rest.to_string(), v.clone());
                }
            }
        }
        out
    }

    /// Message for `key` with `{name}` placeholders replaced.
    pub fn t(&self, key: &str, args: &[(&str, &str)]) -> String {
        let raw = self.messages.get(key).or_else(|| self.fallback.get(key));
        let Some(raw) = raw else {
            tracing::warn!(target: "core", key, "missing translation");
            return key.to_string();
        };
        let mut text = raw.clone();
        for (name, value) in args {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUP: &[&str] = &["en-US", "es-ES", "ca-ES"];

    fn sys(tags: &[&str]) -> Vec<String> {
        tags.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn system_language_is_used_when_auto() {
        let r = resolve(&LanguagePref::Auto, &sys(&["es-ES"]), SUP);
        assert_eq!(r.tag, "es-ES");
        assert_eq!(r.source, LanguageSource::System);
        assert_eq!(r.detected.as_deref(), Some("es-ES"));
    }

    #[test]
    fn regional_variant_falls_back_to_language() {
        assert_eq!(resolve(&LanguagePref::Auto, &sys(&["es-MX"]), SUP).tag, "es-ES");
        assert_eq!(resolve(&LanguagePref::Auto, &sys(&["en-GB"]), SUP).tag, "en-US");
    }

    #[test]
    fn unsupported_falls_back_to_english() {
        let r = resolve(&LanguagePref::Auto, &sys(&["ja-JP"]), SUP);
        assert_eq!(r.tag, "en-US");
        assert_eq!(r.source, LanguageSource::Fallback);
    }

    #[test]
    fn later_system_preferences_are_tried() {
        assert_eq!(resolve(&LanguagePref::Auto, &sys(&["ja-JP", "ca-ES"]), SUP).tag, "ca-ES");
    }

    #[test]
    fn manual_choice_wins_over_windows() {
        let r = resolve(&LanguagePref::Manual("ca-ES".into()), &sys(&["es-ES"]), SUP);
        assert_eq!(r.tag, "ca-ES");
        assert_eq!(r.source, LanguageSource::Manual);
    }

    #[test]
    fn bundled_catalogs_have_the_same_keys() {
        let en = parse(BUNDLED[0].1);
        assert_eq!(supported(), vec!["en-US", "es-ES", "ca-ES"]);
        for (tag, json) in BUNDLED {
            let other = parse(json);
            let mut missing: Vec<_> = en.keys().filter(|k| !other.contains_key(*k)).collect();
            missing.sort();
            assert!(missing.is_empty(), "{tag} is missing {missing:?}");
            let mut extra: Vec<_> = other.keys().filter(|k| !en.contains_key(*k)).collect();
            extra.sort();
            assert!(extra.is_empty(), "{tag} has keys en-US lacks: {extra:?}");
            // The same placeholders in every language, or a value goes missing in one.
            for (k, v) in &en {
                let holes = |s: &str| {
                    let mut h: Vec<String> = s
                        .split('{')
                        .skip(1)
                        .filter_map(|p| p.split('}').next().map(str::to_string))
                        .collect();
                    h.sort();
                    h
                };
                assert_eq!(holes(v), holes(&other[k]), "{tag}: {k} placeholders differ");
            }
        }
    }

    #[test]
    fn catalan_is_whole_and_its_own() {
        let ca = Catalog::bundled("ca-ES");
        assert_eq!(ca.t("tray.quit", &[]), "Surt de l'ASTRA");
        assert_eq!(ca.t("settings.title", &[]), "Configuració de l'ASTRA");
        // Valencian, Andorran or an older tag all land on the one Catalan.
        for want in ["ca-ES-valencia", "ca-AD", "ca", "CA-es"] {
            assert_eq!(match_tag(want, &supported()).as_deref(), Some("ca-ES"), "{want}");
        }
        assert_eq!(resolve(&LanguagePref::Auto, &sys(&["ca-ES"]), &supported()).tag, "ca-ES");
    }

    #[test]
    fn linux_words_replace_existing_messages_only() {
        let mut m: HashMap<String, String> = [
            ("settings.general.autostart", "Start with Windows"),
            ("linux.settings.general.autostart", "Start with the session"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        for_linux(&mut m);
        assert_eq!(m["settings.general.autostart"], "Start with the session");
        // Every Linux word stands for a message that exists.
        for (_, json) in BUNDLED {
            let mut raw = HashMap::new();
            flatten("", &serde_json::from_str::<Value>(json).unwrap(), &mut raw);
            for k in raw.keys().filter_map(|k| k.strip_prefix("linux.")) {
                assert!(raw.contains_key(k), "linux.{k} replaces nothing");
            }
        }
    }

    #[test]
    fn placeholders_and_fallbacks() {
        let es = Catalog::bundled("es-ES");
        assert_eq!(es.t("tray.quit", &[]), "Salir de ASTRA");
        assert!(es
            .t("notice.configRecovered", &[("file", "general.json.corrupt-1")])
            .contains("general.json.corrupt-1"));
        assert_eq!(es.t("does.not.exist", &[]), "does.not.exist");
    }
}
