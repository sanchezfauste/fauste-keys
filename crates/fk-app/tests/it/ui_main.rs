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
        "Fill",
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
    assert!(matches!(sent[3], Command::Transport(Request::Fill)));
    assert!(matches!(sent[4], Command::Transport(Request::Break)));
    assert!(matches!(sent[5], Command::Transport(Request::StartStop)));
    // The default snapshot has sync start off: the click turns it on.
    assert!(matches!(
        sent[6],
        Command::Transport(Request::SetSyncStart(true))
    ));
    assert!(matches!(sent[7], Command::Control(ControlAction::TapTempo)));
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
fn the_style_button_asks_the_services_thread() {
    let (mut h, fake) = harness();
    h.get_by_label_contains("Style:").click();
    h.run_steps(1);
    assert_eq!(fake.requests(), vec![ServiceRequest::OpenStyle]);
    with_style(&fake);
    h.run_steps(2);
    assert!(h.query_by_label("Style: Waltz").is_some());
}
