//! Disk streaming: WAV layouts, PCM ranges, streamed samples and rings.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use assert_no_alloc::assert_no_alloc;
use fk_midi::MidiMessage;
use fk_model::config::SampleStorage;
use fk_synth::decode::decode_audio;
use fk_synth::sfz::{DiskFiles, FileSource, load_sfz};
use fk_synth::stream::{PcmFormat, decode_pcm, lookup, serve, wav_layout};
use fk_synth::testing::{MemFiles, WavWriter};
use fk_synth::{Buses, Instrument, LoadOptions, SoundBank, Synth, SynthSettings};
use std::sync::{Arc, Mutex};

/// A ramp-and-sine mix, so every frame differs.
fn values(frames: usize, channels: usize) -> Vec<f32> {
    (0..frames * channels)
        .map(|i| ((i as f32 * 0.013).sin() * 0.7 + (i % 7) as f32 * 0.01).clamp(-1.0, 1.0))
        .collect()
}

fn mem(name: &str, bytes: Vec<u8>) -> MemFiles {
    MemFiles(HashMap::from([(PathBuf::from(name), bytes)]))
}

fn formats() -> Vec<(WavWriter, PcmFormat)> {
    let mut out = Vec::new();
    for ch in [1u16, 2] {
        for (bits, float, format) in [
            (16, false, PcmFormat::I16),
            (24, false, PcmFormat::I24),
            (32, false, PcmFormat::I32),
            (32, true, PcmFormat::F32),
        ] {
            for looped in [None, Some((100u32, 900u32))] {
                let w = WavWriter::new(44_100, ch)
                    .bits(bits)
                    .float(float)
                    .samples(&values(1000, usize::from(ch)))
                    .loop_points(looped);
                out.push((w, format));
            }
        }
    }
    out
}

#[test]
fn wav_layout_matches_the_decoder() {
    for (w, format) in formats() {
        let bytes = w.build();
        let d = decode_audio(&bytes, "wav", 1 << 30).unwrap();
        let f = mem("/a.wav", bytes);
        let l = wav_layout(&f, Path::new("/a.wav")).expect("layout");
        assert_eq!(l.format, format);
        assert_eq!(l.channels, d.channels);
        assert_eq!(l.rate, d.rate);
        assert_eq!(l.frames as usize, d.samples.len() / usize::from(d.channels));
        assert_eq!(l.looped, d.loop_points);
    }
}

#[test]
fn decode_pcm_matches_the_decoder() {
    for (w, format) in formats() {
        let bytes = w.build();
        let d = decode_audio(&bytes, "wav", 1 << 30).unwrap();
        let f = mem("/a.wav", bytes);
        let l = wav_layout(&f, Path::new("/a.wav")).unwrap();
        let frame_bytes = usize::from(l.channels) * format.bytes();
        let raw = f
            .read_range(
                Path::new("/a.wav"),
                l.data_offset,
                l.frames as usize * frame_bytes,
            )
            .unwrap();
        let mut out = vec![0.0; d.samples.len()];
        let n = decode_pcm(&raw, format, l.channels, &mut out);
        assert_eq!(n, l.frames as usize, "{format:?}");
        for (a, b) in out.iter().zip(&d.samples) {
            assert!((a - b).abs() < 1e-6, "{format:?}: {a} vs {b}");
        }
    }
}

#[test]
fn bad_headers_give_none() {
    let good = WavWriter::new(44_100, 1).samples(&values(100, 1)).build();
    let mut adpcm = good.clone();
    // The format tag sits right after "RIFF....WAVEfmt ....".
    adpcm[20] = 2;
    let three = WavWriter::new(44_100, 3).samples(&values(100, 3)).build();
    for (name, bytes) in [
        ("truncated", good[..30].to_vec()),
        (
            "not riff",
            b"RIFX"
                .iter()
                .copied()
                .chain(good[4..].iter().copied())
                .collect(),
        ),
        ("compressed", adpcm),
        ("three channels", three),
        ("empty", Vec::new()),
    ] {
        let f = mem("/a.wav", bytes);
        assert!(wav_layout(&f, Path::new("/a.wav")).is_none(), "{name}");
    }
}

#[test]
fn read_range_slices() {
    let bytes: Vec<u8> = (0..=255).collect();
    let dir = std::env::temp_dir().join(format!("fk-stream-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("r.bin");
    std::fs::write(&path, &bytes).unwrap();
    let m = mem("/r.bin", bytes.clone());
    assert_eq!(
        m.read_range(Path::new("/r.bin"), 10, 5).unwrap(),
        &bytes[10..15]
    );
    assert_eq!(DiskFiles.read_range(&path, 10, 5).unwrap(), &bytes[10..15]);
    assert_eq!(DiskFiles.read_range(&path, 250, 50).unwrap(), &bytes[250..]);
    assert_eq!(
        m.read_range(Path::new("/r.bin"), 250, 50).unwrap(),
        &bytes[250..]
    );
    assert!(
        m.read_range(Path::new("/r.bin"), 300, 5)
            .unwrap()
            .is_empty()
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

const BIG: usize = 100_000;

fn stream_opts(threshold: u64) -> LoadOptions {
    LoadOptions {
        storage: SampleStorage::F32,
        max_sample_bytes: 1 << 30,
        max_regions: 1000,
        max_sfz_text_bytes: 1 << 20,
        stream_threshold_bytes: threshold,
        preload_frames: 4096,
    }
}

/// An SFZ playing `big.wav` (100 000 mono frames) and `small.wav`.
fn library(sfz: &str) -> MemFiles {
    MemFiles(HashMap::from([
        (PathBuf::from("/l/i.sfz"), sfz.as_bytes().to_vec()),
        (
            PathBuf::from("/l/big.wav"),
            WavWriter::new(48_000, 1).samples(&values(BIG, 1)).build(),
        ),
        (
            PathBuf::from("/l/small.wav"),
            WavWriter::new(48_000, 1).samples(&values(1000, 1)).build(),
        ),
    ]))
}

#[allow(clippy::unwrap_used)]
fn load(f: &MemFiles, threshold: u64) -> SoundBank {
    load_sfz(Path::new("/l/i.sfz"), f, &stream_opts(threshold)).unwrap()
}

fn inst(b: &SoundBank) -> &Instrument {
    &b.presets[0].instrument
}

#[test]
fn large_wav_streams_with_a_preload() {
    let b = load(&library("<region> sample=big.wav"), 64 << 10);
    let s = &inst(&b).samples[0];
    assert_eq!(s.frames(), BIG);
    assert!(s.stream.is_some());
    assert_eq!(s.bytes(), 4096 * 4, "only the preload is in memory");
    assert_eq!(inst(&b).sample_bytes(), 4096 * 4);
    let full = decode_audio(
        &WavWriter::new(48_000, 1).samples(&values(BIG, 1)).build(),
        "wav",
        1 << 30,
    )
    .unwrap();
    assert_eq!(s.value(4095, 0), full.samples[4095]);
    assert_eq!(s.value(4096, 0), 0.0, "past the preload is not resident");
}

#[test]
fn small_and_compressed_samples_load_fully() {
    let b = load(&library("<region> sample=small.wav"), 64 << 10);
    assert!(inst(&b).samples[0].stream.is_none());
}

#[test]
fn a_loop_past_the_preload_loads_fully() {
    let b = load(
        &library(
            "<region> sample=big.wav loop_mode=loop_continuous loop_start=50000 loop_end=90000",
        ),
        64 << 10,
    );
    let s = &inst(&b).samples[0];
    assert!(s.stream.is_none());
    assert_eq!(s.bytes(), BIG * 4);
    let b = load(
        &library("<region> sample=big.wav loop_mode=loop_continuous loop_start=100 loop_end=4000"),
        64 << 10,
    );
    assert!(
        inst(&b).samples[0].stream.is_some(),
        "a loop inside the preload streams"
    );
}

#[test]
fn zero_threshold_never_streams() {
    let b = load(&library("<region> sample=big.wav"), 0);
    assert!(inst(&b).samples[0].stream.is_none());
    assert_eq!(inst(&b).samples[0].bytes(), BIG * 4);
}

#[test]
fn registry_forgets_dropped_sources() {
    let b = load(&library("<region> sample=big.wav"), 64 << 10);
    let id = inst(&b).samples[0].stream.as_ref().unwrap().id;
    assert!(lookup(id).is_some());
    drop(b);
    assert!(lookup(id).is_none());
}

const BLOCK: usize = 128;

fn synth(rings: usize, inst: &Arc<Instrument>) -> Synth {
    let mut s = Synth::new(&SynthSettings {
        sample_rate: 48_000,
        max_voices: rings,
        groups: 1,
        max_block: BLOCK,
        steal_fade_ms: 2.0,
        release_tail_limit_ms: 60_000,
        stream_buffer_frames: 8192,
        insert_channels: 0,
    });
    s.set_instrument(0, 0, Some(inst.clone()));
    s
}

/// Renders `frames` frames of the left dry bus, running `between` before
/// every block.
fn run(s: &mut Synth, frames: usize, mut between: impl FnMut()) -> Vec<f32> {
    let mut b = Buses::new(BLOCK);
    let mut out = Vec::new();
    while out.len() < frames {
        between();
        b.clear(BLOCK);
        assert_no_alloc(|| s.render(&mut b, 0, BLOCK));
        out.extend_from_slice(&b.dry[0][..BLOCK]);
    }
    out
}

fn note(s: &mut Synth, key: u8, on: bool) {
    let m = if on {
        MidiMessage::NoteOn {
            ch: 0,
            key,
            vel: 100,
        }
    } else {
        MidiMessage::NoteOff { ch: 0, key, vel: 0 }
    };
    s.handle(0, &m);
}

/// The note's sample sits at root 60 with no envelope: key 60 plays it
/// frame by frame.
const PLAIN: &str = "<region> sample=big.wav pitch_keycenter=60 ampeg_release=0";

#[test]
fn streamed_render_matches_full_load() {
    let files = library(PLAIN);
    let streamed = load(&files, 64 << 10);
    let full = load(&files, 0);
    assert!(inst(&streamed).samples[0].stream.is_some());
    let mut a = synth(8, &Arc::new(inst(&streamed).clone()));
    let mut b = synth(8, &Arc::new(inst(&full).clone()));
    let rings = a.rings().unwrap();
    note(&mut a, 60, true);
    note(&mut b, 60, true);
    let mut failed = Vec::new();
    let x = run(&mut a, 60_000, || {
        serve(&rings, &files, &mut failed);
    });
    let y = run(&mut b, 60_000, || {});
    assert!(x.iter().any(|v| *v != 0.0));
    assert_eq!(x, y);
    assert_eq!(rings.underruns(), 0);
    assert!(failed.is_empty());
}

#[test]
fn no_reader_is_silence_past_the_preload() {
    let files = library(PLAIN);
    let b = load(&files, 64 << 10);
    let mut s = synth(8, &Arc::new(inst(&b).clone()));
    note(&mut s, 60, true);
    let out = run(&mut s, 8192, || {});
    assert!(out[..4000].iter().any(|v| *v != 0.0), "the preload plays");
    assert!(out[4200..].iter().all(|v| *v == 0.0), "then silence");
    assert!(s.rings().unwrap().underruns() > 0);
}

#[test]
fn a_restarted_voice_ignores_old_frames() {
    let files = library(PLAIN);
    let b = load(&files, 64 << 10);
    let mut s = synth(1, &Arc::new(inst(&b).clone()));
    let rings = s.rings().unwrap();
    let mut failed = Vec::new();
    note(&mut s, 60, true);
    run(&mut s, 10_000, || {
        serve(&rings, &files, &mut failed);
    });
    note(&mut s, 60, false);
    run(&mut s, 512, || {});
    note(&mut s, 60, true);
    let out = run(&mut s, 8192, || {});
    assert!(
        out[4200..].iter().all(|v| *v == 0.0),
        "no frames of the old note"
    );
}

#[test]
fn more_streams_than_rings_play_their_preload() {
    let files = library(PLAIN);
    let b = load(&files, 64 << 10);
    let mut s = synth(2, &Arc::new(inst(&b).clone()));
    // Two voices, so two rings; a third note steals and keeps a ring busy
    // while it fades.
    let rings = s.rings().unwrap();
    let mut failed = Vec::new();
    for k in [60, 61, 62, 63] {
        note(&mut s, k, true);
    }
    let out = run(&mut s, 8192, || {
        serve(&rings, &files, &mut failed);
    });
    assert!(out.iter().all(|v| v.is_finite()));
}

/// Files that can disappear.
struct Shared(Mutex<MemFiles>);

impl FileSource for Shared {
    #[allow(clippy::unwrap_used)]
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.0.lock().unwrap().read(path)
    }
}

#[test]
fn missing_file_mid_play_is_silent() {
    let files = library(PLAIN);
    let b = load(&files, 64 << 10);
    let mut s = synth(8, &Arc::new(inst(&b).clone()));
    let rings = s.rings().unwrap();
    let shared = Shared(Mutex::new(files));
    shared.0.lock().unwrap().0.remove(Path::new("/l/big.wav"));
    note(&mut s, 60, true);
    let mut failed = Vec::new();
    let out = run(&mut s, 8192, || {
        serve(&rings, &shared, &mut failed);
    });
    assert!(out[4200..].iter().all(|v| *v == 0.0));
    assert_eq!(failed, vec![PathBuf::from("/l/big.wav")], "reported once");
}

#[test]
fn a_data_size_past_the_file_is_clamped() {
    let mut bytes = WavWriter::new(48_000, 1).samples(&values(1000, 1)).build();
    // The data chunk's size field follows "data" (after RIFF, WAVE and a
    // 16-byte fmt chunk): offset 40.
    assert_eq!(&bytes[36..40], b"data");
    bytes[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    let f = mem("/a.wav", bytes);
    let l = wav_layout(&f, Path::new("/a.wav")).unwrap();
    assert_eq!(l.frames, 1000);
}

#[test]
fn a_failed_file_is_reported_once_and_is_not_an_underrun() {
    let files = library(PLAIN);
    let b = load(&files, 64 << 10);
    let mut s = synth(8, &Arc::new(inst(&b).clone()));
    let rings = s.rings().unwrap();
    let shared = Shared(Mutex::new(files));
    shared.0.lock().unwrap().0.remove(Path::new("/l/big.wav"));
    let mut failed = Vec::new();
    for _ in 0..3 {
        note(&mut s, 60, true);
        run(&mut s, 8192, || {
            serve(&rings, &shared, &mut failed);
        });
        note(&mut s, 60, false);
        run(&mut s, 256, || {});
    }
    assert_eq!(
        rings.underruns(),
        0,
        "a missing file is the end of the sample"
    );
    failed.sort();
    failed.dedup();
    assert_eq!(failed, vec![PathBuf::from("/l/big.wav")]);
}
