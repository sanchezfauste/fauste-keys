//! The song's score data (Phase 7 design §7.2).

use fk_engine::loader::load_song_file;
use fk_midi::testing::{SmfWriter, meta};
use fk_model::score::ScoreNote;

#[allow(clippy::unwrap_used)]
fn load(bytes: &[u8]) -> fk_engine::loader::SongFile {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("s.mid");
    std::fs::write(&p, bytes).unwrap();
    load_song_file(&p, 1 << 24).unwrap()
}

#[test]
fn r55_a_song_gives_each_channel_its_notes_meters_and_keys() {
    let bytes = SmfWriter::new(1, 480)
        .track(&[(0, meta(0x58, &[3, 2, 24, 8])), (0, meta(0x59, &[0xFE, 0]))])
        .track(&[
            (0, vec![0x92, 64, 90]),
            (0, vec![0x92, 67, 90]),
            (480, vec![0x82, 64, 0]),
            (0, vec![0x92, 67, 0]),
            // A note-on with velocity 0 ends a note too.
            (0, vec![0x95, 40, 80]),
            (240, vec![0x95, 40, 0]),
            // Left sounding: ends with the song.
            (0, vec![0x95, 41, 80]),
            (720, vec![0xB0, 7, 100]),
        ])
        .build();
    let f = load(&bytes);
    let s = f.score.expect("a quarter-note song has a score");
    assert_eq!(s.ticks_per_quarter, 480);
    assert_eq!(s.meters, vec![(0, 3, 4)]);
    assert_eq!(s.keys, vec![(0, -2)]);
    assert_eq!(
        s.channels[2],
        vec![
            ScoreNote {
                start: 0,
                end: 480,
                key: 64
            },
            ScoreNote {
                start: 0,
                end: 480,
                key: 67
            },
        ]
    );
    assert_eq!(
        s.channels[5],
        vec![
            ScoreNote {
                start: 480,
                end: 720,
                key: 40
            },
            ScoreNote {
                start: 720,
                end: 1440,
                key: 41
            },
        ]
    );
    assert!(s.channels[0].is_empty());
    assert_eq!(s.length, 1440);
    // No lyrics: the busiest high channel.
    assert_eq!(s.melody, Some(2));
}

#[test]
fn r55_an_smpte_song_has_no_score() {
    // Division 0xE728: 25 frames of 40 ticks.
    let bytes = SmfWriter::new(0, 0xE728)
        .track(&[(0, vec![0x90, 60, 100]), (40, vec![0x80, 60, 0])])
        .build();
    assert!(load(&bytes).score.is_none());
}
