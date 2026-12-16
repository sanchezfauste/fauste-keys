//! The on-screen keyboard (spec §6.2): 88 keys, A0–C8, held keys sink and
//! light, the chord zone tinted, and the split point dragged along a handle
//! under it.
//! It plays with the mouse: press a key, drag across to glide, and the
//! lower on the key, the louder.

use egui::{Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Sense, Shape, Ui, pos2, vec2};
use fk_midi::MidiMessage;

use super::theme;

pub const LOWEST: u8 = 21;
pub const HIGHEST: u8 = 108;
const WHITE_KEYS: f32 = 52.0;
const BLACK_WIDTH: f32 = 0.58;
const BLACK_HEIGHT: f32 = 0.63;
const HANDLE_HEIGHT: f32 = 16.0;
/// How many times its width a white key is long, as on a piano.
const KEY_LENGTH: f32 = 5.5;
const MIN_HEIGHT: f32 = 60.0;
const MAX_HEIGHT: f32 = 200.0;

/// The board's height for `width`: a white key about five and a half
/// times as long as it is wide, kept between 60 and 200 points and within
/// `room` (never below 60).
pub fn board_height(width: f32, room: f32) -> f32 {
    (width / WHITE_KEYS * KEY_LENGTH)
        .min(MAX_HEIGHT)
        .min(room)
        .max(MIN_HEIGHT)
}

/// How far a black key sits from the gap between its two white keys, in
/// white-key widths: as on a piano, the black keys of each group spread
/// apart (C# and F# lean down, D# and A# up, G# stays centred).
fn black_offset(note: u8) -> f32 {
    match note % 12 {
        1 => -0.12,
        3 => 0.12,
        6 => -0.15,
        10 => 0.15,
        _ => 0.0,
    }
}

fn is_black(note: u8) -> bool {
    matches!(note % 12, 1 | 3 | 6 | 8 | 10)
}

/// White keys from A0 up to, not including, `note`.
fn whites_below(note: u8) -> f32 {
    (LOWEST..note).filter(|n| !is_black(*n)).count() as f32
}

/// The rectangle of `note` inside `board`; `None` outside the 88 keys.
pub fn key_rect(board: Rect, note: u8) -> Option<Rect> {
    if !(LOWEST..=HIGHEST).contains(&note) {
        return None;
    }
    let w = board.width() / WHITE_KEYS;
    let x = board.left() + whites_below(note) * w;
    Some(if is_black(note) {
        Rect::from_min_size(
            pos2(
                x + w * (black_offset(note) - BLACK_WIDTH / 2.0),
                board.top(),
            ),
            vec2(w * BLACK_WIDTH, board.height() * BLACK_HEIGHT),
        )
    } else {
        Rect::from_min_size(pos2(x, board.top()), vec2(w, board.height()))
    })
}

/// How much of the board's height a held white key's front tilts away.
const WHITE_SINK: f32 = 0.035;
/// How much of the board's height a held black key's front tilts away.
const BLACK_SINK: f32 = 0.04;

/// The visible face of `note` while held: as on a piano the key tilts
/// down, so its front shows less (at least a point, on a key at least
/// two points long; never past the key).
/// `None` outside the 88 keys.
pub fn held_face(board: Rect, note: u8) -> Option<Rect> {
    let r = key_rect(board, note)?;
    let sink = if is_black(note) {
        BLACK_SINK
    } else {
        WHITE_SINK
    };
    let bottom = (r.bottom() - (board.height() * sink).max(1.0))
        .max(r.top() + 1.0)
        .min(r.bottom());
    Some(Rect::from_min_max(r.min, pos2(r.right(), bottom)))
}

const IVORY: Color32 = Color32::from_rgb(247, 245, 238);
const EBONY: Color32 = Color32::from_rgb(14, 14, 16);
const EBONY_TOP: Color32 = Color32::from_rgb(26, 26, 29);
const EBONY_SHEEN: Color32 = Color32::from_rgb(58, 58, 63);
const CASE: Color32 = Color32::from_rgb(40, 38, 38);
const FELT: Color32 = Color32::from_rgb(112, 24, 32);

/// A corner radius in whole points, as egui stores them.
fn corner(r: f32) -> u8 {
    r.round().clamp(0.0, 255.0) as u8
}

/// Fills `rect` with a gradient between its corners' colours, given
/// clockwise from the top left.
fn shade(painter: &Painter, rect: Rect, corners: [Color32; 4]) {
    let [tl, tr, br, bl] = corners;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), tl);
    mesh.colored_vertex(rect.right_top(), tr);
    mesh.colored_vertex(rect.right_bottom(), br);
    mesh.colored_vertex(rect.left_bottom(), bl);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Fills `rect` with a vertical gradient from `top` to `bottom`.
fn gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    shade(painter, rect, [top, top, bottom, bottom]);
}

/// Fills `rect` with a horizontal gradient from `left` to `right`.
fn hgradient(painter: &Painter, rect: Rect, left: Color32, right: Color32) {
    shade(painter, rect, [left, right, right, left]);
}

pub fn key_center_x(board: Rect, note: u8) -> f32 {
    key_rect(board, note).map_or(board.left(), |r| r.center().x)
}

/// The key under `x` (black keys win where they cover a white one).
pub fn key_at_x(board: Rect, x: f32) -> Option<u8> {
    if x < board.left() || x > board.right() {
        return None;
    }
    let black = (LOWEST..=HIGHEST)
        .filter(|n| is_black(*n))
        .find(|n| key_rect(board, *n).is_some_and(|r| x >= r.left() && x < r.right()));
    black.or_else(|| {
        (LOWEST..=HIGHEST)
            .filter(|n| !is_black(*n))
            .find(|n| key_rect(board, *n).is_some_and(|r| x >= r.left() && x <= r.right()))
    })
}

/// The key under `p`: a black key in the upper part where one is, else
/// the white key under it.
pub fn key_at(board: Rect, p: Pos2) -> Option<u8> {
    if !board.contains(p) {
        return None;
    }
    let black = (LOWEST..=HIGHEST)
        .filter(|n| is_black(*n))
        .find(|n| key_rect(board, *n).is_some_and(|r| r.contains(p)));
    black.or_else(|| {
        (LOWEST..=HIGHEST)
            .filter(|n| !is_black(*n))
            .find(|n| key_rect(board, *n).is_some_and(|r| p.x >= r.left() && p.x <= r.right()))
    })
}

/// The velocity of a mouse press at `p` on `note`: soft at the key's top,
/// loud at its bottom.
fn velocity_at(board: Rect, note: u8, p: Pos2) -> u8 {
    let Some(r) = key_rect(board, note) else {
        return 100;
    };
    let depth = ((p.y - r.top()) / r.height().max(1.0)).clamp(0.0, 1.0);
    (40.0 + 87.0 * depth).round() as u8
}

fn held(keys: [u64; 2], note: u8) -> bool {
    keys.get(usize::from(note / 64))
        .is_some_and(|w| w & (1u64 << (note % 64)) != 0)
}

/// The keyboard's state between frames.
#[derive(Default)]
pub struct KeyboardView {
    /// The split point being dragged.
    drag: Option<u8>,
    /// The keys drawn lit in the last frame.
    lit: Vec<u8>,
    /// The key the mouse holds down.
    pressed: Option<u8>,
}

impl KeyboardView {
    pub fn lit_keys(&self) -> Vec<u8> {
        self.lit.clone()
    }

    /// Forgets the key the mouse holds; the caller lets its note go.
    pub fn release(&mut self) -> Option<u8> {
        self.pressed.take()
    }

    /// Mouse play: the pressed key sounds until released; dragging onto
    /// another key ends it and starts that one.
    fn mouse(&mut self, r: &egui::Response, board: Rect, play: &mut dyn FnMut(MidiMessage)) {
        let down = r.is_pointer_button_down_on() || r.dragged();
        let at = r
            .interact_pointer_pos()
            .filter(|_| down)
            .and_then(|p| key_at(board, p).map(|n| (n, p)));
        let now = at.map(|(n, _)| n);
        if now == self.pressed {
            return;
        }
        if let Some(old) = self.pressed.take() {
            play(MidiMessage::NoteOff {
                ch: 0,
                key: old,
                vel: 0,
            });
        }
        if let Some((note, p)) = at {
            play(MidiMessage::NoteOn {
                ch: 0,
                key: note,
                vel: velocity_at(board, note, p),
            });
            self.pressed = Some(note);
        }
    }

    /// Draws the keyboard and plays what the mouse presses through `play`;
    /// returns the new split point when a drag ends somewhere else.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        keys: [u64; 2],
        split: u8,
        chord_zone: bool,
        names: (&str, &str),
        play: &mut dyn FnMut(MidiMessage),
    ) -> Option<u8> {
        let (board_name, handle_name) = names;
        let width = ui.available_width();
        let height = board_height(width, ui.available_height() - HANDLE_HEIGHT);
        let (board, response) = ui.allocate_exact_size(vec2(width, height), Sense::drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, board_name));
        self.mouse(&response, board, play);
        let shown = self.drag.unwrap_or(split);
        self.lit.clear();
        let painter = ui.painter_at(board.expand(1.0));
        let w = board.width() / WHITE_KEYS;
        let h = board.height();
        let tint = |note: u8, base: Color32| {
            if chord_zone && note < shown {
                base.lerp_to_gamma(theme::LIT, 0.25)
            } else {
                base
            }
        };
        // The case shows through the gaps between the keys.
        painter.rect_filled(board, 0.0, CASE);
        let round = CornerRadius {
            sw: corner(w * 0.12),
            se: corner(w * 0.12),
            ..CornerRadius::ZERO
        };
        for note in (LOWEST..=HIGHEST).filter(|n| !is_black(*n)) {
            let Some(r) = key_rect(board, note) else {
                continue;
            };
            let down = held(keys, note);
            if down {
                self.lit.push(note);
            }
            let r = r.shrink2(vec2(0.5, 0.0));
            // A held key tilts down: its face is shorter, and the case
            // shows in the gap it leaves at the front.
            let face = if down {
                held_face(board, note).map_or(r, |f| f.shrink2(vec2(0.5, 0.0)))
            } else {
                r
            };
            let fill = if down {
                tint(note, IVORY).lerp_to_gamma(theme::ACCENT, 0.6)
            } else {
                tint(note, IVORY)
            };
            painter.rect_filled(face, round, fill);
            if down {
                // The keys beside it stand higher and shade its sides.
                let side = w * 0.12;
                let shade = Color32::from_black_alpha(70);
                hgradient(
                    &painter,
                    Rect::from_min_size(face.min, vec2(side, face.height())),
                    shade,
                    Color32::TRANSPARENT,
                );
                hgradient(
                    &painter,
                    Rect::from_min_max(pos2(face.right() - side, face.top()), face.max),
                    Color32::TRANSPARENT,
                    shade,
                );
            } else {
                // The front edge, a little darker, as the key rounds off.
                gradient(
                    &painter,
                    Rect::from_min_max(pos2(face.left(), face.bottom() - h * 0.035), face.max),
                    Color32::TRANSPARENT,
                    Color32::from_black_alpha(45),
                );
            }
            // The shade under the fallboard, deeper on a held key.
            let (depth, alpha) = if down { (0.3, 110) } else { (0.18, 60) };
            gradient(
                &painter,
                Rect::from_min_size(face.min, vec2(face.width(), h * depth)),
                Color32::from_black_alpha(alpha),
                Color32::TRANSPARENT,
            );
            if note == 60 {
                painter.circle_filled(
                    Pos2::new(face.center().x, face.bottom() - w * 0.6),
                    w * 0.12,
                    theme::NEUTRAL_500,
                );
            }
        }
        for note in (LOWEST..=HIGHEST).filter(|n| is_black(*n)) {
            let Some(r) = key_rect(board, note) else {
                continue;
            };
            let down = held(keys, note);
            if down {
                self.lit.push(note);
            }
            // The key's shadow on the white keys, cast down and to the right.
            painter.rect_filled(
                r.translate(vec2(w * 0.08, h * 0.015)).expand(w * 0.04),
                corner(w * 0.15),
                Color32::from_black_alpha(if down { 40 } else { 80 }),
            );
            // A held key tilts down: its face is shorter, and the gap it
            // leaves at the front is in its own shadow.
            let r = if down {
                let face = held_face(board, note).unwrap_or(r);
                painter.rect_filled(
                    Rect::from_min_max(pos2(r.left(), face.bottom() - 1.0), r.max),
                    round,
                    CASE,
                );
                face
            } else {
                r
            };
            let body = if down {
                tint(note, EBONY).lerp_to_gamma(theme::ACCENT, 0.55)
            } else {
                tint(note, EBONY)
            };
            painter.rect_filled(r, round, body);
            // The top face, lit from above and fading to its front slope;
            // a held key sinks, so its slope shows less.
            let slope = if down { 0.06 } else { 0.11 };
            let face = Rect::from_min_max(
                pos2(r.left() + w * 0.07, r.top()),
                pos2(r.right() - w * 0.07, r.bottom() - r.height() * slope),
            );
            let (top, bottom) = if down {
                (
                    tint(note, EBONY_TOP).lerp_to_gamma(theme::ACCENT, 0.45),
                    tint(note, EBONY_SHEEN).lerp_to_gamma(theme::ACCENT, 0.65),
                )
            } else {
                (tint(note, EBONY_TOP), tint(note, EBONY_SHEEN))
            };
            gradient(&painter, face, top, bottom);
        }
        self.lit.sort_unstable();
        // The felt strip under the fallboard, over the back of the keys.
        painter.rect_filled(
            Rect::from_min_size(board.min, vec2(board.width(), (h * 0.035).max(3.0))),
            0.0,
            FELT,
        );
        painter.rect_filled(
            Rect::from_min_size(
                pos2(board.left(), board.top() + (h * 0.035).max(3.0)),
                vec2(board.width(), (h * 0.02).max(2.0)),
            ),
            0.0,
            Color32::from_black_alpha(70),
        );
        // The handle: a marker under the split key, dragged sideways.
        let x = key_center_x(board, shown);
        let handle = Rect::from_center_size(
            pos2(x, board.bottom() + HANDLE_HEIGHT / 2.0),
            vec2(w.max(12.0) * 1.4, HANDLE_HEIGHT),
        );
        ui.allocate_space(vec2(width, HANDLE_HEIGHT));
        let id = ui.scope_id().with("split-handle");
        let r = ui.interact(handle, id, Sense::drag());
        r.widget_info(|| egui::WidgetInfo::slider(true, f64::from(shown), handle_name));
        let color = if r.dragged() || r.hovered() {
            theme::ACCENT_400
        } else {
            theme::ACCENT
        };
        ui.painter().add(Shape::convex_polygon(
            vec![
                pos2(x, handle.top()),
                pos2(handle.right(), handle.bottom()),
                pos2(handle.left(), handle.bottom()),
            ],
            color,
            egui::Stroke::NONE,
        ));
        if r.dragged()
            && let Some(p) = r.interact_pointer_pos()
            && let Some(note) = key_at_x(board, p.x)
        {
            self.drag = Some(note);
        }
        if r.drag_stopped() {
            if let Some(p) = r.interact_pointer_pos()
                && let Some(note) = key_at_x(board, p.x)
            {
                self.drag = Some(note);
            }
            return self.drag.take().filter(|n| *n != split);
        }
        None
    }
}
