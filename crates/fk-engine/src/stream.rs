//! The disk streaming reader thread (spec §4.2 of Phase 4): it fills the
//! synth's per-voice rings from the files of streamed samples.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use fk_synth::sfz::DiskFiles;
use fk_synth::stream::{Rings, serve};

use crate::telemetry::{Telemetry, set};

/// Pause of the reader when a pass found nothing to read.
const IDLE: Duration = Duration::from_millis(1);

/// The reader thread; stopped and joined when dropped.
pub struct StreamReader {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl StreamReader {
    /// Starts the reader of `rings`; `None` (logged) if the thread cannot
    /// start, in which case streamed voices play their preload only.
    pub fn spawn(rings: Arc<Rings>, telemetry: Arc<Telemetry>) -> Option<StreamReader> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("fk-stream".into())
            .spawn(move || {
                let mut failed = Vec::new();
                let mut logged = std::collections::HashSet::new();
                let mut total = 0u64;
                while !flag.load(Ordering::Relaxed) {
                    let frames = serve(&rings, &DiskFiles, &mut failed);
                    for path in failed.drain(..) {
                        if !logged.contains(&path) {
                            tracing::warn!("streamed sample could not be read: {}", path.display());
                            logged.insert(path);
                        }
                    }
                    total += frames as u64;
                    set::stream_frames(&telemetry, total);
                    set::stream_underruns(&telemetry, rings.underruns());
                    if frames == 0 {
                        std::thread::sleep(IDLE);
                    }
                }
            })
            .map_err(|e| tracing::error!("cannot start the streaming reader: {e}"))
            .ok()?;
        Some(StreamReader {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for StreamReader {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
