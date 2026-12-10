//! The shared-memory link between the render and one plugin's host
//! process.
//!
//! One mapped file holds 32-bit words, every one accessed atomically, so
//! the two processes never race on plain memory:
//!
//! | Words | Content |
//! |---|---|
//! | 0..16 | header: magic, version, `max_block`, `max_events`, `request`, `done`, `frames`, `event_count`, `stop`, the wake-up's process id and number, reserved |
//! | 16.. | `max_events` events of two words: the frame, then the status and data bytes and the length |
//! | then | two channels of `max_block` words: `f32` bits |
//!
//! A block: the app (the render) calls [`Link::begin`], pushes the
//! block's events, and [`Link::request`]s; the host, waiting in
//! [`Link::next_request`], reads the events, renders, writes the audio
//! and [`Link::complete`]s; the app [`Link::wait`]s with a deadline and
//! reads the audio. The app writes events only while the host is idle
//! ([`Link::is_idle`]), so the host never reads a half-written block.
//! App-side calls never allocate or take a user-space lock; `request`
//! makes one non-blocking system call, the host's wake-up
//! (`crate::wake`), so the host waits in the kernel instead of polling
//! with sleeps.

use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use memmap2::MmapMut;

use crate::wake::Wake;

const MAGIC: u32 = 0x464B_4C4B;
const VERSION: u32 = 2;
const HEADER: usize = 16;

const W_MAGIC: usize = 0;
const W_VERSION: usize = 1;
const W_MAX_BLOCK: usize = 2;
const W_MAX_EVENTS: usize = 3;
const W_REQUEST: usize = 4;
const W_DONE: usize = 5;
const W_FRAMES: usize = 6;
const W_EVENTS: usize = 7;
const W_STOP: usize = 8;
const W_WAKE_PID: usize = 9;
const W_WAKE_ID: usize = 10;

/// The most frames and events a link is made for.
const MAX_BLOCK: u32 = 1 << 16;
const MAX_EVENTS: u32 = 1 << 16;

/// The host's wait: spin this long, then wait for the wake-up (checking
/// for a stop every [`WAKE_CHECK`]); without one, yield this long, then
/// sleep in steps of [`SLEEP`].
const SPIN: Duration = Duration::from_micros(50);
const WAKE_CHECK: Duration = Duration::from_millis(20);
const YIELD: Duration = Duration::from_micros(500);
const SLEEP: Duration = Duration::from_micros(100);

/// One MIDI 1.0 message at a frame of the block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawEvent {
    pub frame: u32,
    pub bytes: [u8; 3],
    /// Bytes used, 1–3.
    pub len: u8,
}

/// One side of a link.
pub struct Link {
    map: MmapMut,
    max_block: usize,
    max_events: usize,
    path: PathBuf,
    /// The host's wake-up; `None` when the system would not make one (the
    /// host then polls).
    wake: Option<Wake>,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link")
            .field("path", &self.path)
            .field("max_block", &self.max_block)
            .field("max_events", &self.max_events)
            .finish()
    }
}

impl Link {
    /// Creates the file at `path` (which must not exist) for blocks of up to
    /// `max_block` frames and `max_events` events: the app's side.
    pub fn create(path: &Path, max_block: u32, max_events: u32) -> io::Result<Link> {
        let max_block = max_block.clamp(1, MAX_BLOCK) as usize;
        let max_events = max_events.clamp(1, MAX_EVENTS) as usize;
        let words = HEADER + 2 * max_events + 2 * max_block;
        // A new file only (never one already there, nor a link to one),
        // written whole so a full disk fails here and not on the audio
        // thread's first touch of a page.
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path)?;
        std::io::Write::write_all(&mut file, &vec![0u8; words * 4])?;
        let map = map(&file)?;
        static NEXT_WAKE: AtomicU32 = AtomicU32::new(1);
        let (pid, id) = (
            std::process::id(),
            NEXT_WAKE.fetch_add(1, Ordering::Relaxed),
        );
        let link = Link {
            map,
            max_block,
            max_events,
            path: path.to_path_buf(),
            wake: Wake::create(path, pid, id).ok(),
        };
        if link.wake.is_some() {
            link.store(W_WAKE_PID, pid);
            link.store(W_WAKE_ID, id);
        }
        link.store(W_MAX_BLOCK, max_block as u32);
        link.store(W_MAX_EVENTS, max_events as u32);
        link.store(W_VERSION, VERSION);
        if let Some(w) = link.word(W_MAGIC) {
            w.store(MAGIC, Ordering::Release);
        }
        Ok(link)
    }

    /// Opens a link the app created: the host's side.
    pub fn open(path: &Path) -> io::Result<Link> {
        let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_owned());
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        let len = file.metadata()?.len();
        if len < (HEADER * 4) as u64 || len % 4 != 0 {
            return Err(bad("not a link file"));
        }
        let map = map(&file)?;
        let mut link = Link {
            map,
            max_block: 0,
            max_events: 0,
            path: path.to_path_buf(),
            wake: None,
        };
        if link.word(W_MAGIC).map(|w| w.load(Ordering::Acquire)) != Some(MAGIC)
            || link.load(W_VERSION) != VERSION
        {
            return Err(bad("not a link file of this version"));
        }
        let (block, events) = (link.load(W_MAX_BLOCK), link.load(W_MAX_EVENTS));
        if block == 0 || block > MAX_BLOCK || events == 0 || events > MAX_EVENTS {
            return Err(bad("link sizes out of range"));
        }
        let (block, events) = (block as usize, events as usize);
        if link.words().len() < HEADER + 2 * events + 2 * block {
            return Err(bad("link file too short"));
        }
        link.max_block = block;
        link.max_events = events;
        let (pid, id) = (link.load(W_WAKE_PID), link.load(W_WAKE_ID));
        if id != 0 {
            link.wake = Wake::open(path, pid, id).ok();
        }
        Ok(link)
    }

    pub fn max_block(&self) -> usize {
        self.max_block
    }

    /// The link's file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn words(&self) -> &[AtomicU32] {
        let len = self.map.len() / 4;
        #[allow(unsafe_code)]
        // SAFETY: the mapping is page-aligned and `len` words long, so the
        // pointer is aligned for `AtomicU32` (same size and alignment as
        // `u32`) and in bounds; it lives as long as `self.map`, which the
        // returned borrow keeps alive. Every access to the mapped memory,
        // in this process and the other one, goes through these atomics,
        // so there is no data race on plain memory.
        unsafe {
            std::slice::from_raw_parts(self.map.as_ptr().cast::<AtomicU32>(), len)
        }
    }

    fn word(&self, i: usize) -> Option<&AtomicU32> {
        self.words().get(i)
    }

    fn load(&self, i: usize) -> u32 {
        self.word(i).map_or(0, |w| w.load(Ordering::Relaxed))
    }

    fn store(&self, i: usize, v: u32) {
        if let Some(w) = self.word(i) {
            w.store(v, Ordering::Relaxed);
        }
    }

    fn audio(&self, channel: usize, frame: usize) -> Option<&AtomicU32> {
        self.word(HEADER + 2 * self.max_events + channel * self.max_block + frame)
    }

    // --- The app's side (real-time safe). ---

    /// Whether the host finished the last request (or none was made).
    pub fn is_idle(&self) -> bool {
        self.word(W_DONE).map(|w| w.load(Ordering::Acquire)) == Some(self.load(W_REQUEST))
    }

    /// Starts a block's events. Only while [`Link::is_idle`].
    pub fn begin(&self) {
        self.store(W_EVENTS, 0);
    }

    /// Adds an event to the block; false when the block is full.
    pub fn push_event(&self, e: RawEvent) -> bool {
        let n = self.load(W_EVENTS) as usize;
        if n >= self.max_events {
            return false;
        }
        let [a, b, c] = e.bytes;
        let packed = u32::from_le_bytes([a, b, c, e.len]);
        self.store(HEADER + 2 * n, e.frame);
        self.store(HEADER + 2 * n + 1, packed);
        self.store(W_EVENTS, n as u32 + 1);
        true
    }

    /// Asks the host for `frames` frames (at most `max_block`); returns
    /// the request's sequence number.
    pub fn request(&self, frames: u32) -> u32 {
        self.store(W_FRAMES, frames.min(self.max_block as u32));
        let seq = self.load(W_REQUEST).wrapping_add(1);
        if let Some(w) = self.word(W_REQUEST) {
            w.store(seq, Ordering::Release);
        }
        if let (Some(w), Some(word)) = (&self.wake, self.word(W_REQUEST)) {
            w.signal(word);
        }
        seq
    }

    /// Spins until the host completes `seq` or `deadline` passes.
    pub fn wait(&self, seq: u32, deadline: Instant) -> bool {
        let Some(done) = self.word(W_DONE) else {
            return false;
        };
        loop {
            if done.load(Ordering::Acquire) == seq {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::hint::spin_loop();
        }
    }

    /// Copies the completed block's audio; frames past `max_block` are
    /// silence.
    pub fn read_audio(&self, l: &mut [f32], r: &mut [f32]) {
        for (ch, out) in [l, r].into_iter().enumerate() {
            for (f, x) in out.iter_mut().enumerate() {
                *x = self
                    .audio(ch, f)
                    .filter(|_| f < self.max_block)
                    .map_or(0.0, |w| f32::from_bits(w.load(Ordering::Relaxed)));
            }
        }
    }

    /// Tells the host to end.
    pub fn stop(&self) {
        if let Some(w) = self.word(W_STOP) {
            w.store(1, Ordering::Release);
        }
    }

    // --- The host's side. ---

    /// Whether the app stopped the link.
    pub fn stopped(&self) -> bool {
        self.word(W_STOP)
            .is_some_and(|w| w.load(Ordering::Acquire) != 0)
    }

    /// Waits for the next request: `(sequence, frames)`, or `None` once
    /// `stop` is set or the app stopped the link.
    pub fn next_request(&self, stop: &AtomicBool) -> Option<(u32, u32)> {
        let (Some(request), Some(done), Some(stopped)) =
            (self.word(W_REQUEST), self.word(W_DONE), self.word(W_STOP))
        else {
            return None;
        };
        let start = Instant::now();
        loop {
            if stop.load(Ordering::Relaxed) || stopped.load(Ordering::Acquire) != 0 {
                return None;
            }
            let seq = request.load(Ordering::Acquire);
            if seq != done.load(Ordering::Relaxed) {
                return Some((seq, self.load(W_FRAMES)));
            }
            let waited = start.elapsed();
            if waited < SPIN {
                std::hint::spin_loop();
            } else if let Some(w) = &self.wake {
                w.wait(request, seq, WAKE_CHECK);
            } else if waited < YIELD {
                std::thread::yield_now();
            } else {
                std::thread::sleep(SLEEP);
            }
        }
    }

    /// The current request's events, into `out` (cleared first).
    pub fn events(&self, out: &mut Vec<RawEvent>) {
        out.clear();
        let n = (self.load(W_EVENTS) as usize).min(self.max_events);
        for i in 0..n {
            let frame = self.load(HEADER + 2 * i);
            let [a, b, c, len] = self.load(HEADER + 2 * i + 1).to_le_bytes();
            out.push(RawEvent {
                frame,
                bytes: [a, b, c],
                len,
            });
        }
    }

    /// Writes the block's audio (at most `max_block` frames).
    pub fn write_audio(&self, l: &[f32], r: &[f32]) {
        for (ch, src) in [l, r].into_iter().enumerate() {
            for (f, x) in src.iter().take(self.max_block).enumerate() {
                if let Some(w) = self.audio(ch, f) {
                    w.store(x.to_bits(), Ordering::Relaxed);
                }
            }
        }
    }

    /// Marks request `seq` done (its audio is written).
    pub fn complete(&self, seq: u32) {
        if let Some(w) = self.word(W_DONE) {
            w.store(seq, Ordering::Release);
        }
    }
}

/// A new folder under `parent` that only this user may enter, for link
/// files; never one that already exists.
pub fn private_dir(parent: &Path) -> io::Result<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    for _ in 0..64 {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = parent.join(format!("fauste-keys-{}-{nanos:x}-{n}", std::process::id()));
        #[cfg(unix)]
        let b = {
            let mut b = std::fs::DirBuilder::new();
            std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
            b
        };
        #[cfg(not(unix))]
        let b = std::fs::DirBuilder::new();
        match b.create(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free name for a link folder",
    ))
}

fn map(file: &std::fs::File) -> io::Result<MmapMut> {
    #[allow(unsafe_code)]
    // SAFETY: the file is the link's own, created by the app for this one
    // plugin; it is never truncated while mapped (both sides map it after
    // `set_len` and keep its length), and its contents are only ever read
    // and written through atomics (see `Link::words`), so a change by the
    // other process is never undefined behaviour here.
    unsafe {
        MmapMut::map_mut(file)
    }
}
