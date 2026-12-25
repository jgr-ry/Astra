//! Windows notifications in the drop (Settings › Features › Notifications).
//!
//! The platform layer reads Windows' notification centre (with the user's
//! permission); this keeps the list for the panel, opens the drop when one
//! arrives (unless something asks for quiet: ASTRA's or Windows' Do not
//! disturb, a full-screen app), and — only if the user turned it on — switches
//! Windows' own banners off, remembering each app's previous setting and
//! putting it back when the option or the feature goes off, or when ASTRA
//! quits. Banners go off for every app Windows has notification settings for
//! as soon as the option is on (so an app's first notification does not pop
//! up in Windows too), and for any other app when its first one arrives;
//! never for Windows' own entries (security, AutoPlay…), for apps muted in
//! ASTRA (they show nowhere else) or for those the user keeps on Windows'
//! banner (Settings › Alerts and quiet).
//!
//! ASTRA's list is not Windows' list: some apps take their own notification
//! away seconds after showing it (Discord removes each one from the
//! notification centre 5 s later; many web apps close theirs), and with a copy
//! of Windows' list alone those flashed in the drop and were gone. So what
//! arrived while ASTRA was watching stays if Windows loses it within
//! `KEEP_IF_GONE_WITHIN` (an app's own clean-up); what goes later (read in the
//! app, dismissed in Windows' centre) goes here too. What was already there
//! when ASTRA started reading is never kept: nothing says when it arrived.
//!
//! Calls (`astra_core::calls`): a call ringing keeps Windows' banner — its
//! Answer button — whatever "hide Windows banners" says: it is never taken
//! away, and the apps that ring never have their banner switched off in
//! Windows (their other notifications are taken away as they come instead).
//! The drop opens big on it (`ring`), unless something asks for quiet or a
//! full-screen app is in front; a ringing that stopped is not kept. A missed
//! call is an ordinary notification the drop also tells apart (`calls`).
//!
//! One-time codes (`astra_core::otp`, Settings › Notifications, on unless
//! switched off): a notification carrying one ("Tu código de verificación es
//! 482913") is sent with its code (`otps`), and the drop shows it big with a
//! Copy button. Copying finds the code again here, from the notification
//! itself (the page never says what to copy), and puts it on the clipboard
//! marked private: kept out of ASTRA's clipboard history, Windows' history
//! (Win+V) and its cloud clipboard; two minutes later it is taken off the
//! clipboard if nothing else was copied meanwhile (Windows, unless switched
//! off). No code is ever written to the log.
//!
//! The iPhone's apps (`astra_core::phone_link`, Settings › iPhone, off unless
//! switched on): a notification Phone Link mirrors from an iPhone is sent
//! with the iPhone app it came from (`iphone`: WhatsApp, Mensajes, Teléfono…,
//! its text without the app's name), so the drop groups it under that app;
//! its calls and codes are read from that text. The app gets an id of
//! ASTRA's ("iphone:whatsapp"), which can be muted here like any app but is
//! never a Windows app: Windows' banner switch is never touched for it.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use astra_core::calls::{self, CallSignal};
use astra_core::config::NotificationsConfig;
use astra_core::contacts::Face;
use astra_core::parcels::{self, Parcel};
use astra_core::phone_link::{self, PhoneApp};
use astra_core::{otp, Source};
use astra_platform::notifications::{self as win, Access, AppIcon, NotificationsWatcher, Reading, WinNotification};
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{surface, AppCore};

const MAX_ITEMS: usize = 50;
/// Everything remembered, muted apps and kept notifications included.
const MAX_ALL: usize = 100;
/// A notification that leaves Windows' list this soon after arriving was taken
/// away by its app, not by the user: it stays in ASTRA.
const KEEP_IF_GONE_WITHIN_MS: i64 = 30_000;
/// A kept notification is dropped after this long, as Windows' own expire.
const KEEP_FOR_MS: i64 = 3 * 24 * 3_600_000;
/// Ids dismissed in ASTRA that Windows may still list for a moment.
const MAX_DISMISSED: usize = 500;
/// Where each silenced app's previous banner setting is kept.
const BANNERS_FILE: &str = "banners.json";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationsPayload {
    pub access: Access,
    pub items: Vec<WinNotification>,
    /// App id → logo (`data:` URL); only icons not sent before (all in a
    /// snapshot). An empty URL takes an app's logo back.
    pub icons: BTreeMap<String, String>,
    /// Ids that just arrived (empty in a snapshot).
    pub fresh: Vec<u32>,
    /// Every app seen this session (id → name), muted ones too: Settings lists
    /// them so each can be muted or brought back.
    pub apps: BTreeMap<String, String>,
    /// The apps (ids) a notification can open: those in the Start menu.
    pub openable: Vec<String>,
    /// The notifications that are calls (id → what kind and who).
    pub calls: BTreeMap<u32, CallNote>,
    /// A call that just started ringing, for the drop to open big on (only
    /// when nothing asks for quiet and no full-screen app is in front).
    pub ring: Option<u32>,
    /// The notifications that carry a one-time code (id → the code), while
    /// that option is on.
    pub otps: BTreeMap<u32, String>,
    /// The notifications that tell of a parcel (id → carrier and status),
    /// while that option is on (`astra_core::parcels`).
    pub parcels: BTreeMap<u32, Parcel>,
    /// The notifications Phone Link mirrored from an iPhone app it names
    /// (id → the app and the text without its name), while that option is on.
    pub iphone: BTreeMap<u32, PhoneApp>,
    /// Who a call or an iPhone message is from, found in the iCloud contacts
    /// kept on the PC (id → name and photo), while «Fotos de los contactos»
    /// is on (`crate::contacts`).
    pub faces: BTreeMap<u32, Face>,
}

/// The senders among the calls (who rings, any app: WhatsApp, Teams, the
/// iPhone) and the iPhone's messages (their sender line) that `find` knows.
fn faces_of(
    calls: &BTreeMap<u32, CallNote>,
    iphone: &BTreeMap<u32, PhoneApp>,
    find: impl Fn(&str) -> Option<Face>,
) -> BTreeMap<u32, Face> {
    let mut out = BTreeMap::new();
    for (id, c) in calls {
        if let Some(f) = find(&c.who) {
            out.insert(*id, f);
        }
    }
    for (id, p) in iphone {
        if out.contains_key(id) || p.title.trim().is_empty() {
            continue;
        }
        if let Some(f) = find(&p.title) {
            out.insert(*id, f);
        }
    }
    out
}

/// [`faces_of`] with the contacts kept (none while that switch is off).
fn faces(calls: &BTreeMap<u32, CallNote>, iphone: &BTreeMap<u32, PhoneApp>) -> BTreeMap<u32, Face> {
    if !crate::contacts::active() {
        return BTreeMap::new();
    }
    faces_of(calls, iphone, crate::contacts::face)
}

/// The iPhone app behind a Phone Link notification, with the option on.
fn phone_app(iphone: bool, n: &WinNotification) -> Option<PhoneApp> {
    if !iphone {
        return None;
    }
    phone_link::resolve(&n.app_id, &n.app, &n.title, &n.body)
}

/// What the notification says, for its call or its code: with the option on,
/// a Phone Link one without the iPhone app's name before it.
fn texts(iphone: bool, n: &WinNotification) -> (Cow<'_, str>, Cow<'_, str>) {
    match phone_app(iphone, n) {
        Some(p) => (Cow::Owned(p.title), Cow::Owned(p.body)),
        None => (Cow::Borrowed(n.title.as_str()), Cow::Borrowed(n.body.as_str())),
    }
}

fn call_signal(iphone: bool, n: &WinNotification) -> Option<CallSignal> {
    let (title, body) = texts(iphone, n);
    calls::call_signal(&title, &body)
}

/// The iPhone apps among `items` (none with the option off).
fn iphone_of(iphone: bool, items: &[WinNotification]) -> BTreeMap<u32, PhoneApp> {
    items.iter().filter_map(|n| Some((n.id, phone_app(iphone, n)?))).collect()
}

/// The id the notification is muted by besides its own: its iPhone app's.
fn iphone_id(iphone: bool, n: &WinNotification) -> Option<String> {
    phone_app(iphone, n).map(|p| p.app_id)
}

/// The parcels' news among `items` (none with the option off).
fn parcels_of(on: bool, items: &[WinNotification]) -> BTreeMap<u32, Parcel> {
    if !on {
        return BTreeMap::new();
    }
    items
        .iter()
        .filter_map(|n| Some((n.id, parcels::classify(&n.app_id, &n.app, &n.title, &n.body)?)))
        .collect()
}

/// How long a copied one-time code stays on the clipboard (`otp_clear`).
const OTP_CLEAR_AFTER: std::time::Duration = std::time::Duration::from_secs(120);

/// The one-time codes among `items` (none with the option off; never a call).
/// `iphone`: Phone Link's are read without the iPhone app's name.
fn otps_of(on: bool, iphone: bool, items: &[WinNotification]) -> BTreeMap<u32, String> {
    if !on {
        return BTreeMap::new();
    }
    items
        .iter()
        .filter_map(|n| {
            let (title, body) = texts(iphone, n);
            if calls::call_signal(&title, &body).is_some() {
                return None;
            }
            Some((n.id, otp::find_code(&title, &body)?))
        })
        .collect()
}

/// A notification that tells of a call.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CallNote {
    /// Ringing now (else missed).
    pub ringing: bool,
    /// Who calls, as the notification says (else the app's name).
    pub who: String,
    pub video: bool,
    /// Arrived while ASTRA was watching (not in its first reading).
    pub news: bool,
}

/// Whether the notification is a call ringing now.
fn rings(n: &WinNotification, iphone: bool) -> bool {
    call_signal(iphone, n).is_some_and(|s| s.is_ringing())
}

/// The calls among `items`.
fn calls_of(ledger: &Ledger, items: &[WinNotification]) -> BTreeMap<u32, CallNote> {
    items
        .iter()
        .filter_map(|n| {
            let signal = call_signal(ledger.iphone, n)?;
            let app = phone_app(ledger.iphone, n).map_or_else(|| n.app.clone(), |p| p.name);
            let who = signal
                .who()
                .map(str::to_string)
                .unwrap_or_else(|| if app.is_empty() { n.app_id.clone() } else { app });
            let (ringing, video) = match signal {
                CallSignal::Ringing { video, .. } => (true, video),
                CallSignal::Missed { .. } => (false, false),
            };
            let news = ledger.seen.get(&n.id).is_some_and(|s| s.fresh);
            Some((
                n.id,
                CallNote {
                    ringing,
                    who,
                    video,
                    news,
                },
            ))
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
struct Seen {
    /// When ASTRA first saw it (its own clock, not the notification's).
    first_ms: i64,
    /// Arrived while ASTRA was watching (not in the first reading).
    fresh: bool,
    /// Windows lost it too soon and ASTRA keeps it.
    kept: bool,
}

/// ASTRA's list: Windows' list plus what an app took away too soon.
#[derive(Default)]
struct Ledger {
    /// Everything, muted apps included (unmuting shows them again); newest first.
    all: Vec<WinNotification>,
    seen: HashMap<u32, Seen>,
    /// Dismissed in ASTRA: ignored if Windows still lists them for a moment.
    dismissed: BTreeSet<u32>,
    /// The first reading after starting is what was already there, not news.
    primed: bool,
    /// The iPhone's apps are read (the option): its calls with them.
    iphone: bool,
}

impl Ledger {
    /// A reading of Windows' list at `now_ms`. Returns what arrived (ids).
    fn merge(&mut self, windows: Vec<WinNotification>, now_ms: i64) -> Vec<u32> {
        let mut fresh = Vec::new();
        let mut next: Vec<WinNotification> = Vec::with_capacity(windows.len());
        let mut listed: HashSet<u32> = HashSet::with_capacity(windows.len());
        for n in windows {
            if self.dismissed.contains(&n.id) {
                continue;
            }
            listed.insert(n.id);
            if !self.seen.contains_key(&n.id) {
                let is_fresh = self.primed;
                self.seen.insert(
                    n.id,
                    Seen {
                        first_ms: now_ms,
                        fresh: is_fresh,
                        kept: false,
                    },
                );
                if is_fresh {
                    fresh.push(n.id);
                }
            }
            next.push(n);
        }
        // Gone from Windows' list: kept if its app took it away too soon —
        // unless the app put a newer one in its place: a fresh one from the
        // same app with the same title, arriving while the old one was still
        // young (a chat turning "1 message" into "2 messages", a sender's next
        // message in the same chat), which keeping would pile up as duplicates
        // until dismissed. The app's own list shows the latest one too.
        let replacements: Vec<(String, String)> = next
            .iter()
            .filter(|m| fresh.contains(&m.id))
            .map(|m| (m.app_id.clone(), m.title.clone()))
            .collect();
        let replaced = |n: &WinNotification| replacements.iter().any(|(app, title)| *app == n.app_id && *title == n.title);
        for n in std::mem::take(&mut self.all) {
            if listed.contains(&n.id) {
                continue;
            }
            let Some(s) = self.seen.get_mut(&n.id) else { continue };
            let young = now_ms - s.first_ms < KEEP_IF_GONE_WITHIN_MS;
            let too_soon = s.fresh && young;
            let expired = now_ms - s.first_ms > KEEP_FOR_MS;
            // A call that stopped ringing is over: nothing to keep.
            if (s.kept || too_soon) && !expired && !(young && replaced(&n)) && !rings(&n, self.iphone) {
                s.kept = true;
                next.push(n);
            }
        }
        next.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms).then(b.id.cmp(&a.id)));
        next.truncate(MAX_ALL);
        // `seen` follows the list (plus what Windows still has, so a reading
        // beyond the cap does not come back as news).
        self.seen
            .retain(|id, _| listed.contains(id) || next.iter().any(|n| n.id == *id));
        self.primed = true;
        self.all = next;
        fresh
    }

    /// Taken away in ASTRA: gone here now, and not back from Windows later.
    fn dismiss(&mut self, ids: &[u32]) {
        self.all.retain(|n| !ids.contains(&n.id));
        for id in ids {
            self.seen.remove(id);
            self.dismissed.insert(*id);
        }
        while self.dismissed.len() > MAX_DISMISSED {
            self.dismissed.pop_first();
        }
    }

    /// The permission is gone (or the feature stopped): nothing stays. Nor
    /// what was dismissed: the notification centre may be starting over, and
    /// its ids with it.
    fn clear(&mut self) {
        self.all.clear();
        self.seen.clear();
        self.dismissed.clear();
        self.primed = false;
    }
}

#[derive(Default)]
struct Watching {
    watcher: Option<NotificationsWatcher>,
    ledger: Ledger,
    /// What the drop shows: the ledger minus muted apps, capped.
    items: Vec<WinNotification>,
    apps: BTreeMap<String, String>,
    icons: BTreeMap<String, String>,
    /// App id → whether it is in the Start menu (so a notification can open it).
    openable: BTreeMap<String, bool>,
}

/// The ledger's clock: milliseconds since ASTRA started, on a clock that only
/// goes forward. The wall clock would make a notification "gone too soon"
/// after a time sync set it back, or expire everything after a jump ahead.
fn now_ms() -> i64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as i64
}

impl Watching {
    fn openable(&self) -> Vec<String> {
        self.openable
            .iter()
            .filter(|(_, ok)| **ok)
            .map(|(id, _)| id.clone())
            .collect()
    }

    fn payload(
        &self,
        icons: BTreeMap<String, String>,
        fresh: Vec<u32>,
        (otp_on, parcels_on, iphone): Reads,
    ) -> NotificationsPayload {
        let calls = calls_of(&self.ledger, &self.items);
        let phone_apps = iphone_of(iphone, &self.items);
        NotificationsPayload {
            access: Access::Allowed,
            items: self.items.clone(),
            icons,
            fresh,
            apps: self.apps.clone(),
            openable: self.openable(),
            faces: faces(&calls, &phone_apps),
            calls,
            ring: None,
            otps: otps_of(otp_on, iphone, &self.items),
            parcels: parcels_of(parcels_on, &self.items),
            iphone: phone_apps,
        }
    }
}

/// Whether one-time codes, parcels and the iPhone's apps are read.
type Reads = (bool, bool, bool);

/// Whether one-time codes and parcels are read (Settings › Notifications),
/// and the iPhone's apps (Settings › iPhone).
fn reading(core: &AppCore) -> Reads {
    let c = core.notifications.lock();
    (c.otp, c.parcels, c.iphone_apps)
}

static STATE: Mutex<Option<Watching>> = Mutex::new(None);

fn data_url(i: &AppIcon) -> String {
    format!(
        "data:{};base64,{}",
        i.mime,
        base64::engine::general_purpose::STANDARD.encode(&i.bytes)
    )
}

fn banners_path(core: &AppCore) -> std::path::PathBuf {
    core.paths.state.join(BANNERS_FILE)
}

/// Puts back every Windows banner setting ASTRA changed, from `banners.json`
/// alone (the uninstaller, with ASTRA already closed). Returns how many.
pub fn restore_banners_from(state_dir: &std::path::Path) -> usize {
    let path = state_dir.join(BANNERS_FILE);
    let saved: BTreeMap<String, Option<u32>> = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut left = BTreeMap::new();
    let mut back = 0;
    for (app, before) in saved {
        if win::set_banner(&app, before) {
            back += 1;
        } else {
            left.insert(app, before);
        }
    }
    if left.is_empty() {
        let _ = std::fs::remove_file(&path);
    } else if let Ok(bytes) = serde_json::to_vec_pretty(&left) {
        let _ = astra_core::backup::write_atomic(&path, &bytes);
    }
    back
}

/// App id → the banner value it had before ASTRA changed it (None = never set).
fn load_banners(core: &AppCore) -> BTreeMap<String, Option<u32>> {
    std::fs::read(banners_path(core))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_banners(core: &AppCore, map: &BTreeMap<String, Option<u32>>) {
    let path = banners_path(core);
    if map.is_empty() {
        let _ = std::fs::remove_file(path);
    } else if let Ok(bytes) = serde_json::to_vec_pretty(map) {
        let _ = astra_core::backup::write_atomic(&path, &bytes);
    }
}

/// `banners.json` is read, changed and written back by the notifications
/// thread (`silence`) and the main thread (`unsilence`): one at a time, or an
/// app's saved setting can be lost and its banners stay off for good.
static BANNERS: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
/// ASTRA is quitting and has put the banners back: nothing is hidden again.
static QUITTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the app keeps Windows' banners: Windows' own entries (a security
/// alert stays an alert, also once one has arrived), apps muted in ASTRA (a
/// muted app shows nowhere else) and those the user keeps on Windows' banner.
fn spared(config: &NotificationsConfig, app: &str) -> bool {
    app.is_empty()
        || win::is_system_entry(app)
        || config.muted.iter().any(|m| m == app)
        || config.keep_windows_banner.iter().any(|k| k.eq_ignore_ascii_case(app))
}

/// The apps of `apps` whose banner may be switched off in Windows: not the
/// spared ones, and not an app that rings — Windows' switch would take its
/// calls' banner (and Answer button) too; its other notifications are taken
/// away as they come instead (`banners_to_take`). Never an iPhone app's id of
/// ASTRA's: it is no Windows app.
fn to_silence<'a>(config: &NotificationsConfig, apps: &'a [String]) -> Vec<&'a String> {
    apps.iter()
        .filter(|a| !spared(config, a) && !rings_app(a) && !phone_link::is_iphone_id(a))
        .collect()
}

/// Apps seen ringing, beyond those known to (`calls::is_calling_app`), kept
/// in `RINGING_FILE`; `None` until loaded.
static LEARNED: Mutex<Option<BTreeSet<String>>> = Mutex::new(None);
const RINGING_FILE: &str = "ringing-apps.json";

/// Whether the app makes calls: a known calling app, or one seen ringing.
fn rings_app(app: &str) -> bool {
    calls::is_calling_app(app) || LEARNED.lock().as_ref().is_some_and(|l| l.contains(app))
}

fn load_learned(core: &AppCore) {
    let path = core.paths.state.join(RINGING_FILE);
    let list: Vec<String> = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    *LEARNED.lock() = Some(list.into_iter().take(64).collect());
}

/// These apps rang: their banner comes back in Windows if ASTRA had switched
/// it off, and it is never switched off again (remembered across restarts).
fn learn_ringing_apps(core: &Arc<AppCore>, apps: &[String]) {
    let added = {
        let mut guard = LEARNED.lock();
        let learned = guard.get_or_insert_with(BTreeSet::new);
        let added: Vec<String> = apps
            .iter()
            .filter(|a| !a.is_empty() && !calls::is_calling_app(a) && learned.len() < 64 && learned.insert((*a).clone()))
            .cloned()
            .collect();
        if !added.is_empty() {
            let list: Vec<&String> = learned.iter().collect();
            if let Ok(bytes) = serde_json::to_vec(&list) {
                let path = core.paths.state.join(RINGING_FILE);
                if let Err(err) = astra_core::backup::write_atomic(&path, &bytes) {
                    tracing::warn!(target: "notification", %err, "cannot keep the apps that ring");
                }
            }
        }
        added
    };
    if !added.is_empty() {
        tracing::info!(target: "notification", apps = ?added, "apps that ring keep Windows' banner");
    }
    let core = core.clone();
    let _ = std::thread::Builder::new()
        .name("astra-banners".into())
        .spawn(move || give_calls_their_banner(&core));
}

/// The apps that ring get back the Windows banner ASTRA had switched off
/// (by an earlier version, or before ASTRA saw them ring).
fn give_calls_their_banner(core: &AppCore) {
    let ringing: Vec<String> = load_banners(core).into_keys().filter(|a| rings_app(a)).collect();
    if !ringing.is_empty() {
        unsilence(core, Some(&ringing));
    }
}

/// Every app Windows keeps notification settings for, but Windows' own
/// entries: their banners go off ahead of their first notification.
fn registered_apps() -> Vec<String> {
    win::registered_apps()
        .into_iter()
        .filter(|a| !win::is_system_entry(a))
        .collect()
}

/// Hides Windows' banner for these apps (keeping what each had before).
fn silence(core: &AppCore, apps: &[String]) {
    let _one_at_a_time = BANNERS.lock();
    if QUITTING.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    // Asked again under the lock: the feature or the option may have been
    // switched off (and the banners put back) since this reading was taken.
    let config = core.notifications.lock().clone();
    let wanted = core.features.lock().notifications && config.hide_windows_banners;
    if !wanted || STATE.lock().is_none() {
        return;
    }
    let mut saved = load_banners(core);
    let mut changed = false;
    for app in to_silence(&config, apps) {
        if saved.contains_key(app) {
            continue;
        }
        let before = win::banner(app);
        if win::set_banner(app, Some(0)) {
            tracing::info!(target: "notification", app, "Windows banners off for this app");
            saved.insert(app.clone(), before);
            changed = true;
        }
    }
    if changed {
        save_banners(core, &saved);
    }
}

/// Puts back the banner setting ASTRA changed: for these apps, or (None) all.
fn unsilence(core: &AppCore, only: Option<&[String]>) {
    let _one_at_a_time = BANNERS.lock();
    let saved = load_banners(core);
    if saved.is_empty() {
        return;
    }
    let mut left = BTreeMap::new();
    for (app, before) in saved {
        let wanted = only.is_none_or(|apps| apps.contains(&app));
        if !wanted || !win::set_banner(&app, before) {
            left.insert(app, before);
        }
    }
    tracing::info!(target: "notification", left = left.len(), "Windows banners restored");
    save_banners(core, &left);
}

fn emit(app: &AppHandle, payload: NotificationsPayload) {
    let _ = app.emit_to(surface::LABEL, "astra://notifications", payload);
}

/// Windows (or ASTRA) wants quiet: arrivals are kept, the drop does not open.
pub(crate) fn quiet(core: &AppCore) -> bool {
    let (dnd, follow) = {
        let g = core.general.lock();
        (g.do_not_disturb, g.follow_windows_quiet)
    };
    dnd || (follow && astra_platform::power::quiet().is_some())
}

fn on_reading(app: &AppHandle, core: &Arc<AppCore>, reading: Reading, icons: Vec<AppIcon>) {
    match reading {
        Reading::List(list) => on_list(app, core, Some(list), icons),
        Reading::AccessLost => {
            if let Some(st) = STATE.lock().as_mut() {
                st.ledger.clear();
                st.items.clear();
            }
            emit(
                app,
                NotificationsPayload {
                    access: win::access(),
                    items: Vec::new(),
                    icons: BTreeMap::new(),
                    fresh: Vec::new(),
                    apps: BTreeMap::new(),
                    openable: Vec::new(),
                    calls: BTreeMap::new(),
                    ring: None,
                    otps: BTreeMap::new(),
                    parcels: BTreeMap::new(),
                    iphone: BTreeMap::new(),
                    faces: BTreeMap::new(),
                },
            );
        }
    }
}

/// A reading of Windows' list (`Some`), or the same list again after the muted
/// apps changed (`None`).
fn on_list(app: &AppHandle, core: &Arc<AppCore>, list: Option<Vec<WinNotification>>, icons: Vec<AppIcon>) {
    let muted: HashSet<String> = core.notifications.lock().muted.iter().cloned().collect();
    let iphone = core.notifications.lock().iphone_apps;
    // Muted by its own app id, or by its iPhone app's.
    let is_muted = |n: &WinNotification| muted.contains(&n.app_id) || iphone_id(iphone, n).is_some_and(|i| muted.contains(&i));
    let (items, fresh, new_icons, apps, hide, openable, unchecked, call_notes) = {
        let mut guard = STATE.lock();
        let Some(st) = guard.as_mut() else { return };
        st.ledger.iphone = iphone;
        // New = arrived while ASTRA was watching; a muted app's never counts.
        let fresh: Vec<u32> = match list {
            Some(list) => st.ledger.merge(list, now_ms()),
            None => Vec::new(),
        };
        let fresh: Vec<u32> = fresh
            .into_iter()
            .filter(|id| st.ledger.all.iter().any(|n| n.id == *id && !is_muted(n)))
            .collect();
        for n in &st.ledger.all {
            if !n.app_id.is_empty() && !st.apps.contains_key(&n.app_id) {
                let name = if n.app.is_empty() { n.app_id.clone() } else { n.app.clone() };
                st.apps.insert(n.app_id.clone(), name);
            }
            // The iPhone's app, to be muted (or shown again in Settings).
            if let Some(p) = phone_app(iphone, n) {
                st.apps.entry(p.app_id).or_insert_with(|| format!("{} · iPhone", p.name));
            }
        }
        let items: Vec<WinNotification> = st
            .ledger
            .all
            .iter()
            .filter(|n| !is_muted(n))
            .take(MAX_ITEMS)
            .cloned()
            .collect();
        st.items.clone_from(&items);
        let mut new_icons = BTreeMap::new();
        for i in &icons {
            // No picture: the logo sent before is taken back (an empty URL
            // tells the page; a snapshot leaves it out).
            let url = if i.bytes.is_empty() {
                st.icons.remove(&i.app_id);
                String::new()
            } else {
                let url = data_url(i);
                st.icons.insert(i.app_id.clone(), url.clone());
                url
            };
            new_icons.insert(i.app_id.clone(), url);
        }
        let unchecked: Vec<String> = st.apps.keys().filter(|id| !st.openable.contains_key(*id)).cloned().collect();
        let call_notes = calls_of(&st.ledger, &items);
        (
            items,
            fresh,
            new_icons,
            st.apps.clone(),
            core.notifications.lock().hide_windows_banners,
            st.openable(),
            unchecked,
            call_notes,
        )
    };
    if !unchecked.is_empty() {
        check_openable(app, unchecked);
    }
    if !fresh.is_empty() {
        let mut arrived: Vec<String> = items
            .iter()
            .filter(|n| fresh.contains(&n.id))
            .map(|n| n.app_id.clone())
            .collect();
        arrived.sort();
        arrived.dedup();
        tracing::debug!(target: "notification", count = fresh.len(), "Windows notifications arrived");
        core.bus.publish(
            "notification.arrived",
            Source::Service("notifications".into()),
            json!({ "count": fresh.len(), "apps": arrived }),
        );
        if hide {
            silence(core, &arrived);
            take_banners(core, &items, &fresh);
        }
        let rang: Vec<String> = items
            .iter()
            .filter(|n| fresh.contains(&n.id) && call_notes.get(&n.id).is_some_and(|c| c.ringing))
            .map(|n| n.app_id.clone())
            .collect();
        if !rang.is_empty() {
            learn_ringing_apps(core, &rang);
        }
        // «Avisos del PC en el iPhone»: a call missed on the PC (not one the
        // iPhone itself rang for, mirrored by Phone Link: it knows already).
        for n in items
            .iter()
            .filter(|n| fresh.contains(&n.id) && !phone_link::is_phone_link(&n.app_id))
        {
            if let Some(c) = call_notes.get(&n.id).filter(|c| !c.ringing && c.news) {
                let app_name = if n.app.is_empty() { n.app_id.as_str() } else { n.app.as_str() };
                crate::push::alert_t(core, astra_core::webpush::Kind::Call, &[("who", &c.who), ("app", app_name)]);
            }
        }
    }
    let announce = !fresh.is_empty() && !quiet(core);
    // A call that just started ringing opens the drop big on it — not over a
    // full-screen app (it would wait there, and be over when shown).
    let ring = ring_of(&items, &fresh, &call_notes).filter(|_| announce && !surface::fullscreen_in_front());
    if let Some(id) = ring {
        tracing::info!(target: "notification", id, "a call is ringing");
    }
    let (otp_on, parcels_on, _) = reading(core);
    let otps = otps_of(otp_on, iphone, &items);
    let parcels = parcels_of(parcels_on, &items);
    let iphone = iphone_of(iphone, &items);
    let faces = faces(&call_notes, &iphone);
    emit(
        app,
        NotificationsPayload {
            faces,
            access: Access::Allowed,
            items,
            icons: new_icons,
            fresh: if announce { fresh } else { Vec::new() },
            apps,
            openable,
            otps,
            parcels,
            calls: call_notes,
            ring,
            iphone,
        },
    );
    // "Stay closed": the notch's dot and the sound only. A call opens anyway.
    let opens = core.notifications.lock().arrival != astra_core::config::Arrival::Closed;
    if announce && (opens || ring.is_some()) {
        if let Some(s) = surface::surface() {
            s.alert(false);
        }
    }
}

/// The newest call among what just arrived that is ringing.
fn ring_of(items: &[WinNotification], fresh: &[u32], call_notes: &BTreeMap<u32, CallNote>) -> Option<u32> {
    items
        .iter()
        .find(|n| fresh.contains(&n.id) && call_notes.get(&n.id).is_some_and(|c| c.ringing))
        .map(|n| n.id)
}

/// Looks up whether these apps are in the Start menu (a notification can only
/// open an app from there: never a path or a link it carries), then tells the drop.
fn check_openable(app: &AppHandle, ids: Vec<String>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let list = crate::actions::apps().await;
        let on = reading(&app.state::<Arc<AppCore>>());
        let payload = {
            let mut guard = STATE.lock();
            let Some(st) = guard.as_mut() else { return };
            for id in ids {
                let ok = !id.is_empty() && list.iter().any(|a| a.id.eq_ignore_ascii_case(&id));
                st.openable.insert(id, ok);
            }
            st.payload(BTreeMap::new(), Vec::new(), on)
        };
        emit(&app, payload);
    });
}

fn start(app: &AppHandle, core: &Arc<AppCore>) {
    let mut guard = STATE.lock();
    if guard.as_ref().is_some_and(|s| s.watcher.is_some()) {
        return;
    }
    let (a, c) = (app.clone(), core.clone());
    let watcher = win::watch_notifications(Box::new(move |reading, icons| on_reading(&a, &c, reading, icons)));
    // Banners being taken away: the list is read often, so they go at once.
    watcher.fast(core.notifications.lock().hide_windows_banners);
    *guard = Some(Watching {
        watcher: Some(watcher),
        ..Watching::default()
    });
    drop(guard);
    silence_registered(core);
}

/// Windows' banners of these notifications, taken away as soon as ASTRA
/// sees them (it keeps and shows them; the ledger keeps what Windows loses
/// this young). Windows' "Show notification banners" switch, which ASTRA
/// also turns off, only takes effect once Windows' notification service
/// reads it again (the next sign-in): until then this is what hides them.
fn take_banners(core: &AppCore, items: &[WinNotification], fresh: &[u32]) {
    let config = core.notifications.lock().clone();
    if !config.hide_windows_banners || !core.features.lock().notifications || QUITTING.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let ids = banners_to_take(&config, items, fresh);
    if ids.is_empty() {
        return;
    }
    tracing::debug!(target: "notification", count = ids.len(), "Windows banners taken away");
    if let Some(w) = STATE.lock().as_ref().and_then(|s| s.watcher.as_ref()) {
        w.remove(ids);
    }
}

/// Which of the notifications just arrived lose their Windows banner: those
/// of apps not spared (Windows' own, muted, kept on Windows' banner; an
/// iPhone app muted or kept by its id of ASTRA's too) — but never a call
/// ringing: its banner is how it is answered.
fn banners_to_take(config: &NotificationsConfig, items: &[WinNotification], fresh: &[u32]) -> Vec<u32> {
    let iphone = config.iphone_apps;
    items
        .iter()
        .filter(|n| {
            fresh.contains(&n.id)
                && !spared(config, &n.app_id)
                && !iphone_id(iphone, n).is_some_and(|i| spared(config, &i))
                && !rings(n, iphone)
        })
        .map(|n| n.id)
        .collect()
}

/// Reads Windows' list often while its banners are being taken away.
fn apply_pace(core: &AppCore) {
    let fast = core.notifications.lock().hide_windows_banners;
    if let Some(w) = STATE.lock().as_ref().and_then(|s| s.watcher.as_ref()) {
        w.fast(fast);
    }
}

/// With "hide Windows banners" on, every app Windows knows goes quiet there
/// now, not after its first notification (off the caller's thread: it is a
/// registry walk). `silence` asks again whether it is wanted.
fn silence_registered(core: &Arc<AppCore>) {
    if !core.notifications.lock().hide_windows_banners {
        return;
    }
    let core = core.clone();
    let spawned = std::thread::Builder::new().name("astra-banners".into()).spawn(move || {
        give_calls_their_banner(&core);
        silence(&core, &registered_apps());
    });
    if let Err(err) = spawned {
        tracing::warn!(target: "notification", %err, "cannot hide the banners of registered apps");
    }
}

fn stop(app: &AppHandle) {
    if STATE.lock().take().is_some() {
        emit(
            app,
            NotificationsPayload {
                access: win::access(),
                items: Vec::new(),
                icons: BTreeMap::new(),
                fresh: Vec::new(),
                apps: BTreeMap::new(),
                openable: Vec::new(),
                calls: BTreeMap::new(),
                ring: None,
                otps: BTreeMap::new(),
                parcels: BTreeMap::new(),
                iphone: BTreeMap::new(),
                faces: BTreeMap::new(),
            },
        );
    }
}

/// At start: the feature's state as saved. Banners changed by an ASTRA that
/// did not get to restore them (a crash) come back if the option is off.
pub fn init(app: &AppHandle, core: &Arc<AppCore>) {
    load_learned(core);
    let (on, hide) = (
        core.features.lock().notifications,
        core.notifications.lock().hide_windows_banners,
    );
    if !on || !hide {
        unsilence(core, None);
    }
    if on {
        start(app, core);
    }
}

pub fn set_enabled(app: &AppHandle, core: &Arc<AppCore>, on: bool) {
    if on {
        start(app, core);
    } else {
        stop(app);
        unsilence(core, None);
    }
}

pub fn config_changed(app: &AppHandle, core: &Arc<AppCore>, previous: &NotificationsConfig, next: &NotificationsConfig) {
    if previous.hide_windows_banners != next.hide_windows_banners {
        apply_pace(core);
    }
    if previous.hide_windows_banners && !next.hide_windows_banners {
        unsilence(core, None);
    }
    if !previous.hide_windows_banners && next.hide_windows_banners {
        // Apps already showing in ASTRA go quiet in Windows from now on, and
        // so does every app Windows has notification settings for.
        let apps: Vec<String> = STATE
            .lock()
            .as_ref()
            .map(|s| s.items.iter().map(|n| n.app_id.clone()).collect())
            .unwrap_or_default();
        silence(core, &apps);
        silence_registered(core);
    }
    let (kept, unkept) = added_and_removed(&previous.keep_windows_banner, &next.keep_windows_banner);
    // An app the user keeps on Windows' banner gets it back now; one taken off
    // that list goes quiet again (if the option is on: `silence` asks).
    if !kept.is_empty() {
        unsilence(core, Some(&kept));
    }
    if !unkept.is_empty() {
        silence(core, &unkept);
    }
    if previous.otp != next.otp || previous.parcels != next.parcels || previous.iphone_apps != next.iphone_apps {
        // The codes (or the parcels, or the iPhone's apps) show or go at once.
        on_list(app, core, None, Vec::new());
    }
    if previous.muted != next.muted {
        // An app muted in ASTRA gets its Windows banners back (it shows nowhere
        // otherwise), and the list is filtered again at once; one shown again
        // goes quiet in Windows again.
        let (newly, unmuted) = added_and_removed(&previous.muted, &next.muted);
        if !newly.is_empty() {
            unsilence(core, Some(&newly));
        }
        if !unmuted.is_empty() {
            silence(core, &unmuted);
        }
        on_list(app, core, None, Vec::new());
    }
}

/// What `next` has that `previous` did not, and the other way round.
fn added_and_removed(previous: &[String], next: &[String]) -> (Vec<String>, Vec<String>) {
    let added = next.iter().filter(|a| !previous.contains(a)).cloned().collect();
    let removed = previous.iter().filter(|a| !next.contains(a)).cloned().collect();
    (added, removed)
}

/// The installer could not start after `restore_banners`: ASTRA goes on, so
/// do its notifications.
#[cfg(windows)]
pub fn resume(app: &AppHandle, core: &Arc<AppCore>) {
    QUITTING.store(false, std::sync::atomic::Ordering::Relaxed);
    if core.features.lock().notifications {
        start(app, core);
    }
}

/// ASTRA is quitting: Windows' banners come back while it is not running.
pub fn restore_banners(_app: &AppHandle, core: &Arc<AppCore>) {
    // A reading in flight on the notifications thread must not hide one again.
    QUITTING.store(true, std::sync::atomic::Ordering::Relaxed);
    STATE.lock().take();
    unsilence(core, None);
}

/// Off the main thread: the access check asks a Windows service.
#[tauri::command(async)]
pub fn notifications_snapshot(core: State<'_, Arc<AppCore>>) -> NotificationsPayload {
    let on = core.features.lock().notifications;
    let (otp_on, parcels_on, iphone) = reading(&core);
    let access = if on { win::access() } else { Access::Unspecified };
    let guard = STATE.lock();
    let st = guard.as_ref();
    NotificationsPayload {
        access,
        items: st.map(|s| s.items.clone()).unwrap_or_default(),
        icons: st.map(|s| s.icons.clone()).unwrap_or_default(),
        fresh: Vec::new(),
        apps: st.map(|s| s.apps.clone()).unwrap_or_default(),
        openable: st.map(Watching::openable).unwrap_or_default(),
        calls: st.map(|s| calls_of(&s.ledger, &s.items)).unwrap_or_default(),
        ring: None,
        otps: st.map(|s| otps_of(otp_on, iphone, &s.items)).unwrap_or_default(),
        parcels: st.map(|s| parcels_of(parcels_on, &s.items)).unwrap_or_default(),
        faces: st
            .map(|s| faces(&calls_of(&s.ledger, &s.items), &iphone_of(iphone, &s.items)))
            .unwrap_or_default(),
        iphone: st.map(|s| iphone_of(iphone, &s.items)).unwrap_or_default(),
    }
}

/// What the drop shows now (muted apps left out), newest first.
pub(crate) fn shown() -> Vec<WinNotification> {
    STATE.lock().as_ref().map(|s| s.items.clone()).unwrap_or_default()
}

/// The ids among `shown()` that tell of a missed call (for «Hola de nuevo»).
pub(crate) fn missed_calls() -> BTreeSet<u32> {
    STATE
        .lock()
        .as_ref()
        .map(|s| {
            calls_of(&s.ledger, &s.items)
                .into_iter()
                .filter(|(_, c)| !c.ringing)
                .map(|(id, _)| id)
                .collect()
        })
        .unwrap_or_default()
}

/// Copies the one-time code of notification `id`: found again here from the
/// notification (the page never says what to copy), put on the clipboard
/// marked private (not in ASTRA's history nor Windows'), and taken off it
/// two minutes later unless something else was copied (with that option).
/// False when it has no code (or the option is off). The code is never logged.
#[tauri::command]
pub async fn notifications_copy_code(app: AppHandle, core: State<'_, Arc<AppCore>>, id: u32) -> Result<bool, String> {
    let (on, clear, iphone) = {
        let c = core.notifications.lock();
        (c.otp, c.otp_clear, c.iphone_apps)
    };
    let code = STATE.lock().as_ref().and_then(|s| {
        let n = s.items.iter().find(|n| n.id == id)?;
        otps_of(on, iphone, std::slice::from_ref(n)).remove(&id)
    });
    let Some(code) = code else { return Ok(false) };
    let copied = crate::input::write_secret(&app, code, clear.then_some(OTP_CLEAR_AFTER)).await?;
    tracing::debug!(target: "notification", id, copied, clear, "one-time code copied");
    Ok(copied)
}

/// Asks Windows for access (its consent prompt may appear).
#[tauri::command]
pub async fn notifications_request_access() -> Access {
    if crate::setup::gated() {
        return Access::Unspecified;
    }
    tauri::async_runtime::spawn_blocking(win::request_access)
        .await
        .unwrap_or(Access::Unavailable)
}

/// Opens Windows' own page where notification access is granted.
#[tauri::command]
pub fn notifications_open_privacy() {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer.exe")
        .arg("ms-settings:privacy-notifications")
        .spawn();
}

/// Dismisses notifications here and in Windows' notification centre.
#[tauri::command]
pub fn notifications_dismiss(app: AppHandle, ids: Vec<u32>) {
    let on = reading(&app.state::<Arc<AppCore>>());
    let mut guard = STATE.lock();
    let Some(st) = guard.as_mut() else { return };
    st.items.retain(|n| !ids.contains(&n.id));
    st.ledger.dismiss(&ids);
    if let Some(w) = st.watcher.as_ref() {
        w.remove(ids);
    }
    let payload = st.payload(BTreeMap::new(), Vec::new(), on);
    drop(guard);
    emit(&app, payload);
}

/// Opens the app a notification came from (Windows has no way to "click" the
/// notification itself), then takes it away, as Windows does with one clicked.
/// Only an app of the Start menu, found by the notification's app id.
#[tauri::command]
pub async fn notifications_open(app: AppHandle, id: u32) -> Result<(), String> {
    let (app_id, ringing) = STATE
        .lock()
        .as_ref()
        .and_then(|s| {
            s.ledger
                .all
                .iter()
                .find(|n| n.id == id)
                .map(|n| (n.app_id.clone(), rings(n, s.ledger.iphone)))
        })
        .ok_or("gone")?;
    let list = crate::actions::apps().await;
    let target = list
        .iter()
        .find(|a| a.id.eq_ignore_ascii_case(&app_id))
        .cloned()
        .ok_or("noApp")?;
    tauri::async_runtime::spawn_blocking(move || astra_platform::desktop::launch(&target))
        .await
        .map_err(|_| "system".to_string())??;
    tracing::info!(target: "notification", app = app_id, "opened from a notification");
    // A call still ringing keeps its Windows banner: it is answered there.
    if !ringing {
        notifications_dismiss(app, vec![id]);
    }
    Ok(())
}

/// "Silence this app" on a card: ASTRA stops showing it (Settings can bring
/// it back). Only an app the drop has shown.
#[tauri::command]
pub fn notifications_mute(app: AppHandle, core: State<'_, Arc<AppCore>>, app_id: String) -> Result<(), String> {
    let known = STATE.lock().as_ref().is_some_and(|s| s.apps.contains_key(&app_id));
    if !known {
        return Err("gone".into());
    }
    crate::settings::mute_notifications_app(&app, &core, &app_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(id: u32, app: &str, created_at_ms: i64) -> WinNotification {
        WinNotification {
            id,
            app_id: app.into(),
            app: app.into(),
            title: format!("t{id}"),
            body: String::new(),
            created_at_ms,
        }
    }

    #[test]
    fn banners_are_spared_for_muted_and_kept_apps() {
        let config = NotificationsConfig {
            hide_windows_banners: true,
            muted: vec!["Spotify".into()],
            keep_windows_banner: vec!["5319275A.WhatsAppDesktop_cw5n1h2txyewy!App".into()],
            ..NotificationsConfig::default()
        };
        let apps: Vec<String> = [
            "Spotify",
            "5319275a.whatsappdesktop_cw5n1h2txyewy!app",
            "Microsoft.Office.OUTLOOK.EXE.15",
            "",
            // Windows' own: never silenced, not even once one has arrived.
            "Windows.SystemToast.SecurityAndMaintenance",
            "Windows.Defender.SecurityCenter",
            // An app that rings: Windows' switch would hide its calls too.
            "com.squirrel.Discord.Discord",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(to_silence(&config, &apps), [&apps[2]]);
    }

    fn said(id: u32, app: &str, title: &str, body: &str) -> WinNotification {
        WinNotification {
            id,
            app_id: app.into(),
            app: "WhatsApp".into(),
            title: title.into(),
            body: body.into(),
            created_at_ms: i64::from(id),
        }
    }

    const WA: &str = "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App";

    #[test]
    fn a_call_ringing_keeps_its_windows_banner() {
        let config = NotificationsConfig {
            hide_windows_banners: true,
            ..NotificationsConfig::default()
        };
        let items = vec![
            said(3, WA, "Marta", "Llamada de voz perdida"),
            said(2, WA, "Marta", "Llamada de voz entrante"),
            said(1, WA, "Marta", "¿Bajas?"),
        ];
        // The message and the missed call lose it; the ringing never does.
        assert_eq!(banners_to_take(&config, &items, &[1, 2, 3]), vec![3, 1]);
        // And WhatsApp's switch in Windows is never turned off.
        assert!(to_silence(&config, &[WA.to_string()]).is_empty());
    }

    const PL: &str = "Microsoft.YourPhone_8wekyb3d8bbwe!App";

    fn phone(id: u32, title: &str, body: &str) -> WinNotification {
        WinNotification {
            app: "Enlace Móvil".into(),
            ..said(id, PL, title, body)
        }
    }

    #[test]
    fn iphone_calls_and_codes_are_read_without_the_app_s_name() {
        let items = vec![
            phone(3, "Teléfono", "Marta\nLlamada perdida"),
            phone(2, "Mensajes", "BBVA\nTu código de verificación es 482913"),
            phone(1, "WhatsApp", "Lucía\n¿Bajas?"),
        ];
        // Option off: as before (the three lines read as no call; the code
        // is found anyway), and no iPhone app.
        let mut l = Ledger::default();
        l.merge(items.clone(), 0);
        assert!(calls_of(&l, &items).is_empty());
        assert!(iphone_of(false, &items).is_empty());
        assert_eq!(otps_of(true, false, &items).get(&2).map(String::as_str), Some("482913"));
        // Option on: the missed call is Marta's, the code is found, each has its app.
        l.iphone = true;
        let notes = calls_of(&l, &items);
        assert_eq!(notes.len(), 1);
        assert_eq!((notes[&3].ringing, notes[&3].who.as_str()), (false, "Marta"));
        assert_eq!(otps_of(true, true, &items).get(&2).map(String::as_str), Some("482913"));
        let apps = iphone_of(true, &items);
        assert_eq!(apps[&1].app_id, "iphone:whatsapp");
        assert_eq!((apps[&1].title.as_str(), apps[&1].body.as_str()), ("Lucía", "¿Bajas?"));
        assert_eq!(apps[&3].app_id, "iphone:phone");
        // Phone Link ringing: kept on Windows' banner (its Answer button).
        let ring = phone(4, "Marta", "Llamada entrante");
        assert!(rings(&ring, true) && rings(&ring, false));
        let config = NotificationsConfig {
            hide_windows_banners: true,
            iphone_apps: true,
            ..NotificationsConfig::default()
        };
        assert_eq!(banners_to_take(&config, &[ring, items[2].clone()], &[4, 1]), vec![1]);
    }

    #[test]
    fn an_iphone_app_is_muted_and_kept_by_its_id_but_never_touched_in_windows() {
        let items = vec![phone(2, "WhatsApp", "Lucía\n¿Bajas?"), phone(1, "Mensajes", "Banco\nHola")];
        let config = NotificationsConfig {
            hide_windows_banners: true,
            iphone_apps: true,
            keep_windows_banner: vec!["iphone:whatsapp".into()],
            ..NotificationsConfig::default()
        };
        // WhatsApp on the iPhone keeps Windows' banner; Mensajes loses it.
        assert_eq!(banners_to_take(&config, &items, &[1, 2]), vec![1]);
        // ASTRA's ids are never Windows' switch.
        assert!(to_silence(&config, &["iphone:messages".to_string()]).is_empty());
        let off = NotificationsConfig {
            iphone_apps: false,
            ..config
        };
        assert_eq!(banners_to_take(&off, &items, &[1, 2]), vec![2, 1]);
    }

    #[test]
    fn a_call_that_stopped_ringing_is_not_kept() {
        let mut l = Ledger::default();
        l.merge(Vec::new(), 0);
        l.merge(
            vec![said(1, WA, "Marta", "Videollamada entrante"), said(2, WA, "Marta", "Hola")],
            1_000,
        );
        // WhatsApp takes both away seconds later: the message stays, the ringing goes.
        l.merge(Vec::new(), 5_000);
        assert_eq!(ids(&l), vec![2]);
    }

    #[test]
    fn callers_and_iphone_senders_get_their_contact_s_face() {
        let call = |who: &str| CallNote {
            ringing: true,
            who: who.into(),
            video: false,
            news: true,
        };
        let msg = |title: &str| PhoneApp {
            app_id: "iphone:messages".into(),
            key: Some("messages".into()),
            name: "Mensajes".into(),
            title: title.into(),
            body: "Hola".into(),
        };
        let calls = BTreeMap::from([(1, call("+34 600 11 22 33")), (2, call("Desconocido"))]);
        let iphone = BTreeMap::from([(1, msg("ignored")), (3, msg("Marta")), (4, msg("")), (5, msg("BBVA"))]);
        let find = |who: &str| {
            matches!(who, "+34 600 11 22 33" | "Marta").then(|| Face {
                name: "Marta García".into(),
                photo: Some("data:image/jpeg;base64,AA".into()),
            })
        };
        let found = faces_of(&calls, &iphone, find);
        assert_eq!(
            found.keys().copied().collect::<Vec<_>>(),
            vec![1, 3],
            "the WhatsApp/iPhone call by its number, the message by its sender"
        );
        assert_eq!(found[&1].name, "Marta García");
        // With the switch off nothing is looked up.
        assert!(faces(&calls, &iphone).is_empty());
    }

    #[test]
    fn calls_say_who_what_and_whether_new() {
        let mut l = Ledger::default();
        let old = said(1, WA, "Pare", "Llamada perdida");
        l.merge(vec![old.clone()], 0);
        let ring = said(2, WA, "Marta", "Videollamada entrante");
        let msg = said(3, WA, "Marta", "Hola");
        l.merge(vec![old.clone(), ring.clone(), msg.clone()], 1_000);
        let notes = calls_of(&l, &[ring.clone(), msg, old]);
        assert_eq!(notes.len(), 2);
        assert_eq!(
            notes[&2],
            CallNote {
                ringing: true,
                who: "Marta".into(),
                video: true,
                news: true
            }
        );
        // Already there when ASTRA started: not news.
        assert!(!notes[&1].ringing && !notes[&1].news && notes[&1].who == "Pare");
        assert_eq!(ring_of(&[ring], &[2], &notes), Some(2));
    }

    #[test]
    fn only_new_notifications_of_silenced_apps_lose_their_banner() {
        let n = |id: u32, app: &str| WinNotification {
            id,
            app_id: app.into(),
            app: app.into(),
            title: format!("t{id}"),
            body: String::new(),
            created_at_ms: i64::from(id),
        };
        let config = NotificationsConfig {
            hide_windows_banners: true,
            keep_windows_banner: vec!["WhatsApp".into()],
            ..NotificationsConfig::default()
        };
        let items = vec![
            n(1, "com.squirrel.Discord.Discord"),
            n(2, "WhatsApp"),
            n(3, "Microsoft.WindowsAlarms_8wekyb3d8bbwe!App"),
            n(4, "Windows.SystemToast.SecurityAndMaintenance"),
            n(5, "com.squirrel.Discord.Discord"),
        ];
        // 5 was already there: only what just arrived.
        assert_eq!(banners_to_take(&config, &items, &[1, 2, 3, 4]), vec![1]);
        assert_eq!(banners_to_take(&config, &items, &[]), Vec::<u32>::new());
    }

    #[test]
    fn list_changes_say_what_came_and_what_went() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(added_and_removed(&s(&["A", "B"]), &s(&["B", "C"])), (s(&["C"]), s(&["A"])));
        assert_eq!(added_and_removed(&[], &[]), (vec![], vec![]));
    }

    fn ids(l: &Ledger) -> Vec<u32> {
        l.all.iter().map(|n| n.id).collect()
    }

    #[test]
    fn what_was_already_there_is_not_news_and_is_not_kept() {
        let mut l = Ledger::default();
        assert!(l.merge(vec![n(1, "Outlook", 1_000)], 10_000).is_empty());
        assert_eq!(ids(&l), [1]);
        // Dismissed in Windows 2 s later: gone here too (it was old news).
        assert!(l.merge(vec![], 12_000).is_empty());
        assert!(ids(&l).is_empty());
    }

    #[test]
    fn discord_takes_its_notification_away_after_5_s_and_astra_keeps_it() {
        let mut l = Ledger::default();
        l.merge(vec![], 0);
        assert_eq!(l.merge(vec![n(7, "com.squirrel.Discord.Discord", 1_000)], 1_500), [7]);
        assert_eq!(
            l.merge(vec![n(7, "com.squirrel.Discord.Discord", 1_000)], 3_000),
            Vec::<u32>::new()
        );
        // Gone from Windows' list 5 s after it was shown.
        assert!(l.merge(vec![], 6_500).is_empty());
        assert_eq!(ids(&l), [7], "kept");
        // And it stays kept, well past the 30 s window.
        l.merge(vec![], 120_000);
        assert_eq!(ids(&l), [7]);
        // Until dismissed in ASTRA.
        l.dismiss(&[7]);
        assert!(ids(&l).is_empty());
        // A late reading that still lists it does not bring it back.
        assert!(l.merge(vec![n(7, "com.squirrel.Discord.Discord", 1_000)], 121_000).is_empty());
        assert!(ids(&l).is_empty());
    }

    #[test]
    fn a_notification_its_app_replaced_with_a_newer_one_is_not_kept_as_a_duplicate() {
        let same_title = |id: u32, created: i64| WinNotification {
            title: "Ana".into(),
            body: format!("{id} mensajes"),
            ..n(id, "WhatsApp", created)
        };
        let mut l = Ledger::default();
        l.merge(vec![], 0);
        assert_eq!(l.merge(vec![same_title(1, 1_000)], 1_500), [1]);
        // 2 s later the app swaps it for "2 mensajes": one card, the new one.
        assert_eq!(l.merge(vec![same_title(2, 3_000)], 3_500), [2]);
        assert_eq!(ids(&l), [2]);
        // A different conversation taken away early is Discord's clean-up: kept.
        let other = WinNotification {
            title: "Luis".into(),
            ..n(3, "WhatsApp", 4_000)
        };
        l.merge(vec![same_title(2, 3_000), other.clone()], 4_500);
        l.merge(vec![same_title(2, 3_000)], 9_000);
        assert_eq!(ids(&l), [3, 2]);
        // Already kept (the removal and the replacement fell in different
        // readings): a newer one with the same title still takes its place
        // while it is young…
        l.merge(vec![], 12_000);
        assert_eq!(ids(&l), [3, 2]);
        assert_eq!(l.merge(vec![same_title(4, 14_000)], 14_500), [4]);
        assert_eq!(ids(&l), [4, 3]);
        // …but not once it is old: that is a new message, not a replacement.
        l.merge(vec![], 20_000);
        assert_eq!(l.merge(vec![same_title(5, 60_000)], 60_500), [5]);
        assert_eq!(ids(&l), [5, 4, 3]);
    }

    #[test]
    fn a_notification_the_user_dealt_with_later_goes_away() {
        let mut l = Ledger::default();
        l.merge(vec![], 0);
        assert_eq!(l.merge(vec![n(3, "Slack", 1_000)], 1_500), [3]);
        // Read in Slack a minute later: Slack removes it, ASTRA follows.
        l.merge(vec![], 61_500);
        assert!(ids(&l).is_empty());
    }

    #[test]
    fn kept_notifications_expire_and_the_list_is_capped_newest_first() {
        let mut l = Ledger::default();
        l.merge(vec![], 0);
        l.merge(vec![n(1, "A", 1_000)], 1_000);
        l.merge(vec![], 2_000);
        assert_eq!(ids(&l), [1]);
        l.merge(vec![], 1_000 + KEEP_FOR_MS + 1);
        assert!(ids(&l).is_empty(), "three days later");

        let mut l = Ledger::default();
        l.merge(vec![], 0);
        let many: Vec<_> = (1..=150).map(|i| n(i, "A", i as i64 * 10)).collect();
        let fresh = l.merge(many, 5_000);
        assert_eq!(fresh.len(), 150);
        assert_eq!(l.all.len(), MAX_ALL);
        assert_eq!(l.all[0].id, 150);
        // Those beyond the cap are not news when Windows lists them again.
        let again: Vec<_> = (1..=150).map(|i| n(i, "A", i as i64 * 10)).collect();
        assert!(l.merge(again, 6_000).is_empty());
    }

    #[test]
    fn losing_access_clears_everything_and_the_next_reading_is_a_snapshot() {
        let mut l = Ledger::default();
        l.merge(vec![], 0);
        l.merge(vec![n(1, "A", 1_000)], 1_000);
        l.clear();
        assert!(ids(&l).is_empty());
        assert!(l.merge(vec![n(1, "A", 1_000), n(2, "A", 2_000)], 50_000).is_empty());
        assert_eq!(ids(&l), [2, 1]);
    }
}
