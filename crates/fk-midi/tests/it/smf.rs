use fk_midi::testing::{SmfWriter, meta};
use fk_midi::{
    Division, EventKind, MetaEvent, MidiMessage, SmfError, SmfWarning, parse_smf, trailing_chunks,
};
use proptest::prelude::*;

const MAX: usize = 1 << 24;

fn channel(e: &EventKind) -> Option<MidiMessage> {
    match e {
        EventKind::Channel(m) => Some(*m),
        _ => None,
    }
}

#[test]
fn reads_format0_with_tempo_and_notes() {
    let bytes = SmfWriter::new(0, 96)
        .track(&[
            (0, meta(0x51, &[0x07, 0xA1, 0x20])),
            (0, vec![0x90, 60, 100]),
            (96, vec![0x80, 60, 0]),
        ])
        .build();
    let smf = parse_smf(&bytes, MAX).unwrap();
    assert_eq!(smf.format, 0);
    assert_eq!(smf.division, Division::TicksPerQuarter(96));
    let ev = &smf.tracks[0].events;
    assert_eq!(ev[0].kind, EventKind::Meta(MetaEvent::Tempo(500_000)));
    assert_eq!(
        (ev[1].tick, channel(&ev[1].kind)),
        (
            0,
            Some(MidiMessage::NoteOn {
                ch: 0,
                key: 60,
                vel: 100
            })
        )
    );
    assert_eq!(
        (ev[2].tick, channel(&ev[2].kind)),
        (
            96,
            Some(MidiMessage::NoteOff {
                ch: 0,
                key: 60,
                vel: 0
            })
        )
    );
    assert!(smf.warnings.is_empty());
}

#[test]
fn running_status_is_followed() {
    let bytes = SmfWriter::new(0, 96)
        .track(&[
            (0, vec![0x90, 60, 100]),
            (10, vec![64, 90]),
            (10, vec![60, 0]),
        ])
        .build();
    let smf = parse_smf(&bytes, MAX).unwrap();
    let notes: Vec<_> = smf.tracks[0]
        .events
        .iter()
        .filter_map(|e| channel(&e.kind).map(|m| (e.tick, m)))
        .collect();
    assert_eq!(
        notes,
        vec![
            (
                0,
                MidiMessage::NoteOn {
                    ch: 0,
                    key: 60,
                    vel: 100
                }
            ),
            (
                10,
                MidiMessage::NoteOn {
                    ch: 0,
                    key: 64,
                    vel: 90
                }
            ),
            (
                20,
                MidiMessage::NoteOff {
                    ch: 0,
                    key: 60,
                    vel: 0
                }
            ),
        ]
    );
}

#[test]
fn note_on_velocity_zero_is_note_off() {
    let bytes = SmfWriter::new(0, 96)
        .track(&[(0, vec![0x93, 50, 0])])
        .build();
    let smf = parse_smf(&bytes, MAX).unwrap();
    assert_eq!(
        channel(&smf.tracks[0].events[0].kind),
        Some(MidiMessage::NoteOff {
            ch: 3,
            key: 50,
            vel: 0
        })
    );
}

#[test]
fn reads_format1_tracks_separately() {
    let bytes = SmfWriter::new(1, 480)
        .track(&[(0, meta(0x03, b"Tempo map"))])
        .track(&[(480, vec![0x99, 36, 100])])
        .build();
    let smf = parse_smf(&bytes, MAX).unwrap();
    assert_eq!(smf.tracks.len(), 2);
    assert_eq!(
        smf.tracks[0].events[0].kind,
        EventKind::Meta(MetaEvent::TrackName(b"Tempo map".to_vec()))
    );
    assert_eq!(smf.tracks[1].events[0].tick, 480);
}

#[test]
fn sysex_f0_and_f7_forms() {
    let bytes = SmfWriter::new(0, 96)
        .track(&[
            (0, vec![0xF0, 3, 0x43, 0x10, 0xF7]),
            (0, vec![0xF7, 2, 0x01, 0x02]),
        ])
        .build();
    let smf = parse_smf(&bytes, MAX).unwrap();
    assert_eq!(
        smf.tracks[0].events[0].kind,
        EventKind::SysEx(vec![0x43, 0x10, 0xF7])
    );
    assert_eq!(
        smf.tracks[0].events[1].kind,
        EventKind::SysEx(vec![0x01, 0x02])
    );
}

#[test]
fn lyrics_and_markers_are_kept() {
    let bytes = SmfWriter::new(0, 96)
        .track(&[
            (0, meta(0x06, b"Main A")),
            (5, meta(0x05, b"la ")),
            (0, meta(0x58, &[3, 2, 24, 8])),
        ])
        .build();
    let smf = parse_smf(&bytes, MAX).unwrap();
    let ev = &smf.tracks[0].events;
    assert_eq!(
        ev[0].kind,
        EventKind::Meta(MetaEvent::Marker(b"Main A".to_vec()))
    );
    assert_eq!(
        ev[1].kind,
        EventKind::Meta(MetaEvent::Lyric(b"la ".to_vec()))
    );
    assert_eq!(
        ev[2].kind,
        EventKind::Meta(MetaEvent::TimeSignature {
            num: 3,
            denom_pow2: 2,
            clocks: 24,
            thirty_seconds: 8
        })
    );
}

#[test]
fn format2_is_rejected() {
    let bytes = SmfWriter::new(2, 96).track(&[]).build();
    assert_eq!(
        parse_smf(&bytes, MAX).unwrap_err(),
        SmfError::Format2Unsupported
    );
}

#[test]
fn not_an_smf_is_rejected() {
    assert_eq!(parse_smf(b"RIFF....", MAX).unwrap_err(), SmfError::NotSmf);
    assert_eq!(
        parse_smf(b"MThd\0\0\0\x06\0", MAX).unwrap_err(),
        SmfError::BadHeader
    );
}

#[test]
fn too_large_is_rejected_before_parsing() {
    let bytes = SmfWriter::new(0, 96)
        .track(&[(0, vec![0x90, 60, 100])])
        .build();
    assert_eq!(
        parse_smf(&bytes, 10).unwrap_err(),
        SmfError::TooLarge {
            len: bytes.len(),
            max: 10
        }
    );
}

#[test]
fn chunk_length_past_end_is_truncated_error() {
    let body = vec![0x00, 0x90, 60, 100, 0x10, 0x80, 60, 0];
    let bytes = SmfWriter::new(0, 96).raw_track(1000, &body).build();
    let smf = parse_smf(&bytes, MAX).unwrap();
    assert_eq!(smf.tracks[0].events.len(), 2);
    assert_eq!(smf.warnings, vec![SmfWarning::TruncatedTrack { track: 0 }]);
}

#[test]
fn claimed_length_is_not_preallocated() {
    let bytes = SmfWriter::new(0, 96)
        .raw_track(0xFFFF_FFF0, &[0x00, 0x90, 60, 100])
        .build();
    let smf = parse_smf(&bytes, MAX).unwrap();
    assert!(smf.tracks[0].events.capacity() <= 64);
    let sysex = SmfWriter::new(0, 96)
        .raw_track(20, &[0x00, 0xF0, 0x8F, 0xFF, 0xFF, 0x7F, 1, 2])
        .build();
    let smf = parse_smf(&sysex, MAX).unwrap();
    assert!(smf.tracks[0].events.is_empty());
    assert!(!smf.warnings.is_empty());
}

#[test]
fn bad_event_stops_the_track_with_a_warning() {
    // A data byte with no running status yet.
    let bytes = SmfWriter::new(0, 96)
        .track(&[(0, vec![60, 100]), (0, vec![0x90, 60, 100])])
        .build();
    let smf = parse_smf(&bytes, MAX).unwrap();
    assert!(smf.tracks[0].events.is_empty());
    assert!(matches!(
        smf.warnings[0],
        SmfWarning::BadEvent { track: 0, .. }
    ));
}

#[test]
fn trailing_chunks_yields_bytes_after_tracks() {
    let bytes = SmfWriter::new(0, 96)
        .track(&[])
        .chunk(*b"CASM", &[1, 2, 3, 4])
        .build();
    let chunks: Vec<_> = trailing_chunks(&bytes).collect();
    assert_eq!(chunks, vec![(*b"CASM", &[1u8, 2, 3, 4][..])]);
}

#[test]
fn trailing_chunks_stops_at_a_lying_length() {
    let mut bytes = SmfWriter::new(0, 96)
        .track(&[])
        .chunk(*b"CASM", &[1, 2])
        .build();
    let n = bytes.len();
    bytes[n - 3] = 0x40; // the CASM length's low bytes now claim far more than exists
    let chunks: Vec<_> = trailing_chunks(&bytes).collect();
    assert!(chunks.is_empty());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]
    #[test]
    fn random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
        let _ = parse_smf(&bytes, MAX);
        let _ = trailing_chunks(&bytes).count();
    }

    #[test]
    fn mutated_files_never_panic(pos in 0usize..64, value in any::<u8>()) {
        let mut bytes = SmfWriter::new(1, 96)
            .track(&[(0, meta(0x51, &[7, 0xA1, 0x20])), (0, vec![0x90, 60, 100]), (96, vec![0x80, 60, 0])])
            .track(&[(0, vec![0xF0, 2, 1, 0xF7])])
            .chunk(*b"CASM", &[0; 8])
            .build();
        let i = pos % bytes.len();
        bytes[i] = value;
        let _ = parse_smf(&bytes, MAX);
        let _ = trailing_chunks(&bytes).count();
    }
}
