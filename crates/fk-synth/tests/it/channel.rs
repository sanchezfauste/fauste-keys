use fk_midi::MidiMessage;
use fk_synth::channel::{ChannelChange, ChannelState};

fn cc(c: &mut ChannelState, cc: u8, value: u8) -> ChannelChange {
    c.apply(&MidiMessage::ControlChange { ch: 0, cc, value })
}

#[test]
fn gm_defaults() {
    let c = ChannelState::default();
    assert_eq!((c.volume(), c.expression(), c.pan()), (100, 127, 64));
    assert_eq!(c.bend_range_cents(), 200.0);
    assert_eq!((c.reverb(), c.chorus()), (40, 0));
    assert_eq!((c.damper(), c.sostenuto(), c.soft()), (0, false, false));
    assert_eq!((c.bank(), c.program()), (0, 0));
}

#[test]
fn bank_select_then_program() {
    let mut c = ChannelState::default();
    cc(&mut c, 0, 8);
    cc(&mut c, 32, 3);
    let change = c.apply(&MidiMessage::ProgramChange { ch: 0, program: 25 });
    assert_eq!(change, ChannelChange::Program);
    assert_eq!(c.bank(), 8 * 128 + 3);
    assert_eq!(c.program(), 25);
}

#[test]
fn rpn0_sets_bend_range() {
    let mut c = ChannelState::default();
    cc(&mut c, 101, 0);
    cc(&mut c, 100, 0);
    cc(&mut c, 6, 12);
    cc(&mut c, 38, 50);
    assert_eq!(c.bend_range_cents(), 1250.0);
    c.apply(&MidiMessage::PitchBend { ch: 0, value: 8191 });
    assert!((c.bend_cents() - 1250.0).abs() < 0.2, "{}", c.bend_cents());
    c.apply(&MidiMessage::PitchBend {
        ch: 0,
        value: -8192,
    });
    assert!((c.bend_cents() + 1250.0).abs() < 1e-3);
}

#[test]
fn rpn_null_ignores_data_entry() {
    let mut c = ChannelState::default();
    cc(&mut c, 101, 127);
    cc(&mut c, 100, 127);
    cc(&mut c, 6, 24);
    assert_eq!(c.bend_range_cents(), 200.0);
    // An NRPN selection also deselects the RPN.
    cc(&mut c, 101, 0);
    cc(&mut c, 100, 0);
    cc(&mut c, 99, 1);
    cc(&mut c, 6, 24);
    assert_eq!(c.bend_range_cents(), 200.0);
}

#[test]
fn rpn1_fine_and_rpn2_coarse_tuning() {
    let mut c = ChannelState::default();
    cc(&mut c, 101, 0);
    cc(&mut c, 100, 1);
    cc(&mut c, 6, 96);
    cc(&mut c, 38, 0);
    assert!(
        (c.fine_tune_cents() - 50.0).abs() < 1e-3,
        "{}",
        c.fine_tune_cents()
    );
    cc(&mut c, 100, 2);
    cc(&mut c, 6, 62);
    assert_eq!(c.coarse_tune(), -2);
    assert!((c.mods().pitch_cents - (50.0 - 200.0)).abs() < 1e-3);
}

#[test]
fn cc121_resets_the_right_controllers() {
    let mut c = ChannelState::default();
    cc(&mut c, 7, 50);
    cc(&mut c, 10, 10);
    cc(&mut c, 91, 90);
    cc(&mut c, 11, 20);
    cc(&mut c, 1, 100);
    cc(&mut c, 64, 127);
    cc(&mut c, 66, 127);
    cc(&mut c, 67, 127);
    c.apply(&MidiMessage::PitchBend { ch: 0, value: 4000 });
    c.apply(&MidiMessage::ChannelPressure { ch: 0, value: 90 });
    cc(&mut c, 101, 0);
    cc(&mut c, 100, 0);
    let change = cc(&mut c, 121, 0);
    assert_eq!(change, ChannelChange::ResetControllers);
    assert_eq!((c.expression(), c.modulation(), c.pressure()), (127, 0, 0));
    assert_eq!((c.damper(), c.sostenuto(), c.soft()), (0, false, false));
    assert_eq!(c.bend_cents(), 0.0);
    assert_eq!((c.volume(), c.pan(), c.reverb()), (50, 10, 90), "kept");
    cc(&mut c, 6, 24);
    assert_eq!(c.bend_range_cents(), 200.0, "the RPN selection was reset");
}

#[test]
fn cc123_is_notes_off_and_cc120_sound_off() {
    let mut c = ChannelState::default();
    assert_eq!(cc(&mut c, 123, 0), ChannelChange::NotesOff);
    assert_eq!(cc(&mut c, 120, 0), ChannelChange::SoundOff);
    for mode in [124, 125, 126, 127] {
        assert_eq!(cc(&mut c, mode, 0), ChannelChange::NotesOff);
    }
}

#[test]
fn pedal_changes_are_reported() {
    let mut c = ChannelState::default();
    assert_eq!(cc(&mut c, 64, 30), ChannelChange::Damper);
    assert_eq!(c.damper(), 30);
    assert_eq!(cc(&mut c, 64, 30), ChannelChange::None, "no change");
    assert_eq!(cc(&mut c, 66, 100), ChannelChange::Sostenuto);
    assert!(c.sostenuto());
    assert_eq!(cc(&mut c, 66, 90), ChannelChange::None);
    assert_eq!(cc(&mut c, 66, 10), ChannelChange::Sostenuto);
    assert_eq!(cc(&mut c, 67, 100), ChannelChange::None);
    assert!(c.soft());
}

#[test]
fn mods_follow_controllers() {
    let mut c = ChannelState::default();
    cc(&mut c, 7, 127);
    cc(&mut c, 11, 127);
    cc(&mut c, 10, 0);
    cc(&mut c, 91, 127);
    cc(&mut c, 93, 0);
    cc(&mut c, 1, 127);
    let m = c.mods();
    assert_eq!(m.gain, 1.0);
    assert_eq!(m.pan, -1.0);
    assert_eq!((m.reverb, m.chorus), (1.0, 0.0));
    assert!((m.vibrato_extra_cents - 50.0).abs() < 1e-3);
    cc(&mut c, 7, 64);
    assert!((c.mods().gain - (64.0f32 / 127.0).powi(2)).abs() < 1e-6);
}

#[test]
fn data_entry_msb_alone_sets_whole_semitones() {
    let mut c = ChannelState::default();
    cc(&mut c, 101, 0);
    cc(&mut c, 100, 0);
    cc(&mut c, 38, 99);
    cc(&mut c, 6, 12);
    assert_eq!(c.bend_range_cents(), 1200.0);
}

#[test]
fn controller_values_are_kept() {
    let mut c = ChannelState::default();
    assert_eq!(c.controller(64), 0);
    assert_eq!(c.controller(7), 100);
    assert_eq!(c.controller(11), 127);
    assert_eq!(c.controller(10), 64);
    cc(&mut c, 64, 100);
    assert_eq!(c.controller(64), 100);
    cc(&mut c, 20, 33);
    assert_eq!(c.controller(20), 33);
    cc(&mut c, 121, 0);
    assert_eq!(c.controller(64), 0);
    assert_eq!(c.controller(11), 127);
    assert_eq!(c.controller(20), 33, "121 resets only its own list");
}
