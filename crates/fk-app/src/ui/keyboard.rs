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

/// How long a released key takes to rise from the keybed, as a piano's
/// key returns under its own weight.
pub const RISE_SECONDS: f32 = 0.08;
/// How long a key takes to reach the keybed: the softest note's and the
/// hardest's. A piano's key always goes down to the keybed for the hammer
/// to fly; how hard it is struck is how fast it gets there.
const SLOWEST_SECONDS: f32 = 0.12;
const FASTEST_SECONDS: f32 = 0.012;
/// How much further than the keybed full pressure (aftertouch) presses a
/// key into the felt, in depths.
pub const PRESSURE_DEPTH: f32 = 0.15;
/// The velocity a held key moves at while its own is not known yet.
const UNKNOWN_VELOCITY: u8 = 100;

/// One step of a key's motion: its depth (0 up, 1 at the keybed, past 1
/// pressed into the felt) after `dt` seconds, moving towards the keybed
/// at the speed its `velocity` gives while `held` (and on into the felt
/// with its `pressure`), and rising when let go.
pub fn key_depth(depth: f32, held: bool, velocity: u8, pressure: u8, dt: f32) -> f32 {
    let target = if held {
        1.0 + PRESSURE_DEPTH * f32::from(pressure.min(127)) / 127.0
    } else {
        0.0
    };
    let dt = dt.max(0.0);
    if depth < target {
        let v = if velocity == 0 {
            UNKNOWN_VELOCITY
        } else {
            velocity.min(127)
        };
        let hardness = f32::from(v - 1) / 126.0;
        let seconds = SLOWEST_SECONDS - (SLOWEST_SECONDS - FASTEST_SECONDS) * hardness;
        (depth + dt / seconds).min(target)
    } else {
        (depth - dt / RISE_SECONDS).max(target)
    }
}

/// The shadow black key `note` casts, down and to the right, on a white
/// key beside it, and its alpha: the lower the white key stands under the
/// black one (`white` deeper than `black`), the longer and darker the
/// shadow; a black key going down nears the white keys, so its shadow
/// tightens and fades. Depths as in [`key_depth`]. `None` for a white key
/// or one outside the 88.
pub fn black_key_shadow(board: Rect, note: u8, black: f32, white: f32) -> Option<(Rect, u8)> {
    if !is_black(note) {
        return None;
    }
    let r = key_rect(board, note)?;
    let w = board.width() / WHITE_KEYS;
    let h = board.height();
    let black = black.clamp(0.0, 1.0 + PRESSURE_DEPTH);
    let white = white.clamp(0.0, 1.0 + PRESSURE_DEPTH);
    // How much higher the black key stands than the white one beneath.
    let rise = (white - black).max(0.0);
    // How far the black key still stands above the white keys at rest.
    let lift = 1.0 - 0.6 * black.min(1.0);
    let offset = vec2(
        w * (0.08 * lift + 0.10 * rise),
        h * (0.015 * lift + 0.04 * rise),
    );
    let rect = r.translate(offset).expand(w * (0.04 * lift + 0.03 * rise));
    let alpha = 80.0 * (1.0 - 0.5 * black.min(1.0)) + 45.0 * rise;
    Some((rect, alpha.round().clamp(0.0, 170.0) as u8))
}

/// The visible face of `note` at `depth` (0 up, 1 at the keybed, past 1
/// pressed into the felt): as on a piano the key tilts down, so its front
/// shows less (at least a point at the keybed, on a key at least two
/// points long; never past the key). `None` outside the 88 keys.
pub fn held_face(board: Rect, note: u8, depth: f32) -> Option<Rect> {
    let r = key_rect(board, note)?;
    let sink = if is_black(note) {
        BLACK_SINK
    } else {
        WHITE_SINK
    };
    let depth = depth.max(0.0);
    let bottom = (r.bottom() - (board.height() * sink * depth).max(depth.min(1.0)))
        .max(r.top() + 1.0)
        .min(r.bottom());
    Some(Rect::from_min_max(r.min, pos2(r.right(), bottom)))
}

const IVORY: Color32 = Color32::from_rgb(247, 245, 238);
pub const EBONY: Color32 = Color32::from_rgb(14, 14, 16);
const EBONY_TOP: Color32 = Color32::from_rgb(26, 26, 29);
const EBONY_SHEEN: Color32 = Color32::from_rgb(58, 58, 63);
const CASE: Color32 = Color32::from_rgb(40, 38, 38);
const FELT: Color32 = Color32::from_rgb(112, 24, 32);

/// The shades a black key is painted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlackShades {
    /// The top face at its back, under the fallboard.
    pub top: Color32,
    /// The top face at its front, where the light catches it.
    pub sheen: Color32,
    /// The front slope, and the gap a tilted key leaves.
    pub slope: Color32,
}

/// The shades of a black key whose colour is `body`: ebony for a plain
/// key; a coloured key (held, in the chord zone) is that colour all
/// over, its slope a darker shade of it, never black.
pub fn black_key_shades(body: Color32) -> BlackShades {
    if body == EBONY {
        return BlackShades {
            top: EBONY_TOP,
            sheen: EBONY_SHEEN,
            slope: EBONY,
        };
    }
    BlackShades {
        top: body,
        sheen: body.lerp_to_gamma(Color32::WHITE, 0.14),
        slope: body.lerp_to_gamma(Color32::BLACK, 0.35),
    }
}

/// An alpha from a value in 0–255.
fn alpha(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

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
    /// Each key's depth as last drawn (see [`key_depth`]); empty until
    /// the first frame.
    depth: Vec<f32>,
    /// The pitch wheel at the keyboard's left.
    wheel: super::wheel::PitchWheel,
}

/// The room between the pitch wheel and the keys.
const WHEEL_GAP: f32 = 10.0;

/// The pitch wheel's width beside a keyboard `height` points tall.
fn wheel_width(height: f32) -> f32 {
    (height * 0.24).clamp(16.0, 30.0)
}

/// The height the keyboard takes in a view `width` points wide, with
/// as much room as it wants: the keys, as long as their width makes them,
/// and the split handle under them.
pub fn view_height(width: f32) -> f32 {
    let guess = board_height(width, MAX_HEIGHT);
    let side = wheel_width(guess) + WHEEL_GAP;
    board_height(width - side, MAX_HEIGHT) + HANDLE_HEIGHT
}

impl KeyboardView {
    /// Moves every key one frame towards where the input holds it (see
    /// [`key_depth`]), and asks for the next frame while one moves.
    fn move_keys(&mut self, ui: &Ui, keys: [u64; 2], t: &fk_engine::Telemetry) {
        let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.1);
        self.depth.resize(128, 0.0);
        let mut moving = false;
        for (note, d) in (0u8..).zip(self.depth.iter_mut()) {
            let on = held(keys, note);
            let next = key_depth(*d, on, t.key_velocity(note), t.key_pressure(note), dt);
            let rest = key_depth(next, on, t.key_velocity(note), t.key_pressure(note), 1.0);
            moving |= (next - rest).abs() > f32::EPSILON;
            *d = next;
        }
        if moving {
            ui.ctx().request_repaint();
        }
    }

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
        telemetry: &fk_engine::Telemetry,
        split: u8,
        chord_zone: bool,
        names: (&str, &str, &str),
        play: &mut dyn FnMut(MidiMessage),
    ) -> Option<u8> {
        let (board_name, handle_name, wheel_name) = names;
        let full = ui.available_width();
        // The wheel at the left, as on a keyboard; the keys take the rest.
        let guess = board_height(full, ui.available_height() - HANDLE_HEIGHT);
        let side = wheel_width(guess) + WHEEL_GAP;
        let width = full - side;
        let height = board_height(width, ui.available_height() - HANDLE_HEIGHT);
        let (area, _) = ui.allocate_exact_size(vec2(full, height), Sense::hover());
        let wheel = Rect::from_min_size(area.min, vec2(side - WHEEL_GAP, height));
        let board = Rect::from_min_max(pos2(area.left() + side, area.top()), area.max);
        self.wheel
            .show(ui, wheel, telemetry.input_bend(), wheel_name, play);
        let response = ui.interact(board, ui.scope_id().with("keyboard-board"), Sense::drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, board_name));
        self.mouse(&response, board, play);
        let shown = self.drag.unwrap_or(split);
        self.lit.clear();
        let keys = telemetry.keys();
        self.move_keys(ui, keys, telemetry);
        let depth_of =
            |depth: &[f32], note: u8| depth.get(usize::from(note)).copied().unwrap_or(0.0);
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
            if held(keys, note) {
                self.lit.push(note);
            }
            // How far down the key is: 0 up, 1 at the keybed.
            let d = depth_of(&self.depth, note);
            let k = d.min(1.0);
            let r = r.shrink2(vec2(0.5, 0.0));
            // A key going down tilts: its face is shorter, and the case
            // shows in the gap it leaves at the front.
            let face = if d > 0.0 {
                held_face(board, note, d).map_or(r, |f| f.shrink2(vec2(0.5, 0.0)))
            } else {
                r
            };
            let fill = tint(note, IVORY).lerp_to_gamma(theme::ACCENT, 0.6 * k);
            painter.rect_filled(face, round, fill);
            // The front edge, a little darker, as the key rounds off; it
            // turns away as the key goes down.
            gradient(
                &painter,
                Rect::from_min_max(pos2(face.left(), face.bottom() - h * 0.035), face.max),
                Color32::TRANSPARENT,
                Color32::from_black_alpha(alpha(45.0 * (1.0 - k))),
            );
            if d > 0.0 {
                // The keys beside it stand higher and shade its sides:
                // the light comes from the upper left, so its left side
                // lies deeper in shadow; a neighbour gone down as well
                // stands no higher and casts less.
                let side = w * 0.2;
                let rise = |n: u8| (d - depth_of(&self.depth, n)).clamp(0.0, 1.0);
                let (left, right) = (rise(note.saturating_sub(1)), rise(note + 1));
                hgradient(
                    &painter,
                    Rect::from_min_size(face.min, vec2(side, face.height())),
                    Color32::from_black_alpha(alpha(120.0 * left)),
                    Color32::TRANSPARENT,
                );
                hgradient(
                    &painter,
                    Rect::from_min_max(pos2(face.right() - side * 0.6, face.top()), face.max),
                    Color32::TRANSPARENT,
                    Color32::from_black_alpha(alpha(60.0 * right)),
                );
            }
            // The shade under the fallboard, deeper as the key goes down.
            gradient(
                &painter,
                Rect::from_min_size(face.min, vec2(face.width(), h * (0.18 + 0.12 * k))),
                Color32::from_black_alpha(alpha(60.0 + 50.0 * k)),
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
            if held(keys, note) {
                self.lit.push(note);
            }
            let d = depth_of(&self.depth, note);
            let k = d.min(1.0);
            // The key's shadow on each white key beside it, cast down and
            // to the right: longer on a white key gone down, tighter as
            // this key goes down.
            for white in [note - 1, note + 1] {
                let (Some(under), Some((shadow, a))) = (
                    key_rect(board, white),
                    black_key_shadow(board, note, d, depth_of(&self.depth, white)),
                ) else {
                    continue;
                };
                // Soft-edged: layers each a little wider and fainter.
                let clipped = painter.with_clip_rect(under.intersect(board.expand(1.0)));
                for (i, share) in [(0.0, 0.5), (1.0, 0.3), (2.0, 0.2)] {
                    clipped.rect_filled(
                        shadow.expand(i * w * 0.03).shrink(w * 0.03),
                        corner(w * 0.15 + i * w * 0.03),
                        Color32::from_black_alpha(alpha(f32::from(a) * share)),
                    );
                }
            }
            // The key's colour, all over it: ebony, tinted in the chord
            // zone, the accent as it goes down.
            let base = if chord_zone && note < shown {
                EBONY.lerp_to_gamma(theme::LIT, 0.38)
            } else {
                EBONY
            };
            let body = if k > 0.0 {
                base.lerp_to_gamma(theme::ACCENT, 0.85 * k)
            } else {
                base
            };
            let shades = black_key_shades(body);
            // A key going down tilts: its face is shorter, and the gap it
            // leaves at the front shows its slope.
            let r = if d > 0.0 {
                let face = held_face(board, note, d).unwrap_or(r);
                painter.rect_filled(
                    Rect::from_min_max(pos2(r.left(), face.bottom() - 1.0), r.max),
                    round,
                    shades.slope.lerp_to_gamma(Color32::BLACK, 0.3),
                );
                face
            } else {
                r
            };
            painter.rect_filled(r, round, shades.slope);
            // The top face, lit from above and fading to its front slope;
            // a key going down shows less of its slope.
            let slope = 0.11 - 0.05 * k;
            let face = Rect::from_min_max(
                pos2(r.left() + w * 0.07, r.top()),
                pos2(r.right() - w * 0.07, r.bottom() - r.height() * slope),
            );
            gradient(&painter, face, shades.top, shades.sheen);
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
