//! «Comprimir» and «Extraer aquí» in Files (ADR 0026): zips, with the crate
//! the voice model's reader already brings.
//!
//! What a zip says is not trusted: a name that climbs out of its folder stops
//! it, links are left out, names Windows would read as something else are
//! cleaned, and it never writes more than it said (nor than fits). Nothing is
//! ever written over: the zip and the folder are always new, made under a
//! temporary name and given their own only when whole.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::library::{key, Kind};
use crate::phone::{free_name, invisible, RESERVED};

/// Entries of one zip, at most.
const MAX_ENTRIES: usize = 200_000;
/// Left free on the disk after extracting.
const SPARE: u64 = 200 * 1024 * 1024;

/// Why it was not done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    Cancelled,
    /// A file is not there any more.
    Gone,
    /// Another app has it, or there is no permission.
    Locked,
    /// Only in the cloud: it would have to be downloaded.
    Cloud,
    NoSpace,
    /// The zip asks for a password.
    Password,
    /// Not a zip, cut short, or with a name that leaves its folder.
    Broken,
    Other,
}

impl Fail {
    pub fn code(self) -> &'static str {
        match self {
            Fail::Cancelled => "cancelled",
            Fail::Gone => "gone",
            Fail::Locked => "locked",
            Fail::Cloud => "cloud",
            Fail::NoSpace => "noSpace",
            Fail::Password => "password",
            Fail::Broken => "broken",
            Fail::Other => "other",
        }
    }
}

impl From<std::io::Error> for Fail {
    fn from(e: std::io::Error) -> Fail {
        match e.kind() {
            ErrorKind::NotFound => Fail::Gone,
            ErrorKind::PermissionDenied => Fail::Locked,
            ErrorKind::StorageFull => Fail::NoSpace,
            ErrorKind::InvalidData | ErrorKind::InvalidInput | ErrorKind::UnexpectedEof => Fail::Broken,
            _ => match e.raw_os_error() {
                // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
                Some(32 | 33) if cfg!(windows) => Fail::Locked,
                Some(39 | 112) if cfg!(windows) => Fail::NoSpace,
                _ => Fail::Other,
            },
        }
    }
}

impl From<ZipError> for Fail {
    fn from(e: ZipError) -> Fail {
        match e {
            ZipError::Io(e) => e.into(),
            ZipError::UnsupportedArchive(m) if m == ZipError::PASSWORD_REQUIRED => Fail::Password,
            _ => Fail::Broken,
        }
    }
}

fn copy(from: &mut impl Read, to: &mut impl Write, most: u64, cancelled: &AtomicBool) -> Result<u64, Fail> {
    let mut buf = vec![0u8; 128 * 1024];
    let mut done = 0u64;
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err(Fail::Cancelled);
        }
        let n = from.read(&mut buf)?;
        if n == 0 {
            return Ok(done);
        }
        done += n as u64;
        // More than it said: a zip made to fill the disk.
        if done > most {
            return Err(Fail::Broken);
        }
        to.write_all(&buf[..n])?;
    }
}

/// A new file of a temporary name in `dir` (hidden from the page: its
/// extension is one of an unfinished download).
fn temporary(dir: &Path) -> PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    dir.join(format!("ASTRA-{:x}-{n:x}.tmp", std::process::id()))
}

/// Moves a file without ever replacing one (the platform's `move_new`).
pub type Place<'a> = &'a dyn Fn(&Path, &Path) -> std::io::Result<()>;

/// Gives `from` its name in `dir`, or the first free one like it: where it is.
/// `place` moves without ever replacing (`AlreadyExists`: taken meanwhile).
pub fn settle(from: &Path, dir: &Path, name: &str, place: Place) -> Result<PathBuf, Fail> {
    for _ in 0..20 {
        let to = dir.join(free_name(name, |n| dir.join(n).symlink_metadata().is_ok()));
        match place(from, &to) {
            Ok(()) => return Ok(to),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(Fail::Other)
}

/// Compresses `sources` (files and folders) into a new `name` in `dir`: the
/// zip's path. Links inside a folder are left out.
pub fn compress(sources: &[PathBuf], dir: &Path, name: &str, place: Place, cancelled: &AtomicBool) -> Result<PathBuf, Fail> {
    let part = temporary(dir);
    let out = OpenOptions::new().write(true).create_new(true).open(&part)?;
    let result = write_zip(sources, out, &part, cancelled).and_then(|()| settle(&part, dir, name, place));
    if result.is_err() {
        // Ours, unfinished: never one of the user's.
        let _ = std::fs::remove_file(&part);
    }
    result
}

fn write_zip(sources: &[PathBuf], out: File, part: &Path, cancelled: &AtomicBool) -> Result<(), Fail> {
    let mut zip = ZipWriter::new(std::io::BufWriter::new(out));
    let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut queue: Vec<(PathBuf, String)> = Vec::new();
    for s in sources {
        let own = s.file_name().ok_or(Fail::Other)?.to_string_lossy().into_owned();
        // Two files of one name from two folders: both go in.
        let name = free_name(&own, |n| taken.contains(&key(n)));
        taken.insert(key(&name));
        queue.push((s.clone(), name));
    }
    queue.reverse();
    let mut count = 0usize;
    while let Some((path, name)) = queue.pop() {
        if cancelled.load(Ordering::Relaxed) {
            return Err(Fail::Cancelled);
        }
        count += 1;
        if count > MAX_ENTRIES {
            return Err(Fail::Other);
        }
        let meta = std::fs::metadata(&path)?;
        let base = SimpleFileOptions::default();
        let base = meta
            .modified()
            .ok()
            .and_then(zip_time)
            .map_or(base, |t| base.last_modified_time(t));
        if meta.is_dir() {
            zip.add_directory(name.as_str(), base)?;
            for e in std::fs::read_dir(&path)? {
                let e = e?;
                if e.file_type()?.is_symlink() || e.path() == part {
                    continue;
                }
                queue.push((e.path(), format!("{name}/{}", e.file_name().to_string_lossy())));
            }
            continue;
        }
        if crate::files::online_only(&meta) {
            return Err(Fail::Cloud);
        }
        // What is compressed already only costs time to compress again.
        let packed = matches!(
            Kind::of(&name, false),
            Kind::Image | Kind::Video | Kind::Audio | Kind::Archive
        );
        let method = if packed {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        let mut file = File::open(&path)?;
        zip.start_file(
            name.as_str(),
            base.compression_method(method).large_file(meta.len() >= 0xF000_0000),
        )?;
        copy(&mut file, &mut zip, u64::MAX, cancelled)?;
    }
    zip.finish()?.flush()?;
    Ok(())
}

fn zip_time(t: std::time::SystemTime) -> Option<zip::DateTime> {
    use chrono::{Datelike, Timelike};
    let t: chrono::DateTime<chrono::Local> = t.into();
    zip::DateTime::from_date_and_time(
        u16::try_from(t.year()).ok()?,
        t.month() as u8,
        t.day() as u8,
        t.hour() as u8,
        t.minute() as u8,
        t.second().min(59) as u8,
    )
    .ok()
}

/// One part of a path in the zip as a name to save: never a stream
/// ("a.txt:b"), a device ("CON") or a name that reads as another.
fn clean(part: &str) -> String {
    let mut out: String = part
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '\\' | '/') || invisible(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    out.truncate(out.trim_end_matches(['.', ' ']).len());
    let first = out.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    if out.is_empty() || RESERVED.contains(&first.as_str()) {
        out.insert(0, '_');
    }
    out
}

/// Extracts `zip` into a new folder `name` beside it: the folder (or, when
/// the zip only holds one folder, that one: not a folder inside its twin).
/// `free`: the disk's room, when known. A zip from the internet marks what
/// comes out of it, as Windows does, so a program in it is still checked.
pub fn extract(zip: &Path, name: &str, free: Option<u64>, place: Place, cancelled: &AtomicBool) -> Result<PathBuf, Fail> {
    let meta = std::fs::metadata(zip)?;
    if crate::files::online_only(&meta) {
        return Err(Fail::Cloud);
    }
    let dir = zip.parent().ok_or(Fail::Other)?;
    let mut archive = ZipArchive::new(std::io::BufReader::new(File::open(zip)?))?;
    if archive.len() > MAX_ENTRIES {
        return Err(Fail::Broken);
    }
    let part = temporary(dir);
    std::fs::create_dir(&part)?;
    let result = unpack(&mut archive, &part, free, mark_of(zip).as_deref(), cancelled).and_then(|()| {
        let mut top = std::fs::read_dir(&part)?.flatten();
        if let (Some(one), None) = (top.next(), top.next()) {
            if one.file_type()?.is_dir() {
                let own = one.file_name().to_string_lossy().into_owned();
                return settle(&one.path(), dir, &own, place);
            }
        }
        settle(&part, dir, name, place)
    });
    // What is left of the temporary folder is only what came out of the zip.
    if part.exists() {
        let _ = std::fs::remove_dir_all(&part);
    }
    result
}

fn unpack<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    into: &Path,
    free: Option<u64>,
    mark: Option<&[u8]>,
    cancelled: &AtomicBool,
) -> Result<(), Fail> {
    let mut total = 0u64;
    for i in 0..archive.len() {
        total = total.saturating_add(archive.by_index_raw(i)?.size());
    }
    if free.is_some_and(|f| total.saturating_add(SPARE) > f) {
        return Err(Fail::NoSpace);
    }
    for i in 0..archive.len() {
        if cancelled.load(Ordering::Relaxed) {
            return Err(Fail::Cancelled);
        }
        let mut e = archive.by_index(i)?;
        if e.is_symlink() {
            continue;
        }
        // None: a name that leaves the folder ("../x", "C:\x").
        let inside = e.enclosed_name().ok_or(Fail::Broken)?;
        let mut to = into.to_path_buf();
        for c in inside.components() {
            match c {
                Component::Normal(n) => to.push(clean(&n.to_string_lossy())),
                Component::CurDir => {}
                _ => return Err(Fail::Broken),
            }
        }
        if e.is_dir() {
            std::fs::create_dir_all(&to)?;
            continue;
        }
        let (Some(parent), Some(name)) = (to.parent(), to.file_name()) else {
            return Err(Fail::Broken);
        };
        std::fs::create_dir_all(parent)?;
        // Two names that are one here ("A.txt", "a.txt"): both come out.
        let to = parent.join(free_name(&name.to_string_lossy(), |n| parent.join(n).exists()));
        let mut file = OpenOptions::new().write(true).create_new(true).open(&to)?;
        let said = e.size();
        copy(&mut e, &mut file, said, cancelled)?;
        drop(file);
        set_mark(&to, mark);
    }
    Ok(())
}

/// Where Windows keeps that a file came from the internet (the mark
/// SmartScreen and Office read), if it did.
fn mark_of(path: &Path) -> Option<Vec<u8>> {
    if !cfg!(windows) {
        return None;
    }
    let mut out = Vec::new();
    File::open(stream(path)).ok()?.take(4096).read_to_end(&mut out).ok()?;
    Some(out)
}

fn set_mark(path: &Path, mark: Option<&[u8]>) {
    if let Some(m) = mark.filter(|_| cfg!(windows)) {
        let _ = std::fs::write(stream(path), m);
    }
}

fn stream(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(":Zone.Identifier");
    s.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the app's: never over something.
    fn place(a: &Path, b: &Path) -> std::io::Result<()> {
        if b.exists() {
            return Err(ErrorKind::AlreadyExists.into());
        }
        std::fs::rename(a, b)
    }

    fn zip_of(at: &Path, entries: &[(&str, &[u8])]) {
        let mut z = ZipWriter::new(File::create(at).unwrap());
        for (n, b) in entries {
            z.start_file(*n, SimpleFileOptions::default()).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
    }

    fn left(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn what_goes_in_comes_out_and_nothing_is_written_over() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        std::fs::create_dir_all(p.join("Viaje/día 1")).unwrap();
        std::fs::write(p.join("Viaje/día 1/nota ñ.txt"), "hola".repeat(5000)).unwrap();
        std::fs::write(p.join("Viaje/foto.jpg"), b"jpg").unwrap();
        std::fs::create_dir(p.join("otra")).unwrap();
        std::fs::write(p.join("foto.jpg"), b"una").unwrap();
        std::fs::write(p.join("otra/foto.jpg"), b"otra").unwrap();
        std::fs::write(p.join("Viaje.zip"), b"mio").unwrap();
        let go = AtomicBool::new(false);
        let z = compress(&[p.join("Viaje")], p, "Viaje.zip", &place, &go).unwrap();
        assert_eq!(z, p.join("Viaje (1).zip"));
        assert_eq!(std::fs::read(p.join("Viaje.zip")).unwrap(), b"mio");
        // One folder inside: it comes out as itself, beside the one there.
        let out = extract(&z, "Viaje (1)", None, &place, &go).unwrap();
        assert_eq!(out, p.join("Viaje (1)"));
        assert_eq!(std::fs::read(out.join("día 1/nota ñ.txt")).unwrap().len(), 20_000);
        assert_eq!(std::fs::read(out.join("foto.jpg")).unwrap(), b"jpg");

        let two = compress(&[p.join("foto.jpg"), p.join("otra/foto.jpg")], p, "Archivos.zip", &place, &go).unwrap();
        let out = extract(&two, "Archivos", Some(u64::MAX), &place, &go).unwrap();
        assert_eq!(std::fs::read(out.join("foto.jpg")).unwrap(), b"una");
        assert_eq!(std::fs::read(out.join("foto (1).jpg")).unwrap(), b"otra");
        assert!(!left(p).iter().any(|n| n.ends_with(".tmp")));
    }

    #[test]
    fn a_zip_cannot_write_outside_its_folder() {
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("in");
        std::fs::create_dir(&sub).unwrap();
        let go = AtomicBool::new(false);
        for bad in ["../fuera.txt", "a/../../fuera.txt", "/fuera.txt"] {
            let z = sub.join("malo.zip");
            zip_of(&z, &[("bien.txt", b"x"), (bad, b"x")]);
            let r = extract(&z, "malo", None, &place, &go);
            // An absolute name is made relative by some versions of the crate: never outside.
            if let Ok(out) = r {
                assert!(out.starts_with(&sub), "{bad}");
                std::fs::remove_dir_all(out).unwrap();
            }
            assert_eq!(left(d.path()), ["in"], "{bad}");
            assert_eq!(left(&sub), ["malo.zip"], "{bad}");
        }
        assert_eq!(clean("a.txt:oculto"), "a.txt_oculto");
        assert_eq!(clean("con.txt"), "_con.txt");
        assert_eq!(clean("fin. . "), "fin");
        assert_eq!(clean(".gitignore"), ".gitignore");
        assert_eq!(clean("foto\u{202E}gpj.exe"), "foto_gpj.exe");
    }

    #[test]
    fn what_fails_leaves_nothing_behind_and_says_why() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        std::fs::write(p.join("a.txt"), b"hola").unwrap();
        let stop = AtomicBool::new(true);
        let go = AtomicBool::new(false);
        assert_eq!(compress(&[p.join("a.txt")], p, "a.zip", &place, &stop), Err(Fail::Cancelled));
        assert_eq!(compress(&[p.join("no.txt")], p, "a.zip", &place, &go), Err(Fail::Gone));
        std::fs::write(p.join("falso.zip"), b"esto no es un zip").unwrap();
        assert_eq!(extract(&p.join("falso.zip"), "falso", None, &place, &go), Err(Fail::Broken));
        zip_of(&p.join("b.zip"), &[("b.txt", b"hola")]);
        assert_eq!(extract(&p.join("b.zip"), "b", Some(1024), &place, &go), Err(Fail::NoSpace));
        assert_eq!(left(p), ["a.txt", "b.zip", "falso.zip"]);
    }

    #[cfg(windows)]
    #[test]
    fn what_came_from_the_internet_stays_marked() {
        let d = tempfile::tempdir().unwrap();
        let z = d.path().join("web.zip");
        zip_of(&z, &[("setup.exe", b"MZ")]);
        let mark = b"[ZoneTransfer]\r\nZoneId=3\r\n";
        // Only where the disk has streams (NTFS).
        if std::fs::write(stream(&z), mark).is_err() {
            return;
        }
        let out = extract(&z, "web", None, &place, &AtomicBool::new(false)).unwrap();
        assert_eq!(std::fs::read(stream(&out.join("setup.exe"))).unwrap(), mark);
    }
}
