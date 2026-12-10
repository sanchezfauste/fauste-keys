//! Disk streaming of large PCM WAV samples (spec §4.2 of Phase 4): the
//! WAV layout, PCM decoding of byte ranges, the streamed sources and the
//! per-voice rings the reader fills.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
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
    registry()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(source.id, Arc::downgrade(&source));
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

impl Drop for StreamSource {
    fn drop(&mut self) {
        registry()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&self.id);
    }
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
    let (data_offset, size) = data?;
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
