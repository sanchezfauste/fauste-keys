//! The chord loop's keys and its line on the display (R75–R79).

use std::sync::Arc;

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use fk_app::i18n::I18n;
use fk_app::ui::app::AppUi;
use fk_app::ui::format::loop_line;
use fk_engine::conductor::Command;
use fk_engine::snapshot::LoopView;
use fk_engine::telemetry_set as set;
use fk_model::chord_loop::LoopLight::{Off, On, Waiting};
use fk_model::control::ControlAction as A;

use crate::fake::{FakeController, harness};

/// F major, as the telemetry gives a chord.
const F: u32 = 5 * 64 + 1;

fn show(h: &mut Harness<'_, AppUi>, fake: &FakeController, v: LoopView) {
    set::chord_loop(&fake.telemetry, v.bits());
    h.run_steps(2);
}

fn sent(fake: &Arc<FakeController>, a: A) -> bool {
    fake.commands()
        .iter()
        .any(|c| matches!(c, Command::Control(b) if *b == a))
}

#[test]
fn the_loop_keys_send_their_actions() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    assert!(
        h.get_by_label("Chord loop").accesskit_node().is_disabled(),
        "no loop yet"
    );
    let v = LoopView {
        bars: 4,
        ..LoopView::default()
    };
    show(&mut h, &fake, v);
    for (label, a) in [
        ("Record chords", A::ChordRecord),
        ("Chord loop", A::ChordLoop),
        ("Restart section", A::RestartSection),
    ] {
        h.get_by_label(label).click();
        h.run_steps(2);
        assert!(sent(&fake, a), "{label}");
    }
}

#[test]
fn a_waiting_loop_says_so_and_a_first_recording_can_be_ended() {
    let (mut h, fake) = harness();
    let mut v = LoopView {
        recording: Waiting,
        looping: Waiting,
        bars: 2,
        ..LoopView::default()
    };
    show(&mut h, &fake, v);
    assert!(h.query_by_label("Record chords, waiting").is_some());
    assert!(h.query_by_label("Chord loop, waiting").is_some());
    v = LoopView {
        recording: On,
        bar: 1,
        ..LoopView::default()
    };
    show(&mut h, &fake, v);
    assert!(!h.get_by_label("Chord loop").accesskit_node().is_disabled());
}

#[test]
fn the_display_and_stage_mode_show_the_loop() {
    let (mut h, fake) = harness();
    let v = LoopView {
        looping: On,
        bar: 3,
        bars: 8,
        next: F,
        ..LoopView::default()
    };
    show(&mut h, &fake, v);
    assert!(h.query_by_label("LOOP 3/8  →  F").is_some());
    fake.set(|s| {
        let mut cfg = (*s.config).clone();
        cfg.ui.stage_mode = true;
        s.config = Arc::new(cfg);
        s.config_revision += 1;
    });
    h.run_steps(4);
    assert!(h.query_by_label("LOOP 3/8  →  F").is_some());
}

#[test]
fn the_loop_line_follows_what_the_loop_does() {
    let t = I18n::new(Some("en-US"));
    let line = |recording, looping, bar, bars, next| {
        let v = LoopView {
            recording,
            looping,
            bar,
            bars,
            next,
        };
        assert_eq!(LoopView::from_bits(v.bits()), v);
        loop_line(&t, &v).map(|s| s.replace(['\u{2068}', '\u{2069}'], ""))
    };
    assert_eq!(line(Off, Off, 0, 0, 0), None);
    assert_eq!(line(Off, Off, 0, 8, 0).as_deref(), Some("LOOP · 8"));
    assert_eq!(line(Off, Waiting, 0, 8, 0).as_deref(), Some("LOOP · 8"));
    assert_eq!(line(Off, On, 256, 256, 0).as_deref(), Some("LOOP 256/256"));
    assert_eq!(line(Waiting, On, 1, 8, F).as_deref(), Some("REC · WAITING"));
    assert_eq!(line(On, Off, 5, 8, 0).as_deref(), Some("REC · BAR 5"));
}

#[test]
fn the_loop_keys_are_greyed_out_when_they_do_nothing() {
    use fk_engine::snapshot::{AppSnapshot, Front};
    let cases: [fn(&mut AppSnapshot); 2] = [
        |s| s.front = Front::Song,
        |s| s.preview = Some("/styles/Swing.sty".into()),
    ];
    for case in cases {
        let (mut h, fake) = harness();
        fake.set(case);
        let v = LoopView {
            bars: 4,
            ..LoopView::default()
        };
        show(&mut h, &fake, v);
        for label in ["Record chords", "Chord loop"] {
            let n = h.query_by_label(label);
            assert!(
                n.is_none_or(|n| n.accesskit_node().is_disabled()),
                "{label}"
            );
        }
    }
}
