//! Settings › iPhone and AirPods: what Windows knows of the user's Apple
//! devices (paired over Bluetooth), and Windows' Dynamic Lock — locking the
//! PC when the paired iPhone goes away (astra-platform `dynamic_lock`).
//! ASTRA locks nothing itself and never unlocks: it switches Windows' own
//! setting and says how it stands.

use astra_platform::dynamic_lock::{self, DynamicLock};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppleStatus {
    pub dynamic_lock: DynamicLock,
    /// iPhones paired with this PC over Bluetooth (what Dynamic Lock follows).
    pub phones: Vec<String>,
    /// AirPods and Beats paired with this PC.
    pub audio: Vec<String>,
}

fn status() -> AppleStatus {
    let names = astra_platform::bluetooth::paired_names();
    let phones = names
        .iter()
        .filter(|n| n.to_lowercase().contains("iphone"))
        .cloned()
        .collect();
    let audio = names
        .iter()
        .filter(|n| astra_core::airpods::is_apple_audio_name(n))
        .cloned()
        .collect();
    AppleStatus {
        dynamic_lock: dynamic_lock::status(),
        phones,
        audio,
    }
}

#[tauri::command]
pub async fn apple_status() -> AppleStatus {
    tauri::async_runtime::spawn_blocking(status).await.unwrap_or(AppleStatus {
        dynamic_lock: DynamicLock {
            supported: false,
            enabled: false,
            managed: false,
        },
        phones: Vec::new(),
        audio: Vec::new(),
    })
}

/// Turns Windows' Dynamic Lock on or off; answers how it stands then.
#[tauri::command]
pub async fn dynamic_lock_set(on: bool) -> Result<AppleStatus, String> {
    tauri::async_runtime::spawn_blocking(move || dynamic_lock::set(on).map(|_| status()))
        .await
        .map_err(|_| "system".to_string())?
}

/// The Windows Settings pages that go with these: only these two.
fn windows_page(page: &str) -> Option<&'static str> {
    match page {
        "dynamicLock" => Some("ms-settings:signinoptions-dynamiclock"),
        "bluetooth" => Some("ms-settings:bluetooth"),
        _ => None,
    }
}

#[tauri::command]
pub fn apple_open_windows(page: String) -> Result<(), String> {
    let uri = windows_page(&page).ok_or("invalid")?;
    if !cfg!(windows) {
        return Err("unsupported".into());
    }
    astra_platform::desktop::open_uri(uri)
}

#[cfg(test)]
mod tests {
    use super::windows_page;

    #[test]
    fn only_the_two_pages() {
        assert_eq!(windows_page("dynamicLock"), Some("ms-settings:signinoptions-dynamiclock"));
        assert_eq!(windows_page("bluetooth"), Some("ms-settings:bluetooth"));
        assert_eq!(windows_page("ms-settings:display"), None);
        assert_eq!(windows_page(""), None);
    }
}
