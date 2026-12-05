//! The sound page (ADR 0015): the main volume, the microphone and each app's
//! volume. Read only while the page is open (it asks every second); nothing
//! runs in the background.

use std::collections::BTreeMap;
use std::path::Path;

use astra_platform::audio::{self, Mixer, SoundOutput};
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

pub(crate) fn icon(exe: &str) -> Option<String> {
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

// ── Where the sound goes out (Settings › Features › Sound output) ───────────
//
// The active outputs for the Sound page's "Salida" and the palette's "Sonido
// por …", read when asked; choosing one makes it the system's default. The
// quick alert "Ahora suena por …" follows from the switch itself
// (audio_watch → quick.rs), so nothing is told from here.

fn output_on(core: &crate::AppCore) -> Result<(), String> {
    if core.features.lock().output {
        Ok(())
    } else {
        Err("off".into())
    }
}

/// Only an output the system lists now can be chosen.
fn listed(list: &[SoundOutput], id: &str) -> bool {
    !id.is_empty() && list.iter().any(|o| o.id == id)
}

#[tauri::command]
pub async fn sound_outputs(core: tauri::State<'_, std::sync::Arc<crate::AppCore>>) -> Result<Vec<SoundOutput>, String> {
    output_on(&core)?;
    blocking(audio::outputs).await
}

/// Makes `id` the default output; the outputs as they are after.
#[tauri::command]
pub async fn sound_set_output(
    core: tauri::State<'_, std::sync::Arc<crate::AppCore>>,
    id: String,
) -> Result<Vec<SoundOutput>, String> {
    output_on(&core)?;
    blocking(move || {
        if !listed(&audio::outputs()?, &id) {
            return Err("gone".into());
        }
        audio::set_output(&id)?;
        tracing::info!(target: "core", "sound output chosen");
        audio::outputs()
    })
    .await
}

// ── The user's own sounds (Settings › Sounds) ───────────────────────────────
//
// A WAV, MP3 or OGG file per event, checked by its bytes (`astra_core::
// sound_file`: at most 2 MB and 10 s) and copied into ASTRA's `sounds`
// folder, so it still plays if the original is moved or deleted. The pages
// get its bytes (base64) and play them with Web Audio, like ASTRA's own.

/// A custom sound for the page to play.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomSound {
    /// The file as kept (`timerDone.mp3`): a new one is a new name to cache.
    pub file: String,
    pub mime: &'static str,
    /// The file's bytes, base64.
    pub data: String,
}

fn sounds_dir(core: &crate::AppCore) -> std::path::PathBuf {
    core.paths.root.join("sounds")
}

fn known_event(event: &str) -> Result<(), String> {
    if astra_core::config::SOUND_EVENTS.contains(&event) {
        Ok(())
    } else {
        Err("invalid".into())
    }
}

/// The event's files other than `keep` (older picks).
fn remove_others(dir: &Path, event: &str, keep: Option<&str>) {
    let Ok(list) = std::fs::read_dir(dir) else { return };
    for e in list.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let mine = astra_core::config::custom_sound_file_ok(event, &name)
            || (name.starts_with(&format!("{event}-")) && name.ends_with(".part"));
        if mine && Some(name.as_str()) != keep {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Checks a picked file and copies it in as `event`'s sound; the name kept.
pub(crate) fn take_sound(dir: &Path, event: &str, picked: &Path) -> Result<String, String> {
    use astra_core::sound_file::{self, SoundFileError};
    let meta = std::fs::metadata(picked).map_err(|_| "disk".to_string())?;
    if !meta.is_file() {
        return Err(SoundFileError::NotSound.code().into());
    }
    if meta.len() > sound_file::MAX_BYTES {
        return Err(SoundFileError::TooLarge.code().into());
    }
    let bytes = std::fs::read(picked).map_err(|_| "disk".to_string())?;
    let kind = sound_file::check(&bytes).map_err(|e| e.code().to_string())?;
    std::fs::create_dir_all(dir).map_err(|_| "disk".to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let name = format!("{event}-{stamp}.{}", kind.extension());
    let tmp = dir.join(format!("{name}.part"));
    std::fs::write(&tmp, &bytes).map_err(|_| "disk".to_string())?;
    std::fs::rename(&tmp, dir.join(&name)).map_err(|_| {
        let _ = std::fs::remove_file(&tmp);
        "disk".to_string()
    })?;
    remove_others(dir, event, Some(&name));
    Ok(name)
}

/// Asks for a sound file (Windows' Open dialog) and makes it `event`'s
/// sound. None if the dialog was cancelled; an error code when the file is
/// not a short sound.
#[tauri::command]
pub async fn sound_custom_pick(app: tauri::AppHandle, event: String) -> Result<Option<String>, String> {
    use tauri::Manager;
    use tauri_plugin_dialog::DialogExt;
    known_event(&event)?;
    let core = app.state::<std::sync::Arc<crate::AppCore>>().inner().clone();
    let (title, filter) = {
        let c = core.catalog.lock();
        (c.t("settings.sounds.pickTitle", &[]), c.t("settings.sounds.pickFilter", &[]))
    };
    let window = app.get_webview_window(crate::settings::LABEL);
    let dialog = app.dialog().clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut d = dialog.file().set_title(&title).add_filter(&filter, &["wav", "mp3", "ogg"]);
        if let Some(w) = window.as_ref() {
            d = d.set_parent(w);
        }
        d.blocking_pick_file()
    })
    .await
    .map_err(|_| "disk".to_string())?;
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    let dir = sounds_dir(&core);
    let ev = event.clone();
    let name = tauri::async_runtime::spawn_blocking(move || take_sound(&dir, &ev, &path))
        .await
        .map_err(|_| "disk".to_string())??;
    let kept = name.clone();
    crate::settings::change_general(&app, &core, move |g| {
        g.custom_sounds.insert(event.clone(), kept);
    })?;
    tracing::info!(target: "core", file = %name, "custom sound chosen");
    Ok(Some(name))
}

/// `event`'s own sound back (the copied file is deleted).
#[tauri::command]
pub fn sound_custom_reset(
    app: tauri::AppHandle,
    core: tauri::State<'_, std::sync::Arc<crate::AppCore>>,
    event: String,
) -> Result<(), String> {
    known_event(&event)?;
    remove_others(&sounds_dir(&core), &event, None);
    crate::settings::change_general(&app, &core, |g| {
        g.custom_sounds.remove(&event);
    })
}

/// `event`'s custom sound, if it has one and its file is still there.
#[tauri::command]
pub async fn sound_custom_read(
    core: tauri::State<'_, std::sync::Arc<crate::AppCore>>,
    event: String,
) -> Result<Option<CustomSound>, String> {
    known_event(&event)?;
    let Some(file) = core.general.lock().custom_sounds.get(&event).cloned() else {
        return Ok(None);
    };
    if !astra_core::config::custom_sound_file_ok(&event, &file) {
        return Ok(None);
    }
    let path = sounds_dir(&core).join(&file);
    blocking(move || {
        let Ok(bytes) = std::fs::read(&path) else { return Ok(None) };
        // Checked again: the folder is the user's to change.
        let Ok(kind) = astra_core::sound_file::check(&bytes) else {
            return Ok(None);
        };
        Ok(Some(CustomSound {
            file,
            mime: kind.mime(),
            data: base64::engine::general_purpose::STANDARD.encode(bytes),
        }))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(secs: u32) -> Vec<u8> {
        let rate = 8_000u32;
        let data = rate * secs;
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(36 + data).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&[1, 0, 1, 0]);
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&[1, 0, 8, 0]);
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data.to_le_bytes());
        v.resize(v.len() + data as usize, 128);
        v
    }

    #[test]
    fn only_a_listed_output_can_be_chosen() {
        let out = |id: &str| SoundOutput {
            id: id.into(),
            name: id.into(),
            kind: audio::OutputKind::Speakers,
            current: false,
        };
        let list = [out("{0.0.0.00000000}.{a}"), out("{0.0.0.00000000}.{b}")];
        assert!(listed(&list, "{0.0.0.00000000}.{b}"));
        assert!(!listed(&list, "{0.0.0.00000000}.{c}"));
        assert!(!listed(&list, ""));
        assert!(!listed(&[], "{0.0.0.00000000}.{a}"));
    }

    #[test]
    fn a_picked_sound_is_copied_in_and_replaces_the_old_one() {
        let dir = tempfile_dir();
        let src = dir.join("mine.mp3"); // the name lies: the bytes say WAV
        std::fs::write(&src, wav(2)).unwrap();
        let sounds = dir.join("sounds");
        std::fs::create_dir_all(&sounds).unwrap();
        std::fs::write(sounds.join("timerDone.ogg"), b"old").unwrap();
        std::fs::write(sounds.join("reminder-1.wav"), b"another event's").unwrap();
        let kept = take_sound(&sounds, "timerDone", &src).unwrap();
        assert!(kept.starts_with("timerDone-") && kept.ends_with(".wav"), "{kept}");
        assert!(sounds.join(&kept).exists());
        assert!(!sounds.join("timerDone.ogg").exists());
        assert!(sounds.join("reminder-1.wav").exists());
        // The original can go: the copy stays.
        std::fs::remove_file(&src).unwrap();
        assert!(sounds.join(&kept).exists());
        let long = dir.join("long.wav");
        std::fs::write(&long, wav(12)).unwrap();
        assert_eq!(take_sound(&sounds, "reminder", &long).unwrap_err(), "soundTooLong");
        let text = dir.join("notes.wav");
        std::fs::write(&text, b"just text, not a sound").unwrap();
        assert_eq!(take_sound(&sounds, "reminder", &text).unwrap_err(), "soundNotSound");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn tempfile_dir() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("astra-sounds-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
}
