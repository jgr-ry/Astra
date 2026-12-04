//! Recording the screen to an MP4 (H.264 video, AAC sound): the monitor
//! the drop is on, at its own resolution, 30 frames a second, with what the
//! PC plays when that can be heard.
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
//!   encoder otherwise) and writes the MP4. The PC's sound comes from WASAPI
//!   loopback (what the default output plays), converted to 16-bit stereo for
//!   the AAC encoder. Everything ships with Windows: no ffmpeg, no download.
//!
//! One thread does it all (capture, sound, encoding), so nothing here ever
//! runs on the UI thread and every COM object lives and dies on that thread.
//! A frame repeats when the screen does not change (Windows only sends one
//! when something moved); a recording that falls behind skips frames rather
//! than drifting. Sound that cannot be set up (an output in a rate AAC does
//! not take, no output at all) leaves a silent recording, never none. The
//! pure parts (state, limits, rates, sound conversion) are in astra-core
//! `recording`.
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
    /// The PC's sound is in it.
    pub audio: bool,
    /// Why it ended.
    pub why: StopWhy,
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
/// does not exist yet), with the PC's sound when `audio`. Returns once the
/// capture runs (or why it cannot: "unsupported", "capture", "encoder").
/// Blocks for a moment: call off the UI thread.
pub fn start(window: RawWindow, path: &Path, audio: bool) -> Result<Recording, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let ended = Arc::new(AtomicBool::new(false));
    let why = Arc::new(Mutex::new(None));
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    let job = imp::Job {
        window,
        path: path.to_path_buf(),
        audio,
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

    use astra_core::recording::{self as rec, StopWhy};
    use parking_lot::Mutex;
    use windows::core::{Interface, HSTRING};
    use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
    use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
    use windows::Graphics::DirectX::DirectXPixelFormat;
    use windows::Win32::Foundation::{HMODULE, HWND};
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
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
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
    use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
    use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

    use super::Finished;
    use crate::RawWindow;

    /// Textures the frames are copied into, in turn: the encoder may still
    /// be reading the last few while the next one is copied.
    const RING: usize = 6;
    /// AAC at 192 kbit/s.
    const AAC_BYTES_PER_SEC: u32 = 24_000;
    /// How far the sound may lag the clock (nothing playing: loopback sends
    /// nothing) before silence fills the gap.
    const SILENCE_AFTER: u64 = 2_000_000;
    /// What is kept back of that gap (packets still on their way).
    const SILENCE_KEEP: u64 = 600_000;
    /// Sound arriving this far behind the clock (after a silence) is moved
    /// to its place with silence before it.
    const SILENCE_STEP: u64 = 1_000_000;

    pub struct Job {
        pub window: RawWindow,
        pub path: PathBuf,
        pub audio: bool,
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

    /// The PC's sound as it plays (WASAPI loopback on the default output).
    struct Loopback {
        client: IAudioClient,
        capture: IAudioCaptureClient,
        rate: u32,
        channels: usize,
        float: bool,
        block: usize,
    }

    impl Loopback {
        fn open() -> Result<Loopback, String> {
            unsafe {
                let devices: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(err("audio"))?;
                let device = devices.GetDefaultAudioEndpoint(eRender, eConsole).map_err(err("audio"))?;
                let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(err("audio"))?;
                let format = client.GetMixFormat().map_err(err("audio"))?;
                let f: WAVEFORMATEX = std::ptr::read_unaligned(format);
                // IEEE float, or EXTENSIBLE whose sub-format says float (its
                // first field, 24 bytes in).
                let sub = if f.wFormatTag == 0xFFFE && f.cbSize >= 22 {
                    std::ptr::read_unaligned((format as *const u8).add(24) as *const u32)
                } else {
                    u32::from(f.wFormatTag)
                };
                let bits = f.wBitsPerSample;
                let float = sub == 3 && bits == 32;
                let pcm16 = sub == 1 && bits == 16;
                let (rate, channels, block) = (f.nSamplesPerSec, usize::from(f.nChannels), usize::from(f.nBlockAlign));
                let init = if (float || pcm16) && rec::aac_rate(rate) && channels > 0 {
                    // A second of buffer: the loop reads it every few milliseconds.
                    client
                        .Initialize(
                            AUDCLNT_SHAREMODE_SHARED,
                            AUDCLNT_STREAMFLAGS_LOOPBACK,
                            10_000_000,
                            0,
                            format,
                            None,
                        )
                        .map_err(err("audio"))
                } else {
                    tracing::info!(target: "windows", rate, channels, bits, "recording: the output's format is not taken; no sound");
                    Err("audio".to_string())
                };
                CoTaskMemFree(Some(format as *const _));
                init?;
                let capture: IAudioCaptureClient = client.GetService().map_err(err("audio"))?;
                Ok(Loopback {
                    client,
                    capture,
                    rate,
                    channels,
                    float,
                    block,
                })
            }
        }

        /// Whatever arrived since the last call, as 16-bit stereo.
        fn read(&self) -> Vec<i16> {
            let mut out = Vec::new();
            unsafe {
                while let Ok(n) = self.capture.GetNextPacketSize() {
                    if n == 0 {
                        break;
                    }
                    let mut data = std::ptr::null_mut();
                    let (mut frames, mut flags) = (0u32, 0u32);
                    if self
                        .capture
                        .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                        .is_err()
                    {
                        break;
                    }
                    let len = frames as usize * self.block;
                    if flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data.is_null() {
                        out.extend(std::iter::repeat_n(0i16, frames as usize * 2));
                    } else if self.float {
                        let samples = std::slice::from_raw_parts(data as *const f32, len / 4);
                        out.extend(rec::float_to_stereo_i16(samples, self.channels));
                    } else {
                        let samples = std::slice::from_raw_parts(data as *const i16, len / 2);
                        out.extend(rec::i16_to_stereo(samples, self.channels));
                    }
                    let _ = self.capture.ReleaseBuffer(frames);
                }
            }
            out
        }
    }

    fn media_type(set: impl FnOnce(&IMFMediaType) -> windows::core::Result<()>) -> windows::core::Result<IMFMediaType> {
        let t = unsafe { MFCreateMediaType()? };
        set(&t)?;
        Ok(t)
    }

    /// The sink writer, its video stream and (when it could be added) its sound stream.
    fn writer(
        path: &std::path::Path,
        manager: &IMFDXGIDeviceManager,
        w: u32,
        h: u32,
        audio: Option<&Loopback>,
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
            let sound = audio.and_then(|a| {
                let added = (|| -> windows::core::Result<u32> {
                    let pcm = |t: &IMFMediaType| -> windows::core::Result<()> {
                        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, a.rate)?;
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
                        t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, a.rate * 4)?;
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
            let loopback = if job.audio { Loopback::open().ok() } else { None };
            let (writer, vstream, astream) = writer(&job.path, &manager, w, h, loopback.as_ref())?;
            let loopback = loopback.filter(|_| astream.is_some());
            let ring: Vec<ID3D11Texture2D> = (0..RING)
                .map(|_| texture(&device, w, h))
                .collect::<windows::core::Result<_>>()
                .map_err(err("capture"))?;

            session.StartCapture().map_err(err("capture"))?;
            if let Some(l) = &loopback {
                let _ = l.client.Start();
            }
            let start = Instant::now();
            let _ = ready.try_send(Ok(()));
            tracing::info!(target: "windows", w, h, audio = loopback.is_some(), "recording the screen");

            let frame_len = rec::frame_time(1, rec::FPS);
            let (mut slot, mut have, mut next_frame, mut written) = (0usize, false, 0u64, 0u64);
            let mut audio_frames = 0u64;
            let mut last_check = Instant::now();
            let dir = job.path.parent().map(std::path::Path::to_path_buf);
            let mut failure: Option<String> = None;
            let mut content = size;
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
                // The sound that arrived, and silence while nothing plays.
                if let (Some(l), Some(a)) = (&loopback, astream) {
                    let mut pcm = l.read();
                    let at = audio_frames * rec::TICKS_PER_SEC / u64::from(l.rate);
                    if pcm.is_empty() && now > at + SILENCE_AFTER {
                        let gap = (now - SILENCE_KEEP - at) * u64::from(l.rate) / rec::TICKS_PER_SEC;
                        pcm = vec![0; gap as usize * 2];
                    }
                    if !pcm.is_empty() {
                        // Sound again after a silence the fill did not quite
                        // cover: silence up to where this packet began, so it
                        // stays in step with the picture.
                        let len = pcm.len() as u64 / 2 * rec::TICKS_PER_SEC / u64::from(l.rate);
                        let lag = now.saturating_sub(at + len);
                        if lag > SILENCE_STEP {
                            let gap = lag * u64::from(l.rate) / rec::TICKS_PER_SEC;
                            let mut padded = vec![0; gap as usize * 2];
                            padded.extend_from_slice(&pcm);
                            pcm = padded;
                        }
                        let frames = pcm.len() as u64 / 2;
                        let dur = frames * rec::TICKS_PER_SEC / u64::from(l.rate);
                        if let Err(e) = audio_sample(&pcm, at, dur).and_then(|s| writer.WriteSample(a, &s)) {
                            tracing::debug!(target: "windows", %e, "recording: sound lost");
                        }
                        audio_frames += frames;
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
            if let Some(l) = &loopback {
                let _ = l.client.Stop();
            }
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
                audio: loopback.is_some(),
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

    use super::Finished;
    use crate::RawWindow;

    #[allow(dead_code)]
    pub struct Job {
        pub window: RawWindow,
        pub path: PathBuf,
        pub audio: bool,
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
            super::start(0, &dir.join("astra-x.mp4"), false).err().as_deref(),
            Some("unsupported")
        );
    }
}
