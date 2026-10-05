//! `.astra-backup`: every setting in one readable file, to move ASTRA to
//! another PC or to go back to how it was.
//!
//! The file is JSON: a small header and each configuration file as it is on
//! disk. **Secrets are never included** (API keys, tokens): they stay in
//! Windows' Credential Manager and are entered again on a new PC. Nothing
//! leaves the computer unless the user saves the file somewhere that syncs.
//!
//! Restoring checks every file against the schema this version understands
//! (migrations included) before writing anything, and writes each one
//! atomically through the normal config path.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{
    self, AiConfig, AppearanceConfig, ConfigDomain, DeveloperConfig, FeaturesConfig, GeneralConfig, IntegrationsConfig,
    MotionConfig, NotificationsConfig, ShortcutsConfig,
};

pub const FORMAT: &str = "astra-backup";
pub const VERSION: u32 = 1;
pub const EXTENSION: &str = "astra-backup";
/// Far more than any real backup; protects against picking the wrong file.
pub const MAX_BYTES: usize = 2 * 1024 * 1024;
/// Backups kept in ASTRA's own folder (the oldest go first).
pub const KEEP: usize = 12;

type Check = fn(&[u8]) -> Result<(), String>;

/// The configuration files a backup carries, and how each one is checked.
const DOMAINS: &[(&str, Check)] = &[
    (GeneralConfig::FILE, config::check::<GeneralConfig>),
    (AppearanceConfig::FILE, config::check::<AppearanceConfig>),
    (MotionConfig::FILE, config::check::<MotionConfig>),
    (AiConfig::FILE, config::check::<AiConfig>),
    (IntegrationsConfig::FILE, config::check::<IntegrationsConfig>),
    (ShortcutsConfig::FILE, config::check::<ShortcutsConfig>),
    (DeveloperConfig::FILE, config::check::<DeveloperConfig>),
    (FeaturesConfig::FILE, config::check::<FeaturesConfig>),
    (NotificationsConfig::FILE, config::check::<NotificationsConfig>),
    ("automations.json", check_automations),
];

fn check_automations(bytes: &[u8]) -> Result<(), String> {
    config::check::<crate::automations::AutomationsConfig>(bytes)?;
    // The same rules Settings enforces (valid steps, unique ids, at most 50).
    let rules: crate::automations::AutomationsConfig =
        serde_json::from_slice(bytes).map_err(|e| format!("does not match schema: {e}"))?;
    crate::automations::validate(&rules)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub format: String,
    pub version: u32,
    pub app_version: String,
    pub created_at_ms: i64,
    /// Configuration file name → its contents.
    pub config: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub app_version: String,
    pub created_at_ms: i64,
    /// Which settings it holds ("general", "ai"…), in a stable order.
    pub parts: Vec<String>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum BackupError {
    #[error("too large to be an ASTRA backup")]
    TooLarge,
    #[error("not an ASTRA backup")]
    NotABackup,
    #[error("made by a newer ASTRA")]
    FromFuture,
    #[error("{file}: {reason}")]
    BadFile { file: String, reason: String },
    #[error("{0}")]
    Io(String),
}

impl BackupError {
    /// A short code the UI translates (`backups.error.<code>`).
    pub fn code(&self) -> &'static str {
        match self {
            BackupError::TooLarge => "tooLarge",
            BackupError::NotABackup => "notABackup",
            BackupError::FromFuture => "fromFuture",
            BackupError::BadFile { .. } => "badFile",
            BackupError::Io(_) => "disk",
        }
    }
}

/// Reads the current configuration into a backup. Missing files are skipped
/// (they are defaults); a file that is not valid JSON is skipped too — it would
/// be quarantined at the next start anyway.
pub fn create(config_dir: &Path, app_version: &str, now_ms: i64) -> Backup {
    let mut files = BTreeMap::new();
    for (name, _) in DOMAINS {
        let Ok(bytes) = std::fs::read(config_dir.join(name)) else {
            continue;
        };
        if let Ok(value @ Value::Object(_)) = serde_json::from_slice::<Value>(&bytes) {
            files.insert((*name).to_string(), value);
        }
    }
    Backup {
        format: FORMAT.into(),
        version: VERSION,
        app_version: app_version.into(),
        created_at_ms: now_ms,
        config: files,
    }
}

pub fn encode(backup: &Backup) -> Vec<u8> {
    let mut out = serde_json::to_vec_pretty(backup).unwrap_or_default();
    out.push(b'\n');
    out
}

/// Parses and checks a backup. Nothing is written.
pub fn decode(bytes: &[u8]) -> Result<Backup, BackupError> {
    if bytes.len() > MAX_BYTES {
        return Err(BackupError::TooLarge);
    }
    let backup: Backup = serde_json::from_slice(bytes).map_err(|_| BackupError::NotABackup)?;
    if backup.format != FORMAT {
        return Err(BackupError::NotABackup);
    }
    if backup.version > VERSION {
        return Err(BackupError::FromFuture);
    }
    for (name, value) in &backup.config {
        let Some((_, check)) = DOMAINS.iter().find(|(n, _)| n == name) else {
            return Err(BackupError::BadFile {
                file: name.clone(),
                reason: "unknown settings file".into(),
            });
        };
        let bytes = serde_json::to_vec(value).unwrap_or_default();
        check(&bytes).map_err(|reason| BackupError::BadFile {
            file: name.clone(),
            reason,
        })?;
    }
    Ok(backup)
}

pub fn summary(backup: &Backup) -> Summary {
    Summary {
        app_version: backup.app_version.clone(),
        created_at_ms: backup.created_at_ms,
        parts: DOMAINS
            .iter()
            .filter(|(n, _)| backup.config.contains_key(*n))
            .map(|(n, _)| n.trim_end_matches(".json").to_string())
            .collect(),
    }
}

/// Writes a checked backup's files into `config_dir`, each atomically. Files
/// the backup does not hold are left as they are.
pub fn restore(config_dir: &Path, backup: &Backup) -> Result<(), BackupError> {
    std::fs::create_dir_all(config_dir).map_err(|e| BackupError::Io(e.to_string()))?;
    for (name, value) in &backup.config {
        let mut text = serde_json::to_vec_pretty(value).map_err(|e| BackupError::Io(e.to_string()))?;
        text.push(b'\n');
        write_atomic(&config_dir.join(name), &text).map_err(|e| BackupError::Io(e.to_string()))?;
    }
    Ok(())
}

/// Temp file in the same folder, flushed, then renamed over the target.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let temp = path.with_file_name(crate::config::store_temp_name(name));
    {
        let mut f = std::fs::File::create(&temp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&temp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

/// The backups in ASTRA's own folder, newest first.
pub fn list(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == EXTENSION))
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    found.into_iter().map(|(_, p)| p).collect()
}

/// Deletes the oldest backups in ASTRA's own folder beyond `keep`.
pub fn prune(dir: &Path, keep: usize) {
    for old in list(dir).into_iter().skip(keep) {
        let _ = std::fs::remove_file(old);
    }
}

/// A file name for a backup made at local time `stamp` ("2026-10-05 10.42").
pub fn file_name(stamp: &str, label: Option<&str>) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ' ') {
                    c
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .trim()
            .to_string()
    };
    match label {
        Some(l) => format!("ASTRA {} {}.{EXTENSION}", clean(stamp), clean(l)),
        None => format!("ASTRA {}.{EXTENSION}", clean(stamp)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, value: Value) {
        std::fs::write(dir.join(name), serde_json::to_vec(&value).unwrap()).unwrap();
    }

    #[test]
    fn round_trip_carries_settings_but_never_secrets() {
        let dir = tempfile::tempdir().unwrap();
        config::save(
            dir.path(),
            &GeneralConfig {
                do_not_disturb: true,
                ..GeneralConfig::default()
            },
        )
        .unwrap();
        config::save(dir.path(), &AiConfig::default()).unwrap();
        // Something that is not a settings file must not travel.
        std::fs::write(dir.path().join("notes.txt"), "sk-ant-secret").unwrap();

        let b = create(dir.path(), "0.1.0", 1_000);
        let bytes = encode(&b);
        assert!(!String::from_utf8_lossy(&bytes).contains("sk-ant"));
        let back = decode(&bytes).unwrap();
        assert_eq!(back, b);
        assert_eq!(summary(&back).parts, vec!["general", "ai"]);

        let other = tempfile::tempdir().unwrap();
        restore(other.path(), &back).unwrap();
        let general = config::load::<GeneralConfig>(other.path());
        assert!(general.value.do_not_disturb);
        assert_eq!(general.outcome, config::LoadOutcome::Loaded);
    }

    #[test]
    fn anything_else_is_refused_before_writing() {
        assert_eq!(decode(b"hello"), Err(BackupError::NotABackup));
        assert_eq!(
            decode(br#"{"format":"zip","version":1,"appVersion":"","createdAtMs":0,"config":{}}"#),
            Err(BackupError::NotABackup)
        );
        assert_eq!(
            decode(br#"{"format":"astra-backup","version":9,"appVersion":"","createdAtMs":0,"config":{}}"#),
            Err(BackupError::FromFuture)
        );
        assert_eq!(decode(&vec![b' '; MAX_BYTES + 1]), Err(BackupError::TooLarge));

        let unknown = br#"{"format":"astra-backup","version":1,"appVersion":"","createdAtMs":0,"config":{"../evil.json":{"schemaVersion":1}}}"#;
        assert!(matches!(decode(unknown), Err(BackupError::BadFile { .. })));
        let future = br#"{"format":"astra-backup","version":1,"appVersion":"","createdAtMs":0,"config":{"general.json":{"schemaVersion":999}}}"#;
        assert!(matches!(decode(future), Err(BackupError::BadFile { .. })));
        let broken = br#"{"format":"astra-backup","version":1,"appVersion":"","createdAtMs":0,"config":{"general.json":{"displayMode":3}}}"#;
        assert!(matches!(decode(broken), Err(BackupError::BadFile { .. })));
    }

    #[test]
    fn invalid_files_are_left_out_of_a_new_backup() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("general.json"), "{ not json").unwrap();
        write(dir.path(), "motion.json", serde_json::json!({ "schemaVersion": 1 }));
        let b = create(dir.path(), "0.1.0", 0);
        assert_eq!(b.config.keys().collect::<Vec<_>>(), vec!["motion.json"]);
    }

    #[test]
    fn names_are_safe_and_old_backups_are_pruned() {
        assert_eq!(file_name("2026-10-05 10.42", None), "ASTRA 2026-10-05 10.42.astra-backup");
        assert_eq!(
            file_name("2026/10/05", Some("before restore")),
            "ASTRA 2026-10-05 before restore.astra-backup"
        );
        let dir = tempfile::tempdir().unwrap();
        for i in 0..5 {
            std::fs::write(dir.path().join(format!("{i}.{EXTENSION}")), "{}").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        std::fs::write(dir.path().join("keep.txt"), "x").unwrap();
        prune(dir.path(), 2);
        let left: Vec<_> = list(dir.path())
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(left, vec!["4.astra-backup", "3.astra-backup"]);
        assert!(dir.path().join("keep.txt").exists());
    }
}
