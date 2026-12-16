#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
//! The part mixer's fader widget.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use fk_app::ui::fader::{Axis, fader_u8};

#[derive(Default)]
struct State {
    value: u8,
    changes: u32,
    double: bool,
}

fn harness(start: u8) -> Harness<'static, State> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(200.0, 200.0))
        .build_ui_state(
            |ui, s: &mut State| {
                ui.add_space(20.0);
                let r = fader_u8(
                    ui,
                    &mut s.value,
                    Axis::Vertical,
                    100.0,
                    false,
                    "Bass volume",
                );
                if r.changed() {
                    s.changes += 1;
                }
                s.double |= r.double_clicked();
            },
            State {
                value: start,
                ..State::default()
            },
        );
    h.run_steps(2);
    h
}

#[test]
fn a_fader_is_named_for_screen_readers() {
    let h = harness(64);
    let _ = h.get_by_label("Bass volume");
}

#[test]
fn a_fader_follows_a_drag() {
    let mut h = harness(0);
    let rect = h.get_by_label("Bass volume").rect();
    // From the bottom (0) up to the middle of the travel.
    h.drag_at(egui::pos2(rect.center().x, rect.bottom() - 2.0));
    h.run_steps(1);
    for i in 1..=5 {
        let y = rect.bottom() - 2.0 - (rect.height() / 2.0 - 2.0) * i as f32 / 5.0;
        h.hover_at(egui::pos2(rect.center().x, y));
        h.run_steps(1);
    }
    h.drop_at(egui::pos2(rect.center().x, rect.center().y));
    h.run_steps(1);
    let v = h.state().value;
    assert!((54..=74).contains(&v), "{v}");
    assert!(h.state().changes > 0);
}

#[test]
fn a_fader_steps_with_the_arrow_keys() {
    let mut h = harness(64);
    h.get_by_label("Bass volume").focus();
    h.run_steps(1);
    h.key_press(egui::Key::ArrowUp);
    h.run_steps(1);
    assert_eq!(h.state().value, 65);
    h.key_press(egui::Key::ArrowDown);
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(1);
    assert_eq!(h.state().value, 63);
    h.key_press(egui::Key::PageUp);
    h.run_steps(1);
    assert_eq!(h.state().value, 79);
}

#[test]
fn a_fader_stays_in_range() {
    let mut h = harness(126);
    h.get_by_label("Bass volume").focus();
    h.run_steps(1);
    for _ in 0..3 {
        h.key_press(egui::Key::PageUp);
        h.run_steps(1);
    }
    assert_eq!(h.state().value, 127);
}

#[test]
fn a_click_on_the_cap_does_not_move_the_fader() {
    let mut h = harness(64);
    let rect = h.get_by_label("Bass volume").rect();
    // The cap sits half way; click a little off its centre.
    h.get_by_label("Bass volume").hover();
    let at = egui::pos2(rect.center().x, rect.center().y + 4.0);
    h.drag_at(at);
    h.run_steps(1);
    h.drop_at(at);
    h.run_steps(1);
    assert_eq!(h.state().value, 64);
    assert_eq!(h.state().changes, 0);
}

#[test]
fn a_cap_grabbed_off_centre_moves_by_the_drag() {
    let mut h = harness(64);
    let rect = h.get_by_label("Bass volume").rect();
    let from = egui::pos2(rect.center().x, rect.center().y + 4.0);
    h.drag_at(from);
    h.run_steps(1);
    let to = egui::pos2(from.x, from.y - 10.0);
    h.hover_at(to);
    h.run_steps(1);
    h.drop_at(to);
    h.run_steps(1);
    let v = h.state().value;
    // 10 points up of a travel about 86 points long: about 15 steps.
    assert!((74..=84).contains(&v), "{v}");
}

#[test]
fn a_click_on_the_slot_jumps_there() {
    let mut h = harness(64);
    let rect = h.get_by_label("Bass volume").rect();
    let at = egui::pos2(rect.center().x, rect.top() + 7.0);
    h.drag_at(at);
    h.run_steps(1);
    h.drop_at(at);
    h.run_steps(1);
    assert_eq!(h.state().value, 127);
}
