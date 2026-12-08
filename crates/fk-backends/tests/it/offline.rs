use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use fk_backends::{AudioCallback, Null, Offline};

/// Records each block's frame count and writes the frame index.
struct Recorder {
    blocks: Vec<usize>,
    next: usize,
}

impl AudioCallback for Recorder {
    fn process(&mut self, out: &mut [f32], frames: usize, channels: usize) {
        self.blocks.push(frames);
        for f in 0..frames {
            for c in 0..channels {
                if let Some(s) = out.get_mut(f * channels + c) {
                    *s = (self.next + f) as f32;
                }
            }
        }
        self.next += frames;
    }
}

#[test]
fn offline_calls_in_blocks() {
    let mut rec = Recorder {
        blocks: Vec::new(),
        next: 0,
    };
    let backend = Offline {
        rate: 48_000,
        block: 128,
        channels: 2,
    };
    let out = backend.run(&mut rec, 300);
    assert_eq!(rec.blocks, vec![128, 128, 44]);
    assert_eq!(out.len(), 600);
}

#[test]
fn offline_output_is_what_the_callback_wrote() {
    let mut rec = Recorder {
        blocks: Vec::new(),
        next: 0,
    };
    let backend = Offline {
        rate: 48_000,
        block: 64,
        channels: 2,
    };
    let out = backend.run(&mut rec, 200);
    for (i, pair) in out.chunks(2).enumerate() {
        assert_eq!(pair, [i as f32, i as f32]);
    }
}

struct Counter(Arc<AtomicUsize>);

impl AudioCallback for Counter {
    fn process(&mut self, _out: &mut [f32], _frames: usize, _channels: usize) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn null_runs_and_returns_the_callback() {
    let count = Arc::new(AtomicUsize::new(0));
    let handle = Null::start(48_000, 128, Box::new(Counter(Arc::clone(&count))));
    let deadline = Instant::now() + Duration::from_secs(2);
    while count.load(Ordering::Relaxed) == 0 && Instant::now() < deadline {
        std::thread::yield_now();
    }
    let mut cb = handle.stop();
    let seen = count.load(Ordering::Relaxed);
    assert!(seen >= 1, "the null backend never called back");
    let mut out = [0.0f32; 4];
    cb.process(&mut out, 2, 2);
    assert_eq!(count.load(Ordering::Relaxed), seen + 1);
}
