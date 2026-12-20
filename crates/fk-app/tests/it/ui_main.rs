#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! The main screen against a fake controller (spec §6.2).

use std::path::PathBuf;

use egui_kittest::kittest::{NodeT, Queryable};
use fk_app::session::ServiceRequest;
use fk_app::ui::format;
use fk_engine::conductor::Command;
use fk_engine::snapshot::StyleInfo;
use fk_engine::telemetry_set as set;
use fk_model::chord::{Chord, ChordType};
use fk_model::control::ControlAction;
use fk_model::note::PitchClass;
use fk_model::section::{BREAK, Section, Variation};
use fk_model::transport::Request;

use crate::fake::{FakeController, harness};

fn waltz() -> StyleInfo {
    use Variation::*;
    StyleInfo {
        path: PathBuf::from("/styles/Waltz.sty"),
        name: "Waltz".into(),
        sections: vec![
            Section::Intro(A),
            Section::Main(A),
            Section::Main(B),
            Section::Fill { from: A, to: A },
            Section::Fill { from: B, to: B },
            BREAK,
            Section::Ending(A),
            Section::Ending(B),
        ],
        tempo: 12_000,
        presets: 0,
        time_signature: (3, 4),
    }
}

fn with_style(fake: &FakeController) {
    fake.set(|s| s.style = Some(waltz()));
}

fn disabled(h: &egui_kittest::Harness<'_, fk_app::ui::app::AppUi>, label: &str) -> bool {
    h.get_by_label_contains(label)
        .accesskit_node()
        .is_disabled()
}

#[test]
fn chord_names_use_the_common_symbols() {
    let g = PitchClass::new(7);
    let name = |kind, bass: Option<u8>| {
        format::chord_name(Chord {
            root: g,
            kind,
            bass: bass.map(PitchClass::new),
        })
    };
    assert_eq!(name(ChordType::Minor7, None), "Gm7");
    assert_eq!(name(ChordType::Major, None), "G");
    assert_eq!(name(ChordType::Seventh, None), "G7");
    assert_eq!(name(ChordType::Maj7, None), "Gmaj7");
    assert_eq!(name(ChordType::Dim7, None), "Gdim7");
    assert_eq!(name(ChordType::Major, Some(11)), "G/B");
    let bb = Chord {
        root: PitchClass::new(10),
        kind: ChordType::Minor,
        bass: None,
    };
    assert_eq!(format::chord_name(bb), "Bbm");
    // Every type has its own symbol.
    let mut seen = std::collections::BTreeSet::new();
    for kind in ChordType::ALL {
        assert!(seen.insert(format::chord_suffix(kind)), "{kind:?}");
    }
}

#[test]
fn the_chord_code_round_trips() {
    for (i, kind) in ChordType::ALL.iter().enumerate() {
        assert_eq!(*kind as usize, i);
        let code = 3 * 64 + i as u32 + 1;
        assert_eq!(
            format::chord_from_code(code),
            Some(Chord {
                root: PitchClass::new(3),
                kind: *kind,
                bass: None
            })
        );
    }
    assert_eq!(format::chord_from_code(0), None);
    assert_eq!(format::chord_from_code(63), None);
}

#[test]
fn tempo_is_shown_in_whole_or_tenth_bpm() {
    assert_eq!(format::tempo(12_000), "120 BPM");
    assert_eq!(format::tempo(9_950), "99.5 BPM");
}

#[test]
fn sections_the_style_lacks_are_disabled() {
    let (mut h, fake) = harness();
    with_style(&fake);
    h.run_steps(2);
    assert!(!disabled(&h, "Main A"));
    assert!(!disabled(&h, "Main B"));
    assert!(disabled(&h, "Main C"));
    assert!(disabled(&h, "Main D"));
    assert!(!disabled(&h, "Intro 1"));
    assert!(disabled(&h, "Intro 2"));
    assert!(!disabled(&h, "Ending 2"));
    assert!(disabled(&h, "Ending 3"));
    assert!(!disabled(&h, "Break"));
    // No style: every section is off, the transport switches are not.
    fake.set(|s| s.style = None);
    h.run_steps(2);
    assert!(disabled(&h, "Main A"));
    assert!(!disabled(&h, "Sync start"));
}

#[test]
fn the_current_section_is_lit_and_the_pending_one_marked() {
    let (mut h, fake) = harness();
    with_style(&fake);
    set::section(
        &fake.telemetry,
        u32::from(Section::Main(Variation::A).index()),
    );
    set::pending(
        &fake.telemetry,
        u32::from(Section::Main(Variation::B).index()),
    );
    h.run_steps(2);
    assert!(h.query_by_label("Main A, playing").is_some());
    assert!(h.query_by_label("Main B, next").is_some());
    assert!(h.query_by_label("Main C").is_some());
    set::section(&fake.telemetry, u32::from(BREAK.index()));
    set::pending(&fake.telemetry, u32::MAX);
    h.run_steps(2);
    assert!(h.query_by_label("Break, playing").is_some());
    assert!(h.query_by_label("Main A").is_some());
}

#[test]
fn clicks_send_transport_requests() {
    let (mut h, fake) = harness();
    with_style(&fake);
    h.run_steps(2);
    for label in [
        "Main B",
        "Intro 1",
        "Ending 2",
        "Fill B",
        "Break",
        "Start/Stop",
        "Sync start",
        "Tap tempo",
    ] {
        h.get_by_label(label).click();
        h.run_steps(1);
    }
    let sent = fake.commands();
    assert!(matches!(
        sent[0],
        Command::Transport(Request::Variation(Variation::B))
    ));
    assert!(matches!(
        sent[1],
        Command::Transport(Request::Intro(Variation::A))
    ));
    assert!(matches!(
        sent[2],
        Command::Transport(Request::Ending(Variation::B))
    ));
    assert!(matches!(
        sent[3],
        Command::Transport(Request::FillTo(Variation::B))
    ));
    assert!(matches!(sent[4], Command::Transport(Request::Break)));
    assert!(matches!(sent[5], Command::Transport(Request::StartStop)));
    // The button is pressed, as on the panel: the transport decides.
    assert!(matches!(sent[6], Command::Transport(Request::SyncStart)));
    assert!(
        matches!(sent[7], Command::Control(ControlAction::TapTempo)),
        "{:?}",
        &sent[6..]
    );
    assert_eq!(sent.len(), 8);
}

#[test]
fn tempo_and_transpose_steps_send_control_actions() {
    let (mut h, fake) = harness();
    for label in ["Tempo down", "Tempo up", "Transpose down", "Transpose up"] {
        h.get_by_label(label).click();
        h.run_steps(1);
    }
    let sent = fake.commands();
    assert!(matches!(
        sent[0],
        Command::Control(ControlAction::TempoDown)
    ));
    assert!(matches!(sent[1], Command::Control(ControlAction::TempoUp)));
    assert!(matches!(
        sent[2],
        Command::Control(ControlAction::TransposeDown)
    ));
    assert!(matches!(
        sent[3],
        Command::Control(ControlAction::TransposeUp)
    ));
}

#[test]
fn the_header_shows_tempo_bar_and_chord() {
    let (mut h, fake) = harness();
    set::tempo(&fake.telemetry, 12_000);
    set::bar(&fake.telemetry, 12);
    set::beat(&fake.telemetry, 3);
    set::chord(&fake.telemetry, 7 * 64 + ChordType::Minor7 as u32 + 1);
    fake.set(|s| s.transport.transpose = -2);
    h.run_steps(2);
    assert!(h.query_by_label("120 BPM").is_some());
    assert!(h.query_by_label("Bar 12 · 3").is_some());
    assert!(h.query_by_label("Gm7").is_some());
    assert!(h.query_by_label("-2").is_some());
}

#[test]
fn the_style_button_shows_the_loaded_style() {
    let (mut h, fake) = harness();
    with_style(&fake);
    h.run_steps(2);
    assert!(h.query_by_label("Style: Waltz").is_some());
}

fn zones_sent(fake: &FakeController) -> Vec<fk_model::zones::ZoneSettings> {
    fake.commands()
        .into_iter()
        .filter_map(|c| match c {
            Command::SetZones(z) => Some(z),
            _ => None,
        })
        .collect()
}

#[test]
fn part_switches_send_zones() {
    use fk_model::zones::{KeyboardPart, ZoneSettings};
    let (mut h, fake) = harness();
    fake.set(|s| s.zones = ZoneSettings::new(54));
    h.run_steps(2);
    h.get_by_label("Right 2").click();
    h.run_steps(1);
    let sent = zones_sent(&fake);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].enabled.contains(KeyboardPart::Right2));
    assert!(sent[0].enabled.contains(KeyboardPart::Right1));
    assert!(!sent[0].enabled.contains(KeyboardPart::Left));
    assert_eq!(sent[0].split_point, 54);
    // From a snapshot with Right 2 and Left on, Left goes off.
    fake.set(|s| {
        s.zones.enabled.insert(KeyboardPart::Right2);
        s.zones.enabled.insert(KeyboardPart::Left);
    });
    h.run_steps(2);
    h.get_by_label("Left").click();
    h.run_steps(1);
    let sent = zones_sent(&fake);
    assert!(sent[1].enabled.contains(KeyboardPart::Right2));
    assert!(!sent[1].enabled.contains(KeyboardPart::Left));
}

#[test]
fn part_sounds_and_volumes_are_shown() {
    let (mut h, fake) = harness();
    fake.set(|s| {
        s.keyboard[0] = Some("Grand Piano".into());
        s.keyboard[3] = Some("Warm Pad".into());
    });
    h.run_steps(2);
    assert!(h.query_by_label_contains("Grand Piano").is_some());
    assert!(h.query_by_label_contains("Warm Pad").is_some());
    assert!(h.query_by_label("Right 1 volume").is_some());
    assert!(h.query_by_label("Master volume").is_some());
}

#[test]
fn style_part_mutes_toggle() {
    let (mut h, fake) = harness();
    fake.set(|s| s.transport.mutes = 0b0000_0100);
    h.run_steps(2);
    // Bass is muted: shown off; Rhythm 1 is on.
    assert!(h.query_by_label("Bass, muted").is_some());
    assert!(h.query_by_label("Rhythm 1").is_some());
    h.get_by_label("Bass, muted").click();
    h.run_steps(1);
    h.get_by_label("Phrase 2").click();
    h.run_steps(1);
    let sent = fake.commands();
    assert!(matches!(
        sent[0],
        Command::Transport(Request::ToggleMute(2))
    ));
    assert!(matches!(
        sent[1],
        Command::Transport(Request::ToggleMute(7))
    ));
}

#[test]
fn held_keys_are_lit() {
    let (mut h, fake) = harness();
    set::keys_low(&fake.telemetry, 0);
    set::keys_high(&fake.telemetry, (1 << (64 - 64)) | (1 << (100 - 64)));
    h.run_steps(2);
    assert_eq!(h.state().lit_keys(), vec![64, 100]);
    set::keys_low(&fake.telemetry, 1 << 60);
    set::keys_high(&fake.telemetry, 0);
    h.run_steps(2);
    assert_eq!(h.state().lit_keys(), vec![60]);
    // Keys outside the 88 drawn are not lit.
    set::keys_low(&fake.telemetry, 1 << 5);
    h.run_steps(2);
    assert!(h.state().lit_keys().is_empty());
}

#[test]
fn dragging_the_split_point_sends_zones_once() {
    use fk_app::ui::keyboard;
    use fk_model::zones::ZoneSettings;
    let (mut h, fake) = harness();
    fake.set(|s| s.zones = ZoneSettings::new(54));
    h.run_steps(2);
    let board = h.get_by_label("On-screen keyboard").rect();
    let handle = h.get_by_label("Split point").rect();
    let target = keyboard::key_center_x(board, 60);
    h.drag_at(handle.center());
    h.run_steps(1);
    for i in 1..=5 {
        let x = handle.center().x + (target - handle.center().x) * i as f32 / 5.0;
        h.hover_at(egui::pos2(x, handle.center().y));
        h.run_steps(1);
    }
    assert!(
        zones_sent(&fake).is_empty(),
        "nothing is sent while dragging"
    );
    h.drop_at(egui::pos2(target, handle.center().y));
    h.run_steps(2);
    let sent = zones_sent(&fake);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].split_point, 60);
}

#[test]
fn key_positions_cover_the_88_keys() {
    use fk_app::ui::keyboard;
    let board = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1040.0, 100.0));
    let mut last = f32::MIN;
    for note in 21..=108u8 {
        let x = keyboard::key_center_x(board, note);
        assert!(x > last, "{note}");
        assert_eq!(keyboard::key_at_x(board, x), Some(note), "{note}");
        last = x;
    }
    assert_eq!(keyboard::key_at_x(board, -5.0), None);
}

#[test]
fn an_armed_sync_start_waits_for_a_chord_while_stopped() {
    let (mut h, fake) = harness();
    fake.set(|s| s.transport.sync_start = true);
    h.run_steps(2);
    let _ = h.get_by_label("Sync start, waiting");
    fake.set(|s| s.transport.sync_start = false);
    h.run_steps(2);
    let _ = h.get_by_label("Sync start");
}

#[test]
fn black_keys_sit_off_centre_as_on_a_piano() {
    use fk_app::ui::keyboard;
    // 52 white keys of 20 px: C4 (key 60) starts at white key 23.
    let board = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1040.0, 120.0));
    let w = 20.0;
    let gap = |below: u8| {
        keyboard::key_rect(board, below)
            .map(|r| r.right())
            .unwrap_or(0.0)
    };
    let centre = |n: u8| keyboard::key_center_x(board, n);
    // C# and F# lean towards the low side, D# and A# towards the high
    // side, G# sits on its gap.
    assert!(centre(61) < gap(60) - 0.05 * w, "C#");
    assert!(centre(63) > gap(62) + 0.05 * w, "D#");
    assert!(centre(66) < gap(65) - 0.05 * w, "F#");
    assert!((centre(68) - gap(67)).abs() < 0.01, "G#");
    assert!(centre(70) > gap(69) + 0.05 * w, "A#");
}

#[test]
fn the_keyboard_takes_a_piano_key_shape_when_there_is_room() {
    use fk_app::ui::keyboard;
    // A white key is about five and a half times as long as it is wide,
    // within a usable range, and never more than the room there is.
    assert_eq!(keyboard::board_height(1040.0, 400.0), 110.0);
    assert_eq!(keyboard::board_height(1560.0, 400.0), 165.0);
    assert_eq!(keyboard::board_height(4000.0, 400.0), 200.0);
    assert_eq!(keyboard::board_height(400.0, 400.0), 60.0);
    assert_eq!(keyboard::board_height(1560.0, 90.0), 90.0);
    assert_eq!(keyboard::board_height(1560.0, 20.0), 60.0);
}

fn running(fake: &FakeController) {
    use fk_engine::audio::{AudioReport, AudioStatus};
    fake.set(|s| {
        s.audio = Some(AudioReport {
            status: AudioStatus::Running {
                rate: 48_000,
                block: 256,
            },
            realtime: Some(true),
            xruns: 2,
            contention: 0,
        })
    });
}

#[test]
fn status_shows_counters_and_substitutions() {
    use fk_engine::snapshot::Substitution;
    use fk_model::soundmap::Fallback;
    let (mut h, fake) = harness();
    running(&fake);
    set::voices(&fake.telemetry, 34);
    set::load_permille(&fake.telemetry, 120);
    let sub = |program| Substitution {
        bank: 0,
        program,
        level: Fallback::GeneralMidi,
    };
    fake.set(|s| s.substitutions = vec![sub(33), sub(48), sub(80)]);
    h.run_steps(2);
    assert!(
        h.query_by_label("Voices 34/256 · CPU 12% · Latency 5.3 ms · Xruns 2")
            .is_some()
    );
    h.get_by_label_contains("3 sounds substituted").click();
    h.run_steps(2);
    assert!(h.query_by_label_contains("Bank 0 · Program 34").is_some());
    h.get_by_label("Panic").click();
    h.run_steps(1);
    assert!(matches!(
        fake.commands().last(),
        Some(Command::Control(ControlAction::Panic))
    ));
}

#[test]
fn notices_are_localised() {
    use fk_engine::loader::LoadError;
    use fk_engine::snapshot::Notice;
    let (mut h, fake) = crate::fake::harness_in("es-ES");
    fake.set(|s| {
        s.messages = vec![Notice {
            file: "x.txt".into(),
            error: LoadError::NotASoundFile,
        }]
    });
    h.run_steps(2);
    assert!(
        h.query_by_label("x.txt: no es un archivo de sonido (SF2, SF3 o SFZ)")
            .is_some()
    );
}

fn library(fake: &FakeController) {
    use fk_engine::snapshot::SourceInfo;
    fake.set(|s| {
        s.sources = vec![SourceInfo {
            path: PathBuf::from("/sounds/GM.sf2"),
            name: "GM".into(),
            presets: vec![
                (0, 48, "Strings".into()),
                (0, 0, "Grand Piano".into()),
                (120 * 128, 0, "Standard Kit".into()),
            ],
            memory: 0,
            warnings: 0,
        }]
    });
}

#[test]
fn picker_groups_by_family_and_filters() {
    use fk_app::ui::picker::{Family, entries, group};
    let (_, fake) = harness();
    library(&fake);
    let snap = fake.snapshot.load_full();
    let all = entries(&snap.sources);
    let groups = group(&all, &[120, 126, 127], "");
    let families: Vec<Family> = groups.iter().map(|(f, _)| *f).collect();
    assert_eq!(families, vec![Family::Gm(0), Family::Gm(6), Family::Drums]);
    let strings = group(&all, &[120, 126, 127], "STR");
    assert_eq!(strings.len(), 1);
    assert_eq!(strings[0].1[0].name, "Strings");
    assert!(group(&all, &[120], "nothing like this").is_empty());
}

#[test]
fn choosing_a_sound_sends_it_for_the_part() {
    use fk_model::zones::KeyboardPart;
    let (mut h, fake) = harness();
    library(&fake);
    h.run_steps(2);
    h.get_by_label("Right 2 sound: none").click();
    h.run_steps(2);
    h.get_by_label("049 Strings").click();
    h.run_steps(2);
    let sent = fake.commands();
    match sent.last() {
        Some(Command::SetKeyboardSound { part, sound }) => {
            assert_eq!(*part, KeyboardPart::Right2);
            assert_eq!(
                (sound.source.as_str(), sound.bank, sound.program),
                ("GM", 0, 48)
            );
        }
        other => panic!("{other:?}"),
    }
    // The picker closes after a choice.
    assert!(h.query_by_label("049 Strings").is_none());
}

#[test]
fn shortcuts_map_the_defaults() {
    use egui::{Key, Modifiers};
    use fk_app::ui::shortcuts::action_for;
    use fk_model::control::default_shortcuts;
    let s = default_shortcuts();
    assert_eq!(
        action_for(&s, Key::Space, Modifiers::NONE),
        Some(ControlAction::StartStop)
    );
    assert_eq!(
        action_for(&s, Key::F5, Modifiers::NONE),
        Some(ControlAction::Fill)
    );
    assert_eq!(
        action_for(&s, Key::Escape, Modifiers::NONE),
        Some(ControlAction::Panic)
    );
    assert_eq!(action_for(&s, Key::F5, Modifiers::CTRL), None);
    assert_eq!(action_for(&s, Key::Q, Modifiers::NONE), None);
    let (mut h, fake) = harness();
    h.key_press(Key::F5);
    h.run_steps(1);
    assert!(matches!(
        fake.commands().as_slice(),
        [Command::Control(ControlAction::Fill)]
    ));
}

#[test]
fn shortcuts_wait_while_typing() {
    let (mut h, fake) = harness();
    library(&fake);
    h.run_steps(2);
    h.get_by_label("Right 1 sound: none").click();
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Search sounds")
        .type_text(" ");
    h.key_press(egui::Key::Space);
    h.key_press(egui::Key::F5);
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .all(|c| !matches!(c, Command::Control(_))),
        "{:?}",
        fake.commands()
    );
}

#[test]
fn the_picker_adds_sound_libraries() {
    let (mut h, fake) = harness();
    h.get_by_label("Right 1 sound: none").click();
    h.run_steps(2);
    h.get_by_label("Add sound libraries…").click();
    h.run_steps(2);
    assert_eq!(fake.requests(), vec![ServiceRequest::AddSources]);
}

#[test]
fn the_screen_repaints_on_its_own() {
    // Live values (held keys, bar, chord) change without any input event.
    let (mut h, _) = harness();
    h.run_steps(1);
    let delay = h
        .output()
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|v| v.repaint_delay);
    assert!(
        delay.is_some_and(|d| d <= std::time::Duration::from_millis(33)),
        "{delay:?}"
    );
}

#[test]
fn soundfont_drum_kits_are_drums() {
    use fk_app::ui::picker::{Entry, Family, group};
    let kit = Entry {
        source: "GM".into(),
        bank: fk_model::soundmap::GM_KIT_BANK,
        program: 0,
        name: "Standard".into(),
    };
    let groups = group(std::slice::from_ref(&kit), &[120, 126, 127], "");
    assert_eq!(groups[0].0, Family::Drums);
}

#[test]
fn the_picker_adds_libraries_only_when_there_are_none() {
    let (mut h, fake) = harness();
    library(&fake);
    h.run_steps(2);
    h.get_by_label("Right 1 sound: none").click();
    h.run_steps(2);
    assert!(h.query_by_label("Add sound libraries…").is_none());
    assert!(
        h.query_by_label("Sound libraries are in Settings, under Sound.")
            .is_some()
    );
}

fn inserts_sent(
    fake: &FakeController,
) -> Vec<(
    fk_model::zones::KeyboardPart,
    fk_model::insert::InsertSettings,
)> {
    fake.commands()
        .into_iter()
        .filter_map(|c| match c {
            Command::SetInsert { part, settings } => Some((part, settings)),
            _ => None,
        })
        .collect()
}

#[test]
fn fx_button_opens_the_panel_and_sets_a_kind() {
    use fk_model::insert::InsertKind;
    use fk_model::zones::KeyboardPart;
    let (mut h, fake) = harness();
    h.run_steps(2);
    h.get_by_label("Right 1 effect: none").click();
    h.run_steps(2);
    h.get_by_label("Delay").click();
    h.run_steps(2);
    let sent = inserts_sent(&fake);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, KeyboardPart::Right1);
    assert_eq!(
        sent[0].1,
        fk_model::insert::InsertSettings::for_kind(InsertKind::Delay)
    );
    // The button shows the effect the snapshot holds.
    fake.set(|s| {
        let mut cfg = (*s.config).clone();
        cfg.sound.inserts[3].kind = InsertKind::Phaser;
        s.config = std::sync::Arc::new(cfg);
    });
    h.run_steps(2);
    assert!(h.query_by_label("Left effect: Phaser").is_some());
}

#[test]
fn fx_sliders_send_the_settings() {
    use fk_model::insert::{InsertKind, InsertSettings};
    let (mut h, fake) = harness();
    fake.set(|s| {
        let mut cfg = (*s.config).clone();
        cfg.sound.inserts[1] = InsertSettings::for_kind(InsertKind::Rotary);
        s.config = std::sync::Arc::new(cfg);
    });
    h.run_steps(2);
    h.get_by_label("Right 2 effect: Rotary speaker").click();
    h.run_steps(2);
    use egui::accesskit::Role;
    assert!(
        h.query_by_role_and_label(Role::Slider, "Horn/drum")
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::Slider, "Delay time")
            .is_none()
    );
    h.get_by_role_and_label(Role::Slider, "Mix").focus();
    h.run_steps(1);
    h.key_press(egui::Key::ArrowLeft);
    h.run_steps(2);
    let sent = inserts_sent(&fake);
    let last = sent.last().expect("a SetInsert");
    assert_eq!(last.1.kind, InsertKind::Rotary);
    assert!(last.1.mix < 1.0, "{}", last.1.mix);
    // The speed switch sends the shared action.
    h.get_by_role_and_label(Role::Button, "Fast").click();
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::Control(ControlAction::RotarySpeed)))
    );
}

#[test]
fn dragging_an_fx_slider_saves_once() {
    use egui::accesskit::Role;
    use fk_model::insert::{InsertKind, InsertSettings};
    let (mut h, fake) = harness();
    fake.set(|s| {
        let mut cfg = (*s.config).clone();
        cfg.sound.inserts[0] = InsertSettings::for_kind(InsertKind::Delay);
        s.config = std::sync::Arc::new(cfg);
    });
    h.run_steps(2);
    h.get_by_label("Right 1 effect: Delay").click();
    h.run_steps(2);
    let r = h
        .get_by_role_and_label(Role::Slider, "Mix")
        .accesskit_node()
        .bounding_box()
        .unwrap();
    let at = |x: f64| egui::pos2(x as f32, ((r.y0 + r.y1) / 2.0) as f32);
    let button = |pressed| egui::Event::PointerButton {
        pos: at(r.x0 + 10.0),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let before = fake.commands().len();
    h.event(egui::Event::PointerMoved(at(r.x0 + 10.0)));
    h.event(button(true));
    h.run_steps(1);
    for x in [20.0, 40.0, 60.0] {
        h.event(egui::Event::PointerMoved(at(r.x0 + x)));
        h.run_steps(1);
    }
    let during: Vec<_> = fake.commands().into_iter().skip(before).collect();
    assert!(
        during
            .iter()
            .any(|c| matches!(c, Command::PreviewInsert { .. }))
    );
    assert!(
        !during
            .iter()
            .any(|c| matches!(c, Command::SetInsert { .. }))
    );
    h.event(egui::Event::PointerButton {
        pos: at(r.x0 + 60.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(2);
    let sets: Vec<_> = inserts_sent(&fake);
    let last = sets.last().expect("one SetInsert at the end");
    assert!(last.1.mix > 0.3, "{}", last.1.mix);
    assert_eq!(
        fake.commands()
            .into_iter()
            .skip(before)
            .filter(|c| matches!(c, Command::SetInsert { .. }))
            .count(),
        1
    );
}

fn plugin_list(fake: &crate::fake::FakeController) {
    use fk_engine::plugins::PluginEntry;
    fake.set(|s| {
        s.plugins = std::sync::Arc::new(vec![PluginEntry {
            id: "x.sine".into(),
            name: "Sine Synth".into(),
            vendor: "Maker".into(),
            path: "/clap/sine.clap".into(),
        }]);
    });
}

#[test]
fn choosing_a_plugin_sends_it_for_the_part() {
    use fk_model::control::PluginSound;
    use fk_model::zones::KeyboardPart;
    let (mut h, fake) = harness();
    library(&fake);
    plugin_list(&fake);
    h.run_steps(2);
    h.get_by_label("Right 2 sound: none").click();
    h.run_steps(2);
    // The search finds plugins by name.
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Search sounds")
        .type_text("sine");
    h.run_steps(2);
    assert!(h.query_by_label("049 Strings").is_none());
    h.get_by_label("Sine Synth").click();
    h.run_steps(2);
    match fake.commands().last() {
        Some(Command::SetKeyboardPlugin { part, plugin }) => {
            assert_eq!(*part, KeyboardPart::Right2);
            assert_eq!(
                plugin.as_ref(),
                Some(&PluginSound {
                    id: "x.sine".into(),
                    path: "/clap/sine.clap".into(),
                    name: "Sine Synth".into(),
                    state: None,
                })
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(
        h.query_by_label("Sine Synth").is_none(),
        "the picker closes"
    );
}

#[test]
fn a_sampler_sound_takes_over_from_the_plugin() {
    use fk_model::control::PluginSound;
    use fk_model::zones::KeyboardPart;
    let (mut h, fake) = harness();
    library(&fake);
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.sound.keyboard_plugins[0] = Some(PluginSound {
            id: "x.sine".into(),
            path: "/clap/sine.clap".into(),
            name: "Sine Synth".into(),
            state: None,
        });
        s.config = std::sync::Arc::new(c);
    });
    h.run_steps(2);
    h.get_by_label("Right 1 sound: Sine Synth (starting)")
        .click();
    h.run_steps(2);
    h.get_by_label("049 Strings").click();
    h.run_steps(2);
    let sent = fake.commands();
    assert!(
        sent.iter().any(|c| matches!(
            c,
            Command::SetKeyboardPlugin {
                part: KeyboardPart::Right1,
                plugin: None
            }
        )),
        "{sent:?}"
    );
    assert!(matches!(
        sent.last(),
        Some(Command::SetKeyboardSound { .. })
    ));
}

#[test]
fn the_part_shows_its_plugin() {
    use fk_model::control::PluginSound;
    let (mut h, fake) = harness();
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.sound.keyboard_plugins[3] = Some(PluginSound {
            id: "x.pad".into(),
            path: "/clap/pad.clap".into(),
            name: "Warm Pad".into(),
            state: None,
        });
        s.config = std::sync::Arc::new(c);
        s.keyboard_plugins_live[3] = true;
    });
    h.run_steps(2);
    assert!(h.query_by_label("Left sound: Warm Pad").is_some());
}

#[test]
fn a_plugin_part_has_a_window_toggle() {
    use fk_model::control::PluginSound;
    use fk_model::zones::KeyboardPart;
    let (mut h, fake) = harness();
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.sound.keyboard_plugins[0] = Some(PluginSound {
            id: "x.pad".into(),
            path: "/clap/pad.clap".into(),
            name: "Warm Pad".into(),
            state: None,
        });
        s.config = std::sync::Arc::new(c);
        s.keyboard_plugins_live[0] = true;
    });
    h.run_steps(2);
    // A plugin part has no insert effect: the window toggle takes its place.
    assert!(h.query_by_label("Right 1 effect: none").is_none());
    h.get_by_label("Right 1: plugin window").click();
    h.run_steps(2);
    assert!(fake.commands().iter().any(|c| matches!(
        c,
        Command::SetPluginWindow {
            part: KeyboardPart::Right1,
            open: true
        }
    )));
}

#[test]
fn style_presets_offer_what_the_style_has() {
    let (mut h, fake) = harness();
    fake.set(|s| {
        s.style = Some(StyleInfo {
            presets: 2,
            ..waltz()
        })
    });
    h.run_steps(2);
    h.get_by_label("Style preset 2").click();
    h.run_steps(2);
    assert!(fake.commands().iter().any(|c| matches!(
        c,
        Command::Control(fk_model::control::ControlAction::StylePreset(1))
    )));
    // Preset 3 is not in this style.
    let before = fake.commands().len();
    h.get_by_label("Style preset 3").click();
    h.run_steps(2);
    assert_eq!(fake.commands().len(), before);
}

#[test]
fn style_presets_rest_during_a_preview() {
    let (mut h, fake) = harness();
    fake.set(|s| {
        s.style = Some(StyleInfo {
            presets: 2,
            ..waltz()
        });
        s.preview = Some(PathBuf::from("/styles/Other.sty"));
    });
    h.run_steps(2);
    let before = fake.commands().len();
    h.get_by_label("Style preset 1").click();
    h.run_steps(2);
    assert_eq!(fake.commands().len(), before);
}

#[test]
fn the_harmony_switch_sends_its_action() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    h.get_by_label("Harmony").click();
    h.run_steps(2);
    assert!(fake.commands().iter().any(|c| matches!(
        c,
        Command::Control(fk_model::control::ControlAction::Harmony)
    )));
}

#[test]
fn pads_play_when_loaded_and_stop_all() {
    let (mut h, fake) = harness();
    fake.set(|s| s.pads = [true, false, false, false]);
    h.run_steps(2);
    h.get_by_label("Pad 1").click();
    h.get_by_label("Pad 2").click();
    h.get_by_label("Stop pads").click();
    h.run_steps(2);
    let cmds = fake.commands();
    let pad = |a: fk_model::control::ControlAction| {
        cmds.iter()
            .filter(|c| matches!(c, Command::Control(x) if *x == a))
            .count()
    };
    use fk_model::control::ControlAction as A;
    assert_eq!(pad(A::Pad(0)), 1);
    // Pad 2 has no phrase.
    assert_eq!(pad(A::Pad(1)), 0);
    assert_eq!(pad(A::PadsStop), 1);
}

#[test]
fn the_record_button_toggles_and_shows_the_time() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    h.get_by_label("Record on/off").click();
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::Control(ControlAction::Record)))
    );
    let since = std::time::Instant::now() - std::time::Duration::from_secs(65);
    fake.set(|snap| snap.recording = Some(since));
    h.run_steps(2);
    assert!(h.query_by_label_contains("01:05").is_some());
}

#[test]
fn audio_lost_while_recording_is_shown() {
    let (mut h, fake) = harness();
    set::record_dropped(&fake.telemetry, 5);
    fake.set(|snap| {
        snap.recording = Some(std::time::Instant::now());
        snap.record_dropped_base = 5;
    });
    h.run_steps(2);
    assert!(h.query_by_label_contains("lost").is_none());
    set::record_dropped(&fake.telemetry, 7);
    h.run_steps(2);
    assert!(h.query_by_label_contains("lost").is_some());
}

#[test]
fn the_mic_button_switches_the_voice() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    h.get_by_label("Microphone on/off").click();
    h.run_steps(2);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::Control(ControlAction::Mic)))
    );
}

#[test]
fn a_held_white_key_shows_a_shorter_face() {
    use egui::{Rect, pos2, vec2};
    use fk_app::ui::keyboard;
    let board = Rect::from_min_size(pos2(0.0, 0.0), vec2(1040.0, 110.0));
    let up = keyboard::key_rect(board, 60).unwrap();
    let down = keyboard::held_face(board, 60, 1.0).unwrap();
    assert_eq!(down.top(), up.top());
    assert_eq!((down.left(), down.right()), (up.left(), up.right()));
    assert!(up.bottom() - down.bottom() >= 2.0, "{up:?} {down:?}");
}

#[test]
fn a_held_black_key_shows_a_shorter_face() {
    use egui::{Rect, pos2, vec2};
    use fk_app::ui::keyboard;
    let board = Rect::from_min_size(pos2(0.0, 0.0), vec2(1040.0, 110.0));
    let up = keyboard::key_rect(board, 61).unwrap();
    let down = keyboard::held_face(board, 61, 1.0).unwrap();
    assert_eq!(down.top(), up.top());
    assert_eq!((down.left(), down.right()), (up.left(), up.right()));
    assert!(up.bottom() - down.bottom() >= 2.0, "{up:?} {down:?}");
}

#[test]
fn the_sink_shows_on_the_smallest_board() {
    use egui::{Rect, pos2, vec2};
    use fk_app::ui::keyboard;
    let board = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 60.0));
    for note in [60, 61] {
        let up = keyboard::key_rect(board, note).unwrap();
        let down = keyboard::held_face(board, note, 1.0).unwrap();
        assert!(up.bottom() - down.bottom() >= 1.0, "{note}");
        assert!(down.height() > 0.0, "{note}");
    }
    assert_eq!(keyboard::held_face(board, 20, 1.0), None);
}

#[test]
fn a_tiny_board_still_sinks_a_point_and_never_inverts() {
    use egui::{Rect, pos2, vec2};
    use fk_app::ui::keyboard;
    for height in [10.0, 1.5] {
        let board = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, height));
        for note in [60, 61] {
            let up = keyboard::key_rect(board, note).unwrap();
            let down = keyboard::held_face(board, note, 1.0).unwrap();
            assert!(down.bottom() <= up.bottom(), "{height} {note}");
            assert!(down.bottom() > down.top(), "{height} {note}");
            if up.height() >= 2.0 {
                assert!(up.bottom() - down.bottom() >= 1.0, "{height} {note}");
            }
        }
    }
}

#[test]
fn a_key_sinks_with_its_depth() {
    use egui::{Rect, pos2, vec2};
    use fk_app::ui::keyboard;
    let board = Rect::from_min_size(pos2(0.0, 0.0), vec2(1040.0, 110.0));
    let up = keyboard::key_rect(board, 60).unwrap();
    assert_eq!(keyboard::held_face(board, 60, 0.0).unwrap(), up);
    let full = up.bottom() - keyboard::held_face(board, 60, 1.0).unwrap().bottom();
    let half = up.bottom() - keyboard::held_face(board, 60, 0.5).unwrap().bottom();
    assert!((half - full / 2.0).abs() < 0.01, "{half} {full}");
    let pressed = up.bottom() - keyboard::held_face(board, 60, 1.15).unwrap().bottom();
    assert!(pressed > full, "pressure presses into the felt");
}

/// The depth after `ms` of steps of a frame (16 ms or less) from `from`.
fn depth_after(from: f32, held: bool, velocity: u8, pressure: u8, ms: f32) -> f32 {
    use fk_app::ui::keyboard::key_depth;
    let mut d = from;
    let mut t = 0.0;
    while t < ms {
        let dt = (ms - t).min(16.0);
        d = key_depth(d, held, velocity, pressure, dt / 1000.0);
        t += dt;
    }
    d
}

#[test]
fn a_hard_note_reaches_the_bottom_at_once_and_a_soft_one_slowly() {
    assert_eq!(depth_after(0.0, true, 127, 0, 13.0), 1.0);
    let soft = depth_after(0.0, true, 20, 0, 16.0);
    assert!(soft > 0.0 && soft < 0.25, "{soft}");
    assert_eq!(depth_after(0.0, true, 20, 0, 130.0), 1.0);
    assert_eq!(
        depth_after(0.0, true, 1, 0, 121.0),
        1.0,
        "even the softest bottoms out"
    );
}

#[test]
fn a_released_key_rises_in_eighty_milliseconds() {
    let half = depth_after(1.0, false, 0, 0, 40.0);
    assert!((half - 0.5).abs() < 0.05, "{half}");
    assert_eq!(depth_after(1.0, false, 0, 0, 81.0), 0.0);
}

#[test]
fn pressure_presses_a_held_key_into_the_felt() {
    let d = depth_after(0.0, true, 100, 127, 500.0);
    assert!((d - 1.15).abs() < 1e-4, "{d}");
    assert_eq!(depth_after(0.0, true, 100, 0, 500.0), 1.0);
    let back = depth_after(1.15, true, 100, 0, 500.0);
    assert_eq!(back, 1.0, "easing off lets it rise to the keybed");
}

fn shadow(black: f32, white: f32) -> (egui::Rect, u8) {
    use egui::{Rect, pos2, vec2};
    let board = Rect::from_min_size(pos2(0.0, 0.0), vec2(1040.0, 110.0));
    fk_app::ui::keyboard::black_key_shadow(board, 61, black, white).unwrap()
}

#[test]
fn a_black_key_casts_a_longer_darker_shadow_on_a_white_key_gone_down() {
    let (rest, a) = shadow(0.0, 0.0);
    let (down, b) = shadow(0.0, 1.0);
    assert!(down.bottom() > rest.bottom() + 2.0, "{rest:?} {down:?}");
    assert!(down.right() > rest.right(), "{rest:?} {down:?}");
    assert!(b > a + 30, "{a} {b}");
}

#[test]
fn a_black_key_gone_down_casts_a_tighter_lighter_shadow() {
    let (rest, a) = shadow(0.0, 0.0);
    let (down, b) = shadow(1.0, 0.0);
    assert!(down.bottom() < rest.bottom(), "{rest:?} {down:?}");
    assert!(down.width() < rest.width());
    assert!(b < a, "{a} {b}");
}

#[test]
fn a_black_key_casts_no_shadow_outside_the_keys() {
    use egui::{Rect, pos2, vec2};
    let board = Rect::from_min_size(pos2(0.0, 0.0), vec2(1040.0, 110.0));
    assert!(
        fk_app::ui::keyboard::black_key_shadow(board, 60, 0.0, 0.0).is_none(),
        "a white key"
    );
    assert!(
        fk_app::ui::keyboard::black_key_shadow(board, 10, 0.0, 0.0).is_none(),
        "off the 88 keys"
    );
}

#[test]
fn the_wheel_bends_in_proportion_to_its_turn() {
    use fk_app::ui::wheel::wheel_bend;
    assert_eq!(wheel_bend(0.0, 40.0), 0);
    assert_eq!(wheel_bend(40.0, 40.0), 8191);
    assert_eq!(wheel_bend(-40.0, 40.0), -8192);
    assert_eq!(wheel_bend(80.0, 40.0), 8191, "no further than the end");
    assert_eq!(wheel_bend(20.0, 40.0), 4096);
    assert_eq!(wheel_bend(10.0, 0.0), 0, "no travel, no bend");
}

#[test]
fn the_pitch_wheel_sits_left_of_the_keyboard() {
    let (h, _) = harness();
    let board = h.get_by_label("On-screen keyboard").rect();
    let wheel = h.get_by_label("Pitch bend").rect();
    assert!(wheel.right() < board.left(), "{wheel:?} {board:?}");
    assert!(wheel.top() >= board.top() - 1.0 && wheel.bottom() <= board.bottom() + 1.0);
    assert!(wheel.height() > board.height() * 0.6);
}

fn bends(fake: &FakeController) -> Vec<i16> {
    fake.played
        .lock()
        .unwrap()
        .iter()
        .filter_map(|m| match m {
            fk_midi::MidiMessage::PitchBend { value, .. } => Some(*value),
            _ => None,
        })
        .collect()
}

#[test]
fn the_wheel_pushed_up_bends_up_and_springs_back() {
    let (mut h, fake) = harness();
    let wheel = h.get_by_label("Pitch bend").rect();
    let from = wheel.center();
    h.drag_at(from);
    h.run_steps(1);
    for i in 1..=4 {
        h.hover_at(egui::pos2(from.x, from.y - 5.0 * i as f32));
        h.run_steps(1);
    }
    let up = bends(&fake);
    assert!(up.last().is_some_and(|v| *v > 1000), "{up:?}");
    h.drop_at(egui::pos2(from.x, from.y - 20.0));
    h.run_steps(2);
    assert_eq!(
        bends(&fake).last(),
        Some(&0),
        "it springs back to the centre"
    );
}

#[test]
fn the_wheel_follows_the_keyboards_own() {
    let (mut h, fake) = harness();
    set::input_bend_raw(&fake.telemetry, 8192 + 4096);
    h.run_steps(2);
    let wheel = h.get_by_label("Pitch bend");
    assert_eq!(wheel.accesskit_node().numeric_value(), Some(4096.0));
    assert!(bends(&fake).is_empty(), "showing it sends nothing");
}

#[test]
fn fill_keys_follow_the_styles_mains() {
    let (mut h, fake) = harness();
    with_style(&fake);
    h.run_steps(2);
    assert!(!disabled(&h, "Fill A"));
    assert!(!disabled(&h, "Fill B"));
    assert!(disabled(&h, "Fill C"));
    assert!(disabled(&h, "Fill D"));
}

#[test]
fn the_fill_playing_lights_its_key() {
    let (mut h, fake) = harness();
    with_style(&fake);
    let fill_b = Section::Fill {
        from: Variation::B,
        to: Variation::B,
    };
    set::section(&fake.telemetry, u32::from(fill_b.index()));
    h.run_steps(2);
    assert!(h.query_by_label("Fill B, playing").is_some());
    assert!(h.query_by_label("Fill A").is_some());
}

#[test]
fn a_main_chosen_while_stopped_is_shown() {
    let (mut h, fake) = harness();
    with_style(&fake);
    fake.set(|s| s.transport.variation = 1);
    h.run_steps(2);
    assert!(h.query_by_label("Main B, selected").is_some());
    assert!(h.query_by_label("Main A").is_some());
}

#[test]
fn auto_fill_is_a_switch_on_the_panel() {
    let (mut h, fake) = harness();
    with_style(&fake);
    h.run_steps(2);
    h.get_by_label("Auto fill").click();
    h.run_steps(1);
    assert!(
        fake.commands()
            .iter()
            .any(|c| matches!(c, Command::Control(ControlAction::AutoFill))),
        "{:?}",
        fake.commands()
    );
}

#[test]
fn a_coloured_black_key_has_no_black_front() {
    use fk_app::ui::keyboard::{EBONY, black_key_shades};
    use fk_app::ui::theme;
    let lit = black_key_shades(theme::ACCENT);
    assert_ne!(lit.slope, EBONY);
    assert!(
        lit.slope.r() > lit.slope.b(),
        "the slope keeps the colour's hue"
    );
    assert!(
        lit.slope.r() < lit.top.r(),
        "the slope is a darker shade of the face"
    );
    // A plain key keeps its ebony front.
    assert_eq!(black_key_shades(EBONY).slope, EBONY);
}
