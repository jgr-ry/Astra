//! Windows notifications in the drop (Settings › Features › Notifications).
//!
//! The platform layer reads Windows' notification centre (with the user's
//! permission); this keeps the list for the panel, opens the drop when one
//! arrives (unless something asks for quiet: ASTRA's or Windows' Do not
//! disturb, a full-screen app), and — only if the user turned it on — switches
//! Windows' own banners off for the apps ASTRA shows, remembering each app's
//! previous setting and putting it back when the option or the feature goes
//! off, or when ASTRA quits.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use astra_core::config::NotificationsConfig;
use astra_core::Source;
use astra_platform::notifications::{self as win, Access, AppIcon, NotificationsWatcher, WinNotification};
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, State};

use crate::{surface, AppCore};

const MAX_ITEMS: usize = 50;
/// Where each silenced app's previous banner setting is kept.
const BANNERS_FILE: &str = "banners.json";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationsPayload {
    pub access: Access,
    pub items: Vec<WinNotification>,
    /// App id → logo (`data:` URL); only icons not sent before (all in a snapshot).
    pub icons: BTreeMap<String, String>,
    /// Ids that just arrived (empty in a snapshot).
    pub fresh: Vec<u32>,
    /// Every app seen this session (id → name), muted ones too: Settings lists
    /// them so each can be muted or brought back.
    pub apps: BTreeMap<String, String>,
    /// The apps (ids) a notification can open: those in the Start menu.
    pub openable: Vec<String>,
}

#[derive(Default)]
struct Watching {
    watcher: Option<NotificationsWatcher>,
    /// Everything Windows has, muted apps included (unmuting shows them again).
    all: Vec<WinNotification>,
    /// What the drop shows: `all` minus muted apps.
    items: Vec<WinNotification>,
    known: HashSet<u32>,
    apps: BTreeMap<String, String>,
    icons: BTreeMap<String, String>,
    /// App id → whether it is in the Start menu (so a notification can open it).
    openable: BTreeMap<String, bool>,
    /// The first reading after starting is what was already there, not news.
    primed: bool,
}

impl Watching {
    fn openable(&self) -> Vec<String> {
        self.openable
            .iter()
            .filter(|(_, ok)| **ok)
            .map(|(id, _)| id.clone())
            .collect()
    }

    fn payload(&self, icons: BTreeMap<String, String>, fresh: Vec<u32>) -> NotificationsPayload {
        NotificationsPayload {
            access: Access::Allowed,
            items: self.items.clone(),
            icons,
            fresh,
            apps: self.apps.clone(),
            openable: self.openable(),
        }
    }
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

/// Hides Windows' banner for these apps (keeping what each had before).
fn silence(core: &AppCore, apps: &[String]) {
    let _one_at_a_time = BANNERS.lock();
    if QUITTING.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    // Asked again under the lock: the feature or the option may have been
    // switched off (and the banners put back) since this reading was taken.
    let wanted = core.features.lock().notifications && core.notifications.lock().hide_windows_banners;
    if !wanted || STATE.lock().is_none() {
        return;
    }
    let mut saved = load_banners(core);
    let mut changed = false;
    for app in apps {
        if saved.contains_key(app) || app.is_empty() {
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
fn quiet(core: &AppCore) -> bool {
    let (dnd, follow) = {
        let g = core.general.lock();
        (g.do_not_disturb, g.follow_windows_quiet)
    };
    dnd || (follow && astra_platform::power::quiet().is_some())
}

fn on_list(app: &AppHandle, core: &Arc<AppCore>, all: Vec<WinNotification>, icons: Vec<AppIcon>) {
    let muted: HashSet<String> = core.notifications.lock().muted.iter().cloned().collect();
    let (items, fresh, new_icons, apps, hide, openable, unchecked) = {
        let mut guard = STATE.lock();
        let Some(st) = guard.as_mut() else { return };
        // New = not in Windows' list last time; a muted app's never counts, and
        // neither does what was already there when ASTRA started reading.
        let fresh: Vec<u32> = if st.primed {
            all.iter()
                .filter(|n| !st.known.contains(&n.id) && !muted.contains(&n.app_id))
                .map(|n| n.id)
                .collect()
        } else {
            Vec::new()
        };
        st.primed = true;
        st.known = all.iter().map(|n| n.id).collect();
        for n in &all {
            if !n.app_id.is_empty() && !st.apps.contains_key(&n.app_id) {
                let name = if n.app.is_empty() { n.app_id.clone() } else { n.app.clone() };
                st.apps.insert(n.app_id.clone(), name);
            }
        }
        let items: Vec<WinNotification> = all
            .iter()
            .filter(|n| !muted.contains(&n.app_id))
            .take(MAX_ITEMS)
            .cloned()
            .collect();
        st.all = all;
        st.items.clone_from(&items);
        let mut new_icons = BTreeMap::new();
        for i in &icons {
            let url = data_url(i);
            st.icons.insert(i.app_id.clone(), url.clone());
            new_icons.insert(i.app_id.clone(), url);
        }
        let unchecked: Vec<String> = st.apps.keys().filter(|id| !st.openable.contains_key(*id)).cloned().collect();
        (
            items,
            fresh,
            new_icons,
            st.apps.clone(),
            core.notifications.lock().hide_windows_banners,
            st.openable(),
            unchecked,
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
        }
    }
    let announce = !fresh.is_empty() && !quiet(core);
    emit(
        app,
        NotificationsPayload {
            access: Access::Allowed,
            items,
            icons: new_icons,
            fresh: if announce { fresh } else { Vec::new() },
            apps,
            openable,
        },
    );
    // "Stay closed": the notch's dot and the sound only.
    let opens = core.notifications.lock().arrival != astra_core::config::Arrival::Closed;
    if announce && opens {
        if let Some(s) = surface::surface() {
            s.alert(false);
        }
    }
}

/// Looks up whether these apps are in the Start menu (a notification can only
/// open an app from there: never a path or a link it carries), then tells the drop.
fn check_openable(app: &AppHandle, ids: Vec<String>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let list = crate::actions::apps().await;
        let payload = {
            let mut guard = STATE.lock();
            let Some(st) = guard.as_mut() else { return };
            for id in ids {
                let ok = !id.is_empty() && list.iter().any(|a| a.id.eq_ignore_ascii_case(&id));
                st.openable.insert(id, ok);
            }
            st.payload(BTreeMap::new(), Vec::new())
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
    let watcher = win::watch_notifications(Box::new(move |items, icons| on_list(&a, &c, items, icons)));
    *guard = Some(Watching {
        watcher: Some(watcher),
        ..Watching::default()
    });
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
            },
        );
    }
}

/// At start: the feature's state as saved. Banners changed by an ASTRA that
/// did not get to restore them (a crash) come back if the option is off.
pub fn init(app: &AppHandle, core: &Arc<AppCore>) {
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
    if previous.hide_windows_banners && !next.hide_windows_banners {
        unsilence(core, None);
    }
    if !previous.hide_windows_banners && next.hide_windows_banners {
        // Apps already showing in ASTRA go quiet in Windows from now on.
        let apps: Vec<String> = STATE
            .lock()
            .as_ref()
            .map(|s| s.items.iter().map(|n| n.app_id.clone()).collect())
            .unwrap_or_default();
        silence(core, &apps);
    }
    if previous.muted != next.muted {
        // An app muted in ASTRA gets its Windows banners back (it shows nowhere
        // otherwise), and the list is filtered again at once.
        let newly: Vec<String> = next.muted.iter().filter(|m| !previous.muted.contains(m)).cloned().collect();
        if !newly.is_empty() {
            unsilence(core, Some(&newly));
        }
        let all = STATE.lock().as_ref().map(|s| s.all.clone());
        if let Some(all) = all {
            on_list(app, core, all, Vec::new());
        }
    }
}

/// The installer could not start after `restore_banners`: ASTRA goes on, so
/// do its notifications.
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
    }
}

/// Asks Windows for access (its consent prompt may appear).
#[tauri::command]
pub async fn notifications_request_access() -> Access {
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
    let mut guard = STATE.lock();
    let Some(st) = guard.as_mut() else { return };
    st.items.retain(|n| !ids.contains(&n.id));
    st.all.retain(|n| !ids.contains(&n.id));
    if let Some(w) = st.watcher.as_ref() {
        w.remove(ids);
    }
    let payload = st.payload(BTreeMap::new(), Vec::new());
    drop(guard);
    emit(&app, payload);
}

/// Opens the app a notification came from (Windows has no way to "click" the
/// notification itself), then takes it away, as Windows does with one clicked.
/// Only an app of the Start menu, found by the notification's app id.
#[tauri::command]
pub async fn notifications_open(app: AppHandle, id: u32) -> Result<(), String> {
    let app_id = STATE
        .lock()
        .as_ref()
        .and_then(|s| s.all.iter().find(|n| n.id == id).map(|n| n.app_id.clone()))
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
    notifications_dismiss(app, vec![id]);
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
