//! A mixing-desk fader (part mixer design): a recessed slot with a scale
//! and a ridged cap. The part mixer's faders, the keyboard parts' volumes
//! and the group volumes use it.

use egui::{Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, Ui, pos2, vec2};

use super::theme;

/// Which way the fader travels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Up is louder, as on a desk.
    Vertical,
    /// Right is louder.
    Horizontal,
}

/// Steps over the whole travel: one per MIDI value.
const STEPS: f32 = 127.0;
/// The step of Page Up and Page Down: one division of the scale.
const PAGE: f32 = 16.0;
/// The scale's divisions.
const DIVISIONS: usize = 8;
/// The cap across and along the travel.
const CAP_ACROSS: f32 = 22.0;
const CAP_ALONG: f32 = 12.0;
/// The widget across the travel.
const WIDTH: f32 = 28.0;
const SLOT: f32 = 4.0;
const SLOT_FILL: Color32 = Color32::from_rgb(8, 9, 12);

/// A fader over `0.0..=1.0`, `length` points long. `marked` draws the
/// cap's centre line in the accent colour (an overridden part). The
/// response is `changed` when the value moved; arrow keys step it by one
/// 127th, Page Up and Page Down by an eighth of the travel.
pub fn fader(
    ui: &mut Ui,
    value: &mut f32,
    axis: Axis,
    length: f32,
    marked: bool,
    name: &str,
) -> Response {
    let size = match axis {
        Axis::Vertical => vec2(WIDTH, length),
        Axis::Horizontal => vec2(length, WIDTH),
    };
    let (rect, mut r) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let before = value.clamp(0.0, 1.0);
    let mut v = before;
    let travel = Travel::new(rect, axis);
    // A press on the cap grabs it where it is: the fader then moves by
    // the drag, never jumps; a press on the slot moves the cap there.
    let grab_id = r.id.with("grab");
    let held = r.dragged() || r.is_pointer_button_down_on();
    if held && let Some(p) = r.interact_pointer_pos() {
        let grab = ui.data_mut(|d| {
            *d.get_temp_mut_or_insert_with(grab_id, || {
                let cap = travel.rect_at(travel.at(before), CAP_ALONG, CAP_ACROSS);
                if cap.expand(1.0).contains(p) {
                    before - travel.value_at(p)
                } else {
                    0.0
                }
            })
        });
        v = travel.value_at(p) + grab;
    } else {
        ui.data_mut(|d| d.remove::<f32>(grab_id));
    }
    if r.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                r.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
        });
        let steps = ui.input(|i| {
            let n = |k| i.num_presses(k) as f32;
            n(egui::Key::ArrowUp) + n(egui::Key::ArrowRight)
                - n(egui::Key::ArrowDown)
                - n(egui::Key::ArrowLeft)
                + PAGE * (n(egui::Key::PageUp) - n(egui::Key::PageDown))
        });
        if steps != 0.0 {
            v = ((v * STEPS).round() + steps) / STEPS;
        }
    }
    let v = v.clamp(0.0, 1.0);
    if (v - before).abs() > f32::EPSILON {
        *value = v;
        r.mark_changed();
    }
    let shown = f64::from((v * STEPS).round());
    r.widget_info(|| egui::WidgetInfo::slider(true, shown, name));
    if ui.is_rect_visible(rect) {
        paint(ui, &travel, v, marked, r.has_focus());
    }
    if r.hovered() || r.dragged() {
        r = r.on_hover_text_at_pointer(format!("{shown}"));
    }
    r
}

/// A fader over `0..=127`, as [`fader`].
pub fn fader_u8(
    ui: &mut Ui,
    value: &mut u8,
    axis: Axis,
    length: f32,
    marked: bool,
    name: &str,
) -> Response {
    let mut v = f32::from((*value).min(127)) / STEPS;
    let r = fader(ui, &mut v, axis, length, marked, name);
    if r.changed() {
        *value = (v * STEPS).round().clamp(0.0, STEPS) as u8;
    }
    r
}

/// Where the cap's centre runs: from `low` (silent) to `high` (full).
struct Travel {
    axis: Axis,
    low: Pos2,
    high: Pos2,
}

impl Travel {
    fn new(rect: Rect, axis: Axis) -> Travel {
        let c = rect.center();
        let half = CAP_ALONG / 2.0 + 1.0;
        let (low, high) = match axis {
            Axis::Vertical => (
                pos2(c.x, rect.bottom() - half),
                pos2(c.x, rect.top() + half),
            ),
            Axis::Horizontal => (
                pos2(rect.left() + half, c.y),
                pos2(rect.right() - half, c.y),
            ),
        };
        Travel { axis, low, high }
    }

    fn at(&self, v: f32) -> Pos2 {
        self.low + (self.high - self.low) * v
    }

    fn value_at(&self, p: Pos2) -> f32 {
        let span = self.high - self.low;
        let len2 = span.length_sq().max(1.0);
        ((p - self.low).dot(span) / len2).clamp(0.0, 1.0)
    }

    /// A rectangle centred on the travel at `at`, `along` × `across`.
    fn rect_at(&self, at: Pos2, along: f32, across: f32) -> Rect {
        match self.axis {
            Axis::Vertical => Rect::from_center_size(at, vec2(across, along)),
            Axis::Horizontal => Rect::from_center_size(at, vec2(along, across)),
        }
    }
}

fn paint(ui: &Ui, t: &Travel, v: f32, marked: bool, focused: bool) {
    let painter = ui.painter();
    // The scale beside the slot: longer at silent, half and full.
    let across = match t.axis {
        Axis::Vertical => vec2(1.0, 0.0),
        Axis::Horizontal => vec2(0.0, 1.0),
    };
    for i in 0..=DIVISIONS {
        let at = t.at(i as f32 / DIVISIONS as f32);
        let long = i == 0 || i == DIVISIONS / 2 || i == DIVISIONS;
        let (from, to) = (SLOT / 2.0 + 3.0, SLOT / 2.0 + if long { 9.0 } else { 6.0 });
        for side in [-1.0, 1.0] {
            painter.line_segment(
                [at + across * from * side, at + across * to * side],
                Stroke::new(1.0, theme::NEUTRAL_700),
            );
        }
    }
    // The slot, sunk into the panel: dark, lit on its lower edge.
    let slot = Rect::from_two_pos(t.low, t.high).expand2(match t.axis {
        Axis::Vertical => vec2(SLOT / 2.0, 2.0),
        Axis::Horizontal => vec2(2.0, SLOT / 2.0),
    });
    painter.rect_filled(slot, CornerRadius::same(2), SLOT_FILL);
    let lit = match t.axis {
        Axis::Vertical => [slot.right_top(), slot.right_bottom()],
        Axis::Horizontal => [slot.left_bottom(), slot.right_bottom()],
    };
    painter.line_segment(lit, Stroke::new(1.0, theme::NEUTRAL_800));
    // The cap: a drop shadow, a face lit from above, ridges, and the
    // centre line the eye reads the level from.
    let at = t.at(v);
    let cap = t.rect_at(at, CAP_ALONG, CAP_ACROSS);
    painter.rect_filled(
        cap.translate(vec2(0.0, 2.0)).expand(1.0),
        CornerRadius::same(3),
        Color32::from_black_alpha(110),
    );
    painter.rect_filled(cap, CornerRadius::same(2), theme::NEUTRAL_500);
    let top = Rect::from_min_max(cap.min, pos2(cap.max.x, cap.center().y));
    painter.rect_filled(top, CornerRadius::same(2), theme::NEUTRAL_300);
    let ridge = |offset: f32, stroke: Stroke| {
        let (a, b) = match t.axis {
            Axis::Vertical => (
                pos2(cap.left() + 2.0, at.y + offset),
                pos2(cap.right() - 2.0, at.y + offset),
            ),
            Axis::Horizontal => (
                pos2(at.x + offset, cap.top() + 2.0),
                pos2(at.x + offset, cap.bottom() - 2.0),
            ),
        };
        painter.line_segment([a, b], stroke);
    };
    for offset in [-3.5, 3.5] {
        ridge(offset, Stroke::new(1.0, theme::NEUTRAL_600));
    }
    let line = if marked { theme::ACCENT } else { theme::BG };
    ridge(0.0, Stroke::new(2.0, line));
    if focused {
        painter.rect_stroke(
            cap.expand(2.0),
            CornerRadius::same(3),
            Stroke::new(1.5, theme::ACCENT_400),
            egui::StrokeKind::Outside,
        );
    }
}
