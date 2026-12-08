use fk_midi::MidiMessage;

#[test]
fn note_on_velocity_zero_is_note_off() {
    assert_eq!(
        MidiMessage::parse(&[0x91, 60, 0]),
        Some(MidiMessage::NoteOff {
            ch: 1,
            key: 60,
            vel: 0
        })
    );
    assert_eq!(
        MidiMessage::parse(&[0x90, 60, 100]),
        Some(MidiMessage::NoteOn {
            ch: 0,
            key: 60,
            vel: 100
        })
    );
}

#[test]
fn parse_rejects_status_less_bytes() {
    assert_eq!(MidiMessage::parse(&[60, 100]), None);
    assert_eq!(MidiMessage::parse(&[]), None);
    assert_eq!(MidiMessage::parse(&[0x90, 60]), None);
    assert_eq!(MidiMessage::parse(&[0xF8]), None);
}

#[test]
fn pitch_bend_is_centered() {
    assert_eq!(
        MidiMessage::parse(&[0xE0, 0x00, 0x40]),
        Some(MidiMessage::PitchBend { ch: 0, value: 0 })
    );
    assert_eq!(
        MidiMessage::parse(&[0xE0, 0x7F, 0x7F]),
        Some(MidiMessage::PitchBend { ch: 0, value: 8191 })
    );
    assert_eq!(
        MidiMessage::parse(&[0xE0, 0x00, 0x00]),
        Some(MidiMessage::PitchBend {
            ch: 0,
            value: -8192
        })
    );
}

#[test]
fn data_bytes_are_masked_to_seven_bits() {
    assert_eq!(MidiMessage::parse(&[0xB0, 0xFF, 0x80]), None);
}

#[test]
fn round_trip_to_bytes() {
    for bytes in [
        vec![0x80, 60, 64],
        vec![0x9F, 61, 1],
        vec![0xA2, 10, 20],
        vec![0xB3, 64, 127],
        vec![0xC4, 5],
        vec![0xD5, 99],
        vec![0xE6, 0x12, 0x34],
    ] {
        let m = MidiMessage::parse(&bytes).unwrap();
        let (out, len) = m.to_bytes();
        assert_eq!(&out[..len], &bytes[..], "{m:?}");
    }
}
