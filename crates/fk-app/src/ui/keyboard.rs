//! The on-screen keyboard (spec §6.2): 88 keys, A0–C8, held keys lit, the
//! chord zone tinted, and the split point dragged along a handle under it.

use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

use super::theme;

pub const LOWEST: u8 = 21;
pub const HIGHEST: u8 = 108;
const WHITE_KEYS: f32 = 52.0;
const BLACK_WIDTH: f32 = 0.6;
const BLACK_HEIGHT: f32 = 0.62;
const HANDLE_HEIGHT: f32 = 16.0;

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
            pos2(x - w * BLACK_WIDTH / 2.0, board.top()),
            vec2(w * BLACK_WIDTH, board.height() * BLACK_HEIGHT),
        )
    } else {
        Rect::from_min_size(pos2(x, board.top()), vec2(w, board.height()))
    })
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
}

impl KeyboardView {
    pub fn lit_keys(&self) -> Vec<u8> {
        self.lit.clone()
    }

    /// Draws the keyboard; returns the new split point when a drag ends
    /// somewhere else.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        keys: [u64; 2],
        split: u8,
        chord_zone: bool,
        names: (&str, &str),
    ) -> Option<u8> {
        let (board_name, handle_name) = names;
        let width = ui.available_width();
        let height = (ui.available_height() - HANDLE_HEIGHT).clamp(60.0, 120.0);
        let (board, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, board_name));
        let shown = self.drag.unwrap_or(split);
        self.lit.clear();
        let painter = ui.painter_at(board.expand(1.0));
        let w = board.width() / WHITE_KEYS;
        let colour = |note: u8, base: Color32, lit: &mut Vec<u8>| {
            if held(keys, note) {
                lit.push(note);
                theme::ACCENT
            } else if chord_zone && note < shown {
                base.lerp_to_gamma(theme::LIT, 0.25)
            } else {
                base
            }
        };
        for note in (LOWEST..=HIGHEST).filter(|n| !is_black(*n)) {
            if let Some(r) = key_rect(board, note) {
                let fill = colour(note, Color32::from_gray(236), &mut self.lit);
                painter.rect_filled(r.shrink2(vec2(0.5, 0.0)), 1.0, fill);
                if note == 60 {
                    painter.circle_filled(
                        Pos2::new(r.center().x, r.bottom() - w * 0.6),
                        w * 0.12,
                        theme::NEUTRAL_500,
                    );
                }
            }
        }
        for note in (LOWEST..=HIGHEST).filter(|n| is_black(*n)) {
            if let Some(r) = key_rect(board, note) {
                let fill = colour(note, Color32::from_gray(28), &mut self.lit);
                painter.rect_filled(r, 1.0, fill);
            }
        }
        self.lit.sort_unstable();
        painter.rect_stroke(
            board,
            0.0,
            Stroke::new(1.0, theme::NEUTRAL_800),
            egui::StrokeKind::Inside,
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
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                pos2(x, handle.top()),
                pos2(handle.right(), handle.bottom()),
                pos2(handle.left(), handle.bottom()),
            ],
            color,
            Stroke::NONE,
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
