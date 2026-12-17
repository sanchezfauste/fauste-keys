use fk_engine::{ACCOMPANIMENT, InputEvent, Render, RenderCommand, RenderHandle};
use fk_midi::MidiMessage;
use fk_model::section::{Section, Variation};
use fk_model::transport::Request;
use fk_style::{StyleEvent, StyleEventKind};

use fk_model::chord::{Chord, ChordType};
use fk_model::note::PitchClass;
use fk_model::transpose::{ChannelRules, Ntt, Rtr, transpose_note};

use crate::support::{
    BAR, BAR_FRAMES, BLOCK, RHYTHM, note, note_frames, render, routed, run, send, settings, sine,
    style, style_with_setup,
};

const A: Variation = Variation::A;
/// The bass part's channel (0-based): part 2.
const BASS: u8 = 10;

fn req(h: &mut RenderHandle, r: Request) {
    send(h, RenderCommand::Transport(r));
}

fn keys(h: &mut RenderHandle, keys: &[u8], down: bool) {
    for &key in keys {
        let message = if down {
            MidiMessage::NoteOn {
                ch: 0,
                key,
                vel: 100,
            }
        } else {
            MidiMessage::NoteOff { ch: 0, key, vel: 0 }
        };
        assert!(
            h.input
                .push(InputEvent {
                    message,
                    arrival_us: 0
                })
                .is_ok()
        );
    }
}

/// The accompaniment group's messages on `ch`.
fn on_channel(r: &Render, ch: u8) -> Vec<MidiMessage> {
    r.event_log()
        .iter()
        .filter(|e| usize::from(e.group) == ACCOMPANIMENT)
        .map(|e| e.msg)
        .filter(|m| match *m {
            MidiMessage::NoteOn { ch: c, .. }
            | MidiMessage::NoteOff { ch: c, .. }
            | MidiMessage::ControlChange { ch: c, .. }
            | MidiMessage::ProgramChange { ch: c, .. } => c == ch,
            _ => false,
        })
        .collect()
}

fn ons(r: &Render, ch: u8) -> Vec<u8> {
    on_channel(r, ch)
        .into_iter()
        .filter_map(|m| match m {
            MidiMessage::NoteOn { key, vel, .. } if vel > 0 => Some(key),
            _ => None,
        })
        .collect()
}

/// The keys ended on `ch` (shifts, which only move a note, excluded).
fn offs(r: &Render, ch: u8) -> Vec<u8> {
    r.event_log()
        .iter()
        .filter(|e| usize::from(e.group) == ACCOMPANIMENT && e.shifted_to.is_none())
        .filter_map(|e| match e.msg {
            MidiMessage::NoteOff { ch: c, key, .. } if c == ch => Some(key),
            _ => None,
        })
        .collect()
}

/// The shifts on `ch`: (from, to).
fn shifts(r: &Render, ch: u8) -> Vec<(u8, u8)> {
    r.event_log()
        .iter()
        .filter(|e| usize::from(e.group) == ACCOMPANIMENT)
        .filter_map(|e| match (e.msg, e.shifted_to) {
            (MidiMessage::NoteOff { ch: c, key, .. }, Some(to)) if c == ch => Some((key, to)),
            _ => None,
        })
        .collect()
}

/// Loads a one-section style, plays `chord` (chord-zone keys) and starts.
fn play(events: Vec<StyleEvent>, chord: &[u8]) -> (Render, RenderHandle) {
    let (mut r, mut h) = render();
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![(Section::Main(A), BAR, events)])),
    );
    req(&mut h, Request::SetSyncStart(false));
    keys(&mut h, chord, true);
    run(&mut r, BLOCK);
    req(&mut h, Request::StartStop);
    (r, h)
}

#[test]
fn rhythm_parts_are_never_transposed() {
    let events = [note(8, 60, 0, 100), note(RHYTHM, 61, 0, 100)].concat();
    let (mut r, _h) = play(events, &[41, 45, 48]);
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(ons(&r, 8), vec![60]);
    assert_eq!(ons(&r, RHYTHM), vec![61]);
}

#[test]
fn r30_default_bass_follows_the_root() {
    // Without chord tables the bass is a melodic line from CM7 whose roots
    // above F# move down: F major +5, G major −5, B major −1.
    for (chord, want) in [([41, 45, 48], 53), ([43, 47, 50], 43), ([35, 39, 42], 47)] {
        let (mut r, _h) = play(note(BASS, 48, 0, 100).to_vec(), &chord);
        run(&mut r, BAR_FRAMES as usize / 2);
        assert_eq!(ons(&r, BASS), vec![want], "chord {chord:?}");
    }
}

#[test]
fn r2b_without_chord_only_rhythm_plays() {
    let events = [note(RHYTHM, 61, 0, 100), note(BASS, 48, 0, 100)].concat();
    let (mut r, _h) = play(events, &[]);
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(ons(&r, RHYTHM), vec![61]);
    assert_eq!(ons(&r, BASS), Vec::<u8>::new());
}

#[test]
fn r2b_accompaniment_off_releases_the_other_parts() {
    let events = [note(RHYTHM, 61, 0, 1800), note(BASS, 48, 0, 1800)].concat();
    let (mut r, mut h) = play(events, &[36, 40, 43]);
    run(&mut r, BAR_FRAMES as usize / 4);
    req(&mut h, Request::Accompaniment(false));
    run(&mut r, BLOCK);
    assert_eq!(offs(&r, BASS), vec![48]);
    assert_eq!(offs(&r, RHYTHM), Vec::<u8>::new());
    assert_eq!(r.chord(), None);
}

#[test]
fn r26_mute_releases_and_silences_but_keeps_position() {
    let events = [note(BASS, 48, 0, 1800), note(RHYTHM, 61, 0, 100)].concat();
    let (mut r, mut h) = play(events, &[36, 40, 43]);
    run(&mut r, BAR_FRAMES as usize / 4);
    req(&mut h, Request::ToggleMute(2));
    run(&mut r, BLOCK);
    assert_eq!(offs(&r, BASS), vec![48]);
    run(&mut r, BAR_FRAMES as usize);
    // Muted: the second bar's bass note does not play; the rhythm does.
    assert_eq!(ons(&r, BASS), vec![48]);
    assert_eq!(ons(&r, RHYTHM), vec![61, 61]);
    req(&mut h, Request::ToggleMute(2));
    run(&mut r, BAR_FRAMES as usize);
    assert_eq!(ons(&r, BASS), vec![48, 48]);
}

#[test]
fn r72_solo_releases_and_silences_the_other_parts() {
    let events = [note(BASS, 48, 0, 1800), note(RHYTHM, 61, 0, 100)].concat();
    let (mut r, mut h) = play(events, &[36, 40, 43]);
    run(&mut r, BAR_FRAMES as usize / 4);
    // Solo the rhythm (channel 9, part 1): the sounding bass lets go.
    req(&mut h, Request::ToggleSolo(1));
    run(&mut r, BLOCK);
    assert_eq!(offs(&r, BASS), vec![48]);
    run(&mut r, BAR_FRAMES as usize);
    assert_eq!(ons(&r, BASS), vec![48]);
    assert_eq!(ons(&r, RHYTHM), vec![61, 61]);
    req(&mut h, Request::ToggleSolo(1));
    run(&mut r, BAR_FRAMES as usize);
    assert_eq!(ons(&r, BASS), vec![48, 48]);
}

#[test]
fn chord_change_releases_by_the_played_key() {
    // The default bass rule shifts the held C to F (R31); its note-off
    // ends the key it sounds.
    let (mut r, mut h) = play(note(BASS, 48, 0, 960).to_vec(), &[36, 40, 43]);
    run(&mut r, BAR_FRAMES as usize / 4);
    keys(&mut h, &[36, 40, 43], false);
    keys(&mut h, &[41, 45, 48], true);
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(ons(&r, BASS), vec![48]);
    assert_eq!(offs(&r, BASS), vec![53]);
}

#[test]
fn full_sounding_table_releases_the_oldest() {
    let mut s = settings();
    s.sounding_notes_per_part = 8;
    let (mut r, mut h) = Render::new(&s);
    let events: Vec<StyleEvent> = (0..10u8)
        .map(|i| StyleEvent {
            tick: u32::from(i),
            kind: StyleEventKind::Channel(MidiMessage::NoteOn {
                ch: RHYTHM,
                key: 60 + i,
                vel: 100,
            }),
        })
        .collect();
    send(
        &mut h,
        RenderCommand::LoadStyle(style(vec![(Section::Main(A), BAR, events)])),
    );
    req(&mut h, Request::StartStop);
    run(&mut r, BLOCK * 4);
    assert_eq!(offs(&r, RHYTHM), vec![60, 61]);
    assert_eq!(ons(&r, RHYTHM).len(), 10);
}

#[test]
fn r33_setup_applied_on_load_and_start() {
    let (mut r, mut h) = render();
    let setup = vec![
        StyleEvent {
            tick: 0,
            kind: StyleEventKind::Channel(MidiMessage::ProgramChange {
                ch: RHYTHM,
                program: 5,
            }),
        },
        StyleEvent {
            tick: 0,
            kind: StyleEventKind::Channel(MidiMessage::ControlChange {
                ch: BASS,
                cc: 7,
                value: 90,
            }),
        },
        StyleEvent {
            tick: 0,
            kind: StyleEventKind::SysEx(vec![0x7E, 0x7F, 0x09, 0x01, 0xF7]),
        },
    ];
    send(
        &mut h,
        RenderCommand::LoadStyle(style_with_setup(
            setup,
            vec![(Section::Main(A), BAR, Vec::new())],
        )),
    );
    run(&mut r, BLOCK);
    let pc = MidiMessage::ProgramChange {
        ch: RHYTHM,
        program: 5,
    };
    let cc = MidiMessage::ControlChange {
        ch: BASS,
        cc: 7,
        value: 90,
    };
    assert_eq!(on_channel(&r, RHYTHM), vec![pc]);
    assert_eq!(on_channel(&r, BASS), vec![cc]);
    assert_eq!(h.telemetry.sysex_ignored(), 1);
    req(&mut h, Request::StartStop);
    run(&mut r, BLOCK);
    assert_eq!(on_channel(&r, RHYTHM), vec![pc, pc]);
    assert_eq!(h.telemetry.sysex_ignored(), 2);
}

#[test]
fn foreign_channel_events_are_counted() {
    let events = [note(0, 60, 0, 100), note(RHYTHM, 61, 0, 100)].concat();
    let (mut r, h) = play(events, &[]);
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(note_frames(&r, 60), Vec::<u64>::new());
    // The note-on and its note-off.
    assert_eq!(h.telemetry.foreign_channel_events(), 2);
}

#[test]
fn r25_transpose_moves_a_held_chord() {
    let (mut r, mut h) = play(note(BASS, 48, 0, 100).to_vec(), &[36, 40, 43]);
    run(&mut r, BAR_FRAMES as usize / 2);
    req(&mut h, Request::Transpose(2));
    run(&mut r, BAR_FRAMES as usize);
    assert_eq!(
        r.chord().map(|c| c.root.get()),
        Some(2),
        "the held C chord follows the transpose to D"
    );
    assert_eq!(ons(&r, BASS), vec![48, 50]);
}

const C_MAJOR: [u8; 3] = [36, 40, 43];
const F_MAJOR: [u8; 3] = [41, 45, 48];

/// Loads `style`, plays `chord` and starts.
fn play_style(style: std::sync::Arc<fk_style::Style>, chord: &[u8]) -> (Render, RenderHandle) {
    let (mut r, mut h) = render();
    send(&mut h, RenderCommand::LoadStyle(style));
    req(&mut h, Request::SetSyncStart(false));
    keys(&mut h, chord, true);
    run(&mut r, BLOCK);
    req(&mut h, Request::StartStop);
    (r, h)
}

fn one_main(events: Vec<StyleEvent>) -> Vec<(Section, u32, Vec<StyleEvent>)> {
    vec![(Section::Main(A), BAR, events)]
}

/// Releases `from` and presses `to` in the chord zone.
fn change_chord(h: &mut RenderHandle, from: &[u8], to: &[u8]) {
    keys(h, from, false);
    keys(h, to, true);
}

fn bass(edit: impl Fn(&mut ChannelRules)) -> ChannelRules {
    let mut c = ChannelRules::default_for_part(2);
    edit(&mut c);
    c
}

#[test]
fn casm_routes_channel_3_to_the_bass() {
    let s = routed(Vec::new(), one_main(note(3, 48, 0, 100).to_vec()), |c| {
        c[3] = Some(bass(|_| {}));
    });
    let (mut r, _h) = play_style(s, &F_MAJOR);
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(ons(&r, BASS), vec![53]);
}

#[test]
fn r29_muted_chord_silences_the_part() {
    let events = [note(BASS, 48, 0, 100), note(RHYTHM, 61, 0, 100)].concat();
    let s = routed(Vec::new(), one_main(events), |c| {
        c[usize::from(BASS)] = Some(bass(|b| b.chord_mute &= !(1 << ChordType::Minor as u64)));
    });
    let (mut r, _h) = play_style(s, &[36, 39, 43]);
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(ons(&r, BASS), Vec::<u8>::new());
    assert_eq!(ons(&r, RHYTHM), vec![61]);
}

#[test]
fn r30_notes_follow_the_chord_tables() {
    const CHORD1: u8 = 11;
    let events = [
        note(CHORD1, 52, 0, 100),
        note(CHORD1, 55, 0, 100),
        note(CHORD1, 59, 0, 100),
    ]
    .concat();
    let (mut r, _h) = play_style(routed(Vec::new(), one_main(events), |_| {}), &F_MAJOR);
    run(&mut r, BAR_FRAMES as usize / 2);
    let rules = ChannelRules::default_for_part(3);
    let f = Chord {
        root: PitchClass::new(5),
        kind: ChordType::Major,
        bass: None,
    };
    let want: Vec<u8> = [52, 55, 59]
        .iter()
        .filter_map(|&n| transpose_note(n, rules.source_chord, f, rules.rules_for(n)))
        .collect();
    let mut got = ons(&r, CHORD1);
    got.sort_unstable();
    let mut want_sorted = want.clone();
    want_sorted.sort_unstable();
    assert_eq!(got, want_sorted);
    assert_eq!(want_sorted, vec![53, 57, 60]);
}

/// A whole-bar bass note under C, then F a quarter bar in.
fn held_bass_through_a_change(rtr: Rtr) -> Render {
    let s = routed(
        Vec::new(),
        one_main(note(BASS, 48, 0, BAR - 10).to_vec()),
        |c| {
            c[usize::from(BASS)] = Some(bass(|b| {
                b.rules = b.rules.map(|n| NoteRulesExt::with_rtr(n, rtr))
            }));
        },
    );
    let (mut r, mut h) = play_style(s, &C_MAJOR);
    run(&mut r, BAR_FRAMES as usize / 4);
    change_chord(&mut h, &C_MAJOR, &F_MAJOR);
    // Up to just before the bar line: the Main's loop would play again.
    run(&mut r, BAR_FRAMES as usize * 3 / 4 - 2 * BLOCK);
    r
}

trait NoteRulesExt {
    fn with_rtr(self, rtr: Rtr) -> Self;
}

impl NoteRulesExt for fk_model::transpose::NoteRules {
    fn with_rtr(mut self, rtr: Rtr) -> Self {
        self.rtr = rtr;
        self
    }
}

#[test]
fn r31_pitch_shift_moves_a_held_note() {
    let r = held_bass_through_a_change(Rtr::PitchShift);
    assert_eq!(ons(&r, BASS), vec![48], "no new attack");
    assert_eq!(shifts(&r, BASS), vec![(48, 53)]);
    assert_eq!(offs(&r, BASS), vec![53], "it ends at the key it sounds");
}

#[test]
fn r31_retrigger_restrikes() {
    let r = held_bass_through_a_change(Rtr::Retrigger);
    assert_eq!(ons(&r, BASS), vec![48, 53]);
    assert_eq!(offs(&r, BASS), vec![48, 53]);
}

#[test]
fn r31_stop_ends_the_note() {
    let r = held_bass_through_a_change(Rtr::Stop);
    assert_eq!(ons(&r, BASS), vec![48]);
    assert_eq!(offs(&r, BASS), vec![48]);
}

#[test]
fn r31_new_chord_mute_releases() {
    let s = routed(
        Vec::new(),
        one_main(note(BASS, 48, 0, BAR - 10).to_vec()),
        |c| {
            c[usize::from(BASS)] = Some(bass(|b| b.chord_mute &= !(1 << ChordType::Minor as u64)));
        },
    );
    let (mut r, mut h) = play_style(s, &C_MAJOR);
    run(&mut r, BAR_FRAMES as usize / 4);
    r.clear_event_log();
    change_chord(&mut h, &C_MAJOR, &[36, 39, 43]);
    run(&mut r, BLOCK);
    assert_eq!(offs(&r, BASS), vec![48]);
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(ons(&r, BASS), Vec::<u8>::new());
    assert_eq!(offs(&r, BASS), vec![48], "ended once");
}

#[test]
fn output_shift_follows_sound_map_transpose() {
    // A half-bar bass note, its channel transposed an octave by the sound
    // map; F comes a quarter bar in.
    let s = routed(
        Vec::new(),
        one_main(note(BASS, 48, 0, BAR / 2).to_vec()),
        |_| {},
    );
    let (mut r, mut h) = play_style(s, &C_MAJOR);
    let mut adjust = fk_engine::SoundAdjust::NEUTRAL;
    adjust.transpose = 12;
    send(
        &mut h,
        RenderCommand::SetInstrument {
            group: ACCOMPANIMENT as u8,
            channel: BASS,
            instrument: Some(sine()),
            adjust,
        },
    );
    // No reverb or chorus tail to wait for.
    for cc in [91, 93] {
        send(
            &mut h,
            RenderCommand::Channel {
                group: ACCOMPANIMENT as u8,
                msg: MidiMessage::ControlChange {
                    ch: BASS,
                    cc,
                    value: 0,
                },
            },
        );
    }
    run(&mut r, BAR_FRAMES as usize / 4);
    change_chord(&mut h, &C_MAJOR, &F_MAJOR);
    run(&mut r, BAR_FRAMES as usize / 4 + 4800);
    assert_eq!(ons(&r, BASS), vec![60]);
    assert_eq!(shifts(&r, BASS), vec![(60, 65)]);
    assert_eq!(offs(&r, BASS), vec![65]);
    // The shifted voice ended with that note-off: silence before the loop.
    let tail = run(&mut r, BAR_FRAMES as usize / 4);
    assert!(crate::support::peak(&tail) < 1e-3);
}

#[test]
fn r32_rhythm_routes_untransposed() {
    let s = routed(Vec::new(), one_main(note(2, 61, 0, 100).to_vec()), |c| {
        c[2] = Some(ChannelRules {
            rules: [ChannelRules::default_for_part(1).rules[1]; 3],
            ..ChannelRules::default_for_part(1)
        });
    });
    let (mut r, _h) = play_style(s, &F_MAJOR);
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(ons(&r, RHYTHM), vec![61]);
}

#[test]
fn r33_setup_follows_the_routing() {
    let setup = vec![StyleEvent {
        tick: 0,
        kind: StyleEventKind::Channel(MidiMessage::ProgramChange { ch: 2, program: 33 }),
    }];
    let s = routed(setup, one_main(note(RHYTHM, 61, 0, 100).to_vec()), |c| {
        c[2] = Some(ChannelRules::default_for_part(5));
    });
    let (mut r, _h) = play_style(s, &C_MAJOR);
    run(&mut r, BLOCK);
    assert!(on_channel(&r, 13).contains(&MidiMessage::ProgramChange {
        ch: 13,
        program: 33
    }));
}

#[test]
fn same_key_two_sources_one_part() {
    // Channel 4 is transposed (48 → 53 under F), channel 3 is not; both
    // play on the bass part with source key 48.
    let events = [note(4, 48, 0, 800), note(3, 48, 100, 300)].concat();
    let s = routed(Vec::new(), one_main(events), |c| {
        c[4] = Some(bass(|_| {}));
        c[3] = Some(bass(|b| {
            b.rules = b.rules.map(|mut n| {
                n.ntt = Ntt::Bypass;
                n
            })
        }));
    });
    let (mut r, _h) = play_style(s, &F_MAJOR);
    run(&mut r, BAR_FRAMES as usize);
    assert_eq!(ons(&r, BASS), vec![53, 48]);
    assert_eq!(offs(&r, BASS), vec![48, 53]);
}

/// Two held phrase notes, C4 and E4 under C, then E major a quarter bar
/// in: under root transposition both move up a third (R31).
fn two_held_through_a_change(rtr: Rtr) -> Vec<u8> {
    const PHRASE: u8 = 14;
    let events = [note(PHRASE, 60, 0, BAR - 10), note(PHRASE, 64, 0, BAR - 10)].concat();
    let s = routed(Vec::new(), one_main(events), |c| {
        let mut p = ChannelRules::default_for_part(6);
        p.rules = p.rules.map(|n| NoteRulesExt::with_rtr(n, rtr));
        c[usize::from(PHRASE)] = Some(p);
    });
    let (mut r, mut h) = play_style(s, &C_MAJOR);
    send(
        &mut h,
        RenderCommand::SetInstrument {
            group: ACCOMPANIMENT as u8,
            channel: PHRASE,
            instrument: Some(sine()),
            adjust: fk_engine::SoundAdjust::NEUTRAL,
        },
    );
    run(&mut r, BAR_FRAMES as usize / 4);
    change_chord(&mut h, &C_MAJOR, &[40, 44, 47]);
    run(&mut r, 2 * BLOCK);
    let mut keys: Vec<u8> = r
        .voices_held()
        .filter(|&(g, ch, _)| g == ACCOMPANIMENT && ch == PHRASE)
        .map(|(_, _, k)| k)
        .collect();
    keys.sort_unstable();
    keys
}

#[test]
fn r31_shifts_move_held_notes_together() {
    assert_eq!(two_held_through_a_change(Rtr::PitchShift), vec![64, 68]);
}

#[test]
fn r31_restrikes_do_not_cut_each_other() {
    assert_eq!(two_held_through_a_change(Rtr::Retrigger), vec![64, 68]);
}

#[test]
fn r30_two_notes_on_one_key_end_with_the_last() {
    // Root fixed over CM7 puts B4 and C5 both on C5 under C major: the
    // short note ending must not cut the long one.
    const PHRASE: u8 = 14;
    let events = [note(PHRASE, 71, 0, BAR / 4), note(PHRASE, 72, 0, BAR - 10)].concat();
    let s = routed(Vec::new(), one_main(events), |c| {
        let mut p = ChannelRules::default_for_part(6);
        p.rules = p.rules.map(|mut n| {
            n.ntr = fk_model::transpose::Ntr::RootFixed;
            n.ntt = fk_model::transpose::Ntt::Chord;
            n
        });
        c[usize::from(PHRASE)] = Some(p);
    });
    let (mut r, mut h) = play_style(s, &C_MAJOR);
    send(
        &mut h,
        RenderCommand::SetInstrument {
            group: ACCOMPANIMENT as u8,
            channel: PHRASE,
            instrument: Some(sine()),
            adjust: fk_engine::SoundAdjust::NEUTRAL,
        },
    );
    run(&mut r, BAR_FRAMES as usize / 2);
    let held: Vec<u8> = r
        .voices_held()
        .filter(|&(g, ch, _)| g == ACCOMPANIMENT && ch == PHRASE)
        .map(|(_, _, k)| k)
        .collect();
    assert!(held.contains(&72), "the long note still sounds: {held:?}");
}

#[test]
fn set_chord_is_followed_without_keys() {
    let major = |root| Chord {
        root: PitchClass::new(root),
        kind: ChordType::Major,
        bass: None,
    };
    // No chord: the bass waits.
    let (mut r, mut h) = play(note(BASS, 48, 0, 100).to_vec(), &[]);
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(ons(&r, BASS), Vec::<u8>::new());
    // C major from the conductor: the bass plays as written.
    let (mut r, mut h2) = play(note(BASS, 48, 0, 100).to_vec(), &[]);
    send(&mut h2, RenderCommand::SetChord(Some(major(0))));
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(ons(&r, BASS), vec![48]);
    // G major: down to 43, as if the keys had played it.
    let (mut r, mut h3) = play(note(BASS, 48, 0, 100).to_vec(), &[]);
    send(&mut h3, RenderCommand::SetChord(Some(major(7))));
    run(&mut r, BAR_FRAMES as usize / 2);
    assert_eq!(ons(&r, BASS), vec![43]);
    // None forgets it.
    send(&mut h3, RenderCommand::SetChord(None));
    run(&mut r, BLOCK);
    assert_eq!(r.chord(), None);
    let _ = &mut h;
}

/// A note moved without an attack (R31) reaches a MIDI output as a new
/// note, so the module never keeps the key it left (Phase 6, R44).
#[test]
fn r31_a_moved_note_goes_out_as_a_new_note() {
    use fk_model::config::MidiOutRoute::{Off, Out};
    let s = routed(
        Vec::new(),
        one_main(note(BASS, 48, 0, BAR - 10).to_vec()),
        |c| {
            c[usize::from(BASS)] = Some(bass(|b| {
                b.rules = b.rules.map(|n| NoteRulesExt::with_rtr(n, Rtr::PitchShift))
            }));
        },
    );
    let (mut r, mut h) = play_style(s, &C_MAJOR);
    send(&mut h, RenderCommand::SetMidiOut([Off, Out, Off]));
    run(&mut r, BAR_FRAMES as usize / 4);
    change_chord(&mut h, &C_MAJOR, &F_MAJOR);
    run(&mut r, BAR_FRAMES as usize);
    let c = h.midi_out.as_mut().expect("queue");
    let sent: Vec<MidiMessage> = std::iter::from_fn(|| c.pop().ok())
        .filter(|m| m.channel() == BASS)
        .collect();
    let on = |k: u8| {
        sent.iter()
            .any(|m| matches!(m, MidiMessage::NoteOn { key, vel, .. } if *key == k && *vel > 0))
    };
    let off = |k: u8| {
        sent.iter().any(|m| {
            matches!(m, MidiMessage::NoteOff { key, .. } | MidiMessage::NoteOn { key, vel: 0, .. } if *key == k)
        })
    };
    assert!(on(53), "{sent:?}");
    assert!(off(48), "{sent:?}");
    assert!(off(53), "{sent:?}");
}

#[test]
fn transport_view_round_trips_solos() {
    let view = fk_engine::snapshot::TransportView {
        mutes: 0b1000_0001,
        solos: 0b0100_0010,
        transpose: -3,
        ..Default::default()
    };
    assert_eq!(
        fk_engine::snapshot::TransportView::from_bits(view.bits()),
        view
    );
}
