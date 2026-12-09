use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fk_backends::AudioCallback;
use fk_engine::RenderCommand;
use fk_engine::Telemetry;
use fk_engine::audio::{
    AudioOut, AudioStatus, AudioTiming, ClockMode, Device, DeviceCallback, LiveStream, OpenError,
    OpenedStream, SharedRender,
};
use fk_model::config::AudioConfig;
use fk_model::section::{Section, Variation};
use fk_model::transport::Request;

use crate::support::{BLOCK, SR, marked, render, send, style};

/// What the test controls and sees of the fake device.
#[derive(Default)]
struct FakeState {
    refuse: bool,
    rate: Option<u32>,
    opened: usize,
    /// Every call to `open`, played or not.
    attempts: usize,
    /// While opening, wait for the render to move on (it must not stand
    /// still while the device opens) and record whether it did.
    watch: Option<Arc<Telemetry>>,
    moved_while_opening: Option<bool>,
    lost: Arc<AtomicBool>,
    callback: Option<Box<dyn AudioCallback>>,
    /// The configurations passed to `configure`.
    configured: Vec<AudioConfig>,
}

struct FakeDevice(Arc<Mutex<FakeState>>);

struct FakeStream(Arc<AtomicBool>);

impl LiveStream for FakeStream {
    fn lost(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    fn realtime_denied(&self) -> bool {
        false
    }
    fn xruns(&self) -> u64 {
        0
    }
}

impl Device for FakeDevice {
    fn configure(&mut self, config: &AudioConfig) {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        s.configured.push(config.clone());
        // The device is planned at the configured rate, as cpal's is.
        s.rate = Some(config.sample_rate);
    }

    fn open(&mut self, rate: u32, cb: Box<dyn AudioCallback>) -> Result<OpenedStream, OpenError> {
        let mut s = self
            .0
            .lock()
            .map_err(|e| OpenError::Unavailable(e.to_string()))?;
        s.attempts += 1;
        if let Some(t) = s.watch.clone() {
            let b0 = t.blocks();
            let until = Instant::now() + Duration::from_secs(2);
            while t.blocks() == b0 && Instant::now() < until {
                std::thread::yield_now();
            }
            s.moved_while_opening = Some(t.blocks() != b0);
        }
        if s.refuse {
            return Err(OpenError::Unavailable("no device".into()));
        }
        if let Some(r) = s.rate.filter(|r| *r != rate) {
            // Refused before it plays a block.
            return Err(OpenError::Rate(r));
        }
        s.opened += 1;
        s.callback = Some(cb);
        Ok(OpenedStream {
            rate,
            block: BLOCK,
            stream: Box::new(FakeStream(Arc::clone(&s.lost))),
        })
    }
}

fn timing() -> AudioTiming {
    AudioTiming {
        watchdog: Duration::from_millis(500),
        reconnect: Duration::from_millis(2000),
        start_grace: Duration::from_millis(3000),
    }
}

/// A shared render playing a one-bar style.
fn playing() -> SharedRender {
    let (r, mut h) = render();
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![marked(Section::Main(Variation::A), 40)])),
    );
    send(&mut h, RenderCommand::Transport(Request::StartStop));
    // The handle's queues stay alive as long as the render does.
    std::mem::forget(h);
    Arc::new(Mutex::new(r))
}

fn pump(state: &Arc<Mutex<FakeState>>, blocks: usize) {
    let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
    let mut buf = vec![0.0f32; BLOCK * 2];
    if let Some(cb) = s.callback.as_mut() {
        for _ in 0..blocks {
            cb.process(&mut buf, BLOCK, 2);
        }
    }
}

fn beats(r: &SharedRender) -> Option<(Section, u32, u32)> {
    r.lock().unwrap_or_else(|e| e.into_inner()).position()
}

#[test]
fn device_callback_writes_silence_on_contention() {
    let r = playing();
    let mut cb = DeviceCallback::new(Arc::clone(&r));
    let held = r.lock().unwrap_or_else(|e| e.into_inner());
    let mut buf = vec![1.0f32; BLOCK * 2];
    cb.process(&mut buf, BLOCK, 2);
    assert!(buf.iter().all(|x| *x == 0.0));
    assert_eq!(cb.contention(), 1);
    drop(held);
}

#[test]
fn lost_device_keeps_the_bar_moving_and_reopens() {
    let state = Arc::new(Mutex::new(FakeState::default()));
    let r = playing();
    let t0 = Instant::now();
    let mut out = AudioOut::new(
        Arc::clone(&r),
        Box::new(FakeDevice(Arc::clone(&state))),
        SR,
        BLOCK,
        timing(),
        ClockMode::Manual,
        t0,
    );
    assert!(matches!(out.report().status, AudioStatus::Running { .. }));
    pump(&state, 10);
    out.step(t0 + Duration::from_millis(10));
    // Unplugged.
    {
        let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
        s.lost.store(true, Ordering::Relaxed);
        s.refuse = true;
    }
    out.step(t0 + Duration::from_millis(20));
    assert!(matches!(out.report().status, AudioStatus::Lost { .. }));
    let before = beats(&r);
    // Half a bar at 120 BPM in 4/4.
    out.advance(SR as usize);
    assert_ne!(beats(&r), before, "the virtual clock moves the bar");
    // Retried only after the interval, and it comes back when the device
    // does.
    state.lock().unwrap_or_else(|e| e.into_inner()).refuse = false;
    out.step(t0 + Duration::from_millis(1000));
    assert!(matches!(out.report().status, AudioStatus::Lost { .. }));
    out.step(t0 + Duration::from_millis(2100));
    assert!(matches!(out.report().status, AudioStatus::Running { .. }));
    assert_eq!(state.lock().unwrap_or_else(|e| e.into_inner()).opened, 2);
}

#[test]
fn silent_device_trips_the_watchdog() {
    let state = Arc::new(Mutex::new(FakeState::default()));
    let t0 = Instant::now();
    let mut out = AudioOut::new(
        playing(),
        Box::new(FakeDevice(Arc::clone(&state))),
        SR,
        BLOCK,
        timing(),
        ClockMode::Manual,
        t0,
    );
    pump(&state, 1);
    out.step(t0 + Duration::from_millis(100));
    out.step(t0 + Duration::from_millis(400));
    assert!(matches!(out.report().status, AudioStatus::Running { .. }));
    // No block asked for since 100 ms.
    out.step(t0 + Duration::from_millis(700));
    assert!(matches!(out.report().status, AudioStatus::Lost { .. }));
}

#[test]
fn reopen_at_another_rate_stays_lost() {
    let state = Arc::new(Mutex::new(FakeState {
        rate: Some(44_100),
        ..FakeState::default()
    }));
    let t0 = Instant::now();
    let out = AudioOut::new(
        playing(),
        Box::new(FakeDevice(Arc::clone(&state))),
        SR,
        BLOCK,
        timing(),
        ClockMode::Manual,
        t0,
    );
    match out.report().status {
        AudioStatus::Lost { reason } => assert!(
            reason.contains("44100") && reason.contains("choose 44100 Hz in Settings"),
            "{reason}"
        ),
        other => panic!("{other:?}"),
    }
    // Not retried: it would only fail the same way.
    let mut out = out;
    out.step(t0 + Duration::from_secs(10));
    out.step(t0 + Duration::from_secs(20));
    let s = state.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(s.attempts, 1);
    assert_eq!(s.opened, 0);
}

#[test]
fn the_virtual_clock_keeps_playing_while_the_device_opens() {
    let state = Arc::new(Mutex::new(FakeState {
        refuse: true,
        ..FakeState::default()
    }));
    let (r, h) = render();
    let telemetry = Arc::clone(&h.telemetry);
    std::mem::forget(h);
    let t0 = Instant::now();
    let mut out = AudioOut::new(
        Arc::new(Mutex::new(r)),
        Box::new(FakeDevice(Arc::clone(&state))),
        SR,
        BLOCK,
        timing(),
        ClockMode::Thread,
        t0,
    );
    {
        let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
        s.watch = Some(telemetry);
    }
    out.step(t0 + Duration::from_millis(2100));
    let moved = state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .moved_while_opening;
    assert_eq!(moved, Some(true));
}

#[test]
fn a_poisoned_render_plays_silence() {
    let r = playing();
    let r2 = Arc::clone(&r);
    let _ = std::thread::spawn(move || {
        let _held = r2.lock();
        panic!("a render that panicked");
    })
    .join();
    assert!(r.is_poisoned());
    let mut cb = DeviceCallback::new(Arc::clone(&r));
    let mut buf = vec![1.0f32; BLOCK * 2];
    cb.process(&mut buf, BLOCK, 2);
    assert!(buf.iter().all(|x| *x == 0.0));
    assert_eq!(cb.contention(), 1);
}

#[test]
fn restart_reconfigures_and_reopens() {
    let state = Arc::new(Mutex::new(FakeState::default()));
    let t0 = Instant::now();
    let mut out = AudioOut::new(
        playing(),
        Box::new(FakeDevice(Arc::clone(&state))),
        SR,
        BLOCK,
        timing(),
        ClockMode::Manual,
        t0,
    );
    let cfg = AudioConfig {
        device: Some("USB".into()),
        ..AudioConfig::default()
    };
    out.restart(&cfg, t0);
    out.step(t0);
    let s = state.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(s.configured, vec![cfg]);
    assert_eq!(s.opened, 2);
    assert!(matches!(out.report().status, AudioStatus::Running { .. }));
}

#[test]
fn restart_clears_a_refused_rate() {
    let state = Arc::new(Mutex::new(FakeState {
        rate: Some(44_100),
        ..FakeState::default()
    }));
    let t0 = Instant::now();
    let mut out = AudioOut::new(
        playing(),
        Box::new(FakeDevice(Arc::clone(&state))),
        SR,
        BLOCK,
        timing(),
        ClockMode::Manual,
        t0,
    );
    assert!(matches!(out.report().status, AudioStatus::Lost { .. }));
    out.restart(&AudioConfig::default(), t0);
    out.step(t0);
    assert!(matches!(out.report().status, AudioStatus::Running { .. }));
}

#[test]
fn restart_keeps_the_running_rate() {
    // The sample rate changed in the settings applies at the next start:
    // a restart before that still opens at the render's rate.
    let state = Arc::new(Mutex::new(FakeState::default()));
    let t0 = Instant::now();
    let mut out = AudioOut::new(
        playing(),
        Box::new(FakeDevice(Arc::clone(&state))),
        SR,
        BLOCK,
        timing(),
        ClockMode::Manual,
        t0,
    );
    let cfg = AudioConfig {
        sample_rate: 44_100,
        device: Some("USB".into()),
        ..AudioConfig::default()
    };
    out.restart(&cfg, t0);
    out.step(t0);
    assert!(
        matches!(out.report().status, AudioStatus::Running { .. }),
        "{:?}",
        out.report().status
    );
    let s = state.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(s.configured.last().map(|c| c.sample_rate), Some(SR));
}

#[test]
fn a_slow_first_block_is_not_lost() {
    let state = Arc::new(Mutex::new(FakeState::default()));
    let t0 = Instant::now();
    let mut out = AudioOut::new(
        playing(),
        Box::new(FakeDevice(Arc::clone(&state))),
        SR,
        BLOCK,
        timing(),
        ClockMode::Manual,
        t0,
    );
    // Past the watchdog, inside the start grace: still starting.
    out.step(t0 + Duration::from_millis(600));
    assert!(matches!(out.report().status, AudioStatus::Running { .. }));
    out.step(t0 + Duration::from_millis(3100));
    assert!(matches!(out.report().status, AudioStatus::Lost { .. }));
}

#[test]
fn the_clock_plays_until_the_first_block() {
    let state = Arc::new(Mutex::new(FakeState::default()));
    let r = playing();
    let t0 = Instant::now();
    let mut out = AudioOut::new(
        Arc::clone(&r),
        Box::new(FakeDevice(Arc::clone(&state))),
        SR,
        BLOCK,
        timing(),
        ClockMode::Manual,
        t0,
    );
    // Opened, no block yet: the style keeps moving on the clock.
    let before = beats(&r);
    out.advance(SR as usize);
    assert_ne!(beats(&r), before, "the clock plays while the device starts");
    // The device plays: the clock stops.
    pump(&state, 1);
    out.step(t0 + Duration::from_millis(10));
    let before = beats(&r);
    out.advance(SR as usize);
    assert_eq!(beats(&r), before);
}
