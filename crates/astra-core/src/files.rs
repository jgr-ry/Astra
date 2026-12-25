//! Finding the user's files by name for the chat (ADR 0014): a walk of their
//! own folders (Desktop, Documents, Downloads, Pictures, Music, Videos), in
//! a time budget, that never follows links and skips what is not theirs to
//! look through (hidden folders, other programs' dependencies and caches).
//!
//! Its own walk rather than Windows Search: on the PCs it was measured on, the
//! index did not cover the user's folders (a trimmed-down Windows), and Linux
//! has no common index. Pure Rust (`std::fs`), so it is tested here.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::actions::{normalize, FileKind, Found};

/// Folders never looked through: dependencies, caches and build output of
/// other programs (thousands of files nobody searches for by name).
const SKIP: &[&str] = &[
    "node_modules",
    "__pycache__",
    "site-packages",
    "venv",
    ".venv",
    "$recycle.bin",
    "appdata",
    "system volume information",
    "bower_components",
    "vendor",
];
/// Deepest folder level looked at below each root.
const MAX_DEPTH: usize = 9;
/// Entries looked at, at most, in one search.
const MAX_SEEN: usize = 400_000;

/// What a search found, and whether it looked everywhere in time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Results {
    pub found: Vec<Found>,
    pub complete: bool,
}

struct Hit {
    score: i32,
    found: Found,
}

/// Kept only in the cloud (OneDrive's or iCloud's "online-only"): reading its
/// contents would download it. Its name, size and dates are here.
pub fn online_only(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_OFFLINE, _RECALL_ON_OPEN, _RECALL_ON_DATA_ACCESS.
        meta.file_attributes() & (0x1000 | 0x40000 | 0x400000) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

fn unix(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Hidden on Windows (the attribute) or anywhere (a leading dot).
pub fn hidden(name: &str, meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM
        if meta.file_attributes() & (0x2 | 0x4) != 0 {
            return true;
        }
    }
    #[cfg(not(windows))]
    let _ = meta;
    name.starts_with('.')
}

/// How well a name answers the words asked for (0: not at all).
fn score(name: &str, words: &[String], whole: &str) -> i32 {
    let n = normalize(name);
    if words.is_empty() || !words.iter().all(|w| n.contains(w.as_str())) {
        return 0;
    }
    let stem = match n.rsplit_once(' ') {
        // "informe final pdf" → "informe final": the extension is a word after normalising.
        Some((s, ext)) if name.rsplit_once('.').is_some_and(|(_, e)| normalize(e) == ext) => s.to_string(),
        _ => n.clone(),
    };
    if stem == whole {
        100
    } else if stem.starts_with(whole) {
        70
    } else if n.contains(whole) {
        50
    } else {
        30
    }
}

/// Searches `roots` for names containing every word of `query`. Results are
/// the best and newest first, at most `limit`; `now` is Unix seconds.
pub fn search(
    roots: &[PathBuf],
    query: &str,
    kind: FileKind,
    days: Option<u32>,
    limit: usize,
    budget: Duration,
    now: u64,
) -> Results {
    let whole = normalize(query);
    let words: Vec<String> = whole.split(' ').filter(|w| !w.is_empty()).map(str::to_string).collect();
    let started = Instant::now();
    let since = days.map(|d| now.saturating_sub(u64::from(d) * 86_400));
    let mut hits: Vec<Hit> = Vec::new();
    let mut seen = 0usize;
    let mut complete = true;
    // Breadth first: the closer to the top of a folder, the sooner it is found.
    let mut queue: std::collections::VecDeque<(PathBuf, usize)> = roots.iter().map(|r| (r.clone(), 0)).collect();
    // A root inside another (Pictures inside a redirected Documents…): once.
    // A set, not a list: a developer's Documents has tens of thousands of
    // folders, and a linear check per folder ate the whole budget.
    let mut visited: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    while let Some((dir, depth)) = queue.pop_front() {
        if started.elapsed() > budget || seen > MAX_SEEN {
            complete = false;
            break;
        }
        if !visited.insert(dir.clone()) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let entries: Vec<_> = entries.flatten().collect();
        // Rust's build output sits next to its Cargo.toml.
        let cargo = entries.iter().any(|e| e.file_name() == "Cargo.toml");
        for e in entries {
            seen += 1;
            let name = e.file_name().to_string_lossy().to_string();
            // Never follows a link: the entry's own type, not its target's.
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            if hidden(&name, &meta) {
                continue;
            }
            let dir_entry = ft.is_dir();
            let lower = name.to_ascii_lowercase();
            if dir_entry && (SKIP.contains(&lower.as_str()) || (cargo && lower == "target")) {
                continue;
            }
            let ext = Path::new(&name)
                .extension()
                .map(|x| x.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let item_kind = if dir_entry { FileKind::Folder } else { FileKind::of(&ext) };
            let wanted = match kind {
                FileKind::Any => true,
                FileKind::Folder => dir_entry,
                k => !dir_entry && item_kind == k,
            };
            let modified = meta.modified().map(unix).unwrap_or(0);
            if wanted && since.is_none_or(|s| modified >= s) {
                let s = score(&name, &words, &whole);
                if s > 0 {
                    // Recent ones first among equals.
                    let age_days = now.saturating_sub(modified) / 86_400;
                    let fresh = match age_days {
                        0..=7 => 8,
                        8..=30 => 4,
                        _ => 0,
                    };
                    hits.push(Hit {
                        score: s + fresh - depth as i32,
                        found: Found {
                            name: name.clone(),
                            path: e.path().display().to_string(),
                            dir: dir_entry,
                            size: if dir_entry { 0 } else { meta.len() },
                            modified,
                            kind: item_kind,
                        },
                    });
                }
            }
            if dir_entry && depth < MAX_DEPTH {
                queue.push_back((e.path(), depth + 1));
            }
        }
    }
    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.found.modified.cmp(&a.found.modified))
            .then_with(|| a.found.path.cmp(&b.found.path))
    });
    hits.truncate(limit);
    Results {
        found: hits.into_iter().map(|h| h.found).collect(),
        complete,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    #[test]
    fn names_are_found_by_their_words_and_junk_is_skipped() {
        let home = tempfile::tempdir().unwrap();
        let docs = home.path().join("Documents");
        let desk = home.path().join("Desktop");
        touch(&docs.join("Facturas/Factura Octubre 2026.pdf"));
        touch(&docs.join("Facturas/factura-septiembre.pdf"));
        touch(&docs.join("notas.txt"));
        touch(&desk.join("Proyecto/node_modules/factura/index.js"));
        touch(&desk.join("Proyecto/.git/factura"));
        touch(&desk.join("Rusty/target/debug/factura.d"));
        touch(&desk.join("Rusty/Cargo.toml"));
        touch(&desk.join("Fotos/Facturación foto.jpg"));
        let roots = vec![docs.clone(), desk.clone(), docs.join("Facturas")];
        let now = unix(SystemTime::now());
        let r = search(&roots, "factura", FileKind::Any, None, 10, Duration::from_secs(5), now);
        assert!(r.complete);
        let names: Vec<&str> = r.found.iter().map(|f| f.name.as_str()).collect();
        // The folder named exactly first; dependencies, hidden folders and build output never.
        assert!(names.contains(&"Facturas"));
        assert!(names.contains(&"Factura Octubre 2026.pdf"));
        assert!(names.contains(&"factura-septiembre.pdf"));
        assert!(names.contains(&"Facturación foto.jpg"));
        assert!(!names.iter().any(|n| *n == "index.js" || *n == "factura.d" || *n == "factura"));
        // A root inside another is walked once: no duplicates.
        let mut paths: Vec<&str> = r.found.iter().map(|f| f.path.as_str()).collect();
        paths.dedup();
        assert_eq!(paths.len(), r.found.len());

        let words = search(
            &roots,
            "octubre factura",
            FileKind::Any,
            None,
            10,
            Duration::from_secs(5),
            now,
        );
        assert_eq!(words.found.len(), 1);
        assert_eq!(words.found[0].kind, FileKind::Document);

        let images = search(&roots, "factura", FileKind::Image, None, 10, Duration::from_secs(5), now);
        assert_eq!(images.found.len(), 1);
        let folders = search(&roots, "factura", FileKind::Folder, None, 10, Duration::from_secs(5), now);
        assert!(folders.found.iter().all(|f| f.dir));

        // Only what changed lately: nothing here is from the future.
        let old = search(
            &roots,
            "factura",
            FileKind::Any,
            Some(1),
            10,
            Duration::from_secs(5),
            now + 30 * 86_400,
        );
        assert!(old.found.is_empty());
        // No time at all: says it did not finish.
        let rushed = search(&roots, "factura", FileKind::Any, None, 10, Duration::ZERO, now);
        assert!(!rushed.complete);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed() {
        let home = tempfile::tempdir().unwrap();
        let docs = home.path().join("Documents");
        touch(&home.path().join("elsewhere/secreto.txt"));
        std::fs::create_dir_all(&docs).unwrap();
        std::os::unix::fs::symlink(home.path().join("elsewhere"), docs.join("link")).unwrap();
        let r = search(&[docs], "secreto", FileKind::Any, None, 10, Duration::from_secs(5), 0);
        assert!(r.found.is_empty());
    }
}
