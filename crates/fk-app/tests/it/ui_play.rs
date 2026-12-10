#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! Playing the app's own keyboards: the on-screen keyboard with the mouse,
//! the computer keyboard with the usual letter layout.

use egui::Key;
use egui_kittest::kittest::Queryable;
use fk_app::ui::keyboard;
use fk_engine::conductor::Command;
use fk_midi::MidiMessage;
use fk_model::control::ControlAction;

use crate::fake::{FakeController, harness};

fn played(fake: &FakeController) -> Vec<(bool, u8)> {
    fake.played
        .lock()
        .unwrap()
        .iter()
        .filter_map(|m| match *m {
            MidiMessage::NoteOn { key, vel, .. } if vel > 0 => Some((true, key)),
            MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                Some((false, key))
            }
            _ => None,
        })
        .collect()
}

/// A point low on white key `note` (below the black keys).
fn white_point(board: egui::Rect, note: u8) -> egui::Pos2 {
    egui::pos2(keyboard::key_center_x(board, note), board.bottom() - 5.0)
}

#[test]
fn clicking_a_key_plays_it_until_released() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    let board = h.get_by_label("On-screen keyboard").rect();
    h.drag_at(white_point(board, 60));
    h.run_steps(1);
    assert_eq!(played(&fake), vec![(true, 60)]);
    h.drop_at(white_point(board, 60));
    h.run_steps(1);
    assert_eq!(played(&fake), vec![(true, 60), (false, 60)]);
}

#[test]
fn a_black_key_is_played_from_its_upper_part() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    let board = h.get_by_label("On-screen keyboard").rect();
    let p = egui::pos2(keyboard::key_center_x(board, 61), board.top() + 5.0);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(1);
    assert_eq!(played(&fake), vec![(true, 61), (false, 61)]);
}

#[test]
fn dragging_across_the_keys_glides() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    let board = h.get_by_label("On-screen keyboard").rect();
    h.drag_at(white_point(board, 60));
    h.run_steps(1);
    h.hover_at(white_point(board, 62));
    h.run_steps(1);
    h.drop_at(white_point(board, 62));
    h.run_steps(1);
    assert_eq!(
        played(&fake),
        vec![(true, 60), (false, 60), (true, 62), (false, 62)]
    );
}

#[test]
fn computer_keys_play_only_when_switched_on() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    h.key_press(Key::A);
    h.run_steps(1);
    assert!(played(&fake).is_empty());
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.ui.computer_keyboard_notes = true;
        s.config = std::sync::Arc::new(c);
    });
    h.run_steps(1);
    h.key_down(Key::A);
    h.run_steps(1);
    h.key_down(Key::W);
    h.run_steps(1);
    h.key_up(Key::A);
    h.key_up(Key::W);
    h.run_steps(1);
    assert_eq!(
        played(&fake),
        vec![(true, 60), (true, 61), (false, 60), (false, 61)]
    );
    // X moves up an octave; held keys still end where they began.
    h.key_press(Key::X);
    h.run_steps(1);
    h.key_down(Key::K);
    h.run_steps(1);
    h.key_up(Key::K);
    h.run_steps(1);
    assert_eq!(played(&fake)[4..], [(true, 84), (false, 84)]);
}

#[test]
fn letter_shortcuts_rest_while_the_computer_keyboard_plays() {
    let (mut h, fake) = harness();
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.ui.computer_keyboard_notes = true;
        s.config = std::sync::Arc::new(c);
    });
    h.run_steps(2);
    // S is store mode, and a note (D) here.
    h.key_press(Key::S);
    h.key_press(Key::F1);
    h.run_steps(1);
    let actions: Vec<ControlAction> = fake
        .commands()
        .into_iter()
        .filter_map(|c| match c {
            Command::Control(a) => Some(a),
            _ => None,
        })
        .collect();
    assert_eq!(
        actions,
        vec![ControlAction::Variation(fk_model::section::Variation::A)]
    );
    assert_eq!(played(&fake), vec![(true, 62), (false, 62)]);
}

#[test]
fn the_computer_keyboard_switch_is_saved() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    h.get_by_label("Computer keyboard").click();
    h.run_steps(2);
    let on = fake
        .commands()
        .into_iter()
        .any(|c| matches!(c, Command::SetConfig(c) if c.ui.computer_keyboard_notes));
    assert!(on);
}

#[test]
fn losing_the_focus_lets_go_of_the_notes() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    h.event(egui::Event::WindowFocused(false));
    h.run_steps(1);
    assert!(*fake.local_released.lock().unwrap() >= 1);
}

fn computer_on(fake: &FakeController, on: bool) {
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.ui.computer_keyboard_notes = on;
        s.config = std::sync::Arc::new(c);
    });
}

#[test]
fn a_release_with_a_modifier_held_still_ends_the_note() {
    let (mut h, fake) = harness();
    computer_on(&fake, true);
    h.run_steps(1);
    h.key_down(Key::A);
    h.run_steps(1);
    h.key_up_modifiers(egui::Modifiers::CTRL, Key::A);
    h.run_steps(1);
    assert_eq!(played(&fake), vec![(true, 60), (false, 60)]);
}

#[test]
fn a_release_after_the_switch_goes_off_still_ends_the_note() {
    let (mut h, fake) = harness();
    computer_on(&fake, true);
    h.run_steps(1);
    h.key_down(Key::A);
    h.run_steps(1);
    computer_on(&fake, false);
    h.run_steps(1);
    h.key_up(Key::A);
    h.run_steps(1);
    assert_eq!(played(&fake), vec![(true, 60), (false, 60)]);
}

#[test]
fn a_mouse_note_ends_when_stage_mode_hides_the_keyboard() {
    let (mut h, fake) = harness();
    h.run_steps(2);
    let board = h.get_by_label("On-screen keyboard").rect();
    h.drag_at(white_point(board, 60));
    h.run_steps(1);
    fake.set(|s| {
        let mut c = (*s.config).clone();
        c.ui.stage_mode = true;
        s.config = std::sync::Arc::new(c);
    });
    h.run_steps(2);
    assert_eq!(played(&fake), vec![(true, 60), (false, 60)]);
}
