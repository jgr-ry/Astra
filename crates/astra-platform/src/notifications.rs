//! Windows notifications (the notification centre), read with the user's
//! permission through `UserNotificationListener`, and — only if the user asks —
//! Windows' own banners switched off per app so ASTRA shows them instead.
//!
//! Verified approach (Windows 11, unpackaged desktop app): access is granted by
//! the user in Settings › Privacy › Notifications; listing works without
//! package identity, but the change event does not (it fails with
//! ERROR_NOT_FOUND), so the list is read every 1.5 s while access is allowed —
//! and not at all otherwise. Banners are the per-app "Show notification
//! banners" switch (HKCU …\Notifications\Settings\<app id>, `ShowBanner`), the
//! same value Windows Settings writes; ASTRA keeps each app's previous value
//! and puts it back. Windows' notification service only reads that value
//! again later (the next sign-in), so while the option is on the app also
//! takes each new banner away as soon as it is seen (`remove`), reading the
//! list every 0.25 s (`fast`).

use std::sync::mpsc::{self, Sender};

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Access {
    Allowed,
    Denied,
    /// Not asked yet (or the prompt was closed).
    Unspecified,
    /// Not available on this Windows.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WinNotification {
    /// Windows' id, unique while the notification exists.
    pub id: u32,
    /// The sending app (AppUserModelID).
    pub app_id: String,
    /// Its display name ("Outlook").
    pub app: String,
    pub title: String,
    pub body: String,
    pub created_at_ms: i64,
}

/// An app's logo for its notifications. No `bytes`: the logo sent for this
/// app before is taken back (it was Windows' generic picture).
#[derive(Debug, Clone)]
pub struct AppIcon {
    pub app_id: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// What the watcher reports.
#[derive(Debug)]
pub enum Reading {
    /// Windows' list (only when it changed, or with new apps' icons).
    List(Vec<WinNotification>),
    /// The user took ASTRA's permission away: nothing may stay on screen.
    AccessLost,
}

/// Every reading, with the icons of apps not seen before.
pub type NotificationsCallback = Box<dyn Fn(Reading, Vec<AppIcon>) + Send>;

#[cfg_attr(not(windows), allow(dead_code))]
enum Msg {
    Remove(Vec<u32>),
    /// Read the list often (Windows' banners are being taken away as they come).
    Fast(bool),
    Stop,
}

/// The watcher thread; dropping it stops it.
pub struct NotificationsWatcher {
    tx: Sender<Msg>,
}

impl NotificationsWatcher {
    /// Removes notifications from Windows' notification centre too.
    pub fn remove(&self, ids: Vec<u32>) {
        let _ = self.tx.send(Msg::Remove(ids));
    }

    /// Reads Windows' list every 0.25 s (`true`) instead of every 1.5 s: while
    /// ASTRA takes Windows' banners away, the sooner it sees one the less of
    /// it shows.
    pub fn fast(&self, on: bool) {
        let _ = self.tx.send(Msg::Fast(on));
    }
}

impl Drop for NotificationsWatcher {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Stop);
    }
}

pub fn watch_notifications(on_change: NotificationsCallback) -> NotificationsWatcher {
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("astra-notifications".into())
        .spawn(move || imp::run(rx, on_change));
    if let Err(err) = spawned {
        tracing::warn!(target: "notification", %err, "cannot start the notifications thread");
    }
    NotificationsWatcher { tx }
}

/// The registry key that holds an app's notification settings, if the app id
/// is one Windows could have written (no empty parts, no "..").
pub fn settings_key(app_id: &str) -> Option<String> {
    let ok = !app_id.is_empty()
        && app_id.len() <= 512
        && !app_id.starts_with('\\')
        && !app_id.split('\\').any(|p| p.is_empty() || p == "..")
        && !app_id.chars().any(|c| c.is_control());
    ok.then(|| format!(r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{app_id}"))
}

/// Entries under `…\Notifications\Settings` that are Windows itself, not an
/// app: security and maintenance, AutoPlay, Wi-Fi, calls, the notification
/// centre's own hints, Defender, the Settings app and the shell. Their banners
/// are never switched off ahead of time (a security alert stays an alert).
pub fn is_system_entry(app_id: &str) -> bool {
    const SYSTEM: [&str; 8] = [
        // Alarms and timers: taking their banner away would silence them.
        "microsoft.windowsalarms",
        "windows.systemtoast.",
        "windows.actioncenter.",
        "windows.defender",
        "windows.immersivecontrolpanel",
        "microsoft.windows.shellexperiencehost",
        "microsoftwindows.client.",
        "microsoft.windows.securityhealth",
    ];
    let id = app_id.to_ascii_lowercase();
    SYSTEM.iter().any(|p| id.starts_with(p))
}

pub use imp::{access, banner, current, registered_apps, request_access, set_banner};

#[cfg(windows)]
mod imp {
    use std::collections::hash_map::DefaultHasher;
    use std::collections::HashMap;
    use std::hash::{Hash, Hasher};
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::time::{Duration, Instant};

    use astra_core::app_logo::{self, ExeId, GenericLogos, Got, LogoAsks, StandIn};
    use astra_core::media::ticks_to_unix_ms;
    use windows::core::{Interface, GUID, HSTRING, PWSTR};
    use windows_future::IAsyncOperation;

    use crate::winrt::join_within;
    use windows::Foundation::Size;
    use windows::Storage::Streams::DataReader;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE,
        RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    };
    use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
    use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

    use super::{settings_key, Access, AppIcon, Msg, NotificationsCallback, Reading, WinNotification};

    const POLL: Duration = Duration::from_millis(1500);
    /// While Windows' banners are being taken away (`Msg::Fast`).
    const FAST_POLL: Duration = Duration::from_millis(250);
    /// Checked this often while access is not allowed (the user may grant it).
    const IDLE: Duration = Duration::from_secs(10);
    const MAX_ICON: u64 = 256 * 1024;
    /// A Store package's manifest is read up to this size.
    const MAX_MANIFEST: u64 = 2 * 1024 * 1024;
    /// The logo's side in pixels: sharp at 200 % where the panel shows it at 32 px.
    const LOGO_PX: u32 = 64;
    /// Longest wait on Windows for the list or an app's logo.
    const WINDOWS_LIMIT: Duration = Duration::from_secs(5);

    fn status(s: UserNotificationListenerAccessStatus) -> Access {
        match s {
            UserNotificationListenerAccessStatus::Allowed => Access::Allowed,
            UserNotificationListenerAccessStatus::Denied => Access::Denied,
            _ => Access::Unspecified,
        }
    }

    fn com() {
        // SAFETY: per-thread initialisation; "already initialised" is harmless.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    pub fn access() -> Access {
        com();
        match UserNotificationListener::Current().and_then(|l| l.GetAccessStatus()) {
            Ok(s) => status(s),
            Err(_) => Access::Unavailable,
        }
    }

    /// Asks Windows for access (it may show its consent prompt). Blocks until
    /// answered: call it off the UI thread.
    pub fn request_access() -> Access {
        com();
        match UserNotificationListener::Current().and_then(|l| l.RequestAccessAsync()?.join()) {
            Ok(s) => status(s),
            Err(_) => Access::Unavailable,
        }
    }

    fn read(n: &UserNotification) -> Option<WinNotification> {
        let id = n.Id().ok()?;
        let info = n.AppInfo().ok();
        let app_id = info
            .as_ref()
            .and_then(|i| i.AppUserModelId().ok())
            .map(|h| h.to_string())
            .unwrap_or_default();
        let app = info
            .as_ref()
            .and_then(|i| i.DisplayInfo().ok())
            .and_then(|d| d.DisplayName().ok())
            .map(|h| h.to_string())
            .unwrap_or_default();
        // ToastGeneric is what every current app sends; an older template
        // (ToastText02 and the like, from older desktop apps) is a binding with
        // another name and the same text elements: the first one with text.
        let visual = n.Notification().ok()?.Visual().ok()?;
        let binding = KnownNotificationBindings::ToastGeneric()
            .and_then(|generic| visual.GetBinding(&generic))
            .ok()
            .or_else(|| visual.Bindings().ok()?.into_iter().next())?;
        let texts: Vec<String> = binding
            .GetTextElements()
            .ok()?
            .into_iter()
            .filter_map(|t| t.Text().ok().map(|h| h.to_string()))
            .filter(|t| !t.trim().is_empty())
            .collect();
        let (title, body) = match texts.split_first() {
            Some((t, rest)) => (t.clone(), rest.join("\n")),
            None => return None,
        };
        let created_at_ms = n
            .CreationTime()
            .ok()
            .and_then(|d| ticks_to_unix_ms(d.UniversalTime))
            .unwrap_or_default();
        Some(WinNotification {
            id,
            app_id,
            app,
            title,
            body,
            created_at_ms,
        })
    }

    /// The best logo for an app's notifications, and whether it is the app's
    /// own (`astra_core::app_logo`). A Store app (its id has a "!"): the
    /// unplated logo its package has (as the taskbar draws it), else the one
    /// Windows gives. A desktop program usually gets a generic placeholder
    /// from Windows (Discord, WhatsApp desktop, Chrome's web notifications), so
    /// its Start menu icon goes first, then the icon it registered for its
    /// notifications, then its program's own; Windows' logo is only a stand-in
    /// — and none when another app got the very same picture (then theirs,
    /// in `taken_back`, is no logo either).
    fn logo_of(
        n: &UserNotification,
        app: &str,
        generic: &mut GenericLogos,
        taken_back: &mut Vec<String>,
    ) -> Option<(AppIcon, Got)> {
        if app.contains('!') {
            return package_icon(n, app)
                .or_else(|| icon(n))
                .or_else(|| start_menu_icon(app))
                .map(|i| (i, Got::Own));
        }
        if let Some(i) = start_menu_icon(app)
            .or_else(|| registered_icon(app))
            .or_else(|| exe_icon(app))
        {
            return Some((i, Got::Own));
        }
        let i = icon(n)?;
        match generic.note(app, &i.bytes) {
            StandIn::Unique => Some((i, Got::StandIn)),
            StandIn::Generic { others } => {
                taken_back.extend(others);
                None
            }
        }
    }

    /// An image's type from its first bytes: the ones the page can show.
    fn image_mime(bytes: &[u8]) -> Option<&'static str> {
        if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            Some("image/png")
        } else if bytes.starts_with(&[0xFF, 0xD8]) {
            Some("image/jpeg")
        } else if bytes.starts_with(b"GIF8") {
            Some("image/gif")
        } else if bytes.starts_with(b"BM") {
            Some("image/bmp")
        } else if bytes.starts_with(&[0, 0, 1, 0]) {
            Some("image/x-icon")
        } else if bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
            Some("image/webp")
        } else {
            None
        }
    }

    fn icon(n: &UserNotification) -> Option<AppIcon> {
        let info = n.AppInfo().ok()?;
        let app_id = info.AppUserModelId().ok()?.to_string();
        let logo = info
            .DisplayInfo()
            .ok()?
            .GetLogo(Size {
                Width: LOGO_PX as f32,
                Height: LOGO_PX as f32,
            })
            .ok()?;
        let stream = join_within(logo.OpenReadAsync().ok()?, WINDOWS_LIMIT).ok()?;
        let size = stream.Size().ok()?;
        if size == 0 || size > MAX_ICON {
            return None;
        }
        let reader = DataReader::CreateDataReader(&stream).ok()?;
        let load = reader.LoadAsync(size as u32).ok()?.cast::<IAsyncOperation<u32>>().ok()?;
        let got = join_within(load, WINDOWS_LIMIT).ok()?;
        let mut bytes = vec![0u8; got as usize];
        reader.ReadBytes(&mut bytes).ok()?;
        let mime = image_mime(&bytes)?;
        Some(AppIcon {
            app_id,
            mime: mime.into(),
            bytes,
        })
    }

    /// The icon of the Start menu entry with this app id
    /// (`shell:AppsFolder\<id>`, as the apps list draws them), for the apps
    /// Windows gives no logo for (most desktop apps: Discord, WhatsApp
    /// desktop…). None when the app is not in the Start menu.
    fn start_menu_icon(app_id: &str) -> Option<AppIcon> {
        // Only an id Windows could have written (no "..", no leading "\").
        settings_key(app_id)?;
        let app = crate::desktop::App {
            name: String::new(),
            id: app_id.to_string(),
        };
        let bytes = crate::desktop::app_icon(&app, LOGO_PX)?;
        if bytes.is_empty() || bytes.len() as u64 > MAX_ICON {
            return None;
        }
        Some(AppIcon {
            app_id: app_id.to_string(),
            mime: "image/png".into(),
            bytes,
        })
    }

    /// A small local file's bytes (none when empty, unreadable or over `max`).
    fn read_small(path: &Path, max: u64) -> Option<Vec<u8>> {
        let mut bytes = Vec::new();
        std::fs::File::open(path).ok()?.take(max + 1).read_to_end(&mut bytes).ok()?;
        (!bytes.is_empty() && bytes.len() as u64 <= max).then_some(bytes)
    }

    /// A Store app's logo from its package: the file its manifest names for
    /// this app, in the variant the taskbar draws (no coloured plate, sharp at
    /// `LOGO_PX`) — `GetLogo` often gives the plated or a tiny one. Only files
    /// inside the package folder are read.
    fn package_icon(n: &UserNotification, app: &str) -> Option<AppIcon> {
        let (_, entry) = app.split_once('!')?;
        let root = PathBuf::from(n.AppInfo().ok()?.Package().ok()?.InstalledPath().ok()?.to_os_string());
        let manifest = read_small(&root.join("AppxManifest.xml"), MAX_MANIFEST)?;
        let logo = app_logo::manifest_logo(&String::from_utf8_lossy(&manifest), entry)?;
        let parts = app_logo::safe_relative(&logo)?;
        let (file, dirs) = parts.split_last()?;
        let dir = dirs.iter().fold(root, |p, d| p.join(d));
        let names: Vec<String> = std::fs::read_dir(&dir)
            .ok()?
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .take(4000)
            .collect();
        let best = app_logo::best_asset(file, &names, LOGO_PX)?;
        let bytes = read_small(&dir.join(best), MAX_ICON)?;
        let mime = image_mime(&bytes)?;
        Some(AppIcon {
            app_id: app.to_string(),
            mime: mime.into(),
            bytes,
        })
    }

    /// A string value under HKCU or HKLM (environment variables expanded).
    fn reg_string(root: HKEY, key: &str, value: &str) -> Option<String> {
        let (key, value) = (HSTRING::from(key), HSTRING::from(value));
        let mut buf = vec![0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: the buffer is ours and its size in bytes is passed; a longer
        // value fails (ERROR_MORE_DATA) and reads as none.
        let r = unsafe {
            RegGetValueW(
                root,
                &key,
                &value,
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if r != ERROR_SUCCESS {
            return None;
        }
        let len = (size as usize / 2).saturating_sub(1).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }

    /// The picture in a local file: an image as it is; an icon, a program or
    /// a library drawn by the shell (the icon it holds).
    fn file_logo(app: &str, path: &Path) -> Option<AppIcon> {
        if !path.is_file() {
            return None;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let (mime, bytes) = if matches!(ext.as_str(), "exe" | "dll" | "ico") {
            ("image/png", crate::desktop::file_icon(path, LOGO_PX)?)
        } else {
            let bytes = read_small(path, MAX_ICON)?;
            (image_mime(&bytes)?, bytes)
        };
        if bytes.is_empty() || bytes.len() as u64 > MAX_ICON {
            return None;
        }
        Some(AppIcon {
            app_id: app.to_string(),
            mime: mime.into(),
            bytes,
        })
    }

    /// The icon a desktop app registered for its notifications
    /// (`Software\Classes\AppUserModelId\<id>`, `IconUri`: what Windows draws
    /// on its banners when the app has no Start menu entry). A local file only.
    fn registered_icon(app: &str) -> Option<AppIcon> {
        settings_key(app)?;
        let key = format!(r"Software\Classes\AppUserModelId\{app}");
        let uri = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
            .into_iter()
            .find_map(|root| reg_string(root, &key, "IconUri"))?;
        file_logo(app, Path::new(&app_logo::local_icon_path(&uri)?))
    }

    /// A known folder's path from its GUID (without braces).
    fn known_folder(guid: &str) -> Option<PathBuf> {
        let id = GUID::try_from(guid).ok()?;
        // SAFETY: the string Windows allocates is read, then freed once.
        unsafe {
            let p = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s.map(PathBuf::from)
        }
    }

    /// The icon of the program an app id that is a path names
    /// (`{known folder}\Steam\steam.exe`, `C:\…\app.exe`), when it is not in
    /// the Start menu.
    fn exe_icon(app: &str) -> Option<AppIcon> {
        let path = match app_logo::exe_of_app_id(app)? {
            ExeId::Path(p) => PathBuf::from(p),
            ExeId::InKnownFolder { folder, rest } => known_folder(&folder)?.join(rest),
        };
        file_logo(app, &path)
    }

    fn image_hash(bytes: &[u8]) -> u64 {
        let mut h = DefaultHasher::new();
        bytes.hash(&mut h);
        h.finish()
    }

    /// The notifications in Windows' list right now (one read, for the probe).
    pub fn current() -> Result<Vec<WinNotification>, String> {
        com();
        let listener = UserNotificationListener::Current().map_err(|e| e.to_string())?;
        if !matches!(listener.GetAccessStatus().map(status), Ok(Access::Allowed)) {
            return Err("denied".into());
        }
        let raw = listener
            .GetNotificationsAsync(NotificationKinds::Toast)
            .and_then(|op| join_within(op, WINDOWS_LIMIT))
            .map_err(|e| e.to_string())?;
        Ok(raw.into_iter().filter_map(|n| read(&n)).collect())
    }

    pub(super) fn run(rx: Receiver<Msg>, on_change: NotificationsCallback) {
        com();
        let listener = match UserNotificationListener::Current() {
            Ok(l) => l,
            Err(err) => {
                tracing::warn!(target: "notification", %err, "notification listener unavailable");
                return;
            }
        };
        tracing::info!(target: "notification", "reading Windows notifications");
        let mut last: Vec<WinNotification> = Vec::new();
        // Per app: when its logo was asked for and what came
        // (`astra_core::app_logo::LogoAsks`), and the picture sent for it.
        let started = Instant::now();
        let mut asks: HashMap<String, LogoAsks> = HashMap::new();
        let mut sent: HashMap<String, u64> = HashMap::new();
        let mut generic = GenericLogos::default();
        let mut fast = false;
        let mut first = true;
        let mut was_allowed = false;
        loop {
            let allowed = matches!(listener.GetAccessStatus().map(status), Ok(Access::Allowed));
            if was_allowed && !allowed {
                // Permission withdrawn in Windows Settings: what was read under
                // it leaves the screen now, not at the next restart.
                tracing::info!(target: "notification", "notification access withdrawn");
                last.clear();
                first = true;
                on_change(Reading::AccessLost, Vec::new());
            }
            was_allowed = allowed;
            if allowed {
                let list = listener
                    .GetNotificationsAsync(NotificationKinds::Toast)
                    .and_then(|op| join_within(op, WINDOWS_LIMIT))
                    .map(|v| v.into_iter().collect::<Vec<_>>());
                match list {
                    Ok(raw) => {
                        let mut items: Vec<WinNotification> = raw.iter().filter_map(read).collect();
                        items.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms).then(b.id.cmp(&a.id)));
                        let mut icons = Vec::new();
                        let now_ms = started.elapsed().as_millis() as i64;
                        for n in &raw {
                            let app = n.AppInfo().and_then(|i| i.AppUserModelId()).map(|h| h.to_string());
                            let Ok(app) = app else { continue };
                            if app.is_empty() {
                                continue;
                            }
                            // Asked once per app; while its own logo has not
                            // come (right after signing in the shell is busy;
                            // a Start menu entry can come later), again later
                            // and less often (`LogoAsks`). A stand-in shown
                            // meanwhile is replaced when the real one comes.
                            let a = asks.entry(app.clone()).or_default();
                            if !a.due(now_ms) {
                                continue;
                            }
                            let mut taken_back = Vec::new();
                            match logo_of(n, &app, &mut generic, &mut taken_back) {
                                Some((i, got)) => {
                                    a.asked(now_ms, got);
                                    let h = image_hash(&i.bytes);
                                    if sent.get(&app) != Some(&h) {
                                        sent.insert(app.clone(), h);
                                        icons.push(i);
                                    }
                                }
                                None => a.asked(now_ms, Got::Nothing),
                            }
                            // Windows' generic picture, shown for another app
                            // while it was the only one with it: taken back.
                            for other in taken_back {
                                if asks.get(&other).is_some_and(|a| a.best() == Got::StandIn) && sent.remove(&other).is_some() {
                                    icons.push(AppIcon {
                                        app_id: other,
                                        mime: String::new(),
                                        bytes: Vec::new(),
                                    });
                                }
                            }
                        }
                        if first || items != last || !icons.is_empty() {
                            first = false;
                            last.clone_from(&items);
                            on_change(Reading::List(items), icons);
                        }
                    }
                    Err(err) => tracing::debug!(target: "notification", %err, "cannot list notifications"),
                }
            }
            match rx.recv_timeout(if !allowed {
                IDLE
            } else if fast {
                FAST_POLL
            } else {
                POLL
            }) {
                Ok(Msg::Fast(on)) => {
                    fast = on;
                    continue;
                }
                Ok(Msg::Remove(ids)) => {
                    for id in ids {
                        let _ = listener.RemoveNotification(id);
                    }
                    // Read again now, so what was dismissed in ASTRA is gone
                    // from the list at once rather than at the next tick.
                    continue;
                }
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        tracing::info!(target: "notification", "stopped reading Windows notifications");
    }

    /// An app's "Show notification banners" value: Some(0) off, Some(1) on,
    /// None when Windows has never stored one (= on).
    pub fn banner(app_id: &str) -> Option<u32> {
        let key = HSTRING::from(settings_key(app_id)?);
        let value = HSTRING::from("ShowBanner");
        let mut data = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: the buffer is a u32 we own and its size is passed.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &key,
                &value,
                RRF_RT_REG_DWORD,
                None,
                Some(&mut data as *mut u32 as *mut _),
                Some(&mut size),
            )
        };
        (r == ERROR_SUCCESS).then_some(data)
    }

    /// Sets an app's banner switch, or (None) removes ASTRA's value so Windows
    /// goes back to its default. True on success.
    pub fn set_banner(app_id: &str, value: Option<u32>) -> bool {
        let Some(path) = settings_key(app_id) else { return false };
        let key = HSTRING::from(path);
        let name = HSTRING::from("ShowBanner");
        // SAFETY: plain registry calls on HKCU with buffers we own.
        unsafe {
            match value {
                None => {
                    let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name);
                    r == ERROR_SUCCESS || r.0 == 2 // ERROR_FILE_NOT_FOUND: nothing to remove
                }
                Some(v) => {
                    let mut hkey = HKEY::default();
                    if RegCreateKeyExW(
                        HKEY_CURRENT_USER,
                        &key,
                        None,
                        None,
                        REG_OPTION_NON_VOLATILE,
                        KEY_SET_VALUE | KEY_QUERY_VALUE,
                        None,
                        &mut hkey,
                        None,
                    ) != ERROR_SUCCESS
                    {
                        return false;
                    }
                    let bytes = v.to_le_bytes();
                    let ok = RegSetValueExW(hkey, &name, None, REG_DWORD, Some(&bytes)) == ERROR_SUCCESS;
                    let _ = RegCloseKey(hkey);
                    ok
                }
            }
        }
    }

    /// Every app id Windows keeps notification settings for (the subkeys of
    /// HKCU `…\Notifications\Settings`): the apps that have ever sent one or
    /// registered to. At most 2000.
    pub fn registered_apps() -> Vec<String> {
        let path = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings");
        let mut key = HKEY::default();
        // SAFETY: `key` is written by the call and closed below.
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &path, Some(0), KEY_READ, &mut key) } != ERROR_SUCCESS {
            return Vec::new();
        }
        let mut out = Vec::new();
        for i in 0..2000u32 {
            let mut buf = [0u16; 520];
            let mut len = buf.len() as u32;
            // SAFETY: `buf` holds `len` UTF-16 units; the call writes at most that.
            let r = unsafe { RegEnumKeyExW(key, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) };
            if r != ERROR_SUCCESS {
                break;
            }
            let id = String::from_utf16_lossy(&buf[..len as usize]);
            if settings_key(&id).is_some() {
                out.push(id);
            }
        }
        // SAFETY: the key opened above, closed once.
        unsafe {
            let _ = RegCloseKey(key);
        }
        out
    }
}

#[cfg(not(windows))]
mod imp {
    use std::sync::mpsc::Receiver;

    use super::{Access, Msg, NotificationsCallback};

    pub fn access() -> Access {
        Access::Unavailable
    }
    pub fn request_access() -> Access {
        Access::Unavailable
    }
    pub fn banner(_app_id: &str) -> Option<u32> {
        None
    }
    pub fn set_banner(_app_id: &str, _value: Option<u32>) -> bool {
        false
    }
    pub fn registered_apps() -> Vec<String> {
        Vec::new()
    }
    pub fn current() -> Result<Vec<super::WinNotification>, String> {
        Err("unsupported".into())
    }
    pub(super) fn run(_rx: Receiver<Msg>, _on_change: NotificationsCallback) {}
}

#[cfg(test)]
mod tests {
    use super::{is_system_entry, settings_key};

    #[test]
    fn windows_own_entries_are_not_apps() {
        for system in [
            "Windows.SystemToast.SecurityAndMaintenance",
            "Windows.SystemToast.AutoPlay",
            "Windows.ActionCenter.SmartOptOut",
            "Windows.Defender.SecurityCenter",
            "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
            "MicrosoftWindows.Client.CBS_cw5n1h2txyewy!Global.SystemTray",
            "Microsoft.WindowsAlarms_8wekyb3d8bbwe!App",
        ] {
            assert!(is_system_entry(system), "{system}");
        }
        for app in [
            "5319275A.WhatsAppDesktop_cw5n1h2txyewy!App",
            "com.squirrel.Discord.Discord",
            "Microsoft.Outlook_8wekyb3d8bbwe!App",
            "Chrome",
            "Microsoft.SkyDrive.Desktop",
        ] {
            assert!(!is_system_entry(app), "{app}");
        }
    }

    #[test]
    fn only_plausible_app_ids_reach_the_registry() {
        assert!(settings_key("Microsoft.Outlook_8wekyb3d8bbwe!App").is_some());
        assert!(settings_key(r"C:\Program Files\App\app.exe").is_some());
        for bad in ["", r"\Software", r"a\..\b", "a\\\\b", "a\u{0}b"] {
            assert!(settings_key(bad).is_none(), "{bad:?}");
        }
    }
}
