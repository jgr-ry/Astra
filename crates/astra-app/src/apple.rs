//! Settings › iPhone and AirPods: what Windows knows of the user's Apple
//! devices (paired over Bluetooth), and locking the PC when the paired
//! iPhone goes away. That is ASTRA's own «Bloquear al alejarte»
//! (`proximity`: it locks the PC itself, never unlocks); Windows' Dynamic
//! Lock (astra-platform `dynamic_lock`) is only reported here, with a link to
//! its page — both on is harmless (either locks).

use astra_platform::dynamic_lock::{self, DynamicLock};
use serde::Serialize;

/// A paired iPhone «Bloquear al alejarte» can follow.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedPhone {
    /// What `general.lockPhone` keeps (its Bluetooth address, 12 hex digits).
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppleStatus {
    pub dynamic_lock: DynamicLock,
    /// iPhones paired with this PC over classic Bluetooth (what «Bloquear al
    /// alejarte» follows).
    pub phones: Vec<PairedPhone>,
    /// AirPods and Beats paired with this PC.
    pub audio: Vec<String>,
}

fn status() -> AppleStatus {
    let names = astra_platform::bluetooth::paired_names();
    let phones = astra_platform::bluetooth::paired_classic()
        .into_iter()
        .filter(|d| d.name.to_lowercase().contains("iphone"))
        .map(|d| PairedPhone {
            id: astra_core::proximity::format_address(d.address),
            name: d.name,
        })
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

/// Turns Windows' Dynamic Lock on or off; answers how it stands then. Settings
/// no longer offers it (ASTRA's own «Bloquear al alejarte» does the job, and
/// Windows' page is linked instead); kept registered, granted to no window.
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
