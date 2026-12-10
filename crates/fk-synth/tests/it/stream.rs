//! Disk streaming: WAV layouts, PCM ranges, streamed samples and rings.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use fk_synth::decode::decode_audio;
use fk_synth::sfz::{DiskFiles, FileSource};
use fk_synth::stream::{PcmFormat, decode_pcm, wav_layout};
use fk_synth::testing::{MemFiles, WavWriter};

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
            .read_range(Path::new("/a.wav"), l.data_offset, l.frames as usize * frame_bytes)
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
        ("not riff", b"RIFX".iter().copied().chain(good[4..].iter().copied()).collect()),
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
    assert_eq!(m.read_range(Path::new("/r.bin"), 10, 5).unwrap(), &bytes[10..15]);
    assert_eq!(DiskFiles.read_range(&path, 10, 5).unwrap(), &bytes[10..15]);
    assert_eq!(DiskFiles.read_range(&path, 250, 50).unwrap(), &bytes[250..]);
    assert_eq!(m.read_range(Path::new("/r.bin"), 250, 50).unwrap(), &bytes[250..]);
    assert!(m.read_range(Path::new("/r.bin"), 300, 5).unwrap().is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}
