use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

const VERSION_KEY: &str = "schemaVersion";

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum MigrationError {
    #[error("no migration from schema version {0}")]
    Unsupported(u32),
    #[error("migration failed: {0}")]
    Invalid(String),
}

/// A configuration domain stored in its own file.
pub trait ConfigDomain: Serialize + DeserializeOwned + Default + Clone {
    /// File name inside the directory it is loaded from, e.g. `general.json`.
    const FILE: &'static str;
    /// Current schema version. Bump it and extend `migrate` together.
    const VERSION: u32;

    /// Upgrades the JSON of version `from` to version `from + 1`.
    fn migrate(from: u32, value: Value) -> Result<Value, MigrationError> {
        let _ = value;
        Err(MigrationError::Unsupported(from))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LoadOutcome {
    /// No file yet: defaults.
    Fresh,
    Loaded,
    Migrated {
        from: u32,
    },
    /// Written by a newer ASTRA: read leniently, must not be saved over.
    FromFuture {
        version: u32,
    },
    /// The file could not be used; it was moved aside.
    Recovered {
        reason: String,
        quarantined: Option<PathBuf>,
        from_backup: bool,
    },
}

#[derive(Debug, Clone)]
pub struct Loaded<T> {
    pub value: T,
    pub outcome: LoadOutcome,
}

impl<T> Loaded<T> {
    /// False when saving would destroy data: written by a newer version, or a
    /// file that is still there but could not be read (locked, unreadable).
    pub fn writable(&self) -> bool {
        !matches!(
            self.outcome,
            LoadOutcome::FromFuture { .. } | LoadOutcome::Recovered { quarantined: None, .. }
        )
    }
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".bak");
    path.with_file_name(name)
}

/// A temp file name no other save (another thread, the same file) can be using.
pub(crate) fn temp_name(file: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!("{file}.tmp-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

fn stamp() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Parses and migrates one file's bytes.
fn decode<T: ConfigDomain>(bytes: &[u8]) -> Result<(T, LoadOutcome), String> {
    let mut value: Value = serde_json::from_slice(bytes).map_err(|e| format!("invalid JSON: {e}"))?;
    let Value::Object(map) = &mut value else {
        return Err("not a JSON object".into());
    };
    let version = match map.get(VERSION_KEY) {
        // Beyond u32: certainly not a version this ASTRA wrote.
        Some(v) => u32::try_from(v.as_u64().ok_or("schemaVersion is not a number")?).unwrap_or(u32::MAX),
        None => return Err("missing schemaVersion".into()),
    };

    if version > T::VERSION {
        // Lenient read of what we understand; `#[serde(default)]` fills the rest.
        // What a newer ASTRA wrote is never moved aside: if even that fails
        // (a value this version has no word for), defaults this session, and
        // the file stays for when ASTRA is updated again.
        let parsed: T = serde_json::from_value(value).unwrap_or_default();
        return Ok((parsed, LoadOutcome::FromFuture { version }));
    }

    let mut current = version;
    while current < T::VERSION {
        value = T::migrate(current, value).map_err(|e| e.to_string())?;
        current += 1;
    }
    let parsed: T = serde_json::from_value(value).map_err(|e| format!("does not match schema: {e}"))?;
    let outcome = if version == T::VERSION {
        LoadOutcome::Loaded
    } else {
        LoadOutcome::Migrated { from: version }
    };
    Ok((parsed, outcome))
}

/// Whether `bytes` are a file this version can load as `T` (migrations
/// included). A file from a newer ASTRA is refused: it could not be saved over.
pub fn check<T: ConfigDomain>(bytes: &[u8]) -> Result<(), String> {
    match decode::<T>(bytes)? {
        (_, LoadOutcome::FromFuture { version }) => Err(format!("written by a newer ASTRA (schema {version})")),
        _ => Ok(()),
    }
}

/// Reads `dir/T::FILE` (or its backup) without changing anything on disk —
/// for the few values needed before loading for real (log level, language).
pub fn peek<T: ConfigDomain>(dir: &Path) -> Option<T> {
    let path = dir.join(T::FILE);
    std::fs::read(&path)
        .ok()
        .and_then(|b| decode::<T>(&b).ok())
        .or_else(|| std::fs::read(backup_path(&path)).ok().and_then(|b| decode::<T>(&b).ok()))
        .map(|(value, _)| value)
}

/// Loads `dir/T::FILE`. Never fails: the outcome says what happened.
pub fn load<T: ConfigDomain>(dir: &Path) -> Loaded<T> {
    let path = dir.join(T::FILE);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Loaded {
                value: T::default(),
                outcome: LoadOutcome::Fresh,
            };
        }
        Err(e) => {
            // Locked or unreadable: do not touch it, run on defaults this session.
            tracing::warn!(target: "core", file = %path.display(), "config unreadable: {e}");
            return Loaded {
                value: T::default(),
                outcome: LoadOutcome::Recovered {
                    reason: e.to_string(),
                    quarantined: None,
                    from_backup: false,
                },
            };
        }
    };

    match decode::<T>(&bytes) {
        Ok((value, outcome)) => Loaded { value, outcome },
        Err(reason) => {
            let quarantine = path.with_file_name(format!("{}.corrupt-{}", T::FILE, stamp()));
            let quarantined = std::fs::rename(&path, &quarantine).ok().map(|_| quarantine);
            tracing::warn!(target: "core", file = %path.display(), "config recovered: {reason}");
            let backup = std::fs::read(backup_path(&path)).ok().and_then(|b| decode::<T>(&b).ok());
            match backup {
                Some((value, _)) => Loaded {
                    value,
                    outcome: LoadOutcome::Recovered {
                        reason,
                        quarantined,
                        from_backup: true,
                    },
                },
                None => Loaded {
                    value: T::default(),
                    outcome: LoadOutcome::Recovered {
                        reason,
                        quarantined,
                        from_backup: false,
                    },
                },
            }
        }
    }
}

/// Writes `dir/T::FILE` atomically, keeping the previous file as `*.bak`.
pub fn save<T: ConfigDomain>(dir: &Path, value: &T) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(T::FILE);

    let mut json = serde_json::to_value(value).map_err(std::io::Error::other)?;
    let Value::Object(fields) = &mut json else {
        return Err(std::io::Error::other("config domain must serialise to an object"));
    };
    // schemaVersion first, for humans reading the file.
    let mut ordered = Map::new();
    ordered.insert(VERSION_KEY.into(), Value::from(T::VERSION));
    for (k, v) in std::mem::take(fields) {
        ordered.insert(k, v);
    }
    let mut text = serde_json::to_vec_pretty(&Value::Object(ordered)).map_err(std::io::Error::other)?;
    text.push(b'\n');

    let temp = path.with_file_name(temp_name(T::FILE));
    let written = std::fs::File::create(&temp).and_then(|mut f| {
        f.write_all(&text)?;
        f.sync_all()
    });
    if let Err(e) = written {
        // A full disk must not leave half files behind.
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    if path.exists() {
        // Only a file that still decodes becomes the last-known-good copy.
        if std::fs::read(&path).ok().is_some_and(|b| decode::<T>(&b).is_ok()) {
            let _ = std::fs::copy(&path, backup_path(&path));
        }
    }
    // std::fs::rename replaces the destination on Windows (MoveFileEx REPLACE_EXISTING).
    if let Err(e) = std::fs::rename(&temp, &path) {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    struct Sample {
        name: String,
        size: u32,
    }

    impl Default for Sample {
        fn default() -> Self {
            Self {
                name: "default".into(),
                size: 1,
            }
        }
    }

    impl ConfigDomain for Sample {
        const FILE: &'static str = "sample.json";
        const VERSION: u32 = 2;

        // v1 called the field `title`.
        fn migrate(from: u32, mut value: Value) -> Result<Value, MigrationError> {
            match from {
                1 => {
                    let map = value.as_object_mut().ok_or(MigrationError::Invalid("not an object".into()))?;
                    if let Some(title) = map.remove("title") {
                        map.insert("name".into(), title);
                    }
                    Ok(value)
                }
                other => Err(MigrationError::Unsupported(other)),
            }
        }
    }

    fn write(dir: &Path, name: &str, text: &str) {
        std::fs::write(dir.join(name), text).unwrap();
    }

    #[test]
    fn missing_file_is_fresh_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let l = load::<Sample>(dir.path());
        assert_eq!(l.outcome, LoadOutcome::Fresh);
        assert_eq!(l.value, Sample::default());
    }

    #[test]
    fn save_then_load() {
        let dir = tempfile::tempdir().unwrap();
        let v = Sample {
            name: "astra".into(),
            size: 7,
        };
        save(dir.path(), &v).unwrap();
        let text = std::fs::read_to_string(dir.path().join("sample.json")).unwrap();
        assert!(text.trim_start().starts_with("{\n  \"schemaVersion\": 2"), "{text}");
        let l = load::<Sample>(dir.path());
        assert_eq!(l.outcome, LoadOutcome::Loaded);
        assert_eq!(l.value, v);
    }

    #[test]
    fn old_version_is_migrated() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "sample.json", r#"{"schemaVersion":1,"title":"old","size":3}"#);
        let l = load::<Sample>(dir.path());
        assert_eq!(l.outcome, LoadOutcome::Migrated { from: 1 });
        assert_eq!(
            l.value,
            Sample {
                name: "old".into(),
                size: 3
            }
        );
    }

    #[test]
    fn newer_version_is_read_leniently_and_not_writable() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "sample.json",
            r#"{"schemaVersion":9,"name":"future","size":4,"fancy":true}"#,
        );
        let l = load::<Sample>(dir.path());
        assert_eq!(l.outcome, LoadOutcome::FromFuture { version: 9 });
        assert_eq!(l.value.name, "future");
        assert!(!l.writable());
    }

    #[test]
    fn corrupt_file_is_quarantined_and_backup_used() {
        let dir = tempfile::tempdir().unwrap();
        save(
            dir.path(),
            &Sample {
                name: "first".into(),
                size: 1,
            },
        )
        .unwrap();
        save(
            dir.path(),
            &Sample {
                name: "second".into(),
                size: 2,
            },
        )
        .unwrap(); // .bak = first
        write(dir.path(), "sample.json", "{ this is not json");
        let l = load::<Sample>(dir.path());
        match &l.outcome {
            LoadOutcome::Recovered {
                quarantined: Some(q),
                from_backup: true,
                ..
            } => {
                assert!(q.exists(), "the broken file is kept for inspection");
                assert_eq!(std::fs::read_to_string(q).unwrap(), "{ this is not json");
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(l.value.name, "first");
    }

    #[test]
    fn corrupt_without_backup_gives_defaults_but_keeps_the_file() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "sample.json", r#"{"name":"no version"}"#);
        let l = load::<Sample>(dir.path());
        assert!(matches!(
            l.outcome,
            LoadOutcome::Recovered {
                from_backup: false,
                quarantined: Some(_),
                ..
            }
        ));
        assert_eq!(l.value, Sample::default());
        assert!(!dir.path().join("sample.json").exists());
    }

    #[test]
    fn a_broken_file_never_becomes_the_backup() {
        let dir = tempfile::tempdir().unwrap();
        save(
            dir.path(),
            &Sample {
                name: "good".into(),
                size: 1,
            },
        )
        .unwrap();
        save(
            dir.path(),
            &Sample {
                name: "good".into(),
                size: 1,
            },
        )
        .unwrap(); // .bak = good
        write(dir.path(), "sample.json", "garbage");
        save(
            dir.path(),
            &Sample {
                name: "new".into(),
                size: 2,
            },
        )
        .unwrap();
        let bak = std::fs::read_to_string(dir.path().join("sample.json.bak")).unwrap();
        assert!(bak.contains("good"), "{bak}");
    }

    #[test]
    fn unknown_old_version_is_recovered_not_crashing() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "sample.json", r#"{"schemaVersion":0}"#);
        let l = load::<Sample>(dir.path());
        assert!(matches!(l.outcome, LoadOutcome::Recovered { .. }));
    }

    #[test]
    fn a_newer_file_this_version_cannot_parse_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("astra-store-future-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // `size` became a string in some future version.
        let text = br#"{"schemaVersion": 9, "name": "x", "size": "huge"}"#;
        std::fs::write(dir.join(Sample::FILE), text).unwrap();
        let loaded = load::<Sample>(&dir);
        assert_eq!(loaded.outcome, LoadOutcome::FromFuture { version: 9 });
        assert_eq!(loaded.value, Sample::default());
        assert!(!loaded.writable());
        assert_eq!(
            std::fs::read(dir.join(Sample::FILE)).unwrap(),
            text,
            "never moved or rewritten"
        );
        // A version beyond u32 is from the future too, not version 1.
        std::fs::write(dir.join(Sample::FILE), br#"{"schemaVersion": 4294967297, "name": "y"}"#).unwrap();
        assert_eq!(load::<Sample>(&dir).outcome, LoadOutcome::FromFuture { version: u32::MAX });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_cannot_be_read_must_not_be_saved_over() {
        let unreadable = Loaded {
            value: Sample::default(),
            outcome: LoadOutcome::Recovered {
                reason: "locked".into(),
                quarantined: None,
                from_backup: false,
            },
        };
        assert!(!unreadable.writable());
        let moved_aside = Loaded {
            value: Sample::default(),
            outcome: LoadOutcome::Recovered {
                reason: "bad".into(),
                quarantined: Some(PathBuf::from("x.corrupt-1")),
                from_backup: true,
            },
        };
        assert!(moved_aside.writable());
    }
}
