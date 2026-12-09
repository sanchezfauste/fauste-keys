//! The audio device and the virtual clock (spec §4.7).
//!
//! The render is shared between the device's callback and a virtual-clock
//! thread as `Arc<Mutex<Render>>`. The callback only ever `try_lock`s it:
//! on contention (a hand-over in progress) it writes silence and counts
//! it, so the audio thread never waits. When the device is lost (it says
//! so, or it stops asking for blocks), the virtual clock renders the same
//! render at real-time pace, so the style keeps its place, and the device
//! is retried at an interval. Every method takes the current `Instant`, so
//! tests drive time.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use fk_backends::{AudioCallback, CpalBackend, CpalStream};
use fk_model::config::AudioConfig;

use crate::Render;

pub type SharedRender = Arc<Mutex<Render>>;

/// The device's callback: renders when the render is free, else silence.
pub struct DeviceCallback {
    render: SharedRender,
    blocks: Arc<AtomicU64>,
    contention: Arc<AtomicU64>,
}

impl DeviceCallback {
    pub fn new(render: SharedRender) -> DeviceCallback {
        DeviceCallback {
            render,
            blocks: Arc::new(AtomicU64::new(0)),
            contention: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Blocks written as silence because the render was busy.
    pub fn contention(&self) -> u64 {
        self.contention.load(Ordering::Relaxed)
    }
}

impl AudioCallback for DeviceCallback {
    fn process(&mut self, out: &mut [f32], frames: usize, channels: usize) {
        self.blocks.fetch_add(1, Ordering::Relaxed);
        match self.render.try_lock() {
            Ok(mut r) => r.process(out, frames, channels),
            // A render that panicked is in a state nobody knows: silence.
            Err(std::sync::TryLockError::Poisoned(_) | std::sync::TryLockError::WouldBlock) => {
                out.fill(0.0);
                self.contention.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// A playing stream; dropping it stops the sound.
pub trait LiveStream: Send {
    fn lost(&self) -> bool;
    fn realtime_denied(&self) -> bool;
    fn xruns(&self) -> u64;
}

pub struct OpenedStream {
    pub rate: u32,
    pub block: usize,
    pub stream: Box<dyn LiveStream>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// No device to play on now; worth retrying.
    Unavailable(String),
    /// The device plays only at this other rate; refused before playing.
    Rate(u32),
}

/// Something that can play a callback.
pub trait Device: Send {
    /// Opens the device at `rate`; a device that would play at another
    /// rate is refused before it plays a block.
    fn open(&mut self, rate: u32, cb: Box<dyn AudioCallback>) -> Result<OpenedStream, OpenError>;

    /// Takes a new host or device choice before an audio restart.
    fn configure(&mut self, _config: &AudioConfig) {}
}

/// The configured cpal device, planned afresh at every open.
pub struct CpalDevice {
    config: AudioConfig,
}

impl CpalDevice {
    pub fn new(config: AudioConfig) -> CpalDevice {
        CpalDevice { config }
    }
}

impl LiveStream for CpalStream {
    fn lost(&self) -> bool {
        CpalStream::lost(self)
    }
    fn realtime_denied(&self) -> bool {
        CpalStream::realtime_denied(self)
    }
    fn xruns(&self) -> u64 {
        CpalStream::xruns(self)
    }
}

impl Device for CpalDevice {
    fn configure(&mut self, config: &AudioConfig) {
        self.config = config.clone();
    }

    fn open(&mut self, rate: u32, cb: Box<dyn AudioCallback>) -> Result<OpenedStream, OpenError> {
        let plan =
            CpalBackend::plan(&self.config).map_err(|e| OpenError::Unavailable(e.to_string()))?;
        if plan.sample_rate != rate {
            return Err(OpenError::Rate(plan.sample_rate));
        }
        let stream =
            CpalBackend::start(&plan, cb).map_err(|e| OpenError::Unavailable(e.to_string()))?;
        Ok(OpenedStream {
            rate: plan.sample_rate,
            block: plan.buffer_frames.unwrap_or(self.config.buffer_frames) as usize,
            stream: Box::new(stream),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioTiming {
    /// No block asked for this long: the device is lost.
    pub watchdog: Duration,
    /// How often a lost device is retried.
    pub reconnect: Duration,
    /// How long a device just opened has to ask for its first block.
    pub start_grace: Duration,
}

impl AudioTiming {
    pub fn from_config(t: &fk_model::config::Tuning) -> AudioTiming {
        AudioTiming {
            watchdog: Duration::from_millis(u64::from(t.watchdog_ms)),
            reconnect: Duration::from_millis(u64::from(t.reconnect_interval_ms)),
            start_grace: Duration::from_millis(u64::from(t.audio_start_grace_ms)),
        }
    }
}

/// Who paces the render while the device is lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockMode {
    /// A thread at real-time pace.
    Thread,
    /// The caller, through [`AudioOut::advance`] (tests).
    Manual,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioStatus {
    Running { rate: u32, block: usize },
    Lost { reason: String },
}

/// What the snapshot shows about audio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioReport {
    pub status: AudioStatus,
    /// Whether the thread rendering now got real-time priority (`None`:
    /// not known yet).
    pub realtime: Option<bool>,
    pub xruns: u64,
    /// Blocks played as silence while the render changed hands.
    pub contention: u64,
}

/// The output: a device when there is one, the virtual clock otherwise.
pub struct AudioOut {
    // Fields drop in order: the stream and the clock let go of their
    // render first, so the render is freed here, never on the audio
    // thread (see also `Drop`).
    stream: Option<Box<dyn LiveStream>>,
    clock: Option<VirtualClock>,
    render: SharedRender,
    device: Box<dyn Device>,
    rate: u32,
    block: usize,
    timing: AudioTiming,
    mode: ClockMode,
    blocks: Arc<AtomicU64>,
    contention: Arc<AtomicU64>,
    seen_blocks: u64,
    /// Whether this stream's playing was logged.
    announced: bool,
    /// The last loss logged, so a device that keeps failing the same
    /// way logs it once.
    last_lost: Option<String>,
    last_block_at: Instant,
    /// `None`: not retried (the device plays at another rate).
    next_retry: Option<Instant>,
    status: AudioStatus,
    xruns: u64,
    scratch: Vec<f32>,
}

impl AudioOut {
    /// Opens the device at once; if it cannot play, the virtual clock
    /// starts and the device is retried.
    pub fn new(
        render: SharedRender,
        device: Box<dyn Device>,
        rate: u32,
        block: usize,
        timing: AudioTiming,
        mode: ClockMode,
        now: Instant,
    ) -> AudioOut {
        let mut out = AudioOut {
            render,
            device,
            rate,
            block: block.max(1),
            timing,
            mode,
            stream: None,
            blocks: Arc::new(AtomicU64::new(0)),
            contention: Arc::new(AtomicU64::new(0)),
            seen_blocks: 0,
            announced: false,
            last_lost: None,
            last_block_at: now,
            clock: None,
            next_retry: Some(now),
            status: AudioStatus::Lost {
                reason: String::new(),
            },
            xruns: 0,
            scratch: vec![0.0; block.max(1) * 2],
        };
        out.try_open(now);
        out
    }

    /// How long the device may ask for no block: the start grace until its
    /// first block, then the watchdog.
    fn patience(&self) -> Duration {
        if self.announced {
            self.timing.watchdog
        } else {
            self.timing.start_grace
        }
    }

    /// Watches the device and retries it; whether the status changed.
    pub fn step(&mut self, now: Instant) -> bool {
        let before = self.status.clone();
        if let Some(stream) = &self.stream {
            self.xruns = stream.xruns();
            let blocks = self.blocks.load(Ordering::Relaxed);
            if stream.lost() {
                self.lose("the audio device went away".into(), now);
            } else if blocks != self.seen_blocks {
                self.seen_blocks = blocks;
                self.last_block_at = now;
                // Logged once the device really plays, so a device that
                // opens and never asks for sound does not log every retry.
                if !self.announced {
                    self.clock = None;
                    self.announced = true;
                    self.last_lost = None;
                    log_status(&self.status);
                }
            } else if now.duration_since(self.last_block_at) >= self.patience() {
                self.lose("the audio device stopped asking for sound".into(), now);
            }
        } else if self.next_retry.is_some_and(|t| now >= t) {
            self.try_open(now);
        }
        self.status != before
    }

    /// Restarts audio on `config`'s host and device: the stream stops (the
    /// virtual clock keeps the style's place), a refused rate is forgotten,
    /// and the device opens again at the next `step`.
    pub fn restart(&mut self, config: &AudioConfig, now: Instant) {
        tracing::info!(host = ?config.host, device = ?config.device, "restarting audio");
        self.stream = None;
        // The render keeps the rate it started with; a new rate in the
        // configuration applies at the next start.
        let mut config = config.clone();
        config.sample_rate = self.rate;
        self.device.configure(&config);
        self.last_lost = None;
        self.next_retry = Some(now);
        if !matches!(self.status, AudioStatus::Lost { .. }) {
            self.status = AudioStatus::Lost {
                reason: "restarting audio".into(),
            };
        }
        self.start_clock();
    }

    /// Renders `frames` on the caller's clock while the device is lost or
    /// has not asked for its first block ([`ClockMode::Manual`]).
    pub fn advance(&mut self, frames: usize) {
        if (self.stream.is_some() && self.announced) || self.mode != ClockMode::Manual {
            return;
        }
        let mut r = self.render.lock().unwrap_or_else(PoisonError::into_inner);
        let mut left = frames;
        while left > 0 {
            let n = left.min(self.block);
            if let Some(buf) = self.scratch.get_mut(..n * 2) {
                r.process(buf, n, 2);
            }
            left -= n;
        }
    }

    pub fn report(&self) -> AudioReport {
        let realtime = match &self.stream {
            Some(s) => Some(!s.realtime_denied()),
            None => self.clock.as_ref().and_then(VirtualClock::realtime),
        };
        AudioReport {
            status: self.status.clone(),
            realtime,
            xruns: self.xruns,
            contention: self.contention.load(Ordering::Relaxed),
        }
    }

    fn lose(&mut self, reason: String, now: Instant) {
        // Dropping the stream stops it and its callback.
        self.stream = None;
        if self.last_lost.as_deref() != Some(reason.as_str()) {
            log_status(&AudioStatus::Lost {
                reason: reason.clone(),
            });
            self.last_lost = Some(reason.clone());
        }
        self.status = AudioStatus::Lost { reason };
        self.next_retry = Some(now + self.timing.reconnect);
        self.start_clock();
    }

    fn try_open(&mut self, now: Instant) {
        // The clock keeps playing while the device opens (that can take a
        // while); `try_lock` makes the overlap safe, at most a block of
        // silence on the device.
        let cb = DeviceCallback {
            render: Arc::clone(&self.render),
            blocks: Arc::clone(&self.blocks),
            contention: Arc::clone(&self.contention),
        };
        match self.device.open(self.rate, Box::new(cb)) {
            Ok(opened) => {
                // The clock plays on until the device's first block, so a
                // device slow to start does not stop the style.
                self.status = AudioStatus::Running {
                    rate: opened.rate,
                    block: opened.block,
                };
                self.announced = false;
                self.stream = Some(opened.stream);
                self.seen_blocks = self.blocks.load(Ordering::Relaxed);
                self.last_block_at = now;
            }
            Err(OpenError::Rate(rate)) => {
                self.lose(
                    format!(
                        "the audio device now plays at {rate} Hz instead of {} Hz; choose {rate} Hz in Settings › Audio and restart the app to use it",
                        self.rate
                    ),
                    now,
                );
                // It would only fail the same way.
                self.next_retry = None;
            }
            Err(OpenError::Unavailable(e)) => self.lose(e, now),
        }
    }

    fn start_clock(&mut self) {
        if self.mode == ClockMode::Thread && self.clock.is_none() {
            self.clock = VirtualClock::start(Arc::clone(&self.render), self.rate, self.block);
        }
    }
}

static PRIORITY_WARNED: AtomicBool = AtomicBool::new(false);

/// The log line of a status change (spec §7: one line per failure).
fn log_status(status: &AudioStatus) {
    match status {
        AudioStatus::Running { rate, block } => {
            tracing::info!(rate, block, "audio device playing");
        }
        AudioStatus::Lost { reason } => {
            tracing::warn!("audio device not available: {reason}; using the virtual clock");
        }
    }
}

/// A thread that renders into nowhere at real-time pace.
struct VirtualClock {
    stop: Arc<AtomicBool>,
    /// 0 unknown, 1 granted, 2 refused.
    realtime: Arc<AtomicU8>,
    thread: Option<JoinHandle<()>>,
}

impl VirtualClock {
    fn start(render: SharedRender, rate: u32, block: usize) -> Option<VirtualClock> {
        let stop = Arc::new(AtomicBool::new(false));
        let realtime = Arc::new(AtomicU8::new(0));
        let (s, rt) = (Arc::clone(&stop), Arc::clone(&realtime));
        let period = Duration::from_secs_f64(block as f64 / f64::from(rate.max(1)));
        let thread = std::thread::Builder::new()
            .name("fk-virtual-clock".to_owned())
            .spawn(move || {
                let granted = thread_priority::set_current_thread_priority(
                    thread_priority::ThreadPriority::Max,
                )
                .is_ok();
                // Once per run: the clock restarts at every device loss.
                if !granted && !PRIORITY_WARNED.swap(true, Ordering::Relaxed) {
                    tracing::warn!("the virtual clock runs at normal priority");
                }
                rt.store(if granted { 1 } else { 2 }, Ordering::Relaxed);
                let mut buf = vec![0.0f32; block * 2];
                let mut next = Instant::now();
                while !s.load(Ordering::Relaxed) {
                    render
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .process(&mut buf, block, 2);
                    next += period;
                    let now = Instant::now();
                    if next > now {
                        std::thread::sleep(next - now);
                    } else {
                        // Fell behind (a suspended machine): no catch-up burst.
                        next = now;
                    }
                }
            });
        match thread {
            Ok(t) => Some(VirtualClock {
                stop,
                realtime,
                thread: Some(t),
            }),
            Err(e) => {
                tracing::error!("cannot start the virtual clock: {e}");
                None
            }
        }
    }

    fn realtime(&self) -> Option<bool> {
        match self.realtime.load(Ordering::Relaxed) {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        }
    }
}

impl Drop for AudioOut {
    fn drop(&mut self) {
        // The callback's hold on the render goes first.
        self.stream = None;
        self.clock = None;
    }
}

impl Drop for VirtualClock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
