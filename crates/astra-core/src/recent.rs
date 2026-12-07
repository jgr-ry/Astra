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
    /// A screen recording made here (Videos\ASTRA).
    Recording,
    /// A photo or screenshot from the iPhone, synced by iCloud for Windows
    /// (Settings › iPhone › Fotos del iPhone).
    Iphone,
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

/// What a browser writes while it downloads (Chrome and Edge's
/// `.crdownload`, Firefox's `.part`, Opera's `.opdownload`): the name the
/// file will have, without the partial extension (Firefox's random part
/// too). `Some("")` when the browser has not named it yet ("Unconfirmed
/// 123.crdownload"); None for anything else.
pub fn partial_download(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    if name.starts_with('.') || name.starts_with("~$") {
        return None;
    }
    let ext = ext(name);
    if !matches!(ext.as_str(), "crdownload" | "part" | "opdownload") {
        return None;
    }
    if lower.starts_with("unconfirmed ") {
        return Some(String::new());
    }
    let stem = &name[..name.len() - ext.len() - 1];
    // Firefox: "<name>.<random>.part" ("big.iso.Ab12xY.part").
    let stem = match stem.rsplit_once('.') {
        Some((before, random))
            if ext == "part"
                && before.contains('.')
                && (4..=8).contains(&random.len())
                && random.chars().all(|c| c.is_ascii_alphanumeric())
                && random.chars().any(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) =>
        {
            before
        }
        _ => stem,
    };
    Some(stem.trim().to_string())
}

/// A file a browser is downloading, as the closed drop shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Downloading {
    /// The name it will have ("" until the browser names it).
    pub name: String,
    /// Bytes so far (no total is known).
    pub bytes: u64,
    /// Bytes a second, smoothed (0 at first).
    pub speed: u64,
    /// How many downloads are going on.
    pub count: usize,
    /// It just finished (the final file is there): a short check, then nothing.
    pub done: bool,
}

/// A partial file being watched: how it grows.
#[derive(Debug, Clone, PartialEq)]
pub struct Growing {
    pub path: String,
    pub name: String,
    pub bytes: u64,
    /// Bytes a second, smoothed.
    pub speed: f64,
    /// When it last grew, and when it was last looked at (ms).
    pub grew_at: u64,
    pub sampled_at: u64,
}

/// A partial file that has not grown for this long is a paused or abandoned
/// download: no longer shown (a new write brings it back).
pub const STALLED_MS: u64 = 60_000;

impl Growing {
    pub fn new(path: String, name: String, bytes: u64, now: u64) -> Self {
        Growing {
            path,
            name,
            bytes,
            speed: 0.0,
            grew_at: now,
            sampled_at: now,
        }
    }

    /// Its size at `now`: the speed follows (smoothed over a few seconds).
    pub fn sample(&mut self, bytes: u64, now: u64) {
        let dt = now.saturating_sub(self.sampled_at);
        if dt == 0 {
            return;
        }
        let grown = bytes.saturating_sub(self.bytes);
        let instant = grown as f64 * 1000.0 / dt as f64;
        self.speed = if self.speed == 0.0 {
            instant
        } else {
            self.speed * 0.7 + instant * 0.3
        };
        if bytes != self.bytes {
            self.grew_at = now;
        }
        self.bytes = bytes;
        self.sampled_at = now;
    }

    pub fn stalled(&self, now: u64) -> bool {
        now.saturating_sub(self.grew_at) >= STALLED_MS
    }
}

/// What the closed drop shows for the downloads going on: the one that grew
/// last (a stalled one never), with how many there are.
pub fn downloading(items: &[Growing], now: u64) -> Option<Downloading> {
    let live: Vec<&Growing> = items.iter().filter(|g| !g.stalled(now)).collect();
    let last = live.iter().max_by_key(|g| g.grew_at)?;
    Some(Downloading {
        name: last.name.clone(),
        bytes: last.bytes,
        speed: last.speed.round() as u64,
        count: live.len(),
        done: false,
    })
}

pub fn is_image(name: &str) -> bool {
    IMAGES.contains(&ext(name).as_str())
}

/// What the iPhone takes as photos: HEIC/HEIF (High Efficiency), or JPEG
/// and PNG (most compatible, and screenshots).
const IPHONE_PHOTOS: &[&str] = &["heic", "heif", "jpg", "jpeg", "png", "gif", "webp"];

/// A photo from the iPhone in iCloud Photos' folder: a picture (not the
/// video of a Live Photo, not a file still being written or a system one).
pub fn iphone_photo(name: &str) -> bool {
    IPHONE_PHOTOS.contains(&ext(name).as_str()) && finished_download(name)
}

/// HEIC or HEIF: Windows needs Microsoft's extension to decode it, so its
/// thumbnail may not come (the page shows a generic one).
pub fn is_heic(name: &str) -> bool {
    matches!(ext(name).as_str(), "heic" | "heif")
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
    fn iphone_photos_are_pictures_not_live_photo_videos() {
        for ok in ["IMG_0042.HEIC", "IMG_0043.JPG", "IMG_0044.jpeg", "IMG_0045.PNG", "photo.heif"] {
            assert!(iphone_photo(ok), "{ok}");
        }
        for no in [
            "IMG_0042.MOV",
            "IMG_0042.mp4",
            ".IMG_0042.HEIC",
            "IMG_0042.HEIC.tmp",
            "Thumbs.db",
            "IMG_0042.AAE",
        ] {
            assert!(!iphone_photo(no), "{no}");
        }
        assert!(is_heic("IMG_0042.HEIC") && is_heic("a.heif") && !is_heic("a.jpg"));
        assert!(!is_image("IMG_0042.HEIC"), "screenshots stay the formats Windows decodes");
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
    fn partial_downloads_are_named_as_they_will_be() {
        assert_eq!(partial_download("video.mp4.crdownload").as_deref(), Some("video.mp4"));
        assert_eq!(partial_download("Unconfirmed 123456.crdownload").as_deref(), Some(""));
        assert_eq!(partial_download("big.iso.part").as_deref(), Some("big.iso"));
        assert_eq!(partial_download("big.iso.Ab12xY.part").as_deref(), Some("big.iso"));
        assert_eq!(partial_download("archive.tar.gz.part").as_deref(), Some("archive.tar.gz"));
        assert_eq!(partial_download("Setup 2.0.opdownload").as_deref(), Some("Setup 2.0"));
        for not in ["factura.pdf", "x.tmp", ".hidden.part", "~$a.part", "part", ""] {
            assert_eq!(partial_download(not), None, "{not}");
        }
    }

    #[test]
    fn a_growing_download_has_a_speed_and_stalls() {
        let mut g = Growing::new("a.crdownload".into(), "a".into(), 0, 0);
        g.sample(1_000_000, 500);
        assert_eq!(g.speed.round() as u64, 2_000_000);
        g.sample(1_500_000, 1000);
        // Smoothed: between the first speed and the new one.
        assert!(g.speed < 2_000_000.0 && g.speed > 1_000_000.0, "{}", g.speed);
        assert_eq!(g.grew_at, 1000);
        g.sample(1_500_000, 1000 + STALLED_MS);
        assert!(g.stalled(1000 + STALLED_MS));
        assert_eq!(downloading(&[g.clone()], 1000 + STALLED_MS), None);

        // Two going on: the one that grew last, with the count.
        let mut a = Growing::new("a".into(), "a.zip".into(), 10, 0);
        let mut b = Growing::new("b".into(), "b.iso".into(), 10, 0);
        a.sample(20, 500);
        b.sample(30, 800);
        let d = downloading(&[a, b], 900).unwrap();
        assert_eq!((d.name.as_str(), d.bytes, d.count, d.done), ("b.iso", 30, 2, false));
        assert_eq!(downloading(&[], 0), None);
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
