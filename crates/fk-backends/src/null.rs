//! Keeps the render running in real time without an audio device (the
//! virtual clock of spec §4.7).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::AudioCallback;

const CHANNELS: usize = 2;

/// A backend that calls back at the device's pace and discards the sound.
pub struct Null;

/// A running [`Null`] backend.
pub struct NullHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Box<dyn AudioCallback>>>,
    /// Returned by `stop` when the thread could not be started.
    idle: Option<Box<dyn AudioCallback>>,
}

impl Null {
    /// Calls `cb` once per `block / rate` seconds on a thread of its own.
    pub fn start(rate: u32, block: usize, cb: Box<dyn AudioCallback>) -> NullHandle {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let block = block.max(1);
        let period = Duration::from_secs_f64(block as f64 / f64::from(rate.max(1)));
        let cell = Arc::new(std::sync::Mutex::new(Some(cb)));
        let taken = Arc::clone(&cell);
        let spawned = std::thread::Builder::new()
            .name("fk-null-audio".into())
            .spawn(move || {
                // The only owner from here on; the mutex is never contended.
                let mut cb = match taken.lock() {
                    Ok(mut g) => g.take(),
                    Err(p) => p.into_inner().take(),
                };
                let mut buf = vec![0.0f32; block * CHANNELS];
                let mut next = Instant::now();
                while !flag.load(Ordering::Relaxed) {
                    if let Some(cb) = cb.as_mut() {
                        cb.process(&mut buf, block, CHANNELS);
                    }
                    next += period;
                    let now = Instant::now();
                    if next > now {
                        std::thread::sleep(next - now);
                    } else {
                        next = now;
                    }
                }
                cb.unwrap_or_else(|| Box::new(Silent))
            });
        match spawned {
            Ok(thread) => NullHandle {
                stop,
                thread: Some(thread),
                idle: None,
            },
            Err(_) => {
                let idle = match cell.lock() {
                    Ok(mut g) => g.take(),
                    Err(p) => p.into_inner().take(),
                };
                NullHandle {
                    stop,
                    thread: None,
                    idle,
                }
            }
        }
    }
}

impl NullHandle {
    /// Stops the thread and hands the callback back.
    pub fn stop(mut self) -> Box<dyn AudioCallback> {
        self.stop.store(true, Ordering::Relaxed);
        let joined = self.thread.take().and_then(|t| t.join().ok());
        joined
            .or_else(|| self.idle.take())
            .unwrap_or_else(|| Box::new(Silent))
    }
}

impl Drop for NullHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Stands in for a callback lost to a panicked thread.
struct Silent;

impl AudioCallback for Silent {
    fn process(&mut self, out: &mut [f32], _frames: usize, _channels: usize) {
        out.fill(0.0);
    }
}
