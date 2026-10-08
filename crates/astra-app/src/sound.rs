//! The sound page (ADR 0015): the main volume, the microphone and each app's
//! volume. Read only while the page is open (it asks every second); nothing
//! runs in the background.

use std::collections::BTreeMap;
use std::path::Path;

use astra_platform::audio::{self, Mixer};
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;

/// Program file → its icon (`data:` URL), read once.
static ICONS: Mutex<BTreeMap<String, Option<String>>> = Mutex::new(BTreeMap::new());

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerView {
    #[serde(flatten)]
    pub mixer: Mixer,
    /// Program file → icon, for the apps listed.
    pub icons: BTreeMap<String, String>,
}

fn icon(exe: &str) -> Option<String> {
    if let Some(i) = ICONS.lock().get(exe) {
        return i.clone();
    }
    let png = astra_platform::desktop::file_icon(Path::new(exe), 32);
    let url = png.map(|b| {
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(b)
        )
    });
    let mut icons = ICONS.lock();
    if icons.len() > 200 {
        icons.clear();
    }
    icons.insert(exe.to_string(), url.clone());
    url
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| "system".to_string())?
}

#[tauri::command]
pub async fn sound_mixer() -> Result<MixerView, String> {
    blocking(|| {
        let mixer = audio::mixer()?;
        let mut icons = BTreeMap::new();
        for a in &mixer.apps {
            if let Some(exe) = &a.exe {
                if let Some(i) = icon(exe) {
                    icons.insert(exe.clone(), i);
                }
            }
        }
        Ok(MixerView { mixer, icons })
    })
    .await
}

#[tauri::command]
pub async fn sound_set_app(id: String, volume: Option<u8>, muted: Option<bool>) -> Result<(), String> {
    blocking(move || audio::set_app(&id, volume, muted)).await
}

#[tauri::command]
pub async fn sound_set_main(volume: Option<u8>, muted: Option<bool>) -> Result<(), String> {
    blocking(move || astra_platform::desktop::set_volume(volume.map(|v| v.min(100)), None, muted).map(|_| ())).await
}

#[tauri::command]
pub async fn sound_set_mic(muted: bool) -> Result<bool, String> {
    blocking(move || audio::set_mic_muted(muted)).await
}
