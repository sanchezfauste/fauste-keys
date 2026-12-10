//! Disk streaming of large PCM WAV samples (spec §4.2 of Phase 4): the
//! WAV layout, PCM decoding of byte ranges, the streamed sources and the
//! per-voice rings the reader fills.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use crate::sfz::FileSource;

/// One streamed sample file: where its frames are, and how many of them
/// stay in memory. Registered under `id` for the reader while it lives.
#[derive(Debug)]
pub struct StreamSource {
    pub id: u64,
    pub path: PathBuf,
    pub layout: WavLayout,
    /// Frames kept in memory (the sample's data).
    pub preload: usize,
}

impl PartialEq for StreamSource {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

type Registry = Mutex<HashMap<u64, Weak<StreamSource>>>;

fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(Registry::default)
}

/// Registers a streamed file under a new id. Never called by the render.
pub fn register(path: PathBuf, layout: WavLayout, preload: usize) -> Arc<StreamSource> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let source = Arc::new(StreamSource {
        id: NEXT.fetch_add(1, Ordering::Relaxed),
        path,
        layout,
        preload,
    });
    let mut map = registry()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Sources nobody holds any more go here, never in a drop: the last
    // holder may be the render.
    map.retain(|_, w| w.strong_count() > 0);
    map.insert(source.id, Arc::downgrade(&source));
    source
}

/// The streamed file registered as `id`, while a sample still holds it.
pub fn lookup(id: u64) -> Option<Arc<StreamSource>> {
    registry()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&id)
        .and_then(Weak::upgrade)
}

/// How a WAV file stores its values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcmFormat {
    I16,
    I24,
    I32,
    F32,
}

impl PcmFormat {
    /// Bytes per value.
    pub fn bytes(self) -> usize {
        match self {
            PcmFormat::I16 => 2,
            PcmFormat::I24 => 3,
            PcmFormat::I32 | PcmFormat::F32 => 4,
        }
    }
}

/// Where a PCM WAV file's frames are and how they are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WavLayout {
    /// Byte offset of the first frame.
    pub data_offset: u64,
    pub frames: u64,
    /// 1 or 2.
    pub channels: u8,
    pub rate: u32,
    pub format: PcmFormat,
    /// The `smpl` chunk's first loop: (start, end exclusive) in frames.
    pub looped: Option<(u32, u32)>,
}

/// Most chunks walked before giving up on a file.
const MAX_CHUNKS: usize = 1024;

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(i)?,
        *b.get(i + 1)?,
        *b.get(i + 2)?,
        *b.get(i + 3)?,
    ]))
}

/// The layout of a PCM WAV file read through `files`, reading only its
/// headers; `None` for anything else (compressed, more than two
/// channels, malformed).
pub fn wav_layout(files: &(impl FileSource + ?Sized), path: &Path) -> Option<WavLayout> {
    let head = files.read_range(path, 0, 12).ok()?;
    if head.get(0..4)? != b"RIFF" || head.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut at = 12u64;
    let mut fmt: Option<(PcmFormat, u8, u32)> = None;
    let mut data: Option<(u64, u64)> = None;
    let mut looped = None;
    for _ in 0..MAX_CHUNKS {
        let h = files.read_range(path, at, 8).ok()?;
        if h.len() < 8 {
            break;
        }
        let id = h.get(0..4)?;
        let size = u64::from(u32_at(&h, 4)?);
        let body = at + 8;
        match id {
            b"fmt " => {
                let b = files.read_range(path, body, size.min(64) as usize).ok()?;
                let mut tag = u16_at(&b, 0)?;
                let channels = u16_at(&b, 2)?;
                let rate = u32_at(&b, 4)?;
                let bits = u16_at(&b, 14)?;
                if tag == 0xFFFE {
                    tag = u16_at(&b, 24)?;
                }
                let format = match (tag, bits) {
                    (1, 16) => PcmFormat::I16,
                    (1, 24) => PcmFormat::I24,
                    (1, 32) => PcmFormat::I32,
                    (3, 32) => PcmFormat::F32,
                    _ => return None,
                };
                if !(1..=2).contains(&channels) || rate == 0 {
                    return None;
                }
                fmt = Some((format, channels as u8, rate));
            }
            b"data" => data = Some((body, size)),
            b"smpl" => {
                let b = files.read_range(path, body, size.min(60) as usize).ok()?;
                if u32_at(&b, 28).is_some_and(|n| n > 0)
                    && let (Some(start), Some(end)) = (u32_at(&b, 44), u32_at(&b, 48))
                {
                    looped = Some((start, end.saturating_add(1)));
                }
            }
            _ => {}
        }
        // Chunks are padded to an even size.
        at = body + size + (size & 1);
    }
    let (format, channels, rate) = fmt?;
    let (data_offset, mut size) = data?;
    // Recorders that stopped early leave sizes past the end of the file.
    if let Some(len) = files.size(path) {
        size = size.min(len.saturating_sub(data_offset));
    }
    let frame = (usize::from(channels) * format.bytes()) as u64;
    let frames = size / frame;
    Some(WavLayout {
        data_offset,
        frames,
        channels,
        rate,
        format,
        looped: looped.filter(|(s, e)| s < e && u64::from(*e) <= frames),
    })
}

/// Decodes whole frames of `bytes` into `out` (interleaved), as far as
/// both reach; returns the frames written. Never allocates.
pub fn decode_pcm(bytes: &[u8], format: PcmFormat, channels: u8, out: &mut [f32]) -> usize {
    let ch = usize::from(channels.max(1));
    let size = format.bytes();
    let frames = (bytes.len() / (size * ch)).min(out.len() / ch);
    for (o, b) in out
        .iter_mut()
        .zip(bytes.chunks_exact(size))
        .take(frames * ch)
    {
        *o = match (format, b) {
            (PcmFormat::I16, &[a, b]) => f32::from(i16::from_le_bytes([a, b])) / 32_768.0,
            (PcmFormat::I24, &[a, b, c]) => {
                (i32::from_le_bytes([0, a, b, c]) >> 8) as f32 / 8_388_608.0
            }
            (PcmFormat::I32, &[a, b, c, d]) => {
                i32::from_le_bytes([a, b, c, d]) as f32 / 2_147_483_648.0
            }
            (PcmFormat::F32, &[a, b, c, d]) => {
                let x = f32::from_le_bytes([a, b, c, d]);
                if x.is_finite() { x } else { 0.0 }
            }
            _ => 0.0,
        };
    }
    frames
}

/// Frames the reader reads into one ring per pass.
const CHUNK_FRAMES: usize = 4096;

/// One voice's streaming buffer: the render asks, the reader fills. All
/// fields are atomics; neither side waits on the other.
#[derive(Debug)]
pub struct Ring {
    /// Two values per frame (the second unused for mono), as `f32` bits.
    data: Box<[AtomicU32]>,
    capacity: usize,
    /// The request: written by the render, `request` last.
    source: AtomicU64,
    start: AtomicU64,
    end: AtomicU64,
    request: AtomicU32,
    /// Frames from `start` the render no longer needs.
    read: AtomicU64,
    /// The request the reader serves, and the frames from `start` it has
    /// written for it.
    served: AtomicU32,
    filled: AtomicU64,
    /// The request whose file failed to read.
    failed: AtomicU32,
}

impl Ring {
    fn new(capacity: usize) -> Ring {
        Ring {
            data: (0..capacity * 2).map(|_| AtomicU32::new(0)).collect(),
            capacity,
            source: AtomicU64::new(0),
            start: AtomicU64::new(0),
            end: AtomicU64::new(0),
            request: AtomicU32::new(0),
            read: AtomicU64::new(0),
            served: AtomicU32::new(0),
            filled: AtomicU64::new(0),
            failed: AtomicU32::new(0),
        }
    }

    /// Asks for frames `start..end` of `source`; returns the request's
    /// generation. Render side.
    pub(crate) fn ask(&self, source: u64, start: u64, end: u64) -> u32 {
        let generation = self.request.load(Ordering::Relaxed).wrapping_add(1).max(1);
        self.source.store(source, Ordering::Relaxed);
        self.start.store(start, Ordering::Relaxed);
        self.end.store(end, Ordering::Relaxed);
        self.read.store(0, Ordering::Relaxed);
        self.request.store(generation, Ordering::Release);
        generation
    }

    /// Value `ch` of frame `frame` for request `generation`, if the reader
    /// has written it. Render side.
    #[inline]
    pub(crate) fn frame(&self, generation: u32, start: u64, frame: u64, ch: usize) -> Option<f32> {
        if self.served.load(Ordering::Acquire) != generation {
            return None;
        }
        let rel = frame.checked_sub(start)?;
        if rel >= self.filled.load(Ordering::Acquire) {
            return None;
        }
        let slot = usize::try_from(rel % self.capacity as u64).ok()? * 2 + ch.min(1);
        Some(f32::from_bits(self.data.get(slot)?.load(Ordering::Relaxed)))
    }

    /// The reader could not read request `generation`'s file: its frames
    /// past the preload are silence, not an underrun.
    #[inline]
    pub(crate) fn ended(&self, generation: u32) -> bool {
        self.failed.load(Ordering::Relaxed) == generation
    }

    /// The render no longer needs frames before `start + done`.
    pub(crate) fn release_to(&self, done: u64) {
        self.read.store(done, Ordering::Release);
    }
}

/// The rings of every voice slot, built with the synth.
#[derive(Debug)]
pub struct Rings {
    rings: Box<[Ring]>,
    underruns: AtomicU64,
}

impl Rings {
    /// `count` rings of `capacity` frames; `None` when the memory cannot
    /// be had (streamed voices then play their preload only).
    pub fn new(count: usize, capacity: usize) -> Option<Rings> {
        let capacity = capacity.max(CHUNK_FRAMES);
        let mut rings = Vec::new();
        rings.try_reserve_exact(count).ok()?;
        for _ in 0..count {
            let mut data = Vec::new();
            data.try_reserve_exact(capacity.checked_mul(2)?).ok()?;
            data.extend((0..capacity * 2).map(|_| AtomicU32::new(0)));
            let mut ring = Ring::new(0);
            ring.data = data.into_boxed_slice();
            ring.capacity = capacity;
            rings.push(ring);
        }
        Some(Rings {
            rings: rings.into_boxed_slice(),
            underruns: AtomicU64::new(0),
        })
    }

    pub fn len(&self) -> usize {
        self.rings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rings.is_empty()
    }

    pub(crate) fn get(&self, i: usize) -> Option<&Ring> {
        self.rings.get(i)
    }

    /// Blocks in which a voice wanted frames the reader had not written.
    pub fn underruns(&self) -> u64 {
        self.underruns.load(Ordering::Relaxed)
    }

    pub(crate) fn underrun(&self) {
        self.underruns.fetch_add(1, Ordering::Relaxed);
    }
}

/// One reader pass: each ring with a request gets at most one chunk of
/// frames. Paths that failed to read are added to `failed` once per
/// request. Returns the frames read. Runs on the reader thread, never
/// the render.
pub fn serve(
    rings: &Rings,
    files: &(impl FileSource + ?Sized),
    failed: &mut Vec<PathBuf>,
) -> usize {
    let mut frames = 0;
    let mut buf: Vec<f32> = Vec::new();
    for ring in rings.rings.iter() {
        let generation = ring.request.load(Ordering::Acquire);
        if generation == 0 {
            continue;
        }
        if ring.served.load(Ordering::Relaxed) != generation {
            ring.filled.store(0, Ordering::Relaxed);
            ring.served.store(generation, Ordering::Release);
        }
        if ring.failed.load(Ordering::Relaxed) == generation {
            continue;
        }
        let start = ring.start.load(Ordering::Relaxed);
        let end = ring.end.load(Ordering::Relaxed);
        let filled = ring.filled.load(Ordering::Relaxed);
        let read = ring.read.load(Ordering::Acquire);
        let total = end.saturating_sub(start);
        let room = (read + ring.capacity as u64).saturating_sub(filled);
        let want = room
            .min(total.saturating_sub(filled))
            .min(CHUNK_FRAMES as u64) as usize;
        if want == 0 {
            continue;
        }
        let Some(src) = lookup(ring.source.load(Ordering::Relaxed)) else {
            ring.failed.store(generation, Ordering::Relaxed);
            continue;
        };
        let l = src.layout;
        let ch = usize::from(l.channels);
        let frame_bytes = ch * l.format.bytes();
        let offset = l.data_offset + (start + filled) * frame_bytes as u64;
        let bytes = files
            .read_range(&src.path, offset, want * frame_bytes)
            .unwrap_or_default();
        buf.clear();
        buf.resize(want * ch, 0.0);
        let got = decode_pcm(&bytes, l.format, l.channels, &mut buf);
        for (f, frame) in buf.chunks_exact(ch).take(got).enumerate() {
            let slot = ((filled + f as u64) % ring.capacity as u64) as usize * 2;
            for (c, v) in frame.iter().enumerate() {
                if let Some(cell) = ring.data.get(slot + c) {
                    cell.store(v.to_bits(), Ordering::Relaxed);
                }
            }
        }
        // A request that changed meanwhile gets its frames from scratch.
        if ring.request.load(Ordering::Acquire) == generation {
            ring.filled.store(filled + got as u64, Ordering::Release);
        }
        if got < want {
            ring.failed.store(generation, Ordering::Relaxed);
            failed.push(src.path.clone());
        }
        frames += got;
    }
    frames
}
