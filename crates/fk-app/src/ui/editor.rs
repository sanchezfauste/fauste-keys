//! The style editor screen (Phase 7 design §7.4, R61–R65): sections and
//! their lengths, each part of the chosen section (record, copy, clear,
//! sound), the recording's settings, and saving. Saving never writes the
//! file the style was opened from: a copy is saved under a new name.

use std::collections::HashMap;

use egui::{RichText, Ui};
use fk_engine::conductor::Command;
use fk_engine::editor::{EditorEdit, EditorView, PartSetup, RecordMode, RecordTarget, SectionView};
use fk_model::chord::{Chord, ChordType};
use fk_model::config::Grid;
use fk_model::note::PitchClass;
use fk_model::section::{Section, Variation};

use super::app::Frame;
use super::cards;
use super::format::{chord_name, note_name};
use super::widgets::{edit_config, gesture_number};
use super::{fonts, theme};
use crate::i18n::Arg;
use crate::session::ServiceRequest;

/// The accompaniment parts' names, in part order.
const PARTS: [&str; 8] = [
    "acc-rhythm1",
    "acc-rhythm2",
    "acc-bass",
    "acc-chord1",
    "acc-chord2",
    "acc-pad",
    "acc-phrase1",
    "acc-phrase2",
];

/// The sections a new style starts with, and their bars.
const NEW_SECTIONS: [(Section, u32); 6] = [
    (Section::Intro(Variation::A), 2),
    (Section::Main(Variation::A), 4),
    (Section::Main(Variation::B), 4),
    (
        Section::Fill {
            from: Variation::A,
            to: Variation::A,
        },
        1,
    ),
    (
        Section::Fill {
            from: Variation::B,
            to: Variation::B,
        },
        1,
    ),
    (Section::Ending(Variation::A), 2),
];

/// What the screen remembers between frames.
#[derive(Default)]
pub(crate) struct EditorState {
    section: Option<Section>,
    mode: RecordMode,
    /// The section the Add button adds.
    adding: Option<Section>,
    /// The source section parts are copied from.
    from: Option<Section>,
    /// Number fields mid-gesture, by name.
    held: HashMap<String, Option<u32>>,
    /// The part the sound, the grid and the rules panels show.
    part: u8,
    grid: super::grid::GridState,
    /// The height of all but the grid on the notes' side, last frame.
    beside_grid: f32,
}

/// The least width that shows the parts and the notes side by side.
const WIDE: f32 = 1000.0;
/// The width of a source chord's button; a longer name shows on hover.
const CHORD_W: f32 = 78.0;
/// The least and the most the parts' side takes.
const PARTS_W: (f32, f32) = (460.0, 600.0);

/// Every section a style may hold, in the order the screen lists them.
fn all_sections() -> Vec<Section> {
    (0..Section::COUNT)
        .filter_map(Section::from_index)
        .collect()
}

fn label(s: Section) -> String {
    s.name().as_str().to_owned()
}

pub(crate) fn show(ui: &mut Ui, f: &Frame<'_>, st: &mut EditorState) {
    let title = RichText::new(f.t.tr("editor-title"))
        .font(fonts::semibold(13.0))
        .color(theme::NEUTRAL_500);
    let Some(view) = f.snap.editor.clone() else {
        ui.label(title);
        start(ui, f);
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(title);
        header(ui, f, &view);
        ui.separator();
        history(ui, f, st, &view);
    });
    ui.separator();
    let sections: Vec<Section> = view.sections.iter().map(|s| s.section).collect();
    if st.section.is_none_or(|s| !sections.contains(&s)) {
        st.section = sections.first().copied();
    }
    if ui.available_width() < WIDE {
        egui::ScrollArea::vertical().show(ui, |ui| {
            section_list(ui, f, st, &view);
            ui.add_space(cards::GAP);
            parts_side(ui, f, st, &view);
            notes_side(ui, f, st, &view, super::grid::ROWS);
        });
        return;
    }
    section_list(ui, f, st, &view);
    ui.add_space(cards::GAP);
    let room = ui.available_rect_before_wrap();
    let split = room.left() + (room.width() * 0.38).clamp(PARTS_W.0, PARTS_W.1);
    let (mut left, mut right) = room.split_left_right_at_x(split);
    left.max.x -= cards::GAP / 2.0;
    right.min.x += cards::GAP / 2.0;
    side(ui, "editor-parts-side", left, |ui| {
        parts_side(ui, f, st, &view);
    });
    side(ui, "editor-notes-side", right, |ui| {
        let rows = super::grid::rows_in(right.height() - st.beside_grid);
        notes_side(ui, f, st, &view, rows);
        let grid = f32::from(rows) * super::grid::ROW_H;
        let beside = ui.min_rect().height() - grid;
        if (beside - st.beside_grid).abs() > 0.5 {
            st.beside_grid = beside;
            ui.ctx().request_repaint();
        }
    });
}

/// One side of the screen, scrolling on its own.
fn side(ui: &mut Ui, id: &str, rect: egui::Rect, add: impl FnOnce(&mut Ui)) {
    let builder = egui::UiBuilder::new()
        .id_salt(id)
        .max_rect(rect)
        .layout(egui::Layout::top_down(egui::Align::LEFT));
    ui.scope_builder(builder, |ui| {
        egui::ScrollArea::vertical()
            .id_salt(id)
            .auto_shrink([false, false])
            .show(ui, add);
    });
}

/// The view of the chosen section.
fn chosen<'a>(st: &EditorState, view: &'a EditorView) -> Option<&'a SectionView> {
    let section = st.section?;
    view.sections.iter().find(|v| v.section == section)
}

/// Recording, the section's parts with the style to copy from, and the
/// chosen part's sound.
fn parts_side(ui: &mut Ui, f: &Frame<'_>, st: &mut EditorState, view: &EditorView) {
    let t = f.t;
    if let Some(sv) = chosen(st, view) {
        let title = t.tr_args(
            "editor-parts",
            &[("section", Arg::from(label(sv.section).as_str()))],
        );
        cards::card(ui, &title, |ui| {
            recording(ui, f, st, view);
            ui.add_space(4.0);
            parts(ui, f, st, view, sv);
            ui.add_space(4.0);
            source(ui, f, st, view);
        });
        let name = part_name(f, st.part);
        let title = t.tr_args("editor-sound-title", &[("part", Arg::from(name.as_str()))]);
        cards::card(ui, &title, |ui| {
            let setup = view
                .setups
                .get(usize::from(st.part))
                .copied()
                .unwrap_or_default();
            ui.add_enabled_ui(view.recording.is_none(), |ui| {
                sound(ui, f, st, &name, setup);
            });
        });
    }
}

/// The chosen part's note grid, `rows` keys high, and transposition rules
/// (R66, R67). In view but not to be edited while a part is recorded.
fn notes_side(ui: &mut Ui, f: &Frame<'_>, st: &mut EditorState, view: &EditorView, rows: u8) {
    let Some(sv) = chosen(st, view) else {
        return;
    };
    let p = usize::from(st.part);
    let name = part_name(f, st.part);
    let title =
        f.t.tr_args("editor-notes-title", &[("part", Arg::from(name.as_str()))]);
    cards::card(ui, &title, |ui| {
        ui.add_enabled_ui(view.recording.is_none(), |ui| {
            super::grid::show(
                ui,
                f,
                &mut st.grid,
                &super::grid::GridPart {
                    section: sv.section,
                    part: st.part,
                    name: &name,
                    notes: sv.notes.get(p).map_or(&[], Vec::as_slice),
                    ticks_per_quarter: view.ticks_per_quarter,
                    len: sv.length_ticks,
                    drums: p < 2,
                },
                rows,
            );
            if let Some(rules) = sv.rules.get(p).copied().flatten() {
                super::rules::show(ui, f, &mut st.held, sv.section, st.part, &name, rules);
            }
        });
    });
}

fn part_name(f: &Frame<'_>, part: u8) -> String {
    f.t.tr(PARTS
        .get(usize::from(part))
        .copied()
        .unwrap_or("acc-rhythm1"))
}

/// Undo, Redo (also Ctrl+Z, Ctrl+Shift+Z, Ctrl+Y) and playing the chosen
/// section on its own (R66, R68).
fn history(ui: &mut Ui, f: &Frame<'_>, st: &EditorState, view: &EditorView) {
    let t = f.t;
    let busy = view.recording.is_some();
    let mut undo = false;
    let mut redo = false;
    undo |= ui
        .add_enabled(
            view.can_undo && !busy,
            egui::Button::new(t.tr("editor-undo")),
        )
        .clicked();
    redo |= ui
        .add_enabled(
            view.can_redo && !busy,
            egui::Button::new(t.tr("editor-redo")),
        )
        .clicked();
    ui.separator();
    match view.playing {
        Some(_) => {
            if ui.button(t.tr("editor-stop-playing")).clicked() {
                f.send(Command::EditorPlay(None));
            }
        }
        None => {
            if let Some(s) = st.section {
                let play = t.tr_args("editor-play", &[("section", Arg::from(label(s).as_str()))]);
                if ui.add_enabled(!busy, egui::Button::new(play)).clicked() {
                    f.send(Command::EditorPlay(Some(s)));
                }
            }
        }
    }
    if !busy && !ui.ctx().egui_wants_keyboard_input() {
        ui.input_mut(|i| {
            let shift = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
            if i.consume_key(shift, egui::Key::Z)
                || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
            {
                redo = true;
            } else if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z) {
                undo = true;
            }
        });
    }
    if undo {
        f.send(Command::EditorUndo);
    }
    if redo {
        f.send(Command::EditorRedo);
    }
}

fn start(ui: &mut Ui, f: &Frame<'_>) {
    let t = f.t;
    ui.label(t.tr("editor-empty"));
    ui.horizontal(|ui| {
        if ui.button(t.tr("editor-new")).clicked() {
            f.send(Command::EditorNew {
                tempo: 12_000,
                meter: (4, 4),
                sections: NEW_SECTIONS.to_vec(),
            });
        }
        let loaded = f.snap.style.as_ref().map(|s| s.name.clone());
        let copy = t.tr_args(
            "editor-copy",
            &[("name", Arg::from(loaded.clone().unwrap_or_default()))],
        );
        if ui
            .add_enabled(loaded.is_some(), egui::Button::new(copy))
            .clicked()
        {
            f.send(Command::EditorCopy);
        }
    });
}

fn header(ui: &mut Ui, f: &Frame<'_>, view: &EditorView) {
    let t = f.t;
    let name = if view.path.is_none() || view.dirty {
        t.tr_args("editor-unsaved", &[("name", Arg::from(view.name.as_str()))])
    } else {
        view.name.clone()
    };
    ui.label(RichText::new(name).font(fonts::semibold(15.0)));
    let busy = view.recording.is_some();
    if ui
        .add_enabled(!busy, egui::Button::new(t.tr("editor-save")))
        .clicked()
    {
        match &view.path {
            Some(p) => f.send(Command::EditorSave(p.clone())),
            None => f.request(ServiceRequest::EditorSaveAs(view.name.clone())),
        }
    }
    if ui
        .add_enabled(!busy, egui::Button::new(t.tr("editor-save-as")))
        .clicked()
    {
        f.request(ServiceRequest::EditorSaveAs(view.name.clone()));
    }
    if ui.button(t.tr("editor-close")).clicked() {
        f.send(Command::EditorClose);
    }
}

fn section_list(ui: &mut Ui, f: &Frame<'_>, st: &mut EditorState, view: &EditorView) {
    let t = f.t;
    let busy = view.recording.is_some();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t.tr("editor-sections")).font(fonts::semibold(11.0)));
        for sv in &view.sections {
            let name = label(sv.section);
            if ui
                .selectable_label(st.section == Some(sv.section), &name)
                .clicked()
            {
                st.section = Some(sv.section);
            }
        }
    });
    let missing: Vec<Section> = all_sections()
        .into_iter()
        .filter(|s| !view.sections.iter().any(|v| v.section == *s))
        .collect();
    if st.adding.is_none_or(|s| !missing.contains(&s)) {
        st.adding = missing.first().copied();
    }
    ui.add_enabled_ui(!busy, |ui| {
        ui.horizontal_wrapped(|ui| {
            if let Some(sv) = chosen(st, view) {
                let name = label(sv.section);
                let bars_name = t.tr_args("editor-bars", &[("section", Arg::from(name.as_str()))]);
                let held = st.held.entry(bars_name.clone()).or_default();
                if let Some(bars) = gesture_number(ui, held, sv.bars, 1..=64, &bars_name) {
                    f.send(Command::Editor(EditorEdit::SetBars {
                        section: sv.section,
                        bars,
                    }));
                }
                ui.label(t.tr("editor-bars-unit"));
                let delete = t.tr_args(
                    "editor-delete-section",
                    &[("section", Arg::from(name.as_str()))],
                );
                if ui
                    .add_enabled(view.sections.len() > 1, egui::Button::new(delete))
                    .clicked()
                {
                    f.send(Command::Editor(EditorEdit::DeleteSection(sv.section)));
                }
            }
            if let Some(adding) = st.adding {
                ui.separator();
                egui::ComboBox::from_id_salt("editor-add-section")
                    .selected_text(label(adding))
                    .show_ui(ui, |ui| {
                        for s in &missing {
                            ui.selectable_value(&mut st.adding, Some(*s), label(*s));
                        }
                    });
                if ui.button(t.tr("editor-add-section")).clicked() {
                    f.send(Command::Editor(EditorEdit::AddSection {
                        section: adding,
                        bars: 2,
                    }));
                    st.section = Some(adding);
                }
            }
        });
    });
}

fn recording(ui: &mut Ui, f: &Frame<'_>, st: &mut EditorState, view: &EditorView) {
    let t = f.t;
    if let Some(r) = view.recording {
        ui.horizontal_wrapped(|ui| {
            let part = t.tr(PARTS
                .get(usize::from(r.part))
                .copied()
                .unwrap_or("acc-bass"));
            ui.label(
                RichText::new(t.tr_args(
                    "editor-recording",
                    &[
                        ("part", Arg::from(part.as_str())),
                        ("section", Arg::from(label(r.section).as_str())),
                    ],
                ))
                .color(theme::DANGER),
            );
            if ui.button(t.tr("editor-stop")).clicked() {
                f.send(Command::EditorRecord(None));
            }
        });
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(
            &mut st.mode,
            RecordMode::Replace,
            t.tr("editor-mode-replace"),
        );
        ui.selectable_value(&mut st.mode, RecordMode::Add, t.tr("editor-mode-add"));
    });
    ui.horizontal_wrapped(|ui| {
        let grid = f.snap.config.editor.quantise;
        let mut chosen = grid;
        egui::ComboBox::from_label(t.tr("editor-quantise"))
            .selected_text(grid_name(f, grid))
            .show_ui(ui, |ui| {
                for g in Grid::ALL {
                    ui.selectable_value(&mut chosen, g, grid_name(f, g));
                }
            });
        if chosen != grid {
            edit_config(f, |c| c.editor.quantise = chosen);
        }
        ui.separator();
        let name = t.tr("editor-count-in");
        let held = st.held.entry(name.clone()).or_default();
        let count = f.snap.config.editor.count_in_bars;
        if let Some(n) = gesture_number(ui, held, count, 0..=4, &name) {
            edit_config(f, |c| c.editor.count_in_bars = n);
        }
        ui.label(&name);
    });
}

fn grid_name(f: &Frame<'_>, g: Grid) -> String {
    match g {
        Grid::Off => f.t.tr("editor-grid-off"),
        Grid::Quarter => "1/4".into(),
        Grid::QuarterTriplet => "1/4 T".into(),
        Grid::Eighth => "1/8".into(),
        Grid::EighthTriplet => "1/8 T".into(),
        Grid::Sixteenth => "1/16".into(),
        Grid::SixteenthTriplet => "1/16 T".into(),
        Grid::ThirtySecond => "1/32".into(),
        Grid::ThirtySecondTriplet => "1/32 T".into(),
    }
}

fn source(ui: &mut Ui, f: &Frame<'_>, st: &mut EditorState, view: &EditorView) {
    let t = f.t;
    let busy = view.recording.is_some();
    ui.add_enabled_ui(!busy, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t.tr("editor-source")).font(fonts::semibold(11.0)));
            if let Some(src) = &view.source {
                ui.label(&src.name);
            }
            if ui.button(t.tr("editor-open-source")).clicked() {
                f.request(ServiceRequest::EditorOpenSource);
            }
        });
        let Some(src) = &view.source else {
            return;
        };
        if st.from.is_none_or(|s| !src.sections.contains(&s)) {
            st.from = src.sections.first().copied();
        }
        let Some(from) = st.from else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("editor-source-section")
                .selected_text(label(from))
                .show_ui(ui, |ui| {
                    for s in &src.sections {
                        ui.selectable_value(&mut st.from, Some(*s), label(*s));
                    }
                });
            let copy = t.tr_args(
                "editor-copy-section",
                &[("section", Arg::from(label(from).as_str()))],
            );
            if ui.button(copy).clicked() {
                f.send(Command::Editor(EditorEdit::CopySection {
                    from_section: from,
                    as_section: from,
                }));
                st.section = Some(from);
            }
        });
    });
}

fn parts(ui: &mut Ui, f: &Frame<'_>, st: &mut EditorState, view: &EditorView, sv: &SectionView) {
    let t = f.t;
    let busy = view.recording.is_some();
    let section = sv.section;
    egui::Grid::new("editor-parts")
        .striped(true)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            for (p, key) in PARTS.iter().enumerate() {
                let part = p as u8;
                let name = t.tr(key);
                let arg = |n: &str| ("part", Arg::from(n.to_owned()));
                if ui
                    .selectable_label(
                        st.part == part,
                        RichText::new(&name).font(fonts::semibold(13.0)),
                    )
                    .clicked()
                {
                    st.part = part;
                }
                let count = sv.notes.get(p).map_or(0, Vec::len);
                ui.label(t.tr_args("editor-has-notes", &[("n", Arg::from(count))]));
                ui.add_enabled_ui(!busy, |ui| {
                    let record = t.tr_args("editor-record", &[arg(&name)]);
                    let icon = RichText::new(egui_phosphor::regular::RECORD).color(theme::DANGER);
                    if short(ui, true, icon, &record) {
                        f.send(Command::EditorRecord(Some(RecordTarget {
                            section,
                            part,
                            mode: st.mode,
                        })));
                    }
                    let clear = t.tr_args("editor-delete-part", &[arg(&name)]);
                    let has = sv.parts.get(p).copied().unwrap_or(false);
                    if short(ui, has, t.tr("editor-clear-short"), &clear) {
                        f.send(Command::Editor(EditorEdit::DeletePart { section, part }));
                    }
                    if let (Some(_), Some(from)) = (&view.source, st.from) {
                        let copy = t.tr_args(
                            "editor-copy-part",
                            &[arg(&name), ("section", Arg::from(label(from).as_str()))],
                        );
                        if short(ui, true, t.tr("editor-copy-short"), &copy) {
                            f.send(Command::Editor(EditorEdit::CopyPart {
                                section,
                                part,
                                from_section: from,
                            }));
                        }
                    }
                });
                ui.add_enabled_ui(!busy, |ui| {
                    if let Some(chord) = sv.chords.get(p).copied().flatten() {
                        chord_picker(ui, f, section, part, &name, chord);
                    }
                });
                ui.end_row();
            }
        });
}

/// A button with a short text; `name` says it whole, on hover too.
fn short(ui: &mut Ui, enabled: bool, text: impl Into<egui::WidgetText>, name: &str) -> bool {
    let r = ui
        .add_enabled(enabled, egui::Button::new(text))
        .on_hover_text(name);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    r.clicked()
}

fn chord_picker(ui: &mut Ui, f: &Frame<'_>, section: Section, part: u8, name: &str, chord: Chord) {
    let t = f.t;
    let mut chosen = chord;
    let title = t.tr_args("editor-chord", &[("part", Arg::from(name))]);
    egui::ComboBox::from_id_salt(("editor-chord", section.index(), part))
        .width(CHORD_W)
        .truncate()
        .selected_text(chord_name(chord))
        .show_ui(ui, |ui| {
            ui.label(&title);
            ui.horizontal_wrapped(|ui| {
                for r in 0..12u8 {
                    let root = PitchClass::new(r);
                    ui.selectable_value(&mut chosen.root, root, note_name(root));
                }
            });
            ui.separator();
            for kind in ChordType::ALL {
                let c = Chord {
                    root: chosen.root,
                    kind,
                    bass: None,
                };
                ui.selectable_value(&mut chosen.kind, kind, chord_name(c));
            }
        })
        .response
        .on_hover_text(format!("{title}: {}", chord_name(chord)));
    if chosen != chord {
        f.send(Command::Editor(EditorEdit::SetSourceChord {
            section,
            part,
            chord: chosen,
        }));
    }
}

/// The chosen part's sound in the style (R64), each number with its name.
fn sound(ui: &mut Ui, f: &Frame<'_>, st: &mut EditorState, name: &str, setup: PartSetup) {
    let t = f.t;
    type Field = fn(&mut PartSetup) -> &mut u8;
    let fields: [(&str, &str, Field); 7] = [
        ("editor-program", "editor-program-short", |s| &mut s.program),
        ("editor-bank-msb", "editor-bank-msb-short", |s| {
            &mut s.bank_msb
        }),
        ("editor-bank-lsb", "editor-bank-lsb-short", |s| {
            &mut s.bank_lsb
        }),
        ("editor-volume", "editor-volume-short", |s| &mut s.volume),
        ("editor-pan", "editor-pan-short", |s| &mut s.pan),
        ("editor-reverb", "editor-reverb-short", |s| &mut s.reverb),
        ("editor-chorus", "editor-chorus-short", |s| &mut s.chorus),
    ];
    let part = st.part;
    let n = cards::columns(ui.available_width(), 136.0, 4);
    let each = fields.len().div_ceil(n).max(1);
    cards::split(ui, n, |ui, column| {
        for (key, short, field) in fields.chunks(each).nth(column).unwrap_or_default() {
            let whole = t.tr_args(key, &[("part", Arg::from(name))]);
            let mut new = setup;
            let value = u32::from(*field(&mut new));
            let held = st.held.entry(whole.clone()).or_default();
            super::settings::row_with(ui, &t.tr(short), 88.0, |ui| {
                if let Some(v) = gesture_number(ui, held, value, 0..=127, &whole) {
                    *field(&mut new) = u8::try_from(v).unwrap_or(127);
                    f.send(Command::Editor(EditorEdit::SetPartSetup {
                        part,
                        setup: new,
                    }));
                }
            });
        }
    });
}
