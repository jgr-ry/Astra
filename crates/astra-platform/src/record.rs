//! Recording the screen to an MP4 (H.264 video, AAC sound): the monitor
//! the drop is on, at its own resolution, 30 frames a second, with what the
//! PC plays and (when asked) what the microphone hears, mixed in one track.
//!
//! **How (Windows).** Three ways were weighed:
//! - `Windows.Media.AppCapture` / the Game Bar: it records only games and
//!   apps that ask for it, gives no file to the caller, and is off on many
//!   PCs. Not usable.
//! - `MediaTranscoder` fed by a `MediaStreamSource`: robust, but it *pulls*
//!   frames from a WinRT callback on its own thread, so stopping cleanly and
//!   adding the sound in step take more machinery than they save.
//! - **Windows.Graphics.Capture + a Media Foundation sink writer** (chosen):
//!   the system's own capture of a monitor (Windows 10 1903+; the same as the
//!   Snipping Tool's recorder), each frame copied on the GPU into a texture
//!   of ours and handed to an `IMFSinkWriter` that converts and encodes on
//!   the GPU too (hardware H.264 where there is one, Microsoft's software
//!   encoder otherwise) and writes the MP4. The sound comes from WASAPI in
//!   shared mode: loopback on the default output (what the PC plays) and,
//!   when asked, capture on the microphone (the default one or the one
//!   chosen), polled with the frames. Each packet carries the time it was
//!   captured (QPC); astra-core `recording::mix` converts both to stereo at
//!   the track's rate, puts them in place on the recording's clock, fills
//!   the silences (loopback sends nothing while nothing plays) and mixes
//!   them. Everything ships with Windows: no ffmpeg, no download.
//!
//! One thread does it all (capture, sound, encoding), so nothing here ever
//! runs on the UI thread and every COM object lives and dies on that thread.
//! A frame repeats when the screen does not change (Windows only sends one
//! when something moved); a recording that falls behind skips frames rather
//! than drifting. Sound that cannot be set up (no output, a microphone kept
//! away by Windows' privacy settings or in use by another app) leaves the
//! rest of the recording as it is, never none; a device that goes away (a
//! headset unplugged) or a default that changes is opened again within a
//! couple of seconds, silence filling the moment between. The pure parts
//! (state, limits, rates, conversion, mixing) are in astra-core `recording`.
//!
//! **Linux**: not available (`available` is false; the button is hidden).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use astra_core::recording::StopWhy;
use parking_lot::Mutex;

use crate::RawWindow;

/// A finished recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Finished {
    pub path: PathBuf,
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
    /// It has a sound track (the PC's sound, the microphone or both).
    pub audio: bool,
    /// The microphone was heard in it (for some or all of it).
    pub mic: bool,
    /// Why the microphone could not be opened when it was asked for:
    /// "denied" (Windows' privacy settings), "busy" (another app holds it
    /// alone), "none" (no microphone), "audio" (anything else).
    pub mic_error: Option<String>,
    /// Why it ended.
    pub why: StopWhy,
}

/// The sound that goes into a recording.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sound {
    /// What the PC plays (the default output).
    pub system: bool,
    /// What the microphone hears: `Some("")` the default microphone (it
    /// follows Windows' default), `Some(id)` that one (the default while it
    /// is not there), `None` no microphone.
    pub mic: Option<String>,
}

/// A recording going on. Dropping it stops it and keeps the file.
pub struct Recording {
    stop: Arc<AtomicBool>,
    /// It ended by itself (too long, the disk full, the capture lost).
    ended: Arc<AtomicBool>,
    why: Arc<Mutex<Option<StopWhy>>>,
    thread: Option<std::thread::JoinHandle<Result<Finished, String>>>,
}

impl Recording {
    /// Whether it ended by itself; `stop` then gives the file.
    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::Relaxed)
    }

    /// Stops it and waits for the file to be finished. Blocks (a second or
    /// two): call off the UI thread.
    pub fn stop(mut self, why: StopWhy) -> Result<Finished, String> {
        self.why.lock().get_or_insert(why);
        self.stop.store(true, Ordering::Relaxed);
        match self.thread.take() {
            Some(t) => t.join().map_err(|_| "encoder".to_string())?,
            None => Err("encoder".into()),
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Screen recording works here (Windows 10 1903 or later).
pub fn available() -> bool {
    imp::available()
}

/// Starts recording the monitor `window` is on into `path` (an .mp4 that
/// does not exist yet), with `sound`. Returns once the capture runs (or why
/// it cannot: "unsupported", "capture", "encoder"). Blocks for a moment:
/// call off the UI thread.
pub fn start(window: RawWindow, path: &Path, sound: Sound) -> Result<Recording, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let ended = Arc::new(AtomicBool::new(false));
    let why = Arc::new(Mutex::new(None));
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    let job = imp::Job {
        window,
        path: path.to_path_buf(),
        sound,
        stop: stop.clone(),
        ended: ended.clone(),
        why: why.clone(),
    };
    let thread = std::thread::Builder::new()
        .name("astra-record".into())
        .spawn(move || imp::run(job, tx))
        .map_err(|_| "encoder".to_string())?;
    match rx.recv_timeout(std::time::Duration::from_secs(15)) {
        Ok(Ok(())) => Ok(Recording {
            stop,
            ended,
            why,
            thread: Some(thread),
        }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            // Never answered: told to stop as soon as it can.
            stop.store(true, Ordering::Relaxed);
            Err("encoder".into())
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::SyncSender;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use astra_core::recording::mix::{self, Mixer, Resampler};
    use astra_core::recording::{self as rec, StopWhy};
    use parking_lot::Mutex;
    use windows::core::{Interface, HRESULT, HSTRING};
    use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
    use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
    use windows::Graphics::DirectX::DirectXPixelFormat;
    use windows::Win32::Foundation::{E_ACCESSDENIED, HMODULE, HWND};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D, D3D11_BIND_RENDER_TARGET,
        D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
        D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;
    use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::Media::Audio::{
        eCapture, eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR, AUDCLNT_E_DEVICE_IN_USE, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
        DEVICE_STATE_ACTIVE, WAVEFORMATEX,
    };
    use windows::Win32::Media::MediaFoundation::{
        IMF2DBuffer, IMFAttributes, IMFDXGIDeviceManager, IMFMediaType, IMFSinkWriter, MFAudioFormat_AAC, MFAudioFormat_PCM,
        MFCreateAttributes, MFCreateDXGIDeviceManager, MFCreateDXGISurfaceBuffer, MFCreateMediaType, MFCreateMemoryBuffer,
        MFCreateSample, MFCreateSinkWriterFromURL, MFMediaType_Audio, MFMediaType_Video, MFShutdown, MFStartup,
        MFVideoFormat_ARGB32, MFVideoFormat_H264, MFVideoFormat_RGB32, MFVideoInterlace_Progressive, MFSTARTUP_FULL,
        MF_MT_ALL_SAMPLES_INDEPENDENT, MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MF_MT_AUDIO_BITS_PER_SAMPLE,
        MF_MT_AUDIO_BLOCK_ALIGNMENT, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_AVG_BITRATE,
        MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
        MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_SINK_WRITER_D3D_MANAGER, MF_VERSION,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
    use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

    use super::{Finished, Sound};
    use crate::RawWindow;

    /// Textures the frames are copied into, in turn: the encoder may still
    /// be reading the last few while the next one is copied.
    const RING: usize = 6;
    /// AAC at 192 kbit/s.
    const AAC_BYTES_PER_SEC: u32 = 24_000;
    /// The mix's sources: what the PC plays, the microphone.
    const SYSTEM: usize = 0;
    const MIC: usize = 1;
    /// How often a lost device, or a default that moved, is looked at again.
    const REOPEN_EVERY: Duration = Duration::from_secs(2);
    /// The sound is written in pieces of at least this much.
    const WRITE_MS: u64 = 40;
    /// `WAVE_FORMAT_IEEE_FLOAT` (mmreg.h).
    const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
    /// `HRESULT_FROM_WIN32(ERROR_NOT_FOUND)`: no such device (no microphone at all).
    const E_NOTFOUND: HRESULT = HRESULT(0x8007_0490_u32 as i32);

    pub struct Job {
        pub window: RawWindow,
        pub path: PathBuf,
        pub sound: Sound,
        pub stop: Arc<AtomicBool>,
        pub ended: Arc<AtomicBool>,
        pub why: Arc<Mutex<Option<StopWhy>>>,
    }

    pub fn available() -> bool {
        static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *AVAILABLE.get_or_init(|| GraphicsCaptureSession::IsSupported().unwrap_or(false))
    }

    fn pack(a: u32, b: u32) -> u64 {
        (u64::from(a) << 32) | u64::from(b)
    }

    fn err(code: &'static str) -> impl Fn(windows::core::Error) -> String {
        move |e| {
            tracing::warn!(target: "windows", %e, code, "screen recording");
            code.to_string()
        }
    }

    /// The performance counter in 100 ns: the clock WASAPI stamps packets with.
    fn qpc_ticks() -> i64 {
        let (mut count, mut freq) = (0i64, 0i64);
        // SAFETY: two out-pointers to locals.
        unsafe {
            let _ = QueryPerformanceCounter(&mut count);
            let _ = QueryPerformanceFrequency(&mut freq);
        }
        (i128::from(count) * i128::from(rec::TICKS_PER_SEC) / i128::from(freq.max(1))) as i64
    }

    /// Which device a sound source records.
    #[derive(Debug, Clone, PartialEq)]
    enum Kind {
        /// What the default output plays.
        System,
        /// A microphone: "" the default one, else its endpoint id.
        Mic(String),
    }

    /// Why a device could not be opened, as `Finished::mic_error` says it.
    fn why(e: &windows::core::Error) -> &'static str {
        match e.code() {
            c if c == E_ACCESSDENIED => "denied",
            c if c == AUDCLNT_E_DEVICE_IN_USE => "busy",
            c if c == E_NOTFOUND => "none",
            _ => "audio",
        }
    }

    unsafe fn id_of(device: &IMMDevice) -> Option<String> {
        unsafe {
            let p = device.GetId().ok()?;
            let id = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            id
        }
    }

    /// The device `kind` should record now: the default output, the default
    /// microphone, or the one chosen while it is plugged in (else the default).
    unsafe fn device_for(devices: &IMMDeviceEnumerator, kind: &Kind) -> windows::core::Result<IMMDevice> {
        unsafe {
            match kind {
                Kind::System => devices.GetDefaultAudioEndpoint(eRender, eConsole),
                Kind::Mic(id) if !id.is_empty() => match devices.GetDevice(&HSTRING::from(id.as_str())) {
                    Ok(d) if d.GetState().is_ok_and(|s| s == DEVICE_STATE_ACTIVE) => Ok(d),
                    _ => devices.GetDefaultAudioEndpoint(eCapture, eConsole),
                },
                Kind::Mic(_) => devices.GetDefaultAudioEndpoint(eCapture, eConsole),
            }
        }
    }

    /// One sound source being captured (WASAPI, shared mode).
    struct Input {
        /// The endpoint it has open (to notice when another should be).
        device: String,
        client: IAudioClient,
        capture: IAudioCaptureClient,
        rate: u32,
        channels: usize,
        float: bool,
        block: usize,
        /// Its rate → the track's (set once the track's rate is known).
        resampler: Resampler,
    }

    impl Input {
        /// Opens `kind`'s device in its own mix format (32-bit float or 16-bit
        /// PCM, any rate: converted here), or as float through the engine's
        /// own converter when it mixes in something else.
        fn open(devices: &IMMDeviceEnumerator, kind: &Kind) -> Result<Input, windows::core::Error> {
            unsafe {
                let device = device_for(devices, kind)?;
                let id = id_of(&device).unwrap_or_default();
                let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
                let format = client.GetMixFormat()?;
                let f: WAVEFORMATEX = std::ptr::read_unaligned(format);
                // IEEE float, or EXTENSIBLE whose sub-format says float (its
                // first field, 24 bytes in).
                let sub = if f.wFormatTag == 0xFFFE && f.cbSize >= 22 {
                    std::ptr::read_unaligned((format as *const u8).add(24) as *const u32)
                } else {
                    u32::from(f.wFormatTag)
                };
                let bits = f.wBitsPerSample;
                let (rate, mix_channels) = (f.nSamplesPerSec, usize::from(f.nChannels));
                let mut flags = if *kind == Kind::System {
                    AUDCLNT_STREAMFLAGS_LOOPBACK
                } else {
                    0
                };
                // A second of buffer: the loop reads it every few milliseconds.
                let init = if ((sub == 3 && bits == 32) || (sub == 1 && bits == 16)) && mix_channels > 0 && rate > 0 {
                    client
                        .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 10_000_000, 0, format, None)
                        .map(|()| (sub == 3, mix_channels, usize::from(f.nBlockAlign)))
                } else {
                    // 24-bit or other: the engine converts to float for us.
                    let channels = mix_channels.clamp(1, 2) as u16;
                    let rate = if rate > 0 { rate } else { 48_000 };
                    let wanted = WAVEFORMATEX {
                        wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
                        nChannels: channels,
                        nSamplesPerSec: rate,
                        nAvgBytesPerSec: rate * 4 * u32::from(channels),
                        nBlockAlign: 4 * channels,
                        wBitsPerSample: 32,
                        cbSize: 0,
                    };
                    flags |= AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
                    client
                        .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 10_000_000, 0, &wanted, None)
                        .map(|()| (true, usize::from(channels), usize::from(wanted.nBlockAlign)))
                };
                CoTaskMemFree(Some(format as *const _));
                let (float, channels, block) = init?;
                let rate = if rate > 0 { rate } else { 48_000 };
                let capture: IAudioCaptureClient = client.GetService()?;
                Ok(Input {
                    device: id,
                    client,
                    capture,
                    rate,
                    channels,
                    float,
                    block,
                    resampler: Resampler::new(rate, rate),
                })
            }
        }

        /// Whatever arrived since the last call, into `mixer` as `source`,
        /// placed by its time stamps (`start`: the recording's start on the
        /// same clock). `Err`: the device is gone (unplugged, disabled).
        fn read(&mut self, mixer: &mut Mixer, source: usize, start: i64) -> Result<(), windows::core::Error> {
            let rate = mixer.rate();
            unsafe {
                loop {
                    if self.capture.GetNextPacketSize()? == 0 {
                        return Ok(());
                    }
                    let mut data = std::ptr::null_mut();
                    let (mut frames, mut flags, mut qpc) = (0u32, 0u32, 0u64);
                    self.capture
                        .GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut qpc))?;
                    let len = frames as usize * self.block;
                    let stereo = if flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data.is_null() {
                        vec![0.0; frames as usize * mix::CHANNELS]
                    } else if self.float {
                        mix::stereo_from_f32(std::slice::from_raw_parts(data as *const f32, len / 4), self.channels)
                    } else {
                        mix::stereo_from_i16(std::slice::from_raw_parts(data as *const i16, len / 2), self.channels)
                    };
                    let _ = self.capture.ReleaseBuffer(frames);
                    let pcm = self.resampler.process(&stereo);
                    let now = mix::frame_of(qpc_ticks() - start, rate).max(0) as u64;
                    let n = (pcm.len() / mix::CHANNELS) as i64;
                    // The packet's own stamp; without one, it ended just now.
                    let at = if qpc != 0 && flags & (AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32) == 0 {
                        mix::frame_of(qpc as i64 - start, rate)
                    } else {
                        now as i64 - n
                    };
                    mixer.push(source, at, now, &pcm);
                }
            }
        }
    }

    impl Drop for Input {
        fn drop(&mut self) {
            // SAFETY: the client is ours; stopping a stopped one is harmless.
            let _ = unsafe { self.client.Stop() };
        }
    }

    /// The sound sources a recording asked for and what became of them.
    struct Sources {
        devices: IMMDeviceEnumerator,
        /// [SYSTEM, MIC]: what is asked for, what is open now.
        wanted: [Option<Kind>; 2],
        open: [Option<Input>; 2],
        /// The microphone was open at some point.
        mic_heard: bool,
        /// Why the microphone could not be opened the first time.
        mic_error: Option<String>,
        last_look: Instant,
    }

    impl Sources {
        fn new(sound: &Sound) -> Option<Sources> {
            let devices: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                .map_err(err("audio"))
                .ok()?;
            let wanted = [sound.system.then_some(Kind::System), sound.mic.clone().map(Kind::Mic)];
            let mut s = Sources {
                devices,
                wanted,
                open: [None, None],
                mic_heard: false,
                mic_error: None,
                last_look: Instant::now(),
            };
            for i in [SYSTEM, MIC] {
                let Some(kind) = s.wanted[i].clone() else { continue };
                match Input::open(&s.devices, &kind) {
                    Ok(input) => {
                        tracing::info!(target: "windows", source = i, rate = input.rate, channels = input.channels, "recording: sound source open");
                        s.mic_heard |= i == MIC;
                        s.open[i] = Some(input);
                    }
                    Err(e) => {
                        tracing::info!(target: "windows", source = i, %e, "recording: a sound source could not be opened");
                        if i == MIC {
                            s.mic_error = Some(why(&e).to_string());
                        }
                    }
                }
            }
            s.open.iter().any(Option::is_some).then_some(s)
        }

        /// The track's rate, from what opened; every source converts to it.
        fn track_rate(&mut self) -> u32 {
            let rate = rec::track_rate(
                self.open[SYSTEM].as_ref().map(|i| i.rate),
                self.open[MIC].as_ref().map(|i| i.rate),
            );
            for input in self.open.iter_mut().flatten() {
                input.resampler = Resampler::new(input.rate, rate);
            }
            rate
        }

        fn start(&self) {
            for input in self.open.iter().flatten() {
                let _ = unsafe { input.client.Start() };
            }
        }

        /// Reads every open source into the mix; one that fails is let go
        /// (its part is silence until it is back).
        fn read(&mut self, mixer: &mut Mixer, start: i64) {
            for (i, slot) in self.open.iter_mut().enumerate() {
                if let Some(input) = slot {
                    if let Err(e) = input.read(mixer, i, start) {
                        tracing::info!(target: "windows", source = i, %e, "recording: a sound source was lost");
                        *slot = None;
                    }
                }
            }
        }

        /// Every couple of seconds: a source lost is opened again, and one
        /// whose device is no longer the one to record (the default output
        /// or microphone changed, the chosen microphone plugged back in) is
        /// moved to it.
        fn look_again(&mut self, rate: u32) {
            if self.last_look.elapsed() < REOPEN_EVERY {
                return;
            }
            self.last_look = Instant::now();
            for i in [SYSTEM, MIC] {
                let Some(kind) = self.wanted[i].clone() else { continue };
                let now = unsafe { device_for(&self.devices, &kind).ok().and_then(|d| id_of(&d)) };
                let Some(now) = now else { continue };
                if self.open[i].as_ref().is_some_and(|input| input.device == now) {
                    continue;
                }
                // The old one goes first (a device opened twice may refuse).
                self.open[i] = None;
                if let Ok(mut input) = Input::open(&self.devices, &kind) {
                    input.resampler = Resampler::new(input.rate, rate);
                    if unsafe { input.client.Start() }.is_ok() {
                        tracing::info!(target: "windows", source = i, rate = input.rate, "recording: sound source open again");
                        self.mic_heard |= i == MIC;
                        self.open[i] = Some(input);
                    }
                }
            }
        }
    }

    fn media_type(set: impl FnOnce(&IMFMediaType) -> windows::core::Result<()>) -> windows::core::Result<IMFMediaType> {
        let t = unsafe { MFCreateMediaType()? };
        set(&t)?;
        Ok(t)
    }

    /// The sink writer, its video stream and (when it could be added) its
    /// sound stream: 16-bit stereo PCM at `audio_rate` in, AAC out.
    fn writer(
        path: &std::path::Path,
        manager: &IMFDXGIDeviceManager,
        w: u32,
        h: u32,
        audio_rate: Option<u32>,
    ) -> Result<(IMFSinkWriter, u32, Option<u32>), String> {
        unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 3).map_err(err("encoder"))?;
            let attrs = attrs.ok_or("encoder")?;
            attrs
                .SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)
                .map_err(err("encoder"))?;
            attrs
                .SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, manager)
                .map_err(err("encoder"))?;
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, &attrs).map_err(err("encoder"))?;
            let video = |t: &IMFMediaType| -> windows::core::Result<()> {
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, pack(w, h))?;
                t.SetUINT64(&MF_MT_FRAME_RATE, pack(rec::FPS, 1))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))
            };
            let out = media_type(|t| {
                video(t)?;
                t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
                t.SetUINT32(&MF_MT_AVG_BITRATE, rec::bitrate(w, h, rec::FPS))
            })
            .map_err(err("encoder"))?;
            let stream = writer.AddStream(&out).map_err(err("encoder"))?;
            // The frames are BGRA textures, rows top-down (a positive stride).
            let input = |sub| {
                media_type(|t| {
                    video(t)?;
                    t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                    t.SetUINT32(&MF_MT_DEFAULT_STRIDE, w * 4)
                })
            };
            let set = |sub| -> windows::core::Result<()> { writer.SetInputMediaType(stream, &input(sub)?, None) };
            set(&MFVideoFormat_ARGB32)
                .or_else(|_| set(&MFVideoFormat_RGB32))
                .map_err(err("encoder"))?;
            let sound = audio_rate.and_then(|rate| {
                let added = (|| -> windows::core::Result<u32> {
                    let pcm = |t: &IMFMediaType| -> windows::core::Result<()> {
                        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
                        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)
                    };
                    let out = media_type(|t| {
                        pcm(t)?;
                        t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
                        t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, AAC_BYTES_PER_SEC)
                    })?;
                    let s = writer.AddStream(&out)?;
                    let input = media_type(|t| {
                        pcm(t)?;
                        t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
                        t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                        t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * 4)?;
                        t.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)
                    })?;
                    writer.SetInputMediaType(s, &input, None)?;
                    Ok(s)
                })();
                added
                    .map_err(|e| tracing::info!(target: "windows", %e, "recording: no sound stream"))
                    .ok()
            });
            writer.BeginWriting().map_err(err("encoder"))?;
            Ok((writer, stream, sound))
        }
    }

    fn texture(device: &ID3D11Device, w: u32, h: u32) -> windows::core::Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut t = None;
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut t))? };
        t.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))
    }

    fn video_sample(
        tex: &ID3D11Texture2D,
        time: u64,
        duration: u64,
    ) -> windows::core::Result<windows::Win32::Media::MediaFoundation::IMFSample> {
        unsafe {
            let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, tex, 0, false)?;
            if let Ok(b2) = buffer.cast::<IMF2DBuffer>() {
                buffer.SetCurrentLength(b2.GetContiguousLength()?)?;
            }
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time as i64)?;
            sample.SetSampleDuration(duration as i64)?;
            Ok(sample)
        }
    }

    fn audio_sample(
        pcm: &[i16],
        time: u64,
        duration: u64,
    ) -> windows::core::Result<windows::Win32::Media::MediaFoundation::IMFSample> {
        unsafe {
            let bytes = pcm.len() * 2;
            let buffer = MFCreateMemoryBuffer(bytes as u32)?;
            let mut ptr = std::ptr::null_mut();
            buffer.Lock(&mut ptr, None, None)?;
            std::ptr::copy_nonoverlapping(pcm.as_ptr() as *const u8, ptr, bytes);
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time as i64)?;
            sample.SetSampleDuration(duration as i64)?;
            Ok(sample)
        }
    }

    /// The mixed sound from where the track is up to `upto`, written.
    fn write_sound(writer: &IMFSinkWriter, stream: u32, mixer: &mut Mixer, upto: u64, last: bool) {
        let rate = u64::from(mixer.rate());
        let from = mixer.written();
        let pcm = if last { mixer.finish(upto) } else { mixer.take(upto) };
        if pcm.is_empty() {
            return;
        }
        let frames = (pcm.len() / mix::CHANNELS) as u64;
        let at = from * rec::TICKS_PER_SEC / rate;
        let dur = (from + frames) * rec::TICKS_PER_SEC / rate - at;
        if let Err(e) = audio_sample(&mix::to_i16(&pcm), at, dur).and_then(|s| unsafe { writer.WriteSample(stream, &s) }) {
            tracing::debug!(target: "windows", %e, "recording: sound lost");
        }
    }

    /// Sets everything up, says so on `ready`, then records until told to stop.
    pub fn run(job: Job, ready: SyncSender<Result<(), String>>) -> Result<Finished, String> {
        // SAFETY: COM and Media Foundation for this thread, released at its end.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let mf = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.is_ok();
        let result = record(&job, &ready);
        if let Err(e) = &result {
            // Said once: either the start failed (the caller waits for that)
            // or it failed later (the caller asks `stop`).
            let _ = ready.try_send(Err(e.clone()));
            let _ = std::fs::remove_file(&job.path);
        }
        job.ended.store(true, Ordering::Relaxed);
        unsafe {
            if mf {
                let _ = MFShutdown();
            }
            if com {
                CoUninitialize();
            }
        }
        result
    }

    fn record(job: &Job, ready: &SyncSender<Result<(), String>>) -> Result<Finished, String> {
        if !available() {
            return Err("unsupported".into());
        }
        unsafe {
            // The device the capture and the encoder share.
            let (mut device, mut context): (Option<ID3D11Device>, Option<ID3D11DeviceContext>) = (None, None);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(err("capture"))?;
            let (device, context) = (device.ok_or("capture")?, context.ok_or("capture")?);
            // The encoder uses it from its own threads.
            if let Ok(mt) = device.cast::<ID3D11Multithread>() {
                let _ = mt.SetMultithreadProtected(true);
            }
            let dxgi: IDXGIDevice = device.cast().map_err(err("capture"))?;
            let d3d: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)
                .and_then(|i| i.cast())
                .map_err(err("capture"))?;

            // The monitor the drop is on.
            let monitor = MonitorFromWindow(HWND(job.window as *mut _), MONITOR_DEFAULTTONEAREST);
            let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().map_err(err("capture"))?;
            let item: GraphicsCaptureItem = interop.CreateForMonitor(monitor).map_err(err("capture"))?;
            let size = item.Size().map_err(err("capture"))?;
            let (w, h) = (rec::even(size.Width.max(2) as u32), rec::even(size.Height.max(2) as u32));
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&d3d, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)
                .map_err(err("capture"))?;
            let session = pool.CreateCaptureSession(&item).map_err(err("capture"))?;
            // Windows 11: no yellow frame round the screen; the pointer in it.
            let _ = session.SetIsBorderRequired(false);
            let _ = session.SetIsCursorCaptureEnabled(true);

            let (mut token, mut manager) = (0u32, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager).map_err(err("encoder"))?;
            let manager = manager.ok_or("encoder")?;
            manager.ResetDevice(&device, token).map_err(err("encoder"))?;
            let wants_sound = job.sound.system || job.sound.mic.is_some();
            let mut sources = if wants_sound { Sources::new(&job.sound) } else { None };
            let mic_error = match &sources {
                Some(s) => s.mic_error.clone(),
                None if job.sound.mic.is_some() => Some("audio".to_string()),
                None => None,
            };
            let rate = sources.as_mut().map(Sources::track_rate);
            let (writer, vstream, astream) = writer(&job.path, &manager, w, h, rate)?;
            let mut sources = sources.filter(|_| astream.is_some());
            let mut mixer = Mixer::new(rate.unwrap_or(48_000), 2);
            let ring: Vec<ID3D11Texture2D> = (0..RING)
                .map(|_| texture(&device, w, h))
                .collect::<windows::core::Result<_>>()
                .map_err(err("capture"))?;

            session.StartCapture().map_err(err("capture"))?;
            let start = Instant::now();
            let start_qpc = qpc_ticks();
            if let Some(s) = &sources {
                s.start();
            }
            let _ = ready.try_send(Ok(()));
            tracing::info!(
                target: "windows",
                w,
                h,
                audio = sources.is_some(),
                mic = sources.as_ref().is_some_and(|s| s.open[MIC].is_some()),
                mic_error = mic_error.as_deref().unwrap_or(""),
                "recording the screen"
            );

            let frame_len = rec::frame_time(1, rec::FPS);
            let (mut slot, mut have, mut next_frame, mut written) = (0usize, false, 0u64, 0u64);
            let mut last_check = Instant::now();
            let dir = job.path.parent().map(std::path::Path::to_path_buf);
            let mut failure: Option<String> = None;
            let mut content = size;
            let write_every = mix::frames_in_ms(WRITE_MS, mixer.rate());
            while !job.stop.load(Ordering::Relaxed) {
                let now = start.elapsed().as_nanos() as u64 / 100;
                // The newest frame Windows has (only when something changed).
                let mut latest = None;
                while let Ok(f) = pool.TryGetNextFrame() {
                    latest = Some(f);
                }
                if let Some(frame) = latest {
                    let copied = (|| -> windows::core::Result<()> {
                        let cs = frame.ContentSize()?;
                        let surface = frame.Surface()?;
                        let access: IDirect3DDxgiInterfaceAccess = surface.cast()?;
                        let src: ID3D11Texture2D = access.GetInterface()?;
                        let next = (slot + 1) % RING;
                        let region = D3D11_BOX {
                            left: 0,
                            top: 0,
                            front: 0,
                            right: w.min(cs.Width.max(0) as u32),
                            bottom: h.min(cs.Height.max(0) as u32),
                            back: 1,
                        };
                        context.CopySubresourceRegion(&ring[next], 0, 0, 0, 0, &src, 0, Some(&region));
                        slot = next;
                        if cs.Width != content.Width || cs.Height != content.Height {
                            // The resolution changed: frames of the new size
                            // from now on (the video keeps its own).
                            content = cs;
                            pool.Recreate(&d3d, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, cs)?;
                        }
                        Ok(())
                    })();
                    match copied {
                        Ok(()) => have = true,
                        Err(e) => tracing::debug!(target: "windows", %e, "recording: a frame lost"),
                    }
                }
                // The frame due now (behind: skip to it rather than drift).
                let due = rec::frame_at(now, rec::FPS);
                if have && due >= next_frame {
                    let s = video_sample(&ring[slot], rec::frame_time(due, rec::FPS), frame_len)
                        .and_then(|s| writer.WriteSample(vstream, &s));
                    if let Err(e) = s {
                        failure = Some(err("encoder")(e));
                        break;
                    }
                    next_frame = due + 1;
                    written += 1;
                }
                // The sound that arrived, placed and mixed; silence where a
                // source sent nothing (nothing playing, a device lost).
                if let (Some(s), Some(a)) = (&mut sources, astream) {
                    s.read(&mut mixer, start_qpc);
                    s.look_again(mixer.rate());
                    let clock = mix::frame_of(qpc_ticks() - start_qpc, mixer.rate()).max(0) as u64;
                    let upto = mixer.ready(clock);
                    if upto >= mixer.written() + write_every {
                        write_sound(&writer, a, &mut mixer, upto, false);
                    }
                }
                // Too long, or the disk filling up: it stops by itself.
                if last_check.elapsed() >= Duration::from_secs(1) {
                    last_check = Instant::now();
                    let free = dir.as_deref().and_then(crate::folders::free_bytes);
                    if let Some(why) = rec::must_stop(start.elapsed().as_millis() as u64, free) {
                        tracing::info!(target: "windows", ?why, "recording stops by itself");
                        job.why.lock().get_or_insert(why);
                        job.ended.store(true, Ordering::Relaxed);
                        break;
                    }
                }
                // Until the next frame is due, at most 5 ms (the sound).
                let wait = rec::frame_time(next_frame, rec::FPS).saturating_sub(start.elapsed().as_nanos() as u64 / 100);
                std::thread::sleep(Duration::from_nanos((wait * 100).clamp(1_000_000, 5_000_000)));
            }
            let duration_ms = start.elapsed().as_millis() as u64;
            let _ = session.Close();
            let _ = pool.Close();
            // The last of the sound, up to the end of the picture.
            let mic = sources.as_ref().is_some_and(|s| s.mic_heard);
            if let (Some(s), Some(a)) = (&mut sources, astream) {
                s.read(&mut mixer, start_qpc);
                let end = mix::frame_of(start.elapsed().as_nanos() as i64 / 100, mixer.rate()).max(0) as u64;
                write_sound(&writer, a, &mut mixer, end, true);
            }
            let audio = sources.is_some();
            drop(sources);
            if let Some(f) = failure {
                return Err(f);
            }
            if written == 0 {
                return Err("nothing".into());
            }
            writer.Finalize().map_err(err("encoder"))?;
            let why = job.why.lock().unwrap_or(StopWhy::Asked);
            Ok(Finished {
                path: job.path.clone(),
                duration_ms,
                width: w,
                height: h,
                audio,
                mic,
                mic_error,
                why,
            })
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::SyncSender;
    use std::sync::Arc;

    use astra_core::recording::StopWhy;
    use parking_lot::Mutex;

    use super::{Finished, Sound};
    use crate::RawWindow;

    #[allow(dead_code)]
    pub struct Job {
        pub window: RawWindow,
        pub path: PathBuf,
        pub sound: Sound,
        pub stop: Arc<AtomicBool>,
        pub ended: Arc<AtomicBool>,
        pub why: Arc<Mutex<Option<StopWhy>>>,
    }

    pub fn available() -> bool {
        false
    }

    pub fn run(_job: Job, ready: SyncSender<Result<(), String>>) -> Result<Finished, String> {
        let _ = ready.try_send(Err("unsupported".into()));
        Err("unsupported".into())
    }
}

#[cfg(test)]
mod tests {
    #[cfg(not(windows))]
    #[test]
    fn it_is_not_offered_where_it_cannot_record() {
        assert!(!super::available());
        let dir = std::env::temp_dir();
        assert_eq!(
            super::start(0, &dir.join("astra-x.mp4"), super::Sound::default())
                .err()
                .as_deref(),
            Some("unsupported")
        );
    }
}
