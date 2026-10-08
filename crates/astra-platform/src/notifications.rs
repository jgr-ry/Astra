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
//! and puts it back.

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

/// Every reading of the list (only when it changed), with new apps' icons.
pub type NotificationsCallback = Box<dyn Fn(Vec<WinNotification>, Vec<AppIcon>) + Send>;

#[cfg_attr(not(windows), allow(dead_code))]
enum Msg {
    Remove(Vec<u32>),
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

pub use imp::{access, banner, current, request_access, set_banner};

#[cfg(windows)]
mod imp {
    use std::collections::HashSet;
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::time::Duration;

    use astra_core::media::ticks_to_unix_ms;
    use windows::core::{Interface, HSTRING};
    use windows_future::IAsyncOperation;

    use crate::winrt::join_within;
    use windows::Foundation::Size;
    use windows::Storage::Streams::DataReader;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE,
        KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, RRF_RT_REG_DWORD,
    };
    use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
    use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

    use super::{settings_key, Access, AppIcon, Msg, NotificationsCallback, WinNotification};

    const POLL: Duration = Duration::from_millis(1500);
    /// Checked this often while access is not allowed (the user may grant it).
    const IDLE: Duration = Duration::from_secs(10);
    const MAX_ICON: u64 = 256 * 1024;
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
        let binding = n
            .Notification()
            .ok()?
            .Visual()
            .ok()?
            .GetBinding(&KnownNotificationBindings::ToastGeneric().ok()?)
            .ok()?;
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

    fn icon(n: &UserNotification) -> Option<AppIcon> {
        let info = n.AppInfo().ok()?;
        let app_id = info.AppUserModelId().ok()?.to_string();
        let logo = info
            .DisplayInfo()
            .ok()?
            .GetLogo(Size {
                Width: 48.0,
                Height: 48.0,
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
        let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            "image/png"
        } else if bytes.starts_with(&[0xFF, 0xD8]) {
            "image/jpeg"
        } else {
            return None;
        };
        Some(AppIcon {
            app_id,
            mime: mime.into(),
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
        let mut icons_seen: HashSet<String> = HashSet::new();
        let mut first = true;
        loop {
            let allowed = matches!(listener.GetAccessStatus().map(status), Ok(Access::Allowed));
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
                                if icons_seen.insert(app) {
                                    icons.extend(icon(n));
                                }
                            }
                        }
                        if first || items != last || !icons.is_empty() {
                            first = false;
                            last.clone_from(&items);
                            on_change(items, icons);
                        }
                    }
                    Err(err) => tracing::debug!(target: "notification", %err, "cannot list notifications"),
                }
            }
            match rx.recv_timeout(if allowed { POLL } else { IDLE }) {
                Ok(Msg::Remove(ids)) => {
                    for id in ids {
                        let _ = listener.RemoveNotification(id);
                    }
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
    pub fn current() -> Result<Vec<super::WinNotification>, String> {
        Err("unsupported".into())
    }
    pub(super) fn run(_rx: Receiver<Msg>, _on_change: NotificationsCallback) {}
}

#[cfg(test)]
mod tests {
    use super::settings_key;

    #[test]
    fn only_plausible_app_ids_reach_the_registry() {
        assert!(settings_key("Microsoft.Outlook_8wekyb3d8bbwe!App").is_some());
        assert!(settings_key(r"C:\Program Files\App\app.exe").is_some());
        for bad in ["", r"\Software", r"a\..\b", "a\\\\b", "a\u{0}b"] {
            assert!(settings_key(bad).is_none(), "{bad:?}");
        }
    }
}
