//! The microphone, for dictation (ADR 0022): the default input device, read
//! only while the user dictates (after a click on the microphone) and never
//! otherwise. What it hears goes to the caller and nowhere else.
//!
//! - **Windows**: WASAPI in shared mode, asking the audio engine itself for
//!   16 kHz mono float (`AUTOCONVERTPCM`), so nothing is resampled here.
//! - **Linux**: PulseAudio's (or PipeWire's) `parec`, in the same format.

use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// The rate of what `record` hands over (mono, f32).
pub const RATE: u32 = 16_000;

/// Records from the default microphone until `stop` is set, `max` has passed
/// or `chunk` returns `false`, handing each piece to `chunk` as it comes.
/// Errors: "noMic" (no input device), "denied" (Windows' privacy settings
/// keep apps away from the microphone), "system".
pub fn record(stop: &AtomicBool, max: Duration, chunk: &mut dyn FnMut(&[f32]) -> bool) -> Result<(), String> {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("ASTRA_MIC_FILE") {
        return from_file(std::path::Path::new(&path), stop, max, chunk);
    }
    imp::record(stop, max, chunk)
}

/// Development builds only: a WAV (16 kHz, mono, 16 bits) heard as if it were
/// the microphone, at its own pace and once, then silence. Tries «Oye ASTRA»
/// end to end without opening a microphone (docs/dev/performance.md).
#[cfg(debug_assertions)]
fn from_file(
    path: &std::path::Path,
    stop: &AtomicBool,
    max: Duration,
    chunk: &mut dyn FnMut(&[f32]) -> bool,
) -> Result<(), String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    /// Where it goes on from when the stream is opened again.
    static AT: AtomicUsize = AtomicUsize::new(0);
    const PIECE: usize = RATE as usize / 50;
    let wav = std::fs::read(path).map_err(|_| "noMic".to_string())?;
    let data = wav.windows(4).position(|w| w == b"data").ok_or("system")? + 8;
    let sound: Vec<f32> = wav[data.min(wav.len())..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
        .collect();
    let started = std::time::Instant::now();
    while !stop.load(Ordering::SeqCst) && started.elapsed() < max {
        std::thread::sleep(Duration::from_millis(20));
        let at = AT.fetch_add(PIECE, Ordering::SeqCst);
        let mut piece = [0f32; PIECE];
        for (to, from) in piece.iter_mut().zip(sound.iter().skip(at)) {
            *to = *from;
        }
        if !chunk(&piece) {
            break;
        }
    }
    Ok(())
}

/// The default microphone's id, to notice that the user chose another one
/// (only from inside `record`'s `chunk`, whose thread has COM ready). `None`
/// when there is none or it cannot be told (Linux: the sound server moves the
/// recording itself).
pub fn default_device() -> Option<String> {
    #[cfg(windows)]
    return imp::default_device();
    #[cfg(not(windows))]
    None
}

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::E_ACCESSDENIED;
    use windows::Win32::Media::Audio::{
        eCapture, eConsole, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
        AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    use super::RATE;

    /// `WAVE_FORMAT_IEEE_FLOAT` (mmreg.h).
    const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
    /// The engine's buffer: 200 ms (in 100 ns units).
    const BUFFER: i64 = 2_000_000;

    fn why(e: windows::core::Error) -> String {
        if e.code() == E_ACCESSDENIED {
            "denied".into()
        } else {
            "noMic".into()
        }
    }

    pub fn default_device() -> Option<String> {
        // SAFETY: COM is initialised on this thread (see the caller's note);
        // the string is WASAPI's own copy, freed here once read.
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let id = devices.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?.GetId().ok()?;
            let text = id.to_string().ok();
            CoTaskMemFree(Some(id.0 as *const _));
            text
        }
    }

    pub fn record(stop: &AtomicBool, max: Duration, chunk: &mut dyn FnMut(&[f32]) -> bool) -> Result<(), String> {
        // SAFETY: COM is initialised and released on this (the caller's own
        // recording) thread; every pointer below comes from WASAPI and is used
        // within the GetBuffer/ReleaseBuffer pair that makes it valid.
        unsafe {
            let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let r = run(stop, max, chunk);
            if com {
                CoUninitialize();
            }
            r
        }
    }

    unsafe fn run(stop: &AtomicBool, max: Duration, chunk: &mut dyn FnMut(&[f32]) -> bool) -> Result<(), String> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(why)?;
            let device = devices.GetDefaultAudioEndpoint(eCapture, eConsole).map_err(why)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(why)?;
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
                nChannels: 1,
                nSamplesPerSec: RATE,
                nAvgBytesPerSec: RATE * 4,
                nBlockAlign: 4,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    BUFFER,
                    0,
                    &format,
                    None,
                )
                .map_err(why)?;
            let capture: IAudioCaptureClient = client.GetService().map_err(why)?;
            client.Start().map_err(why)?;
            let started = Instant::now();
            let mut silent: Vec<f32> = Vec::new();
            let result = 'outer: loop {
                if stop.load(Ordering::SeqCst) || started.elapsed() >= max {
                    break Ok(());
                }
                std::thread::sleep(Duration::from_millis(20));
                loop {
                    let next = match capture.GetNextPacketSize() {
                        Ok(n) => n,
                        Err(e) => break 'outer Err(why(e)),
                    };
                    if next == 0 {
                        break;
                    }
                    let mut data: *mut u8 = std::ptr::null_mut();
                    let mut frames = 0u32;
                    let mut flags = 0u32;
                    if let Err(e) = capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) {
                        break 'outer Err(why(e));
                    }
                    let go_on = if flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data.is_null() {
                        silent.clear();
                        silent.resize(frames as usize, 0.0);
                        chunk(&silent)
                    } else {
                        chunk(std::slice::from_raw_parts(data as *const f32, frames as usize))
                    };
                    let _ = capture.ReleaseBuffer(frames);
                    if !go_on {
                        break 'outer Ok(());
                    }
                }
            };
            let _ = client.Stop();
            result
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::io::Read;
    use std::os::fd::AsRawFd;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use super::RATE;

    /// Nothing at all this long after starting: no microphone is giving any
    /// sound (a sound server with no source): said, not waited on for ever.
    const SILENT_START: Duration = Duration::from_secs(3);
    /// How long one wait for sound lasts: Stop is seen within it.
    const WAIT_MS: i32 = 100;

    pub fn record(stop: &AtomicBool, max: Duration, chunk: &mut dyn FnMut(&[f32]) -> bool) -> Result<(), String> {
        let mut child = Command::new("parec")
            .args([
                "--raw",
                "--format=float32le",
                &format!("--rate={RATE}"),
                "--channels=1",
                "--latency-msec=40",
                // Who is recording, as the sound server (and ASTRA's own
                // microphone dot) names it.
                "--client-name=ASTRA",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "noMic".to_string())?;
        let mut out = child.stdout.take().ok_or("system")?;
        let fd = out.as_raw_fd();
        let started = Instant::now();
        let mut buf = [0u8; 3200];
        let mut carry: Vec<u8> = Vec::new();
        let mut got_any = false;
        let result = loop {
            if stop.load(Ordering::SeqCst) || started.elapsed() >= max {
                break Ok(());
            }
            // Never a read that waits for ever: sound, or a look at Stop.
            let mut ready = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: one pollfd for a descriptor this function owns, for WAIT_MS at most.
            let n = unsafe { libc::poll(&mut ready, 1, WAIT_MS) };
            if n < 0 {
                if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                break Err("system".into());
            }
            if n == 0 {
                if !got_any && started.elapsed() >= SILENT_START {
                    break Err("noMic".into());
                }
                continue;
            }
            let n = match out.read(&mut buf) {
                Ok(0) => break if got_any { Ok(()) } else { Err("noMic".into()) },
                Ok(n) => n,
                Err(_) => break Err("system".into()),
            };
            got_any = true;
            carry.extend_from_slice(&buf[..n]);
            let (whole, _) = carry.as_chunks::<4>();
            let samples: Vec<f32> = whole.iter().map(|b| f32::from_le_bytes(*b)).collect();
            carry.drain(..samples.len() * 4);
            if !chunk(&samples) {
                break Ok(());
            }
        };
        let _ = child.kill();
        let _ = child.wait();
        result
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    pub fn record(_stop: &AtomicBool, _max: Duration, _chunk: &mut dyn FnMut(&[f32]) -> bool) -> Result<(), String> {
        Err("noMic".into())
    }
}
