//! The Files page (ADR 0026): what the user carries between apps (the tray),
//! what just landed in their folders, and what they keep pinned.
//!
//! Pure rules plus plain reads of a folder (`std::fs`), tested here: what a
//! file is, what a folder shows, how arrivals and folders become one list,
//! which names a file may take, and the tray and the pins as they are kept
//! (`state/library.json`: paths only, never a copy of a file).

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::actions::{runs_something, FileKind};
use crate::phone::{invisible, split_ext, RESERVED};
use crate::recent::{self, RecentFile, Source};

/// What a file is, for the page's filters and its tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Image,
    Document,
    Video,
    Audio,
    Archive,
    Program,
    Folder,
    Other,
}

const ARCHIVES: &[&str] = &["zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz", "zst", "iso"];

fn ext(name: &str) -> String {
    split_ext(name).1.trim_start_matches('.').to_ascii_lowercase()
}

impl Kind {
    pub fn of(name: &str, dir: bool) -> Kind {
        if dir {
            return Kind::Folder;
        }
        let e = ext(name);
        if runs_something(&e) {
            return Kind::Program;
        }
        if ARCHIVES.contains(&e.as_str()) {
            return Kind::Archive;
        }
        match FileKind::of(&e) {
            FileKind::Image => Kind::Image,
            FileKind::Document => Kind::Document,
            FileKind::Video => Kind::Video,
            FileKind::Audio => Kind::Audio,
            FileKind::Folder | FileKind::Any => Kind::Other,
        }
    }
}

/// One file (or folder) as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub path: String,
    pub name: String,
    /// The folder it is in, by name ("Descargas").
    pub folder: String,
    pub dir: bool,
    pub size: u64,
    /// When it arrived or last changed (Unix ms).
    pub at: u64,
    pub kind: Kind,
    /// Where it came from, when ASTRA saw it arrive.
    pub source: Option<Source>,
    /// A picture whose text can be read.
    pub image: bool,
    /// A program or script: shown in its folder, never opened from here.
    pub program: bool,
    /// Only in the cloud: opening it downloads it, ASTRA never does by itself.
    pub cloud: bool,
    /// It is not where it was (deleted, or its disk is not there).
    pub missing: bool,
}

fn ms(t: std::io::Result<SystemTime>) -> u64 {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn names(path: &Path) -> Option<(String, String)> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let folder = path
        .parent()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some((name, folder))
}

impl Entry {
    /// From what the system says of it (nothing of the file itself is read).
    pub fn new(path: &Path, meta: &std::fs::Metadata) -> Option<Entry> {
        // A drive's root has no name of its own: its letter.
        let (name, folder) = names(path).unwrap_or_else(|| (path.display().to_string(), String::new()));
        let dir = meta.is_dir();
        let kind = Kind::of(&name, dir);
        let cloud = !dir && crate::files::online_only(meta);
        Some(Entry {
            path: path.to_str()?.to_string(),
            folder,
            dir,
            size: if dir { 0 } else { meta.len() },
            // A download keeps its server's date and a copy its original's:
            // the later of made and changed is when it got here.
            at: ms(meta.created()).max(ms(meta.modified())),
            image: !dir && !cloud && recent::is_image(&name),
            program: kind == Kind::Program,
            kind,
            source: None,
            cloud,
            missing: false,
            name,
        })
    }

    /// One the tray or the pins remember that is not there now.
    pub fn gone(k: &Kept) -> Option<Entry> {
        let (name, folder) = names(Path::new(&k.path))?;
        let kind = Kind::of(&name, k.dir);
        Some(Entry {
            path: k.path.clone(),
            folder,
            dir: k.dir,
            size: 0,
            at: k.at,
            kind,
            source: None,
            image: false,
            program: kind == Kind::Program,
            cloud: false,
            missing: true,
            name,
        })
    }

    fn arrived(f: &RecentFile) -> Option<Entry> {
        let (name, folder) = names(Path::new(&f.path))?;
        Some(Entry {
            path: f.path.clone(),
            folder,
            dir: false,
            size: f.size,
            at: f.at,
            kind: Kind::of(&name, false),
            source: Some(f.source),
            image: f.image,
            program: f.program,
            cloud: false,
            missing: false,
            name,
        })
    }
}

/// How two paths are told apart: Windows' names ignore case.
pub fn key(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\").to_lowercase()
    } else {
        path.to_string()
    }
}

/// How many the page lists of what is recent, and of a folder.
pub const MAX_RECENT: usize = 240;
pub const MAX_FOLDER: usize = 500;
/// Entries of one folder looked at, at most (a folder of a million files).
const MAX_SEEN: usize = 50_000;

/// What a folder holds, newest first: never what is hidden, the system's, a
/// link or a download half done. `dirs`: its folders too (looking inside one).
pub fn list_folder(dir: &Path, dirs: bool, max: usize) -> std::io::Result<Vec<Entry>> {
    let mut out: Vec<Entry> = std::fs::read_dir(dir)?
        .take(MAX_SEEN)
        .flatten()
        .filter_map(|e| {
            let ft = e.file_type().ok()?;
            let name = e.file_name().to_string_lossy().into_owned();
            if ft.is_symlink() || (ft.is_dir() && !dirs) || !recent::finished_download(&name) {
                return None;
            }
            let meta = e.metadata().ok()?;
            if crate::files::hidden(&name, &meta) {
                return None;
            }
            Entry::new(&e.path(), &meta)
        })
        .collect();
    // Folders first when there are any, then the newest.
    out.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then(b.at.cmp(&a.at))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out.truncate(max);
    Ok(out)
}

/// One list of what is recent: the folders' files and what ASTRA saw arrive
/// (which says where each came from), each file once, newest first.
pub fn recents(folders: Vec<Entry>, arrivals: &[RecentFile], max: usize) -> Vec<Entry> {
    let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut out: Vec<Entry> = Vec::with_capacity(folders.len() + arrivals.len());
    for e in folders {
        let k = key(&e.path);
        if let std::collections::hash_map::Entry::Vacant(v) = at.entry(k) {
            v.insert(out.len());
            out.push(e);
        }
    }
    for f in arrivals {
        if let Some(&i) = at.get(&key(&f.path)) {
            // The folder knows it better (its size now); the arrival, when.
            out[i].source = Some(f.source);
            out[i].at = out[i].at.max(f.at);
            out[i].image |= f.image && !out[i].cloud;
        } else if let Some(e) = Entry::arrived(f) {
            at.insert(key(&f.path), out.len());
            out.push(e);
        }
    }
    out.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.path.cmp(&b.path)));
    out.truncate(max);
    out
}

/// Why a name cannot be given to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    Empty,
    /// A character Windows refuses, or one that makes a name read as another.
    Character,
    /// "CON", "NUL"…: Windows' devices.
    Reserved,
    TooLong,
}

impl NameError {
    pub fn code(self) -> &'static str {
        match self {
            NameError::Empty => "nameEmpty",
            NameError::Character => "nameCharacter",
            NameError::Reserved => "nameReserved",
            NameError::TooLong => "nameLong",
        }
    }
}

/// The new name of `old` with what was typed as `stem`: the extension stays
/// (changing it by accident leaves a file nothing opens).
pub fn renamed(old: &str, stem: &str) -> Result<String, NameError> {
    // Windows drops trailing dots and spaces: "a. " would become "a".
    let stem = stem.trim().trim_end_matches(['.', ' ']);
    if stem.is_empty() {
        return Err(NameError::Empty);
    }
    if stem
        .chars()
        .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || invisible(c))
    {
        return Err(NameError::Character);
    }
    let first = stem.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    if RESERVED.contains(&first.as_str()) {
        return Err(NameError::Reserved);
    }
    let name = format!("{stem}{}", split_ext(old).1);
    if name.encode_utf16().count() > 255 {
        return Err(NameError::TooLong);
    }
    Ok(name)
}

/// What a zip of `sources` is called: the file's or folder's own name, or
/// `many` ("Archivos") for several.
pub fn zip_name(sources: &[PathBuf], many: &str) -> String {
    let stem = match sources {
        [one] => one.file_name().map(|n| n.to_string_lossy().into_owned()).map(|n| {
            if one.is_dir() {
                n
            } else {
                split_ext(&n).0.to_string()
            }
        }),
        _ => None,
    };
    format!("{}.zip", stem.unwrap_or_else(|| many.to_string()))
}

/// A file or folder kept on the tray or pinned: where it is, not what it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub path: String,
    /// When it was put there (Unix ms).
    #[serde(default)]
    pub at: u64,
    #[serde(default)]
    pub dir: bool,
    /// The disk's own number for it, to find it again when it is renamed or
    /// moved on that disk (Windows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    Tray,
    Pins,
}

pub const MAX_TRAY: usize = 100;
pub const MAX_PINS: usize = 60;

/// The tray and the pins (`state/library.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Library {
    pub tray: Vec<Kept>,
    pub pins: Vec<Kept>,
    /// The tray was used once: its hint is not needed any more.
    pub tray_used: bool,
}

impl Library {
    pub const fn new() -> Self {
        Library {
            tray: Vec::new(),
            pins: Vec::new(),
            tray_used: false,
        }
    }

    pub fn list(&self, place: Place) -> &Vec<Kept> {
        match place {
            Place::Tray => &self.tray,
            Place::Pins => &self.pins,
        }
    }

    fn list_mut(&mut self, place: Place) -> (&mut Vec<Kept>, usize) {
        match place {
            Place::Tray => (&mut self.tray, MAX_TRAY),
            Place::Pins => (&mut self.pins, MAX_PINS),
        }
    }

    pub fn has(&self, place: Place, path: &str) -> bool {
        let k = key(path);
        self.list(place).iter().any(|x| key(&x.path) == k)
    }

    /// Adds them after what is there, each once: how many went in (fewer when
    /// they were there already, or it is full).
    pub fn add(&mut self, place: Place, items: Vec<Kept>) -> usize {
        let mut added = 0;
        for item in items {
            if self.has(place, &item.path) {
                continue;
            }
            let (list, max) = self.list_mut(place);
            if list.len() >= max {
                break;
            }
            list.push(item);
            added += 1;
        }
        if place == Place::Tray && added > 0 {
            self.tray_used = true;
        }
        added
    }

    pub fn remove(&mut self, place: Place, paths: &[String]) -> bool {
        let gone: HashSet<String> = paths.iter().map(|p| key(p)).collect();
        let (list, _) = self.list_mut(place);
        let before = list.len();
        list.retain(|x| !gone.contains(&key(&x.path)));
        list.len() != before
    }

    /// It is somewhere else now (renamed or moved, here or outside).
    pub fn moved(&mut self, from: &str, to: &str) -> bool {
        let k = key(from);
        let mut changed = false;
        for list in [&mut self.tray, &mut self.pins] {
            if let Some(x) = list.iter_mut().find(|x| key(&x.path) == k) {
                x.path = to.to_string();
                changed = true;
            }
        }
        changed
    }
}

/// The paths Rust itself listed for the page: the only ones a command from
/// the page may act on. The oldest are forgotten past the limit.
#[derive(Debug, Default)]
pub struct Known {
    order: VecDeque<String>,
    set: HashSet<String>,
}

impl Known {
    pub const MAX: usize = 6000;

    pub fn add<'a>(&mut self, paths: impl IntoIterator<Item = &'a str>) {
        for p in paths {
            if self.set.insert(p.to_string()) {
                self.order.push_back(p.to_string());
            }
        }
        while self.order.len() > Self::MAX {
            if let Some(old) = self.order.pop_front() {
                self.set.remove(&old);
            }
        }
    }

    /// Exactly as it was listed (not another spelling of it).
    pub fn has(&self, path: &str) -> bool {
        self.set.contains(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(p: &str) -> Kept {
        Kept {
            path: p.into(),
            at: 1,
            dir: false,
            id: None,
        }
    }

    #[test]
    fn kinds_come_from_the_name_and_programs_win() {
        for (name, kind) in [
            ("foto.JPG", Kind::Image),
            ("IMG_1.heic", Kind::Image),
            ("factura.pdf", Kind::Document),
            ("clip.mp4", Kind::Video),
            ("tema.mp3", Kind::Audio),
            ("fotos.zip", Kind::Archive),
            ("setup.exe", Kind::Program),
            ("acceso.lnk", Kind::Program),
            ("sin extension", Kind::Other),
        ] {
            assert_eq!(Kind::of(name, false), kind, "{name}");
        }
        assert_eq!(Kind::of("fotos.zip", true), Kind::Folder);
    }

    #[test]
    fn a_folder_lists_its_files_newest_first_without_junk() {
        let d = tempfile::tempdir().unwrap();
        for n in ["a.pdf", "b.png", "c.zip.crdownload", "desktop.ini", ".oculto", "~$a.docx"] {
            std::fs::write(d.path().join(n), n).unwrap();
        }
        std::fs::create_dir(d.path().join("Facturas")).unwrap();
        let old = SystemTime::now() - std::time::Duration::from_secs(3600);
        let f = std::fs::File::options().write(true).open(d.path().join("a.pdf")).unwrap();
        f.set_modified(old).unwrap();
        let files = list_folder(d.path(), false, 10).unwrap();
        let mut n: Vec<_> = files.iter().map(|e| e.name.as_str()).collect();
        n.sort_unstable();
        assert_eq!(n, ["a.pdf", "b.png"]);
        let e = files.iter().find(|e| e.name == "b.png").unwrap();
        assert!(e.image && !e.program && !e.missing && e.size == 5 && e.at > 0);
        // Looking inside: its folders first.
        let all = list_folder(d.path(), true, 10).unwrap();
        assert_eq!(all[0].name, "Facturas");
        assert_eq!((all[0].kind, all[0].size), (Kind::Folder, 0));
        assert_eq!(list_folder(d.path(), true, 1).unwrap().len(), 1);
        assert!(list_folder(&d.path().join("nada"), true, 1).is_err());
    }

    #[test]
    fn what_arrived_and_what_is_there_are_one_list() {
        let e = |p: &str, at: u64| Entry {
            path: p.into(),
            name: p.into(),
            folder: String::new(),
            dir: false,
            size: 10,
            at,
            kind: Kind::Document,
            source: None,
            image: false,
            program: false,
            cloud: false,
            missing: false,
        };
        let r = |p: &str, at: u64, source| RecentFile {
            path: p.into(),
            name: p.into(),
            size: 1,
            source,
            at,
            image: false,
            program: false,
        };
        let list = recents(
            vec![e("a.pdf", 5), e("b.pdf", 9), e("a.pdf", 5)],
            &[r("a.pdf", 20, Source::Download), r("c.pdf", 7, Source::Phone)],
            10,
        );
        let got: Vec<_> = list.iter().map(|x| (x.path.as_str(), x.at, x.source, x.size)).collect();
        assert_eq!(
            got,
            [
                ("a.pdf", 20, Some(Source::Download), 10),
                ("b.pdf", 9, None, 10),
                ("c.pdf", 7, Some(Source::Phone), 1)
            ]
        );
        assert_eq!(recents(vec![e("a", 1), e("b", 2)], &[], 1)[0].path, "b");
    }

    #[test]
    fn a_new_name_keeps_the_extension_and_refuses_what_windows_does() {
        assert_eq!(renamed("informe.pdf", " Informe final ").unwrap(), "Informe final.pdf");
        assert_eq!(renamed("a.tar.gz", "copia").unwrap(), "copia.gz");
        assert_eq!(renamed("README", "LEEME").unwrap(), "LEEME");
        assert_eq!(renamed(".env", "x").unwrap(), "x");
        assert_eq!(renamed("a.pdf", "fin. ").unwrap(), "fin.pdf");
        assert_eq!(renamed("a.pdf", " . "), Err(NameError::Empty));
        for bad in ["a/b", "..\\b", "a:b", "que?", "a\u{202E}fdp", "a\tb"] {
            assert_eq!(renamed("a.pdf", bad), Err(NameError::Character), "{bad:?}");
        }
        assert_eq!(renamed("a.pdf", "con"), Err(NameError::Reserved));
        assert_eq!(renamed("a.pdf", "nul.copia"), Err(NameError::Reserved));
        assert_eq!(renamed("a.pdf", &"x".repeat(252)), Err(NameError::TooLong));
        assert!(renamed("a.pdf", &"x".repeat(251)).is_ok());
    }

    #[test]
    fn a_zip_takes_the_name_of_what_it_holds() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("v1.2");
        std::fs::create_dir(&folder).unwrap();
        assert_eq!(zip_name(&[d.path().join("informe.pdf")], "Archivos"), "informe.zip");
        assert_eq!(zip_name(&[folder], "Archivos"), "v1.2.zip");
        assert_eq!(zip_name(&["a".into(), "b".into()], "Archivos"), "Archivos.zip");
    }

    #[test]
    fn the_tray_keeps_each_once_and_follows_what_moves() {
        let mut l = Library::default();
        assert_eq!(l.add(Place::Tray, vec![kept("/a"), kept("/b"), kept("/a")]), 2);
        assert!(l.tray_used);
        assert_eq!(l.add(Place::Pins, vec![kept("/a")]), 1);
        assert!(l.moved("/a", "/c/a2"));
        assert!(l.has(Place::Tray, "/c/a2") && l.has(Place::Pins, "/c/a2") && !l.has(Place::Tray, "/a"));
        assert!(!l.moved("/zzz", "/y"));
        assert!(l.remove(Place::Tray, &["/b".into(), "/nada".into()]));
        assert!(!l.remove(Place::Tray, &["/b".into()]));
        let many = (0..MAX_TRAY + 5).map(|i| kept(&format!("/n{i}"))).collect();
        assert_eq!(l.add(Place::Tray, many), MAX_TRAY - 1);
        // Read back as written; a file from an older or newer version still reads.
        let back: Library = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(back, l);
        let other: Library = serde_json::from_str(r#"{"tray":[{"path":"/x"}],"nuevo":1}"#).unwrap();
        assert_eq!(other.tray, [Kept { at: 0, ..kept("/x") }]);
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_are_the_same_whatever_their_case() {
        let mut l = Library::default();
        l.add(Place::Tray, vec![kept(r"C:\A\Foto.png")]);
        assert_eq!(l.add(Place::Tray, vec![kept(r"c:\a\foto.PNG")]), 0);
    }

    #[test]
    fn only_listed_paths_are_known_and_the_oldest_go() {
        let mut k = Known::default();
        k.add(["/a", "/b", "/a"]);
        assert!(k.has("/a") && !k.has("/A") && !k.has("/c"));
        let many: Vec<String> = (0..Known::MAX).map(|i| format!("/n{i}")).collect();
        k.add(many.iter().map(String::as_str));
        assert!(!k.has("/a") && !k.has("/b") && k.has("/n0"));
    }
}
