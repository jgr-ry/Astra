//! The Files page (ADR 0015): what just landed on the PC — screenshots,
//! finished downloads, files from the phone — newest first. Pure: which names
//! count, and the list's rules, are tested here; the app watches the folders.

use serde::{Deserialize, Serialize};

/// Where a file came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Screenshot,
    Download,
    Phone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentFile {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub source: Source,
    /// When it arrived (Unix ms).
    pub at: u64,
    /// A picture (it gets a thumbnail; its text can be read).
    pub image: bool,
    /// A program or script: shown in its folder, never opened from here.
    pub program: bool,
}

/// How many the page keeps.
pub const MAX: usize = 30;
/// The same file reported again within this long is the same arrival.
pub const SAME_FILE_MS: u64 = 10_000;

/// Extensions of files still being written by a browser or a download manager.
const PARTIAL: &[&str] = &[
    "crdownload",
    "part",
    "partial",
    "tmp",
    "download",
    "opdownload",
    "temp",
    "!ut",
    "aria2",
    "crswap",
    "dtapart",
];
/// Files the system leaves in folders.
const SYSTEM: &[&str] = &["desktop.ini", "thumbs.db", ".ds_store"];
const IMAGES: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];

fn ext(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// A finished download worth showing (not a browser's partial file, a hidden
/// or a system file, an Office lock file).
pub fn finished_download(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !name.is_empty()
        && !name.starts_with('.')
        && !name.starts_with("~$")
        && !SYSTEM.contains(&lower.as_str())
        && !PARTIAL.contains(&ext(name).as_str())
        // Firefox's "<name>.<random>.part" and Chrome's "Unconfirmed 123.crdownload".
        && !lower.contains(".part.")
        && !lower.starts_with("unconfirmed ")
}

pub fn is_image(name: &str) -> bool {
    IMAGES.contains(&ext(name).as_str())
}

/// A screenshot: a picture in the screenshots folder.
pub fn screenshot(name: &str) -> bool {
    is_image(name) && finished_download(name)
}

/// Newest first, each path once, at most [`MAX`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    pub items: Vec<RecentFile>,
}

impl Recent {
    /// Adds (or brings to the top) a file; false when it is the newest already,
    /// seen a moment ago (one file can raise several events).
    pub fn push(&mut self, f: RecentFile) -> bool {
        if self
            .items
            .first()
            .is_some_and(|x| x.path == f.path && x.size == f.size && f.at.saturating_sub(x.at) < SAME_FILE_MS)
        {
            return false;
        }
        self.items.retain(|x| x.path != f.path);
        self.items.insert(0, f);
        self.items.truncate(MAX);
        true
    }

    pub fn remove(&mut self, path: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|x| x.path != path);
        self.items.len() != before
    }

    /// Drops what is gone (moved or deleted since).
    pub fn prune(&mut self, exists: impl Fn(&str) -> bool) -> bool {
        let before = self.items.len();
        self.items.retain(|x| exists(&x.path));
        self.items.len() != before
    }

    pub fn get(&self, path: &str) -> Option<&RecentFile> {
        self.items.iter().find(|x| x.path == path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(path: &str, at: u64) -> RecentFile {
        RecentFile {
            path: path.into(),
            name: path.into(),
            size: 1,
            source: Source::Download,
            at,
            image: false,
            program: false,
        }
    }

    #[test]
    fn only_finished_downloads_count() {
        for ok in [
            "factura.pdf",
            "setup.exe",
            "Captura de pantalla 2026-10-08 153012.png",
            "archivo sin extension",
        ] {
            assert!(finished_download(ok), "{ok}");
        }
        for not in [
            "video.mp4.crdownload",
            "Unconfirmed 123456.crdownload",
            "big.iso.part",
            "big.iso.Ab12.part",
            "x.tmp",
            ".hidden",
            "~$informe.docx",
            "desktop.ini",
            "Thumbs.db",
            "",
        ] {
            assert!(!finished_download(not), "{not}");
        }
        assert!(screenshot("Captura de pantalla 2026-10-08 153012.png"));
        assert!(!screenshot("notas.txt"));
        assert!(is_image("A.JPG"));
    }

    #[test]
    fn the_list_is_newest_first_without_repeats() {
        let mut r = Recent::default();
        assert!(r.push(f("a", 1)));
        assert!(r.push(f("b", 2)));
        assert!(!r.push(f("b", 3)), "the same file again at once is not news");
        assert!(r.push(f("b", 3 + SAME_FILE_MS)), "made again later, it is");
        assert!(r.push(f("a", 4)));
        assert_eq!(r.items.iter().map(|x| x.path.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        for i in 0..40 {
            r.push(f(&format!("n{i}"), 10 + i));
        }
        assert_eq!(r.items.len(), MAX);
        assert_eq!(r.items[0].path, "n39");
        assert!(r.remove("n39"));
        assert!(!r.remove("n39"));
        assert!(r.prune(|p| p != "n38"));
        assert!(r.get("n38").is_none());
        assert!(r.get("n37").is_some());
    }
}
