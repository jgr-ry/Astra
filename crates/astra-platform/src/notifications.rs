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

/// An app's logo for its notifications.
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
    use std::collections::HashMap;
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::time::{Duration, Instant};

    use astra_core::media::ticks_to_unix_ms;
    use windows::core::{Interface, HSTRING, PWSTR};
    use windows_future::IAsyncOperation;

    use crate::winrt::join_within;
    use windows::Foundation::Size;
    use windows::Storage::Streams::DataReader;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, RRF_RT_REG_DWORD,
    };
    use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
    use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

    use super::{settings_key, Access, AppIcon, Msg, NotificationsCallback, Reading, WinNotification};

    const POLL: Duration = Duration::from_millis(1500);
    /// While Windows' banners are being taken away (`Msg::Fast`).
    const FAST_POLL: Duration = Duration::from_millis(250);
    /// An app's logo that did not come is asked again this long after.
    const ICON_RETRY: Duration = Duration::from_secs(60);
    /// Checked this often while access is not allowed (the user may grant it).
    const IDLE: Duration = Duration::from_secs(10);
    const MAX_ICON: u64 = 256 * 1024;
    /// An app's logo is asked for this many times before giving up on it (the
    /// first try can time out while the shell is busy, right after logging in).
    const ICON_TRIES: u8 = 3;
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

    /// The best logo for an app's notifications. A Store app (its id has a
    /// "!") has a proper logo of its own in Windows; a desktop program usually
    /// gets a generic placeholder there (Discord, WhatsApp desktop, Chrome's
    /// web notifications), so its Start menu icon — the one the person knows —
    /// goes first.
    fn logo_of(n: &UserNotification, app: &str) -> Option<AppIcon> {
        if app.contains('!') {
            icon(n).or_else(|| start_menu_icon(app))
        } else {
            start_menu_icon(app).or_else(|| icon(n))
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
            // 64 px: sharp at 150 % scaling where the panel shows it at ~32 px.
            .GetLogo(Size {
                Width: 64.0,
                Height: 64.0,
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
        let bytes = crate::desktop::app_icon(&app, 64)?;
        if bytes.is_empty() || bytes.len() as u64 > MAX_ICON {
            return None;
        }
        Some(AppIcon {
            app_id: app_id.to_string(),
            mime: "image/png".into(),
            bytes,
        })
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
        // App id → how many times its logo was asked for (ICON_TRIES = done).
        // Per app: how many times its logo was asked for, and when last.
        let mut icon_tries: HashMap<String, (u8, Instant)> = HashMap::new();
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
                        for n in &raw {
                            let app = n.AppInfo().and_then(|i| i.AppUserModelId()).map(|h| h.to_string());
                            if let Ok(app) = app {
                                let (tries, at) = icon_tries.entry(app.clone()).or_insert((0, Instant::now()));
                                // Asked once per app; while none comes, again a
                                // minute later (right after signing in the shell
                                // is busy and every try in a row failed), up to
                                // ICON_TRIES times.
                                if *tries < ICON_TRIES && (*tries == 0 || at.elapsed() >= ICON_RETRY) {
                                    *tries += 1;
                                    *at = Instant::now();
                                    if let Some(i) = logo_of(n, &app) {
                                        *tries = ICON_TRIES;
                                        icons.push(i);
                                    }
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
