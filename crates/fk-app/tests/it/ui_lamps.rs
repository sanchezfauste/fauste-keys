//! Only the keys that show a state have a light window.

use std::sync::Arc;

use egui::{Rect, Shape};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use fk_app::ui::app::AppUi;
use fk_app::ui::theme;
use fk_engine::loader::LoadError;
use fk_engine::snapshot::{Notice, Substitution};
use fk_model::soundmap::Fallback;

use crate::fake::{FakeController, harness};
use crate::{ui_setlists, ui_settings, ui_song};

/// Whether `shape` draws a dark light window of `key`: inside it and in its
/// middle (a window over a table has the table's keys behind its own).
fn dark_window(shape: &Shape, key: Rect) -> bool {
    match shape {
        Shape::Vec(list) => list.iter().any(|s| dark_window(s, key)),
        Shape::Rect(r) => {
            r.fill == theme::LAMP_OFF
                && key.contains_rect(r.rect)
                && (r.rect.center().x - key.center().x).abs() < 1.0
        }
        _ => false,
    }
}

/// Whether the key named `label` has a (dark) light window.
fn has_lamp(h: &Harness<'_, AppUi>, label: &str) -> bool {
    let key = h.get_by_label(label).rect();
    h.output().shapes.iter().any(|c| dark_window(&c.shape, key))
}

fn assert_no_lamp(h: &Harness<'_, AppUi>, labels: &[&str]) {
    let wrong: Vec<_> = labels.iter().filter(|l| has_lamp(h, l)).collect();
    assert!(wrong.is_empty(), "a light on {wrong:?}");
}

fn assert_lamp(h: &Harness<'_, AppUi>, labels: &[&str]) {
    let wrong: Vec<_> = labels.iter().filter(|l| !has_lamp(h, l)).collect();
    assert!(wrong.is_empty(), "no light on {wrong:?}");
}

fn substitution(fake: &FakeController) {
    fake.set(|s| {
        s.substitutions = vec![Substitution {
            bank: 0,
            program: 33,
            level: Fallback::FirstSound,
        }];
    });
}

#[test]
fn main_view() {
    let (mut h, fake) = harness();
    substitution(&fake);
    fake.set(|s| {
        s.messages = vec![Notice {
            file: "bad.sty".into(),
            error: LoadError::NotFound,
        }]
    });
    h.run_steps(2);
    assert_no_lamp(&h, &["Panic", "Notices"]);
    let subs = h.get_by_label_contains("substitut").rect();
    assert!(
        !h.output()
            .shapes
            .iter()
            .any(|c| dark_window(&c.shape, subs))
    );
    assert_lamp(&h, &["Sync stop", "Main B", "Fill A", "Break", "Pad 1"]);
}

#[test]
fn song_keys() {
    let (mut h, fake) = harness();
    ui_song::with_song(&fake);
    h.run_steps(2);
    assert_no_lamp(&h, &["Stop", "Previous bar", "Next bar"]);
    assert_lamp(&h, &["Play"]);
}

#[test]
fn stage_view() {
    let (mut h, fake) = harness();
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.ui.stage_mode = true;
        s.config = Arc::new(c);
    });
    h.run_steps(3);
    assert_no_lamp(&h, &["Leave stage mode"]);
    assert_lamp(&h, &["Main B"]);
}

#[test]
fn setlist_editor() {
    let (mut h, fake) = harness();
    ui_setlists::with_setlist(&fake);
    h.run_steps(2);
    ui_setlists::open_editor(&mut h);
    assert_no_lamp(
        &h,
        &["Move entry 2 up", "Move entry 2 down", "Remove entry 2"],
    );
    assert_lamp(&h, &["Text for entry 2"]);
}

#[test]
fn settings_tabs() {
    let tabs: [(&str, &[&str]); 5] = [
        ("Audio", &["Refresh", "Apply and restart audio"]),
        ("Controls", &["Restore all defaults"]),
        ("Arranger", &["Choose a file for pad 1"]),
        (
            "Sound",
            &[
                "Add plugin folder…",
                "Rescan plugins",
                "Add sound libraries…",
                "Choose a sound for bank 0, program 34",
            ],
        ),
        ("Library", &["Add a folder…", "Rescan"]),
    ];
    for (tab, keys) in tabs {
        let (mut h, fake) = harness();
        substitution(&fake);
        ui_settings::open(&mut h, tab);
        assert_no_lamp(&h, &["Back"]);
        assert_no_lamp(&h, keys);
        assert_lamp(&h, &["MIDI"]);
    }
}

#[test]
fn controls_table() {
    let (mut h, _fake) = harness();
    ui_settings::open(&mut h, "Controls");
    assert_no_lamp(
        &h,
        &[
            "Remove the control of Fill",
            "Remove the key of Fill",
            "Reset Fill",
        ],
    );
    assert_lamp(&h, &["Learn a control for Fill", "Learn a key for Fill"]);
    h.get_by_label("Learn a key for Fill").click();
    h.run_steps(2);
    assert_no_lamp(&h, &["Cancel"]);
    // F6 is Break's: the window asks.
    h.key_press(egui::Key::F6);
    h.run_steps(2);
    assert_no_lamp(&h, &["Move", "Keep"]);
}

#[test]
fn a_pads_clear_key() {
    let (mut h, fake) = harness();
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.pads.files[0] = Some("/pads/riff.mid".into());
        s.config = Arc::new(c);
    });
    ui_settings::open(&mut h, "Arranger");
    assert_no_lamp(&h, &["Clear pad 1"]);
}

/// Keys with and without a light window share a row's height.
#[test]
fn mixed_rows_are_even() {
    let height = |h: &Harness<'_, AppUi>, l: &str| h.get_by_label(l).rect().height();
    let (mut h, _fake) = harness();
    ui_settings::open(&mut h, "Controls");
    assert_eq!(
        height(&h, "Learn a key for Fill"),
        height(&h, "Remove the key of Fill")
    );
    let (mut h, fake) = harness();
    ui_setlists::with_setlist(&fake);
    h.run_steps(2);
    ui_setlists::open_editor(&mut h);
    assert_eq!(height(&h, "Text for entry 2"), height(&h, "Remove entry 2"));
}
