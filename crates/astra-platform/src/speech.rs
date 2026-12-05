//! Speaking aloud («Oye ASTRA»'s answers, only to a question asked by voice)
//! and the window in front («¿Qué hay en pantalla?» picks its question by
//! it). Nothing here sends anything anywhere: the voices are the system's.
//!
//! - **Windows**: `Windows.Media.SpeechSynthesis` (the voices of Settings ›
//!   Time & language › Speech, in the user's language) into a
//!   `Windows.Media.Playback.MediaPlayer`; the window in front from Win32.
//! - **Linux**: `spd-say` (Speech Dispatcher) or `espeak-ng`/`espeak` when
//!   one is installed; otherwise silent. The window in front is not read.

use std::sync::atomic::AtomicBool;

/// A system voice to speak with.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    pub id: String,
    pub name: String,
    /// BCP-47 ("es-ES").
    pub language: String,
}

/// The window the user is looking at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FrontWindow {
    /// Its program's file ("Code.exe").
    pub exe: String,
    pub title: String,
    /// Its window class ("#32770" for a standard dialog box).
    pub class: String,
    /// It is one of ASTRA's own windows.
    pub own: bool,
}

/// Whether ASTRA can speak here.
pub fn available() -> bool {
    imp::available()
}

/// The voices installed.
pub fn voices() -> Vec<Voice> {
    imp::voices()
}

/// Says `text` with `voice` (an id from [`voices`]) or, with none or an
/// unknown one, with a voice of `language` ("es", "es-ES"). Blocks until it
/// has been said or `stop` is set (checked every 50 ms).
pub fn speak(text: &str, language: &str, voice: &str, stop: &AtomicBool) -> Result<(), String> {
    let text: String = text.chars().take(4_000).collect();
    if text.trim().is_empty() {
        return Ok(());
    }
    imp::speak(&text, language, voice, stop)
}

/// The window in front, if it can be read here.
pub fn front_window() -> Option<FrontWindow> {
    imp::front_window()
}

/// The voice for `language`: the one asked for, else the language's own
/// (the exact tag first, "es-ES" before "es-MX" for "es"), else none (the
/// system's default).
pub fn pick_voice<'a>(voices: &'a [Voice], language: &str, wanted: &str) -> Option<&'a Voice> {
    if !wanted.is_empty() {
        if let Some(v) = voices.iter().find(|v| v.id == wanted) {
            return Some(v);
        }
    }
    let lang = language.to_lowercase();
    let base = lang.split(['-', '_']).next().unwrap_or("").to_string();
    let home = match base.as_str() {
        "es" => "es-es",
        "ca" => "ca-es",
        "en" => "en-us",
        _ => "",
    };
    voices
        .iter()
        .find(|v| v.language.eq_ignore_ascii_case(&lang))
        .or_else(|| voices.iter().find(|v| v.language.eq_ignore_ascii_case(home)))
        .or_else(|| {
            voices
                .iter()
                .find(|v| v.language.to_lowercase().split(['-', '_']).next() == Some(base.as_str()))
        })
}

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use windows::core::HSTRING;
    use windows::Media::Core::MediaSource;
    use windows::Media::Playback::{MediaPlaybackState, MediaPlayer};
    use windows::Media::SpeechSynthesis::SpeechSynthesizer;
    use windows::Win32::Foundation::{CloseHandle, HWND};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId};

    use super::{FrontWindow, Voice};
    use crate::winrt::join_within;

    pub fn available() -> bool {
        SpeechSynthesizer::AllVoices().and_then(|v| v.Size()).is_ok_and(|n| n > 0)
    }

    pub fn voices() -> Vec<Voice> {
        let Ok(all) = SpeechSynthesizer::AllVoices() else {
            return Vec::new();
        };
        all.into_iter()
            .filter_map(|v| {
                Some(Voice {
                    id: v.Id().ok()?.to_string(),
                    name: v.DisplayName().ok()?.to_string(),
                    language: v.Language().ok()?.to_string(),
                })
            })
            .collect()
    }

    pub fn speak(text: &str, language: &str, voice: &str, stop: &AtomicBool) -> Result<(), String> {
        // SAFETY: COM for this (the caller's speaking) thread, released below.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let r = run(text, language, voice, stop).map_err(|e| {
            tracing::warn!(target: "voice", error = %e, "cannot speak");
            "system".to_string()
        });
        if com {
            // SAFETY: paired with the successful CoInitializeEx above.
            unsafe { CoUninitialize() };
        }
        r
    }

    fn run(text: &str, language: &str, voice: &str, stop: &AtomicBool) -> windows::core::Result<()> {
        let synth = SpeechSynthesizer::new()?;
        let all: Vec<_> = SpeechSynthesizer::AllVoices()?.into_iter().collect();
        let listed: Vec<Voice> = all
            .iter()
            .map(|v| Voice {
                id: v.Id().map(|s| s.to_string()).unwrap_or_default(),
                name: String::new(),
                language: v.Language().map(|s| s.to_string()).unwrap_or_default(),
            })
            .collect();
        if let Some(chosen) = super::pick_voice(&listed, language, voice) {
            if let Some(v) = all.iter().find(|v| v.Id().is_ok_and(|id| id == chosen.id.as_str())) {
                synth.SetVoice(v)?;
            }
        }
        let stream = join_within(
            synth.SynthesizeTextToStreamAsync(&HSTRING::from(text))?,
            Duration::from_secs(20),
        )?;
        let source = MediaSource::CreateFromStream(&stream, &stream.ContentType()?)?;
        let player = MediaPlayer::new()?;
        player.SetSource(&source)?;
        player.Play()?;
        let session = player.PlaybackSession()?;
        let started = Instant::now();
        let mut playing = false;
        loop {
            if stop.load(Ordering::SeqCst) {
                let _ = player.Pause();
                break;
            }
            let state = session.PlaybackState()?;
            if state == MediaPlaybackState::Playing {
                playing = true;
            } else if playing && (state == MediaPlaybackState::Paused || state == MediaPlaybackState::None) {
                break;
            }
            // Never started (no audio device) or far too long: given up.
            if (!playing && started.elapsed() > Duration::from_secs(5)) || started.elapsed() > Duration::from_secs(300) {
                let _ = player.Pause();
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = player.Close();
        Ok(())
    }

    pub fn front_window() -> Option<FrontWindow> {
        // SAFETY: plain Win32 queries on the foreground window's handle and a
        // process handle opened for limited information, closed below.
        unsafe {
            let h: HWND = GetForegroundWindow();
            if h.0.is_null() {
                return None;
            }
            let mut buf = [0u16; 512];
            let n = GetWindowTextW(h, &mut buf);
            let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
            let n = GetClassNameW(h, &mut buf);
            let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid as *mut u32));
            let mut exe = String::new();
            if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut len = buf.len() as u32;
                if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok() {
                    exe = String::from_utf16_lossy(&buf[..len as usize]);
                }
                let _ = CloseHandle(p);
            }
            Some(FrontWindow {
                exe,
                title,
                class,
                own: pid == GetCurrentProcessId(),
            })
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use super::{FrontWindow, Voice};

    /// The speech tool installed, if any.
    fn tool() -> Option<&'static str> {
        let path = std::env::var_os("PATH")?;
        ["spd-say", "espeak-ng", "espeak"]
            .into_iter()
            .find(|t| std::env::split_paths(&path).any(|d| d.join(t).is_file()))
    }

    pub fn available() -> bool {
        tool().is_some()
    }

    pub fn voices() -> Vec<Voice> {
        Vec::new()
    }

    pub fn speak(text: &str, language: &str, _voice: &str, stop: &AtomicBool) -> Result<(), String> {
        let Some(t) = tool() else { return Ok(()) };
        let lang = language.split(['-', '_']).next().unwrap_or("en").to_lowercase();
        let mut cmd = Command::new(t);
        if t == "spd-say" {
            cmd.args(["-w", "-l", &lang, "--", text]);
        } else {
            cmd.args(["-v", &lang, "--", text]);
        }
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "system".to_string())?;
        let started = Instant::now();
        loop {
            if stop.load(Ordering::SeqCst) || started.elapsed() > Duration::from_secs(300) {
                let _ = child.kill();
                if t == "spd-say" {
                    let _ = Command::new("spd-say").arg("-C").stderr(Stdio::null()).status();
                }
                break;
            }
            if child.try_wait().ok().flatten().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = child.wait();
        Ok(())
    }

    pub fn front_window() -> Option<FrontWindow> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(id: &str, language: &str) -> Voice {
        Voice {
            id: id.into(),
            name: id.into(),
            language: language.into(),
        }
    }

    #[test]
    fn the_voice_of_the_language() {
        let all = [v("en", "en-US"), v("mx", "es-MX"), v("es", "es-ES"), v("ca", "ca-ES")];
        assert_eq!(pick_voice(&all, "es", "").map(|v| v.id.as_str()), Some("es"));
        assert_eq!(pick_voice(&all, "es-MX", "").map(|v| v.id.as_str()), Some("mx"));
        assert_eq!(pick_voice(&all, "ca-ES", "").map(|v| v.id.as_str()), Some("ca"));
        assert_eq!(
            pick_voice(&all, "es", "en").map(|v| v.id.as_str()),
            Some("en"),
            "the one chosen"
        );
        assert_eq!(pick_voice(&all, "es", "gone").map(|v| v.id.as_str()), Some("es"));
        assert_eq!(pick_voice(&all, "fr", ""), None);
        let latin = [v("mx", "es-MX")];
        assert_eq!(pick_voice(&latin, "es-ES", "").map(|v| v.id.as_str()), Some("mx"));
    }
}
