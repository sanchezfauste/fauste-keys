//! The style editor's note grid (Phase 7 design §7.5, R66): one part of
//! one section as a piano roll, or as drum lanes on the rhythm parts.
//! A click on an empty cell adds a note one grid step long; a click on a
//! note selects it (Shift adds to the selection); dragging a note moves
//! the selection, dragging its last points lengthens or shortens it;
//! Delete removes it. Each gesture sends the part's whole note list once.

use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, vec2};
use fk_engine::conductor::Command;
use fk_engine::editor::{EditorEdit, RecordedNote};
use fk_model::section::Section;

use super::app::Frame;
use super::fader::Ranged;
use super::format::midi_note_name;
use super::theme;
use super::widgets::gesture_number;
use crate::i18n::Arg;

/// The key column's width.
pub(crate) const LABEL_W: f32 = 110.0;
pub(crate) const ROW_H: f32 = 14.0;
/// The least keys shown at once.
pub(crate) const ROWS: u8 = 25;
/// The least points a quarter note takes at zoom 1; a section that would
/// not fill the view so takes all of it.
const QUARTER: f32 = 24.0;
/// The points at a note's end that resize it.
const EDGE: f32 = 5.0;
const VELOCITY: u8 = 100;

/// The General MIDI percussion names, keys 35–81.
const DRUMS: [&str; 47] = [
    "Acoustic Bass Drum",
    "Bass Drum 1",
    "Side Stick",
    "Acoustic Snare",
    "Hand Clap",
    "Electric Snare",
    "Low Floor Tom",
    "Closed Hi-Hat",
    "High Floor Tom",
    "Pedal Hi-Hat",
    "Low Tom",
    "Open Hi-Hat",
    "Low-Mid Tom",
    "Hi-Mid Tom",
    "Crash Cymbal 1",
    "High Tom",
    "Ride Cymbal 1",
    "Chinese Cymbal",
    "Ride Bell",
    "Tambourine",
    "Splash Cymbal",
    "Cowbell",
    "Crash Cymbal 2",
    "Vibraslap",
    "Ride Cymbal 2",
    "Hi Bongo",
    "Low Bongo",
    "Mute Hi Conga",
    "Open Hi Conga",
    "Low Conga",
    "High Timbale",
    "Low Timbale",
    "High Agogo",
    "Low Agogo",
    "Cabasa",
    "Maracas",
    "Short Whistle",
    "Long Whistle",
    "Short Guiro",
    "Long Guiro",
    "Claves",
    "Hi Wood Block",
    "Low Wood Block",
    "Mute Cuica",
    "Open Cuica",
    "Mute Triangle",
    "Open Triangle",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragKind {
    Move,
    Resize,
}

/// What the grid remembers between frames.
pub(crate) struct GridState {
    /// The section and part shown, and its lowest key.
    shown: Option<(Section, u8)>,
    low: u8,
    zoom: f32,
    /// The selected notes, by start and key.
    selected: Vec<(u32, u8)>,
    drag: Option<(DragKind, Pos2)>,
    velocity: Option<u32>,
}

impl Default for GridState {
    fn default() -> Self {
        Self {
            shown: None,
            low: 48,
            zoom: 1.0,
            selected: Vec::new(),
            drag: None,
            velocity: None,
        }
    }
}

/// What the grid draws on.
pub(crate) struct GridPart<'a> {
    pub section: Section,
    pub part: u8,
    pub name: &'a str,
    pub notes: &'a [RecordedNote],
    pub ticks_per_quarter: u16,
    /// The section's length in ticks.
    pub len: u32,
    pub drums: bool,
}

fn key_label(key: u8, drums: bool) -> String {
    match key.checked_sub(35).and_then(|i| DRUMS.get(usize::from(i))) {
        Some(name) if drums => (*name).to_owned(),
        _ => midi_note_name(key),
    }
}

/// Rounds `ticks` (signed) to the nearest multiple of `grid`.
fn snap_delta(ticks: f32, grid: u32) -> i64 {
    let g = grid.max(1) as f32;
    ((ticks / g).round() * g) as i64
}

/// How many keys fit in `height` points: at least `ROWS`, at most all.
pub(crate) fn rows_in(height: f32) -> u8 {
    (height / ROW_H).clamp(f32::from(ROWS), 128.0) as u8
}

/// The grid, `rows` keys high.
pub(crate) fn show(ui: &mut Ui, f: &Frame<'_>, st: &mut GridState, g: &GridPart<'_>, rows: u8) {
    let t = f.t;
    if st.shown != Some((g.section, g.part)) {
        st.shown = Some((g.section, g.part));
        st.selected.clear();
        st.drag = None;
        st.low = match g.notes.iter().map(|n| n.key).min() {
            Some(k) => k.saturating_sub(4),
            None if g.drums => 35,
            None => 48,
        };
    }
    // The lowest first key that still fills the grid.
    let highest = 128u8.saturating_sub(rows);
    let tpq = f32::from(g.ticks_per_quarter.max(1));
    let grid = f.snap.config.editor.quantise.ticks(g.ticks_per_quarter);
    let step = if grid == 0 {
        u32::from(g.ticks_per_quarter / 4).max(1)
    } else {
        grid
    };
    let send = |notes: Vec<RecordedNote>| {
        f.send(Command::Editor(EditorEdit::SetNotes {
            section: g.section,
            part: g.part,
            notes,
        }));
    };
    let selected: Vec<RecordedNote> = g
        .notes
        .iter()
        .filter(|n| st.selected.contains(&(n.start, n.key)))
        .copied()
        .collect();
    // Before the rows of controls, which must not decide the grid's scale.
    let view = ui.available_width();
    ui.horizontal_wrapped(|ui| {
        if ui.button(t.tr("editor-lower-keys")).clicked() {
            st.low = st.low.min(highest).saturating_sub(12);
        }
        if ui.button(t.tr("editor-higher-keys")).clicked() {
            st.low = st.low.saturating_add(12).min(highest);
        }
        let zoom = t.tr("editor-zoom");
        Ranged::new(&zoom, 0.25..=4.0, 0.0)
            .logarithmic()
            .show(ui, &mut st.zoom);
        ui.label(zoom);
    });
    // Always there, so that selecting a note does not move the grid under
    // the pointer.
    ui.add_enabled_ui(!selected.is_empty(), |ui| {
        ui.horizontal(|ui| {
            let name = t.tr("editor-velocity");
            let vel = selected.first().map_or(VELOCITY, |n| n.vel);
            if let Some(v) = gesture_number(ui, &mut st.velocity, u32::from(vel), 1..=127, &name) {
                let vel = u8::try_from(v).unwrap_or(127);
                send(
                    g.notes
                        .iter()
                        .map(|n| {
                            if st.selected.contains(&(n.start, n.key)) {
                                RecordedNote { vel, ..*n }
                            } else {
                                *n
                            }
                        })
                        .collect(),
                );
            }
            ui.label(name);
        });
    });
    let quarters = (g.len as f32 / tpq).max(0.25);
    let quarter = ((view - LABEL_W) / quarters).max(QUARTER);
    let px = quarter * st.zoom / tpq;
    let width = LABEL_W + g.len as f32 * px;
    let label = t.tr_args("editor-grid", &[("part", Arg::from(g.name))]);
    egui::ScrollArea::horizontal()
        .id_salt("editor-grid")
        .show(ui, |ui| {
            let (rect, resp) = ui.allocate_exact_size(
                vec2(width, f32::from(rows) * ROW_H),
                Sense::click_and_drag(),
            );
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, &label));
            let low = st.low.min(highest);
            let top_key = low + rows - 1;
            let x_of = |tick: u32| rect.left() + LABEL_W + tick as f32 * px;
            let y_of = |key: u8| rect.top() + f32::from(top_key - key) * ROW_H;
            let note_rect = |n: &RecordedNote| {
                Rect::from_min_max(
                    Pos2::new(x_of(n.start), y_of(n.key) + 1.0),
                    Pos2::new(
                        x_of(n.end).max(x_of(n.start) + 3.0),
                        y_of(n.key) + ROW_H - 1.0,
                    ),
                )
            };
            let hit = |pos: Pos2| -> Option<(RecordedNote, bool)> {
                g.notes
                    .iter()
                    .filter(|n| n.key >= low && n.key <= top_key)
                    .find(|n| note_rect(n).contains(pos))
                    .map(|n| (*n, note_rect(n).right() - pos.x <= EDGE))
            };
            // Drawing.
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 0.0, theme::PANEL);
            for key in low..=top_key {
                let y = y_of(key);
                let black = matches!(key % 12, 1 | 3 | 6 | 8 | 10);
                if black && !g.drums {
                    painter.rect_filled(
                        Rect::from_min_max(
                            Pos2::new(rect.left() + LABEL_W, y),
                            Pos2::new(rect.right(), y + ROW_H),
                        ),
                        0.0,
                        theme::BG,
                    );
                }
                painter.text(
                    Pos2::new(rect.left() + 4.0, y + ROW_H / 2.0),
                    egui::Align2::LEFT_CENTER,
                    key_label(key, g.drums),
                    egui::FontId::proportional(10.0),
                    theme::NEUTRAL_500,
                );
            }
            let quarters = (g.len as f32 / tpq).ceil() as u32;
            for q in 0..=quarters {
                let x = x_of(q * u32::from(g.ticks_per_quarter));
                let strong = q % 4 == 0;
                painter.line_segment(
                    [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                    Stroke::new(if strong { 1.0 } else { 0.5 }, theme::NEUTRAL_800),
                );
            }
            let pointer = ui.input(|i| i.pointer.interact_pos());
            let (dt, dk) = match (st.drag, pointer) {
                (Some((_, from)), Some(p)) => (
                    snap_delta((p.x - from.x) / px, step),
                    -((p.y - from.y) / ROW_H).round() as i64,
                ),
                _ => (0, 0),
            };
            // The whole selection moves by one shift, held inside the
            // section and the key range so its notes keep their spacing.
            let chosen = || {
                g.notes
                    .iter()
                    .filter(|n| st.selected.contains(&(n.start, n.key)))
            };
            let (dt, dk) = match st.drag.map(|d| d.0) {
                Some(DragKind::Move) => {
                    let first = chosen().map(|n| i64::from(n.start)).min().unwrap_or(0);
                    let last = chosen().map(|n| i64::from(n.end)).max().unwrap_or(0);
                    let lowest = chosen().map(|n| i64::from(n.key)).min().unwrap_or(0);
                    let highest = chosen().map(|n| i64::from(n.key)).max().unwrap_or(127);
                    (
                        dt.clamp(-first, (i64::from(g.len) - last).max(-first)),
                        dk.clamp(-lowest, 127 - highest),
                    )
                }
                _ => (dt, dk),
            };
            let moved = |n: &RecordedNote, kind: Option<DragKind>| -> RecordedNote {
                let mut m = *n;
                match kind {
                    Some(DragKind::Move) => {
                        let len = n.end - n.start;
                        let start =
                            (i64::from(n.start) + dt).clamp(0, i64::from(g.len.saturating_sub(1)));
                        m.start = u32::try_from(start).unwrap_or(0);
                        m.end = (m.start + len).min(g.len);
                        m.key =
                            u8::try_from((i64::from(n.key) + dk).clamp(0, 127)).unwrap_or(n.key);
                    }
                    Some(DragKind::Resize) => {
                        let end =
                            (i64::from(n.end) + dt).clamp(i64::from(n.start) + 1, i64::from(g.len));
                        m.end = u32::try_from(end).unwrap_or(n.end);
                    }
                    None => {}
                }
                m
            };
            for n in g.notes {
                let sel = st.selected.contains(&(n.start, n.key));
                let shown = if sel {
                    moved(n, st.drag.map(|d| d.0))
                } else {
                    *n
                };
                if shown.key < low || shown.key > top_key {
                    continue;
                }
                let alpha = 120u8.saturating_add(shown.vel);
                let fill = if sel {
                    theme::ACCENT
                } else {
                    Color32::from_rgba_unmultiplied(0x3f, 0xc1, 0x68, alpha)
                };
                painter.rect_filled(note_rect(&shown), 2.0, fill);
            }
            // Gestures.
            if resp.drag_started() {
                let from = ui.input(|i| i.pointer.press_origin());
                if let Some(from) = from
                    && let Some((n, edge)) = hit(from)
                {
                    if !st.selected.contains(&(n.start, n.key)) {
                        st.selected = vec![(n.start, n.key)];
                    }
                    let kind = if edge {
                        DragKind::Resize
                    } else {
                        DragKind::Move
                    };
                    st.drag = Some((kind, from));
                }
            }
            if resp.drag_stopped()
                && let Some((kind, _)) = st.drag
            {
                let notes: Vec<RecordedNote> = g
                    .notes
                    .iter()
                    .map(|n| {
                        if st.selected.contains(&(n.start, n.key)) {
                            moved(n, Some(kind))
                        } else {
                            *n
                        }
                    })
                    .collect();
                st.selected = notes
                    .iter()
                    .zip(g.notes)
                    .filter(|(_, old)| st.selected.contains(&(old.start, old.key)))
                    .map(|(n, _)| (n.start, n.key))
                    .collect();
                st.drag = None;
                if notes != g.notes {
                    send(notes);
                }
            }
            if resp.clicked()
                && let Some(pos) = resp.interact_pointer_pos()
            {
                let shift = ui.input(|i| i.modifiers.shift);
                match hit(pos) {
                    Some((n, _)) => {
                        let id = (n.start, n.key);
                        if shift {
                            if let Some(i) = st.selected.iter().position(|s| *s == id) {
                                st.selected.remove(i);
                            } else {
                                st.selected.push(id);
                            }
                        } else {
                            st.selected = vec![id];
                        }
                    }
                    None if pos.x > rect.left() + LABEL_W => {
                        let tick = ((pos.x - rect.left() - LABEL_W) / px).max(0.0) as u32;
                        let start = tick / step * step;
                        let key = top_key.saturating_sub(((pos.y - rect.top()) / ROW_H) as u8);
                        if start < g.len {
                            let new = RecordedNote {
                                start,
                                end: (start + step).min(g.len),
                                key,
                                vel: VELOCITY,
                            };
                            let mut notes = g.notes.to_vec();
                            notes.push(new);
                            notes.sort_by_key(|n| (n.start, n.key));
                            st.selected = vec![(start, key)];
                            send(notes);
                        }
                    }
                    None => st.selected.clear(),
                }
            }
        });
    let typing = ui.ctx().egui_wants_keyboard_input();
    let delete = !typing
        && ui.is_enabled()
        && !st.selected.is_empty()
        && ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace));
    if delete {
        let notes: Vec<RecordedNote> = g
            .notes
            .iter()
            .filter(|n| !st.selected.contains(&(n.start, n.key)))
            .copied()
            .collect();
        st.selected.clear();
        send(notes);
    }
}
