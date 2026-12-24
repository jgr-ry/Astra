//! «Fotos de los contactos» (Settings › iPhone › iCloud, off unless switched
//! on): the iCloud contacts, read over CardDAV (`astra_core::contacts`) with
//! the iCloud account connected for the calendar (its Apple ID and the
//! app-specific password in the secret store, `icloud::SECRET`), kept on
//! this PC as names, numbers and 96 px photos, so a call or an iPhone message
//! shows the person's photo and name (`notifications`, `faces`).
//!
//! Only `https://*.icloud.com` is asked (`astra_core::icloud::allowed`, for
//! a photo's URL too); nothing is ever written there. The cache is
//! `contacts.json` in ASTRA's state folder — never in a backup (backups take
//! the settings files only) — read again at start, refreshed once a day or
//! on «Actualizar ahora», and deleted when the switch goes off, the account
//! is disconnected or another one is connected. No name or number is logged.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use astra_core::contacts::{self, Cache, Contact, Directory, Discovery, Face, Listed, Photo, Progress};
use astra_core::icloud::{self, Failure, Reply, Request};
use base64::Engine;
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use tauri::State;

use crate::AppCore;

const FILE: &str = "contacts.json";
/// Read again after this long.
const STALE_MS: i64 = 24 * 3_600_000;
/// How often staleness is checked.
const TICK: Duration = Duration::from_secs(3_600);
/// A photo URL's reply, at most.
const MAX_PHOTO: usize = contacts::MAX_PHOTO_BYTES;

/// The directory in memory, while the switch is on and a cache is there.
static DIRECTORY: RwLock<Option<Arc<Directory>>> = RwLock::new(None);
/// A refresh is running.
static BUSY: AtomicBool = AtomicBool::new(false);
/// The last refresh's error (a code), for Settings.
static ERROR: Mutex<Option<String>> = Mutex::new(None);
/// When the cache was last read whole (Unix ms).
static READ_AT: Mutex<Option<i64>> = Mutex::new(None);
/// The user's region (`ES`), for national numbers.
static REGION: Mutex<String> = Mutex::new(String::new());

fn path(core: &AppCore) -> std::path::PathBuf {
    core.paths.state.join(FILE)
}

fn on(core: &AppCore) -> bool {
    let g = core.general.lock();
    g.contact_photos && !g.today.icloud.account.is_empty()
}

fn region(core: &AppCore) -> String {
    let r = contacts::region_of(&astra_platform::region_locale());
    if !r.is_empty() {
        return r;
    }
    contacts::region_of(&core.language.lock().tag)
}

/// Who `who` is, while the switch is on and they are in the directory.
pub fn face(who: &str) -> Option<Face> {
    let dir = DIRECTORY.read().clone()?;
    let region = REGION.lock().clone();
    dir.face(who, &region)
}

/// Whether there is a directory to look in (the switch on, a cache read).
pub fn active() -> bool {
    DIRECTORY.read().is_some()
}

fn install(cache: &Cache) {
    *READ_AT.lock() = (cache.read_at > 0).then_some(cache.read_at);
    *DIRECTORY.write() = Some(Arc::new(Directory::new(cache.contacts.clone())));
}

fn load(core: &AppCore) -> Cache {
    let account = core.general.lock().today.icloud.account.clone();
    std::fs::read(path(core))
        .ok()
        .and_then(|b| serde_json::from_slice::<Cache>(&b).ok())
        .map(|c| c.usable(&account))
        .unwrap_or_default()
}

fn save(core: &AppCore, cache: &Cache) -> Result<(), String> {
    let bytes = serde_json::to_vec(cache).map_err(|_| "system".to_string())?;
    astra_core::backup::write_atomic(&path(core), &bytes).map_err(|_| "system".to_string())
}

/// Everything kept goes: the file and the directory.
fn forget(core: &AppCore) {
    *DIRECTORY.write() = None;
    *READ_AT.lock() = None;
    *ERROR.lock() = None;
    let _ = std::fs::remove_file(path(core));
}

/// Start, and after a change of the switch or of the iCloud account: reads
/// the cache (refreshing it when it is a day old) or forgets everything.
pub fn apply(core: &Arc<AppCore>) {
    *REGION.lock() = region(core);
    if !on(core) {
        forget(core);
        return;
    }
    let cache = load(core);
    let stale = cache.contacts.is_empty() || crate::icloud::now_ms() - cache.read_at > STALE_MS;
    install(&cache);
    if stale {
        spawn_refresh(core.clone());
    }
}

/// The hourly look: a day-old cache is read again.
pub fn init(core: &Arc<AppCore>) {
    apply(core);
    let core = core.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(TICK).await;
            let stale = READ_AT.lock().is_none_or(|at| crate::icloud::now_ms() - at > STALE_MS);
            let refused = matches!(ERROR.lock().as_deref(), Some("icloudAuth" | "icloudNotAppPassword"));
            if on(&core) && stale && !refused {
                refresh(&core).await.ok();
            }
        }
    });
}

fn spawn_refresh(core: Arc<AppCore>) {
    tauri::async_runtime::spawn(async move {
        let _ = refresh(&core).await;
    });
}

/// One request, following redirects (iCloud only); the status and body.
async fn ask(http: &reqwest::Client, mut req: Request, user: &str, password: &str) -> Result<String, Failure> {
    for _ in 0..=icloud::MAX_REDIRECTS {
        let (status, location, body) = crate::icloud::send(http, &req, user, password).await.map_err(|e| {
            if e == "network" {
                Failure::Server
            } else {
                Failure::BadReply
            }
        })?;
        match icloud::classify(status, location.as_deref(), &req.url)? {
            Reply::Redirect(to) => req.url = to,
            Reply::Body => return Ok(body),
        }
    }
    Err(Failure::BadRedirect)
}

async fn discover(http: &reqwest::Client, user: &str, password: &str) -> Result<Vec<String>, Failure> {
    let mut d = Discovery::new();
    let mut req = d.request();
    for _ in 0..(3 + 3 * icloud::MAX_REDIRECTS as usize) {
        let (status, location, body) = crate::icloud::send(http, &req, user, password).await.map_err(|e| {
            if e == "network" {
                Failure::Server
            } else {
                Failure::BadReply
            }
        })?;
        match d.feed(status, location.as_deref(), &body)? {
            Progress::Next(next) => req = next,
            Progress::Done(books) => return Ok(books),
        }
    }
    Err(Failure::BadReply)
}

/// A book's cards (RFC 6578), or by PROPFIND where sync is not offered.
async fn listing(http: &reqwest::Client, book: &str, user: &str, password: &str) -> Result<Vec<Listed>, Failure> {
    match ask(http, contacts::sync_request(book), user, password).await {
        Ok(body) => match contacts::parse_listing(&body, book) {
            Ok(l) => return Ok(l),
            Err(Failure::BadReply) => {}
            Err(f) => return Err(f),
        },
        Err(Failure::Auth) => return Err(Failure::Auth),
        Err(_) => {}
    }
    let body = ask(http, contacts::listing_request(book), user, password).await?;
    contacts::parse_listing(&body, book)
}

/// A photo at an iCloud URL, with the same credentials (iCloud only).
async fn fetch_photo(http: &reqwest::Client, url: &str, user: &str, password: &str) -> Option<Vec<u8>> {
    if !icloud::allowed(url) {
        return None;
    }
    let mut resp = http.get(url).basic_auth(user, Some(password)).send().await.ok()?;
    if resp.status().as_u16() != 200 {
        return None;
    }
    crate::today::read_capped(&mut resp, MAX_PHOTO).await.ok()
}

/// The picture shrunk to a square `data:` URL (off the async threads).
async fn thumbnail(bytes: Vec<u8>) -> Option<String> {
    let (mime, out) = tauri::async_runtime::spawn_blocking(move || astra_platform::picture::square(&bytes, contacts::THUMB))
        .await
        .ok()
        .flatten()?;
    Some(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(out)
    ))
}

/// The account changed during a refresh (never shown: it is read again).
const CHANGED: &str = "accountChanged";

/// Reads the contacts again: only the cards that changed are fetched.
async fn refresh(core: &Arc<AppCore>) -> Result<usize, String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("busy".into());
    }
    let mut r = refresh_inner(core).await;
    // Another account connected while it read the old one's: that one now.
    if r.as_ref().is_err_and(|e| e == CHANGED) {
        r = refresh_inner(core).await;
    }
    if r.as_ref().is_err_and(|e| e == CHANGED) {
        r = Err("network".into());
    }
    BUSY.store(false, Ordering::SeqCst);
    match &r {
        Ok(n) => {
            *ERROR.lock() = None;
            tracing::info!(target: "core", contacts = n, "iCloud contacts read");
        }
        Err(code) => {
            *ERROR.lock() = Some(code.clone());
            tracing::info!(target: "core", reason = %code, "iCloud contacts not read");
        }
    }
    r
}

async fn refresh_inner(core: &Arc<AppCore>) -> Result<usize, String> {
    if !on(core) {
        return Err("icloudNotConnected".into());
    }
    let account = core.general.lock().today.icloud.account.clone();
    let password = tauri::async_runtime::spawn_blocking(crate::icloud::password)
        .await
        .ok()
        .flatten()
        .ok_or("icloudNoPassword")?;
    let fail = |f: Failure| crate::icloud::failure(f, &password);
    let region = REGION.lock().clone();
    let http = crate::icloud::client()?;
    let before = load(core);
    let books = discover(&http, &account, &password).await.map_err(fail)?;
    let mut out: Vec<Contact> = Vec::new();
    let mut failed: Option<Failure> = None;
    'books: for book in &books {
        let listed = listing(&http, book, &account, &password).await.map_err(fail)?;
        let (keep, fetch) = contacts::plan(&before.contacts, &listed);
        out.extend(keep);
        for batch in fetch.chunks(contacts::MULTIGET_BATCH) {
            let body = match ask(&http, contacts::multiget_request(book, batch), &account, &password).await {
                Ok(b) => b,
                Err(Failure::Auth) => return Err(fail(Failure::Auth)),
                // A batch that fails (too big, a server hiccup): the others
                // count, and its cards stay as they were.
                Err(f) => {
                    failed = Some(f);
                    out.extend(contacts::kept_of(&before.contacts, batch));
                    continue;
                }
            };
            let cards = match contacts::parse_cards(&body, book) {
                Ok(cards) => cards,
                Err(f) => {
                    failed = Some(f);
                    out.extend(contacts::kept_of(&before.contacts, batch));
                    continue;
                }
            };
            for f in cards {
                let Some(card) = contacts::parse_vcard(&f.vcard) else {
                    continue;
                };
                let bytes = match &card.photo {
                    Some(Photo::Data(b)) => Some(b.clone()),
                    Some(Photo::Url(u)) => fetch_photo(&http, u, &account, &password).await,
                    None => None,
                };
                let photo = match bytes {
                    Some(b) => thumbnail(b).await,
                    None => None,
                };
                out.push(contacts::contact(&f.url, &f.etag, &card, &region, photo));
                if out.len() >= contacts::MAX_CARDS {
                    break 'books;
                }
            }
        }
    }
    // Switched off (or disconnected) meanwhile: nothing is kept.
    if !on(core) {
        return Err("icloudNotConnected".into());
    }
    if core.general.lock().today.icloud.account != account {
        return Err(CHANGED.into());
    }
    // Nothing could be read at all: that is an error, not an empty book.
    if let Some(f) = failed.filter(|_| out.is_empty()) {
        return Err(fail(f));
    }
    let cache = Cache {
        version: contacts::CACHE_VERSION,
        account,
        read_at: crate::icloud::now_ms(),
        contacts: out,
    };
    let core2 = core.clone();
    let saved = cache.clone();
    tauri::async_runtime::spawn_blocking(move || save(&core2, &saved))
        .await
        .map_err(|_| "system".to_string())??;
    install(&cache);
    Ok(cache.contacts.len())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactsStatus {
    /// Contacts kept.
    pub count: usize,
    /// Of them, with a photo.
    pub photos: usize,
    /// When they were last read (Unix ms).
    pub read_at: Option<i64>,
    pub busy: bool,
    pub error: Option<String>,
}

fn status_now() -> ContactsStatus {
    let dir = DIRECTORY.read().clone();
    ContactsStatus {
        count: dir.as_ref().map_or(0, |d| d.len()),
        photos: dir.as_ref().map_or(0, |d| d.with_photo()),
        read_at: *READ_AT.lock(),
        busy: BUSY.load(Ordering::SeqCst),
        error: ERROR.lock().clone(),
    }
}

/// How the contacts stand, for Settings.
#[tauri::command]
pub fn contacts_status() -> ContactsStatus {
    status_now()
}

/// «Actualizar ahora».
#[tauri::command]
pub async fn contacts_refresh(core: State<'_, Arc<AppCore>>) -> Result<ContactsStatus, String> {
    crate::setup::not_gated()?;
    let core = core.inner().clone();
    refresh(&core).await?;
    Ok(status_now())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_found_while_off() {
        *DIRECTORY.write() = None;
        assert!(face("Marta").is_none());
        assert!(!active());
        let s = status_now();
        assert_eq!((s.count, s.photos), (0, 0));
    }
}
