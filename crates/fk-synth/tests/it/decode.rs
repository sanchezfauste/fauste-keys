use std::sync::Arc;

use fk_midi::MidiMessage;
use fk_model::config::SampleStorage;
use fk_synth::decode::{DecodeError, decode_audio};
use fk_synth::sf2::{LoadOptions, load_sf2};
use fk_synth::testing::{Sf2Writer, WavWriter};
use fk_synth::{Buses, Synth, SynthSettings};
use proptest::prelude::*;

use crate::support::rising_crossings;

const BUDGET: u64 = 1 << 30;

fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_default()
}

fn ramp(n: usize) -> Vec<f32> {
    (0..n).map(|i| (i as f32 / n as f32) * 1.8 - 0.9).collect()
}

#[test]
fn wav_16_24_float_decode() {
    let values = ramp(64);
    for (bits, float, tol) in [
        (16, false, 1.0 / 32768.0),
        (24, false, 1.0 / 8e6),
        (32, true, 1e-7),
    ] {
        let bytes = WavWriter::new(22_050, 2)
            .bits(bits)
            .float(float)
            .samples(&values)
            .build();
        let d = decode_audio(&bytes, "wav", BUDGET).unwrap();
        assert_eq!(
            (d.rate, d.channels, d.samples.len()),
            (22_050, 2, 64),
            "{bits}"
        );
        for (a, b) in d.samples.iter().zip(&values) {
            assert!((a - b).abs() <= tol * 1.5, "{bits}: {a} vs {b}");
        }
        assert_eq!(d.loop_points, None);
    }
}

#[test]
fn wav_smpl_loop_is_read() {
    let bytes = WavWriter::new(44_100, 1)
        .samples(&ramp(100))
        .loop_points(Some((10, 90)))
        .build();
    let d = decode_audio(&bytes, "wav", BUDGET).unwrap();
    assert_eq!(d.loop_points, Some((10, 90)));
}

fn check_sine(name: &str, channels: u8) -> Result<(), DecodeError> {
    let d = decode_audio(
        &fixture(name),
        name.rsplit('.').next().unwrap_or(""),
        BUDGET,
    )?;
    assert_eq!((d.rate, d.channels), (44_100, channels), "{name}");
    let frames = d.samples.len() / usize::from(channels);
    assert!(
        (frames as i64 - 11_025).abs() <= 220,
        "{name}: {frames} frames"
    );
    let left: Vec<f32> = d
        .samples
        .iter()
        .step_by(usize::from(channels))
        .copied()
        .collect();
    let hz = rising_crossings(&left) as f32 / (frames as f32 / 44_100.0);
    assert!((hz - 440.0).abs() <= 6.0, "{name}: {hz} Hz");
    Ok(())
}

#[test]
fn flac_and_vorbis_decode() {
    check_sine("sine-440-mono.flac", 1).unwrap();
    check_sine("sine-440-mono.ogg", 1).unwrap();
    check_sine("sine-440-stereo.ogg", 2).unwrap();
}

#[test]
fn more_than_two_channels_keep_two() {
    let values: Vec<f32> = (0..30).map(|i| (i % 3) as f32 * 0.25).collect();
    let bytes = WavWriter::new(48_000, 3).samples(&values).build();
    let d = decode_audio(&bytes, "wav", BUDGET).unwrap();
    assert_eq!((d.channels, d.samples.len()), (2, 20));
    assert!(
        d.samples
            .chunks(2)
            .all(|f| f[0].abs() < 1e-3 && (f[1] - 0.25).abs() < 1e-3)
    );
}

#[test]
fn decode_rejects_truncated_and_empty() {
    let flac = fixture("sine-440-mono.flac");
    match decode_audio(&flac[..flac.len() / 2], "flac", BUDGET) {
        Ok(d) => assert!(d.samples.len() < 11_025),
        Err(e) => assert!(
            matches!(e, DecodeError::Corrupt | DecodeError::Unsupported),
            "{e:?}"
        ),
    }
    let empty = WavWriter::new(48_000, 1).samples(&[]).build();
    assert_eq!(
        decode_audio(&empty, "wav", BUDGET).unwrap_err(),
        DecodeError::Empty
    );
    assert_eq!(
        decode_audio(b"not audio at all", "xyz", BUDGET).unwrap_err(),
        DecodeError::Unsupported
    );
}

#[test]
fn decoding_stops_at_the_budget() {
    let bytes = WavWriter::new(48_000, 1).samples(&ramp(10_000)).build();
    assert_eq!(
        decode_audio(&bytes, "wav", 1000).unwrap_err(),
        DecodeError::TooLarge
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn decoder_is_total(data in proptest::collection::vec(any::<u8>(), 0..512), ext in "wav|flac|ogg|xyz") {
        let _ = decode_audio(&data, &ext, BUDGET);
    }

    #[test]
    fn mutated_fixtures_do_not_panic(edits in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..6), which in 0usize..3) {
        let (name, ext) = [("sine-440-mono.flac", "flac"), ("sine-440-mono.ogg", "ogg"), ("sine-440-stereo.ogg", "ogg")][which];
        let mut bytes = fixture(name);
        let n = bytes.len().max(1);
        for (at, v) in edits {
            if let Some(b) = bytes.get_mut(at % n) {
                *b = v;
            }
        }
        let _ = decode_audio(&bytes, ext, BUDGET);
    }
}

#[test]
fn sf3_sample_is_decoded() {
    let ogg = fixture("sine-440-mono.ogg");
    let bytes = Sf2Writer::new()
        .compressed_sample("sine", &ogg, 44_100, 69, Some((0, 11_000)))
        .instrument("i", &[&[(54, 1i16.to_le_bytes()), (53, [0, 0])]])
        .preset("P", 0, 0, &[&[(41, [0, 0])]])
        .build();
    let opts = LoadOptions {
        storage: SampleStorage::F32,
        max_sample_bytes: BUDGET,
        max_regions: 100_000,
        max_sfz_text_bytes: 1 << 24,
        stream_threshold_bytes: 0,
        preload_frames: 0,
    };
    let bank = load_sf2(&bytes, &opts).unwrap();
    assert!(bank.warnings.is_empty(), "{:?}", bank.warnings);
    let preset = bank.find(0, 0).unwrap();
    let mut synth = Synth::new(&SynthSettings {
        sample_rate: 44_100,
        max_voices: 8,
        groups: 1,
        max_block: 441,
        steal_fade_ms: 2.0,
        release_tail_limit_ms: 10_000,
        stream_buffer_frames: 0,
        insert_channels: 0,
    });
    synth.set_instrument(0, 0, Some(Arc::clone(&preset.instrument)));
    synth.handle(
        0,
        &MidiMessage::NoteOn {
            ch: 0,
            key: 69,
            vel: 127,
        },
    );
    let mut out = Vec::new();
    let mut b = Buses::new(441);
    for _ in 0..100 {
        b.clear(441);
        synth.render(&mut b, 0, 441);
        out.extend_from_slice(&b.dry[0][..441]);
    }
    let hz = rising_crossings(&out[4410..]) as f32 / 0.9;
    assert!((hz - 440.0).abs() <= 5.0, "{hz}");
}

#[test]
fn sf3_loop_points_are_relative_to_each_decoded_sample() {
    let ogg = fixture("sine-440-mono.ogg");
    let bytes = Sf2Writer::new()
        .compressed_sample("first", &ogg, 44_100, 69, Some((0, 11_000)))
        .compressed_sample("second", &ogg, 44_100, 69, Some((5000, 10_000)))
        .instrument("i", &[&[(54, 1i16.to_le_bytes()), (53, [1, 0])]])
        .preset("P", 0, 0, &[&[(41, [0, 0])]])
        .build();
    let opts = LoadOptions {
        storage: SampleStorage::F32,
        max_sample_bytes: BUDGET,
        max_regions: 100_000,
        max_sfz_text_bytes: 1 << 24,
        stream_threshold_bytes: 0,
        preload_frames: 0,
    };
    let bank = load_sf2(&bytes, &opts).unwrap();
    let r = &bank.find(0, 0).unwrap().instrument.regions[0];
    assert_eq!((r.loop_start, r.loop_end), (5000, 10_000));
}
