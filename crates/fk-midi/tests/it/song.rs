use fk_midi::testing::{SmfWriter, meta};
use fk_midi::{
    ChannelInfo, Chase, MeterChange, MidiMessage, Song, TempoChange, Timebase, parse_smf,
};

const MAX: usize = 1 << 24;

#[allow(clippy::unwrap_used)]
fn song(bytes: &[u8]) -> Song {
    Song::from_smf(&parse_smf(bytes, MAX).unwrap())
}

fn on(ch: u8, key: u8) -> Vec<u8> {
    vec![0x90 | ch, key, 100]
}

fn off(ch: u8, key: u8) -> Vec<u8> {
    vec![0x80 | ch, key, 0]
}

fn tempo(us: u32) -> Vec<u8> {
    meta(0x51, &us.to_be_bytes()[1..])
}

#[test]
fn events_from_every_track_merge_in_tick_order() {
    let s = song(
        &SmfWriter::new(1, 480)
            .track(&[(0, on(0, 60)), (480, off(0, 60))])
            .track(&[(0, on(1, 64)), (240, off(1, 64))])
            .build(),
    );
    let ticks: Vec<(u64, u8)> = s
        .events
        .iter()
        .map(|e| {
            let ch = match e.msg {
                MidiMessage::NoteOn { ch, .. } | MidiMessage::NoteOff { ch, .. } => ch,
                _ => 99,
            };
            (e.tick, ch)
        })
        .collect();
    assert_eq!(ticks, vec![(0, 0), (0, 1), (240, 1), (480, 0)]);
}

#[test]
fn note_off_sorts_before_note_on_of_the_same_key() {
    let s = song(
        &SmfWriter::new(1, 480)
            .track(&[(480, on(0, 60)), (480, off(0, 60))])
            .track(&[(0, on(0, 60)), (480, off(0, 60))])
            .build(),
    );
    let at_480: Vec<MidiMessage> = s
        .events
        .iter()
        .filter(|e| e.tick == 480)
        .map(|e| e.msg)
        .collect();
    assert!(matches!(at_480[0], MidiMessage::NoteOff { key: 60, .. }));
    assert!(matches!(at_480[1], MidiMessage::NoteOn { key: 60, .. }));
}

#[test]
fn tempo_change_in_another_track_moves_later_notes() {
    let s = song(
        &SmfWriter::new(1, 480)
            .track(&[(0, tempo(500_000)), (960, tempo(250_000))])
            .track(&[(0, on(0, 60)), (1440, off(0, 60))])
            .build(),
    );
    assert_eq!(
        s.tempos,
        vec![
            TempoChange {
                tick: 0,
                us_per_quarter: 500_000
            },
            TempoChange {
                tick: 960,
                us_per_quarter: 250_000
            }
        ]
    );
    assert_eq!(s.events.len(), 2);
}

#[test]
fn no_tempo_means_120_bpm_and_no_meter_means_four_four() {
    let s = song(&SmfWriter::new(0, 480).track(&[(0, on(0, 60))]).build());
    assert_eq!(
        s.tempos,
        vec![TempoChange {
            tick: 0,
            us_per_quarter: 500_000
        }]
    );
    assert_eq!(
        s.meters,
        vec![MeterChange {
            tick: 0,
            bar: 0,
            num: 4,
            den: 4
        }]
    );
    assert_eq!(s.timebase, Timebase::Quarter(480));
}

#[test]
fn meters_count_bars() {
    let s = song(
        &SmfWriter::new(0, 480)
            .track(&[
                (0, meta(0x58, &[4, 2, 24, 8])),
                (3840, meta(0x58, &[3, 2, 24, 8])),
                (2880, off(0, 60)),
            ])
            .build(),
    );
    assert_eq!(s.bar_start(2), 2 * 1920);
    assert_eq!(s.bar_start(3), 2 * 1920 + 1440);
    assert_eq!(s.position(2 * 1920 + 480), (3, 2));
    assert_eq!(s.position(0), (1, 1));
    assert_eq!(s.bars(), 4);
}

#[test]
fn length_is_the_last_event_and_bars_round_up() {
    let s = song(
        &SmfWriter::new(0, 480)
            .track(&[(0, on(0, 60)), (1920 * 2 + 1, off(0, 60))])
            .build(),
    );
    assert_eq!(s.length, 1920 * 2 + 1);
    assert_eq!(s.bars(), 3);
}

#[test]
fn channel_info_names_first_bank_and_program() {
    let s = song(
        &SmfWriter::new(0, 480)
            .track(&[
                (0, vec![0xB3, 0, 8]),
                (0, vec![0xB3, 32, 0]),
                (0, vec![0xC3, 24]),
                (10, on(3, 60)),
                (10, vec![0xC3, 30]),
                (0, vec![0xB5, 7, 100]),
            ])
            .build(),
    );
    assert_eq!(
        s.channels[3],
        ChannelInfo {
            has_notes: true,
            bank: 1024,
            program: 24
        }
    );
    assert!(!s.channels[5].has_notes);
    assert!(!s.channels[0].has_notes);
}

#[test]
fn programs_lists_every_program_change_once() {
    let s = song(
        &SmfWriter::new(0, 480)
            .track(&[
                (0, vec![0xC0, 0]),
                (0, on(0, 60)),
                (10, vec![0xC0, 48]),
                (10, vec![0xC0, 0]),
                (0, on(9, 36)),
            ])
            .build(),
    );
    assert_eq!(s.programs(), vec![(0, 0, 0), (0, 0, 48), (9, 0, 0)]);
}

#[test]
fn smpte_division_counts_ticks_per_second() {
    // −25 fps (0xE7), 40 ticks per frame.
    let s = song(
        &SmfWriter::new(0, u16::from_be_bytes([0xE7, 40]))
            .track(&[(0, on(0, 60))])
            .build(),
    );
    assert_eq!(s.timebase, Timebase::Seconds(1000));
}

#[test]
fn sysex_and_meta_events_are_left_out() {
    let s = song(
        &SmfWriter::new(0, 480)
            .track(&[
                (0, vec![0xF0, 3, 0x7E, 0x7F, 0xF7]),
                (0, meta(0x05, b"la")),
                (0, on(0, 60)),
            ])
            .build(),
    );
    assert_eq!(s.events.len(), 1);
}

fn replay(c: &Chase, ch: u8) -> Vec<MidiMessage> {
    let mut v = Vec::new();
    c.replay(ch, &mut |m| v.push(m));
    v
}

#[test]
fn chase_replays_last_values_in_order() {
    let mut c = Chase::default();
    for m in [
        MidiMessage::ControlChange {
            ch: 2,
            cc: 7,
            value: 100,
        },
        MidiMessage::ControlChange {
            ch: 2,
            cc: 7,
            value: 80,
        },
        MidiMessage::ControlChange {
            ch: 2,
            cc: 0,
            value: 1,
        },
        MidiMessage::ProgramChange { ch: 2, program: 5 },
        MidiMessage::PitchBend { ch: 2, value: 900 },
    ] {
        c.apply(&m);
    }
    assert_eq!(
        replay(&c, 2),
        vec![
            MidiMessage::ControlChange {
                ch: 2,
                cc: 0,
                value: 1
            },
            MidiMessage::ControlChange {
                ch: 2,
                cc: 7,
                value: 80
            },
            MidiMessage::ProgramChange { ch: 2, program: 5 },
            MidiMessage::PitchBend { ch: 2, value: 900 },
        ]
    );
    assert!(replay(&c, 3).is_empty());
}

#[test]
fn chase_ignores_notes_and_mode_messages() {
    let mut c = Chase::default();
    c.apply(&MidiMessage::NoteOn {
        ch: 0,
        key: 60,
        vel: 100,
    });
    c.apply(&MidiMessage::ControlChange {
        ch: 0,
        cc: 121,
        value: 0,
    });
    c.apply(&MidiMessage::ControlChange {
        ch: 0,
        cc: 123,
        value: 0,
    });
    assert!(replay(&c, 0).is_empty());
}

#[test]
fn chase_checkpoints_bound_a_seek() {
    let mut events = Vec::new();
    for i in 0..3000u32 {
        events.push((
            1,
            vec![0xB0 | (i % 3) as u8, (i % 100) as u8, (i % 128) as u8],
        ));
    }
    let s = song(&SmfWriter::new(0, 480).track(&events).build());
    let target = 2500;
    let (start, cp) = s.chase_before(target);
    assert!(start <= target && target - start <= fk_midi::CHASE_STRIDE);
    let mut fast = cp.clone();
    for e in &s.events[start..target] {
        fast.apply(&e.msg);
    }
    let mut slow = Chase::default();
    for e in &s.events[..target] {
        slow.apply(&e.msg);
    }
    for ch in 0..3 {
        assert_eq!(replay(&fast, ch), replay(&slow, ch));
    }
    assert_eq!(s.chase_before(0).0, 0);
    assert!(s.chase_before(usize::MAX).0 <= s.events.len());
}

#[test]
fn a_zero_length_note_keeps_its_order() {
    let s = song(
        &SmfWriter::new(0, 480)
            .track(&[(480, on(0, 60)), (0, off(0, 60))])
            .build(),
    );
    assert!(matches!(
        s.events[0].msg,
        MidiMessage::NoteOn { key: 60, .. }
    ));
    assert!(matches!(
        s.events[1].msg,
        MidiMessage::NoteOff { key: 60, .. }
    ));
}

#[test]
fn r55_key_signatures_are_kept_in_tick_order() {
    let s = song(
        &SmfWriter::new(1, 480)
            .track(&[(0, meta(0x59, &[0xFD, 0])), (1920, meta(0x59, &[2, 1]))])
            .track(&[(0, on(0, 60)), (480, off(0, 60))])
            .build(),
    );
    assert_eq!(
        s.keys,
        vec![
            fk_midi::KeyChange {
                tick: 0,
                fifths: -3,
                minor: false
            },
            fk_midi::KeyChange {
                tick: 1920,
                fifths: 2,
                minor: true
            },
        ]
    );
    let none = song(
        &SmfWriter::new(0, 480)
            .track(&[(0, on(0, 60)), (480, off(0, 60))])
            .build(),
    );
    assert!(none.keys.is_empty());
}

#[test]
fn r55_an_out_of_range_key_signature_is_dropped() {
    let s = song(
        &SmfWriter::new(0, 480)
            .track(&[(0, meta(0x59, &[9, 0])), (0, on(0, 60)), (480, off(0, 60))])
            .build(),
    );
    assert!(s.keys.is_empty());
}
