//! The pitch wheel beside the on-screen keyboard: a spring-loaded wheel
//! that the mouse rolls up or down to bend the keyboard's pitch, and that
//! shows the bend a MIDI keyboard's own wheel sends.

use egui::{Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};
use fk_midi::MidiMessage;

use super::theme;

/// How far the wheel turns either way from its centre, in radians.
const MAX_TURN: f32 = 0.9;
/// The ridges around the wheel, one per this many radians.
const RIDGE_STEP: f32 = 0.16;
/// The pointer's travel to bend fully, as a share of the wheel's height.
const TRAVEL: f32 = 0.4;
/// The bands the rubber's shading is drawn in.
const BANDS: u16 = 24;
const SLOT: Color32 = Color32::from_rgb(18, 18, 20);
const RUBBER_EDGE: Color32 = Color32::from_rgb(22, 23, 26);
const RUBBER_LIT: Color32 = Color32::from_rgb(78, 81, 88);

/// The bend for a wheel rolled `offset` points up (down when negative)
/// of a `travel` that bends it fully: −8192..=8191, 0 at the centre.
pub fn wheel_bend(offset: f32, travel: f32) -> i16 {
    if travel <= 0.0 || !offset.is_finite() {
        return 0;
    }
    let share = (offset / travel).clamp(-1.0, 1.0);
    let scale = if share >= 0.0 { 8191.0 } else { 8192.0 };
    (share * scale).round() as i16
}

/// The wheel's state between frames.
#[derive(Default)]
pub struct PitchWheel {
    /// Where the pointer took hold of the wheel, while it holds it.
    grab: Option<f32>,
    /// The bend last sent while held.
    sent: i16,
}

impl PitchWheel {
    /// Draws the wheel in `rect` and plays its bend through `play`;
    /// `input` is the bend the input last sent, shown while the mouse
    /// does not hold the wheel.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        input: i16,
        name: &str,
        play: &mut dyn FnMut(MidiMessage),
    ) {
        let id = ui.scope_id().with("pitch-wheel");
        let r = ui.interact(rect, id, Sense::drag());
        let travel = rect.height() * TRAVEL;
        let held = r.is_pointer_button_down_on() || r.dragged();
        match (held, r.interact_pointer_pos()) {
            (true, Some(p)) => {
                let from = *self.grab.get_or_insert(p.y);
                let bend = wheel_bend(from - p.y, travel);
                if bend != self.sent {
                    self.sent = bend;
                    play(MidiMessage::PitchBend { ch: 0, value: bend });
                }
            }
            _ => {
                // Let go: the spring brings it back to the centre.
                if self.grab.take().is_some() {
                    self.sent = 0;
                    play(MidiMessage::PitchBend { ch: 0, value: 0 });
                }
            }
        }
        let shown = if self.grab.is_some() {
            self.sent
        } else {
            input
        };
        r.widget_info(|| egui::WidgetInfo::slider(true, f64::from(shown), name));
        paint(ui, rect, shown, r.hovered() || self.grab.is_some());
    }
}

/// The wheel in its slot, turned as far as `bend` takes it.
fn paint(ui: &Ui, rect: Rect, bend: i16, lit: bool) {
    let painter = ui.painter_at(rect.expand(1.0));
    let round = CornerRadius::same(corner(rect.width() * 0.25));
    painter.rect_filled(rect, round, SLOT);
    let wheel = rect.shrink2(vec2(rect.width() * 0.14, rect.width() * 0.2));
    let c = wheel.center().y;
    let radius = wheel.height() / 2.0;
    // The rubber, lit from the front: dark where it curves away.
    let band = wheel.height() / f32::from(BANDS);
    for i in 0..BANDS {
        let a = (f32::from(i) + 0.5) / f32::from(BANDS);
        let top = wheel.top() + band * f32::from(i);
        let facing = (std::f32::consts::PI * a).sin();
        painter.rect_filled(
            Rect::from_min_max(
                pos2(wheel.left(), top),
                pos2(wheel.right(), top + band + 0.5),
            ),
            0.0,
            RUBBER_EDGE.lerp_to_gamma(RUBBER_LIT, facing.powf(1.5)),
        );
    }
    // The ridges, rolling with the wheel; foreshortened near its top and
    // bottom, where they turn away.
    let turn = f32::from(bend) / 8192.0 * MAX_TURN;
    let half = std::f32::consts::FRAC_PI_2;
    let first = ((-half - turn) / RIDGE_STEP).ceil() as i32;
    let last = ((half - turn) / RIDGE_STEP).floor() as i32;
    for k in first..=last {
        let angle = k as f32 * RIDGE_STEP + turn;
        let alpha = (angle.cos() * 90.0).clamp(0.0, 255.0) as u8;
        painter.hline(
            wheel.x_range(),
            c - radius * angle.sin(),
            Stroke::new(1.0, Color32::from_black_alpha(alpha)),
        );
    }
    // The centre mark, rolling with the wheel: where it stands shows the
    // bend at a glance.
    let colour = if lit {
        theme::ACCENT_400
    } else {
        theme::ACCENT
    };
    painter.rect_filled(
        Rect::from_center_size(
            pos2(wheel.center().x, c - radius * turn.sin()),
            vec2(wheel.width(), (2.5 * turn.cos()).max(1.0)),
        ),
        0.0,
        colour,
    );
    // The slot's lip over the wheel's top and bottom.
    for (y, h) in [
        (rect.top(), wheel.top() - rect.top() + 2.0),
        (wheel.bottom() - 2.0, rect.bottom() - wheel.bottom() + 2.0),
    ] {
        painter.rect_filled(
            Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), h)),
            round,
            SLOT,
        );
    }
}

fn corner(r: f32) -> u8 {
    r.round().clamp(0.0, 255.0) as u8
}
