//! Cross-platform desktop audio playback engine with zero external audio-crate dependencies.
//!
//! - **Linux:** Dynamically loads `libpulse-simple.so.0` (PulseAudio / PipeWire-Pulse) at
//!   runtime, falling back to `libasound.so.2` (ALSA) — no `-dev` headers or `pkg-config` needed.
//! - **Windows:** Uses native `winmm.dll` (`waveOut*`) multi-buffered PCM playback (MSVC & GNU).
//! - **macOS:** Uses Apple's native `AudioToolbox.framework` (`AudioQueue*`) PCM playback.
//! - **Headless / Disabled:** Gracefully degrades to a silent no-op engine when no audio server
//!   is available or when `BRICKWALL_DISABLE_AUDIO=1` is set.

use std::sync::Arc;
use std::sync::mpsc::{self, Sender};

use crate::audio::mixer::{AUDIO_CHANNELS, AUDIO_SAMPLE_RATE, AudioMixer};
use crate::audio::synth::SoundBank;
use crate::audio::{AudioEvent, AudioSettings};
use crate::game::GamePhase;

/// Environment variable that forces silent no-op audio (useful for headless CI or automated runs).
pub const AUDIO_DISABLE_ENV: &str = "BRICKWALL_DISABLE_AUDIO";

/// Frames rendered per mixer chunk (~23.2 ms at 44.1 kHz — responsive arcade latency without underruns).
const AUDIO_CHUNK_FRAMES: usize = 1024;
const AUDIO_CHUNK_SAMPLES: usize = AUDIO_CHUNK_FRAMES * AUDIO_CHANNELS as usize;

/// Active platform audio backend selected at startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioBackendKind {
    LinuxPulseSimple,
    LinuxAlsa,
    WindowsWaveOut,
    MacOsAudioQueue,
    Silent,
}

impl AudioBackendKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LinuxPulseSimple => "linux-pulse-simple",
            Self::LinuxAlsa => "linux-alsa",
            Self::WindowsWaveOut => "windows-waveout",
            Self::MacOsAudioQueue => "macos-audioqueue",
            Self::Silent => "silent",
        }
    }
}

enum AudioCommand {
    Play(AudioEvent),
    UpdateSettings {
        settings: AudioSettings,
        phase: GamePhase,
    },
    Shutdown,
}

/// Parses an environment variable value for `BRICKWALL_DISABLE_AUDIO`.
pub fn is_audio_disabled_value(raw: Option<&str>) -> bool {
    raw.is_some_and(|v| {
        let trimmed = v.trim();
        trimmed == "1"
            || trimmed.eq_ignore_ascii_case("true")
            || trimmed.eq_ignore_ascii_case("yes")
            || trimmed.eq_ignore_ascii_case("on")
    })
}

/// Non-blocking desktop audio engine facade owned by the main application loop.
pub struct AudioEngine {
    backend: AudioBackendKind,
    sender: Option<Sender<AudioCommand>>,
    handle: Option<BackendHandle>,
}

impl AudioEngine {
    /// Initializes the procedural [`SoundBank`] and starts the best available desktop audio backend.
    ///
    /// Never panics if no audio hardware/daemon is present; falls back cleanly to [`AudioBackendKind::Silent`].
    pub fn start(initial_settings: AudioSettings, initial_phase: GamePhase) -> Self {
        if is_audio_disabled_value(std::env::var(AUDIO_DISABLE_ENV).ok().as_deref()) {
            return Self::start_silent();
        }
        let bank = Arc::new(SoundBank::generate());
        Self::start_with_bank(bank, initial_settings, initial_phase)
    }

    /// Starts the desktop audio engine using a caller-supplied [`SoundBank`].
    pub fn start_with_bank(
        bank: Arc<SoundBank>,
        initial_settings: AudioSettings,
        initial_phase: GamePhase,
    ) -> Self {
        let mixer = AudioMixer::new(bank, initial_settings, initial_phase);
        let (tx, rx) = mpsc::channel::<AudioCommand>();
        match start_platform_backend(mixer, rx) {
            Some((backend, handle)) => Self {
                backend,
                sender: Some(tx),
                handle: Some(handle),
            },
            None => Self::start_silent(),
        }
    }

    /// Creates a guaranteed silent no-op engine (ideal for headless tests and `BRICKWALL_DISABLE_AUDIO=1`).
    pub fn start_silent() -> Self {
        Self {
            backend: AudioBackendKind::Silent,
            sender: None,
            handle: None,
        }
    }

    pub const fn backend_kind(&self) -> AudioBackendKind {
        self.backend
    }

    pub const fn backend_name(&self) -> &'static str {
        self.backend.as_str()
    }

    pub const fn is_hardware_active(&self) -> bool {
        !matches!(self.backend, AudioBackendKind::Silent)
    }

    /// Queues a single arcade sound event for immediate playback.
    pub fn push_event(&self, event: AudioEvent) {
        if let Some(tx) = &self.sender {
            let _ = tx.send(AudioCommand::Play(event));
        }
    }

    /// Queues a batch of arcade sound events in FIFO order.
    pub fn push_events(&self, events: impl IntoIterator<Item = AudioEvent>) {
        if let Some(tx) = &self.sender {
            for event in events {
                if tx.send(AudioCommand::Play(event)).is_err() {
                    break;
                }
            }
        }
    }

    /// Synchronizes mute/volume/BGM toggles and the active [`GamePhase`] with the mixer thread.
    pub fn sync_settings(&self, settings: AudioSettings, phase: GamePhase) {
        if let Some(tx) = &self.sender {
            let _ = tx.send(AudioCommand::UpdateSettings { settings, phase });
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        if let Some(tx) = self.sender.take() {
            let _ = tx.send(AudioCommand::Shutdown);
        }
        if let Some(handle) = self.handle.take() {
            handle.shutdown();
        }
    }
}

fn drain_commands(mixer: &mut AudioMixer, rx: &mpsc::Receiver<AudioCommand>) -> bool {
    loop {
        match rx.try_recv() {
            Ok(AudioCommand::Play(ev)) => mixer.trigger_event(ev),
            Ok(AudioCommand::UpdateSettings { settings, phase }) => {
                mixer.update_settings(settings, phase);
            }
            Ok(AudioCommand::Shutdown) | Err(mpsc::TryRecvError::Disconnected) => return false,
            Err(mpsc::TryRecvError::Empty) => return true,
        }
    }
}

// ============================================================================
// Linux backend: runtime dlopen of libpulse-simple.so.0 -> libasound.so.2
// ============================================================================

#[cfg(target_os = "linux")]
struct BackendHandle {
    thread: Option<std::thread::JoinHandle<()>>,
}

#[cfg(target_os = "linux")]
impl BackendHandle {
    fn shutdown(mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(target_os = "linux")]
fn start_platform_backend(
    mixer: AudioMixer,
    rx: mpsc::Receiver<AudioCommand>,
) -> Option<(AudioBackendKind, BackendHandle)> {
    use std::sync::mpsc as sync_mpsc;

    let (ready_tx, ready_rx) = sync_mpsc::sync_channel::<Option<AudioBackendKind>>(1);
    let builder = std::thread::Builder::new().name("brickwall-audio".to_string());
    let thread = builder
        .spawn(move || {
            linux_audio::run_audio_thread(mixer, rx, ready_tx);
        })
        .ok()?;

    match ready_rx.recv() {
        Ok(Some(kind)) => Some((
            kind,
            BackendHandle {
                thread: Some(thread),
            },
        )),
        _ => {
            let _ = thread.join();
            None
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_audio {
    use std::ffi::{CStr, c_char, c_int, c_long, c_uint, c_ulong, c_void};
    use std::ptr;
    use std::sync::mpsc::{Receiver, SyncSender};

    use super::{
        AUDIO_CHANNELS, AUDIO_CHUNK_FRAMES, AUDIO_CHUNK_SAMPLES, AUDIO_SAMPLE_RATE,
        AudioBackendKind, AudioCommand, AudioMixer, drain_commands,
    };

    const RTLD_NOW: c_int = 2;

    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
    }

    struct DynLib {
        handle: *mut c_void,
    }

    impl DynLib {
        unsafe fn open(soname: &CStr) -> Option<Self> {
            let handle = unsafe { dlopen(soname.as_ptr(), RTLD_NOW) };
            if handle.is_null() {
                None
            } else {
                Some(Self { handle })
            }
        }

        unsafe fn sym(&self, name: &CStr) -> Option<*mut c_void> {
            let ptr = unsafe { dlsym(self.handle, name.as_ptr()) };
            if ptr.is_null() { None } else { Some(ptr) }
        }
    }

    impl Drop for DynLib {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe {
                    dlclose(self.handle);
                }
            }
        }
    }

    // --- PulseAudio Simple API ---

    const PA_STREAM_PLAYBACK: c_int = 1;
    const PA_SAMPLE_S16LE: c_int = 3;

    #[repr(C)]
    struct PaSampleSpec {
        format: c_int,
        rate: u32,
        channels: u8,
    }

    #[repr(C)]
    struct PaBufferAttr {
        maxlength: u32,
        tlength: u32,
        prebuf: u32,
        minreq: u32,
        fragsize: u32,
    }

    type PaSimpleNewFn = unsafe extern "C" fn(
        server: *const c_char,
        name: *const c_char,
        dir: c_int,
        dev: *const c_char,
        stream_name: *const c_char,
        ss: *const PaSampleSpec,
        map: *const c_void,
        attr: *const PaBufferAttr,
        error: *mut c_int,
    ) -> *mut c_void;
    type PaSimpleWriteFn = unsafe extern "C" fn(
        s: *mut c_void,
        data: *const c_void,
        bytes: usize,
        error: *mut c_int,
    ) -> c_int;
    type PaSimpleFlushFn = unsafe extern "C" fn(s: *mut c_void, error: *mut c_int) -> c_int;
    type PaSimpleFreeFn = unsafe extern "C" fn(s: *mut c_void);

    struct PulseSimpleDevice {
        _lib: DynLib,
        stream: *mut c_void,
        write_fn: PaSimpleWriteFn,
        flush_fn: Option<PaSimpleFlushFn>,
        free_fn: PaSimpleFreeFn,
    }

    impl PulseSimpleDevice {
        fn open() -> Option<Self> {
            unsafe {
                let lib = DynLib::open(c"libpulse-simple.so.0")?;
                let new_fn: PaSimpleNewFn = std::mem::transmute(lib.sym(c"pa_simple_new")?);
                let write_fn: PaSimpleWriteFn = std::mem::transmute(lib.sym(c"pa_simple_write")?);
                let flush_fn: Option<PaSimpleFlushFn> =
                    lib.sym(c"pa_simple_flush").map(|p| std::mem::transmute(p));
                let free_fn: PaSimpleFreeFn = std::mem::transmute(lib.sym(c"pa_simple_free")?);

                let spec = PaSampleSpec {
                    format: PA_SAMPLE_S16LE,
                    rate: AUDIO_SAMPLE_RATE,
                    channels: AUDIO_CHANNELS as u8,
                };
                // Target ~2 chunks (~46 ms) buffer for responsive SFX with zero crackle.
                let bytes_per_chunk = (AUDIO_CHUNK_SAMPLES * std::mem::size_of::<i16>()) as u32;
                let attr = PaBufferAttr {
                    maxlength: u32::MAX,
                    tlength: bytes_per_chunk * 2,
                    prebuf: u32::MAX,
                    minreq: u32::MAX,
                    fragsize: u32::MAX,
                };
                let mut err: c_int = 0;
                let stream = new_fn(
                    ptr::null(),
                    c"Brickwall Game".as_ptr(),
                    PA_STREAM_PLAYBACK,
                    ptr::null(),
                    c"Arcade Audio".as_ptr(),
                    &spec,
                    ptr::null(),
                    &attr,
                    &mut err,
                );
                if stream.is_null() {
                    return None;
                }
                Some(Self {
                    _lib: lib,
                    stream,
                    write_fn,
                    flush_fn,
                    free_fn,
                })
            }
        }

        fn write_pcm(&mut self, samples: &[i16]) -> bool {
            let mut err: c_int = 0;
            let rc = unsafe {
                (self.write_fn)(
                    self.stream,
                    samples.as_ptr() as *const c_void,
                    std::mem::size_of_val(samples),
                    &mut err,
                )
            };
            rc >= 0
        }
    }

    impl Drop for PulseSimpleDevice {
        fn drop(&mut self) {
            unsafe {
                if let Some(flush) = self.flush_fn {
                    let mut err: c_int = 0;
                    let _ = flush(self.stream, &mut err);
                }
                (self.free_fn)(self.stream);
            }
        }
    }

    // --- ALSA PCM fallback ---

    const SND_PCM_STREAM_PLAYBACK: c_int = 0;
    const SND_PCM_FORMAT_S16_LE: c_int = 2;
    const SND_PCM_ACCESS_RW_INTERLEAVED: c_int = 3;

    type SndPcmOpenFn = unsafe extern "C" fn(
        pcmp: *mut *mut c_void,
        name: *const c_char,
        stream: c_int,
        mode: c_int,
    ) -> c_int;
    type SndPcmSetParamsFn = unsafe extern "C" fn(
        pcm: *mut c_void,
        format: c_int,
        access: c_int,
        channels: c_uint,
        rate: c_uint,
        soft_resample: c_int,
        latency: c_uint,
    ) -> c_int;
    type SndPcmWriteiFn = unsafe extern "C" fn(
        pcm: *mut c_void,
        buffer: *const c_void,
        size: c_ulong,
    ) -> c_long;
    type SndPcmRecoverFn =
        unsafe extern "C" fn(pcm: *mut c_void, err: c_int, silent: c_int) -> c_int;
    type SndPcmDropFn = unsafe extern "C" fn(pcm: *mut c_void) -> c_int;
    type SndPcmCloseFn = unsafe extern "C" fn(pcm: *mut c_void) -> c_int;

    struct AlsaDevice {
        _lib: DynLib,
        pcm: *mut c_void,
        writei_fn: SndPcmWriteiFn,
        recover_fn: SndPcmRecoverFn,
        drop_fn: Option<SndPcmDropFn>,
        close_fn: SndPcmCloseFn,
    }

    impl AlsaDevice {
        fn open() -> Option<Self> {
            unsafe {
                let lib = DynLib::open(c"libasound.so.2")?;
                let open_fn: SndPcmOpenFn = std::mem::transmute(lib.sym(c"snd_pcm_open")?);
                let set_params_fn: SndPcmSetParamsFn =
                    std::mem::transmute(lib.sym(c"snd_pcm_set_params")?);
                let writei_fn: SndPcmWriteiFn = std::mem::transmute(lib.sym(c"snd_pcm_writei")?);
                let recover_fn: SndPcmRecoverFn =
                    std::mem::transmute(lib.sym(c"snd_pcm_recover")?);
                let drop_fn: Option<SndPcmDropFn> =
                    lib.sym(c"snd_pcm_drop").map(|p| std::mem::transmute(p));
                let close_fn: SndPcmCloseFn = std::mem::transmute(lib.sym(c"snd_pcm_close")?);

                let mut pcm: *mut c_void = ptr::null_mut();
                if open_fn(&mut pcm, c"default".as_ptr(), SND_PCM_STREAM_PLAYBACK, 0) < 0
                    || pcm.is_null()
                {
                    return None;
                }
                if set_params_fn(
                    pcm,
                    SND_PCM_FORMAT_S16_LE,
                    SND_PCM_ACCESS_RW_INTERLEAVED,
                    AUDIO_CHANNELS as c_uint,
                    AUDIO_SAMPLE_RATE as c_uint,
                    1,
                    45_000, // 45 ms latency
                ) < 0
                {
                    close_fn(pcm);
                    return None;
                }
                Some(Self {
                    _lib: lib,
                    pcm,
                    writei_fn,
                    recover_fn,
                    drop_fn,
                    close_fn,
                })
            }
        }

        fn write_pcm(&mut self, samples: &[i16]) -> bool {
            let mut offset_frames = 0usize;
            while offset_frames < AUDIO_CHUNK_FRAMES {
                let remaining = AUDIO_CHUNK_FRAMES - offset_frames;
                let ptr = unsafe { samples.as_ptr().add(offset_frames * AUDIO_CHANNELS as usize) };
                let written = unsafe {
                    (self.writei_fn)(self.pcm, ptr as *const c_void, remaining as c_ulong)
                };
                if written < 0 {
                    let rec = unsafe { (self.recover_fn)(self.pcm, written as c_int, 1) };
                    if rec < 0 {
                        return false;
                    }
                } else {
                    offset_frames += written as usize;
                }
            }
            true
        }
    }

    impl Drop for AlsaDevice {
        fn drop(&mut self) {
            unsafe {
                if let Some(drop_fn) = self.drop_fn {
                    let _ = drop_fn(self.pcm);
                }
                (self.close_fn)(self.pcm);
            }
        }
    }

    pub fn run_audio_thread(
        mut mixer: AudioMixer,
        rx: Receiver<AudioCommand>,
        ready_tx: SyncSender<Option<AudioBackendKind>>,
    ) {
        if let Some(mut pulse) = PulseSimpleDevice::open() {
            let _ = ready_tx.send(Some(AudioBackendKind::LinuxPulseSimple));
            let mut pcm = vec![0i16; AUDIO_CHUNK_SAMPLES];
            while drain_commands(&mut mixer, &rx) {
                mixer.render_stereo_i16(&mut pcm);
                if !pulse.write_pcm(&pcm) {
                    break;
                }
            }
            return;
        }

        if let Some(mut alsa) = AlsaDevice::open() {
            let _ = ready_tx.send(Some(AudioBackendKind::LinuxAlsa));
            let mut pcm = vec![0i16; AUDIO_CHUNK_SAMPLES];
            while drain_commands(&mut mixer, &rx) {
                mixer.render_stereo_i16(&mut pcm);
                if !alsa.write_pcm(&pcm) {
                    break;
                }
            }
            return;
        }

        let _ = ready_tx.send(None);
    }
}

// ============================================================================
// Windows backend: native winmm.dll waveOut multi-buffered PCM playback
// ============================================================================

#[cfg(target_os = "windows")]
struct BackendHandle {
    thread: Option<std::thread::JoinHandle<()>>,
}

#[cfg(target_os = "windows")]
impl BackendHandle {
    fn shutdown(mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(target_os = "windows")]
fn start_platform_backend(
    mixer: AudioMixer,
    rx: mpsc::Receiver<AudioCommand>,
) -> Option<(AudioBackendKind, BackendHandle)> {
    use std::sync::mpsc as sync_mpsc;

    let (ready_tx, ready_rx) = sync_mpsc::sync_channel::<Option<AudioBackendKind>>(1);
    let builder = std::thread::Builder::new().name("brickwall-audio".to_string());
    let thread = builder
        .spawn(move || {
            windows_audio::run_audio_thread(mixer, rx, ready_tx);
        })
        .ok()?;

    match ready_rx.recv() {
        Ok(Some(kind)) => Some((
            kind,
            BackendHandle {
                thread: Some(thread),
            },
        )),
        _ => {
            let _ = thread.join();
            None
        }
    }
}

#[cfg(target_os = "windows")]
mod windows_audio {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::mpsc::{Receiver, SyncSender};
    use std::time::Duration;

    use super::{
        AUDIO_CHANNELS, AUDIO_CHUNK_SAMPLES, AUDIO_SAMPLE_RATE, AudioBackendKind, AudioCommand,
        AudioMixer, drain_commands,
    };

    const WAVE_MAPPER: u32 = u32::MAX;
    const WAVE_FORMAT_PCM: u16 = 1;
    const WHDR_DONE: u32 = 0x0000_0001;
    const CALLBACK_NULL: u32 = 0;
    const BUFFER_COUNT: usize = 3;

    #[repr(C)]
    struct WaveFormatEx {
        w_format_tag: u16,
        n_channels: u16,
        n_samples_per_sec: u32,
        n_avg_bytes_per_sec: u32,
        n_block_align: u16,
        w_bits_per_sample: u16,
        cb_size: u16,
    }

    #[repr(C)]
    struct WaveHdr {
        lp_data: *mut u8,
        dw_buffer_length: u32,
        dw_bytes_recorded: u32,
        dw_user: usize,
        dw_flags: u32,
        dw_loops: u32,
        lp_next: *mut WaveHdr,
        reserved: usize,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveOutOpen(
            phwo: *mut *mut c_void,
            u_device_id: u32,
            pwfx: *const WaveFormatEx,
            dw_callback: usize,
            dw_instance: usize,
            fdw_open: u32,
        ) -> u32;
        fn waveOutPrepareHeader(hwo: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveOutUnprepareHeader(hwo: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveOutWrite(hwo: *mut c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveOutReset(hwo: *mut c_void) -> u32;
        fn waveOutClose(hwo: *mut c_void) -> u32;
    }

    pub fn run_audio_thread(
        mut mixer: AudioMixer,
        rx: Receiver<AudioCommand>,
        ready_tx: SyncSender<Option<AudioBackendKind>>,
    ) {
        let block_align = AUDIO_CHANNELS * 2;
        let format = WaveFormatEx {
            w_format_tag: WAVE_FORMAT_PCM,
            n_channels: AUDIO_CHANNELS,
            n_samples_per_sec: AUDIO_SAMPLE_RATE,
            n_avg_bytes_per_sec: AUDIO_SAMPLE_RATE * block_align as u32,
            n_block_align: block_align,
            w_bits_per_sample: 16,
            cb_size: 0,
        };

        let mut handle: *mut c_void = ptr::null_mut();
        let open_rc = unsafe {
            waveOutOpen(
                &mut handle,
                WAVE_MAPPER,
                &format,
                0,
                0,
                CALLBACK_NULL,
            )
        };
        if open_rc != 0 || handle.is_null() {
            let _ = ready_tx.send(None);
            return;
        }

        let _ = ready_tx.send(Some(AudioBackendKind::WindowsWaveOut));

        let byte_len = (AUDIO_CHUNK_SAMPLES * std::mem::size_of::<i16>()) as u32;
        let hdr_size = std::mem::size_of::<WaveHdr>() as u32;
        let mut pcm_buffers: Vec<Box<[i16]>> = (0..BUFFER_COUNT)
            .map(|_| vec![0i16; AUDIO_CHUNK_SAMPLES].into_boxed_slice())
            .collect();
        let mut headers: Vec<Box<WaveHdr>> = pcm_buffers
            .iter_mut()
            .map(|buf| {
                Box::new(WaveHdr {
                    lp_data: buf.as_mut_ptr() as *mut u8,
                    dw_buffer_length: byte_len,
                    dw_bytes_recorded: 0,
                    dw_user: 0,
                    dw_flags: 0,
                    dw_loops: 0,
                    lp_next: ptr::null_mut(),
                    reserved: 0,
                })
            })
            .collect();

        // Prepare and prime all buffers.
        for idx in 0..BUFFER_COUNT {
            mixer.render_stereo_i16(&mut pcm_buffers[idx]);
            unsafe {
                let hdr_ptr: *mut WaveHdr = &mut *headers[idx];
                if waveOutPrepareHeader(handle, hdr_ptr, hdr_size) == 0 {
                    let _ = waveOutWrite(handle, hdr_ptr, hdr_size);
                }
            }
        }

        while drain_commands(&mut mixer, &rx) {
            let mut refilled_any = false;
            for idx in 0..BUFFER_COUNT {
                let flags = unsafe { std::ptr::read_volatile(&headers[idx].dw_flags) };
                if (flags & WHDR_DONE) != 0 {
                    mixer.render_stereo_i16(&mut pcm_buffers[idx]);
                    unsafe {
                        let hdr_ptr: *mut WaveHdr = &mut *headers[idx];
                        let _ = waveOutWrite(handle, hdr_ptr, hdr_size);
                    }
                    refilled_any = true;
                }
            }
            if !refilled_any {
                std::thread::sleep(Duration::from_millis(4));
            }
        }

        unsafe {
            let _ = waveOutReset(handle);
            for hdr in &mut headers {
                let hdr_ptr: *mut WaveHdr = &mut **hdr;
                let _ = waveOutUnprepareHeader(handle, hdr_ptr, hdr_size);
            }
            let _ = waveOutClose(handle);
        }
    }
}

// ============================================================================
// macOS backend: native AudioToolbox.framework AudioQueue output
// ============================================================================

#[cfg(target_os = "macos")]
struct BackendHandle {
    queue: *mut std::ffi::c_void,
    state_ptr: *mut macos_audio::MacAudioState,
}

#[cfg(target_os = "macos")]
unsafe impl Send for BackendHandle {}

#[cfg(target_os = "macos")]
impl BackendHandle {
    fn shutdown(self) {
        macos_audio::shutdown_audio_queue(self.queue, self.state_ptr);
    }
}

#[cfg(target_os = "macos")]
fn start_platform_backend(
    mixer: AudioMixer,
    rx: mpsc::Receiver<AudioCommand>,
) -> Option<(AudioBackendKind, BackendHandle)> {
    macos_audio::start_audio_queue(mixer, rx)
        .map(|handle| (AudioBackendKind::MacOsAudioQueue, handle))
}

#[cfg(target_os = "macos")]
mod macos_audio {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Receiver;

    use super::{
        AUDIO_CHANNELS, AUDIO_CHUNK_SAMPLES, AUDIO_SAMPLE_RATE, AudioCommand, AudioMixer,
        BackendHandle, drain_commands,
    };

    const BUFFER_COUNT: usize = 3;
    const K_AUDIO_FORMAT_LINEAR_PCM: u32 = u32::from_be_bytes(*b"lpcm");
    const K_LINEAR_PCM_FLAG_IS_SIGNED_INT: u32 = 1 << 2;
    const K_LINEAR_PCM_FLAG_IS_PACKED: u32 = 1 << 3;

    #[repr(C)]
    struct AudioStreamBasicDescription {
        m_sample_rate: f64,
        m_format_id: u32,
        m_format_flags: u32,
        m_bytes_per_packet: u32,
        m_frames_per_packet: u32,
        m_bytes_per_frame: u32,
        m_channels_per_frame: u32,
        m_bits_per_channel: u32,
        m_reserved: u32,
    }

    #[repr(C)]
    struct AudioQueueBuffer {
        m_audio_data_bytes_capacity: u32,
        m_audio_data: *mut c_void,
        m_audio_data_byte_size: u32,
        m_user_data: *mut c_void,
        m_packet_description_capacity: u32,
        m_packet_descriptions: *mut c_void,
        m_packet_description_count: u32,
    }

    type AudioQueueOutputCallback = unsafe extern "C" fn(
        in_user_data: *mut c_void,
        in_aq: *mut c_void,
        in_buffer: *mut AudioQueueBuffer,
    );

    #[link(name = "AudioToolbox", kind = "framework")]
    unsafe extern "C" {
        fn AudioQueueNewOutput(
            in_format: *const AudioStreamBasicDescription,
            in_callback_proc: AudioQueueOutputCallback,
            in_user_data: *mut c_void,
            in_callback_run_loop: *mut c_void,
            in_callback_run_loop_mode: *mut c_void,
            in_flags: u32,
            out_aq: *mut *mut c_void,
        ) -> i32;
        fn AudioQueueAllocateBuffer(
            in_aq: *mut c_void,
            in_buffer_byte_size: u32,
            out_buffer: *mut *mut AudioQueueBuffer,
        ) -> i32;
        fn AudioQueueEnqueueBuffer(
            in_aq: *mut c_void,
            in_buffer: *mut AudioQueueBuffer,
            in_num_packet_descs: u32,
            in_packet_descs: *const c_void,
        ) -> i32;
        fn AudioQueueStart(in_aq: *mut c_void, in_start_time: *const c_void) -> i32;
        fn AudioQueueStop(in_aq: *mut c_void, in_immediate: u8) -> i32;
        fn AudioQueueDispose(in_aq: *mut c_void, in_immediate: u8) -> i32;
    }

    pub struct MacAudioState {
        inner: Mutex<(AudioMixer, Receiver<AudioCommand>)>,
        stopping: AtomicBool,
    }

    unsafe extern "C" fn output_callback(
        in_user_data: *mut c_void,
        in_aq: *mut c_void,
        in_buffer: *mut AudioQueueBuffer,
    ) {
        if in_user_data.is_null() || in_buffer.is_null() {
            return;
        }
        let state = unsafe { &*(in_user_data as *const MacAudioState) };
        if state.stopping.load(Ordering::Acquire) {
            return;
        }

        let buf = unsafe { &mut *in_buffer };
        let sample_count =
            (buf.m_audio_data_bytes_capacity as usize / std::mem::size_of::<i16>()).min(AUDIO_CHUNK_SAMPLES);
        let out_slice =
            unsafe { std::slice::from_raw_parts_mut(buf.m_audio_data as *mut i16, sample_count) };

        let keep_running = match state.inner.lock() {
            Ok(mut guard) => {
                let (ref mut mixer, ref rx) = *guard;
                let alive = drain_commands(mixer, rx);
                mixer.render_stereo_i16(out_slice);
                alive
            }
            Err(_) => {
                out_slice.fill(0);
                false
            }
        };

        if !keep_running || state.stopping.load(Ordering::Acquire) {
            return;
        }

        buf.m_audio_data_byte_size = (sample_count * std::mem::size_of::<i16>()) as u32;
        unsafe {
            let _ = AudioQueueEnqueueBuffer(in_aq, in_buffer, 0, ptr::null());
        }
    }

    pub fn start_audio_queue(
        mixer: AudioMixer,
        rx: Receiver<AudioCommand>,
    ) -> Option<BackendHandle> {
        let bytes_per_frame = AUDIO_CHANNELS as u32 * 2;
        let desc = AudioStreamBasicDescription {
            m_sample_rate: AUDIO_SAMPLE_RATE as f64,
            m_format_id: K_AUDIO_FORMAT_LINEAR_PCM,
            m_format_flags: K_LINEAR_PCM_FLAG_IS_SIGNED_INT | K_LINEAR_PCM_FLAG_IS_PACKED,
            m_bytes_per_packet: bytes_per_frame,
            m_frames_per_packet: 1,
            m_bytes_per_frame: bytes_per_frame,
            m_channels_per_frame: AUDIO_CHANNELS as u32,
            m_bits_per_channel: 16,
            m_reserved: 0,
        };

        let state_box = Box::new(MacAudioState {
            inner: Mutex::new((mixer, rx)),
            stopping: AtomicBool::new(false),
        });
        let state_ptr = Box::into_raw(state_box);

        let mut queue: *mut c_void = ptr::null_mut();
        let status = unsafe {
            AudioQueueNewOutput(
                &desc,
                output_callback,
                state_ptr as *mut c_void,
                ptr::null_mut(),
                ptr::null_mut(),
                0,
                &mut queue,
            )
        };
        if status != 0 || queue.is_null() {
            unsafe {
                drop(Box::from_raw(state_ptr));
            }
            return None;
        }

        let buf_bytes = (AUDIO_CHUNK_SAMPLES * std::mem::size_of::<i16>()) as u32;
        for _ in 0..BUFFER_COUNT {
            let mut buffer: *mut AudioQueueBuffer = ptr::null_mut();
            let alloc_rc = unsafe { AudioQueueAllocateBuffer(queue, buf_bytes, &mut buffer) };
            if alloc_rc != 0 || buffer.is_null() {
                shutdown_audio_queue(queue, state_ptr);
                return None;
            }
            unsafe {
                output_callback(state_ptr as *mut c_void, queue, buffer);
            }
        }

        if unsafe { AudioQueueStart(queue, ptr::null()) } != 0 {
            shutdown_audio_queue(queue, state_ptr);
            return None;
        }

        Some(BackendHandle { queue, state_ptr })
    }

    pub fn shutdown_audio_queue(queue: *mut c_void, state_ptr: *mut MacAudioState) {
        if !state_ptr.is_null() {
            unsafe {
                (*state_ptr).stopping.store(true, Ordering::Release);
            }
        }
        if !queue.is_null() {
            unsafe {
                let _ = AudioQueueStop(queue, 1);
                let _ = AudioQueueDispose(queue, 1);
            }
        }
        if !state_ptr.is_null() {
            unsafe {
                drop(Box::from_raw(state_ptr));
            }
        }
    }
}

// ============================================================================
// Fallback stub for non-desktop targets
// ============================================================================

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
struct BackendHandle;

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
impl BackendHandle {
    fn shutdown(self) {}
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn start_platform_backend(
    _mixer: AudioMixer,
    _rx: mpsc::Receiver<AudioCommand>,
) -> Option<(AudioBackendKind, BackendHandle)> {
    None
}
