//! A part's transposition rules in the style editor (Phase 7 design
//! §7.5, R67): the middle range, and for the notes below, inside and
//! above it how the root moves (NTR), how the notes follow the chord
//! (NTT, with the bass note), the high key, the note range and what a
//! held note does on a chord change (RTR).

use egui::Ui;
use fk_engine::conductor::Command;
use fk_engine::editor::EditorEdit;
use fk_model::note::PitchClass;
use fk_model::section::Section;
use fk_model::transpose::{ChannelRules, NoteRules, Ntr, Ntt, Rtr};

use super::app::Frame;
use super::format::note_name;
use super::widgets::gesture_number;
use crate::i18n::Arg;

const RANGES: [&str; 3] = [
    "editor-range-low",
    "editor-range-middle",
    "editor-range-high",
];

const NTRS: [(Ntr, &str); 3] = [
    (Ntr::RootTransposition, "ntr-root-transposition"),
    (Ntr::RootFixed, "ntr-root-fixed"),
    (Ntr::Guitar, "ntr-guitar"),
];

const NTTS: [(Ntt, &str); 11] = [
    (Ntt::Bypass, "ntt-bypass"),
    (Ntt::Melody, "ntt-melody"),
    (Ntt::Chord, "ntt-chord"),
    (Ntt::MelodicMinor, "ntt-melodic-minor"),
    (Ntt::MelodicMinor5, "ntt-melodic-minor-5"),
    (Ntt::HarmonicMinor, "ntt-harmonic-minor"),
    (Ntt::HarmonicMinor5, "ntt-harmonic-minor-5"),
    (Ntt::NaturalMinor, "ntt-natural-minor"),
    (Ntt::NaturalMinor5, "ntt-natural-minor-5"),
    (Ntt::Dorian, "ntt-dorian"),
    (Ntt::Dorian5, "ntt-dorian-5"),
];

const GUITAR_NTTS: [(Ntt, &str); 3] = [
    (Ntt::GuitarAllPurpose, "ntt-guitar-all"),
    (Ntt::GuitarStroke, "ntt-guitar-stroke"),
    (Ntt::GuitarArpeggio, "ntt-guitar-arpeggio"),
];

const RTRS: [(Rtr, &str); 6] = [
    (Rtr::Stop, "rtr-stop"),
    (Rtr::PitchShift, "rtr-pitch-shift"),
    (Rtr::PitchShiftToRoot, "rtr-pitch-shift-root"),
    (Rtr::Retrigger, "rtr-retrigger"),
    (Rtr::RetriggerToRoot, "rtr-retrigger-root"),
    (Rtr::NoteGenerator, "rtr-note-generator"),
];

/// Number fields mid-gesture, by name.
pub(crate) type Held = std::collections::HashMap<String, Option<u32>>;

fn name_of<T: PartialEq + Copy>(list: &[(T, &'static str)], v: T) -> &'static str {
    list.iter()
        .find(|(x, _)| *x == v)
        .map_or("ntt-bypass", |(_, k)| k)
}

/// A labelled choice from `list`; the new value when it changed.
fn choose<T: PartialEq + Copy>(
    ui: &mut Ui,
    f: &Frame<'_>,
    label: &str,
    list: &[(T, &'static str)],
    value: T,
) -> Option<T> {
    let mut chosen = value;
    egui::ComboBox::from_label(label)
        .selected_text(f.t.tr(name_of(list, value)))
        .show_ui(ui, |ui| {
            for (v, key) in list {
                ui.selectable_value(&mut chosen, *v, f.t.tr(key));
            }
        });
    (chosen != value).then_some(chosen)
}

/// One range's rules; the new rules when something changed.
fn range(
    ui: &mut Ui,
    f: &Frame<'_>,
    held: &mut Held,
    range: &str,
    r: NoteRules,
) -> Option<NoteRules> {
    let t = f.t;
    let label = |key: &str| t.tr_args(key, &[("range", Arg::from(range))]);
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        if let Some(ntr) = choose(ui, f, &label("editor-rule-ntr"), &NTRS, r.ntr) {
            // The note tables of the guitar rule are the guitar's own.
            let ntt = match (ntr, r.ntr) {
                (Ntr::Guitar, _) => Ntt::GuitarAllPurpose,
                (_, Ntr::Guitar) => Ntt::Chord,
                _ => r.ntt,
            };
            out = Some(NoteRules { ntr, ntt, ..r });
        }
        let ntts: &[(Ntt, &str)] = if r.ntr == Ntr::Guitar {
            &GUITAR_NTTS
        } else {
            &NTTS
        };
        if let Some(ntt) = choose(ui, f, &label("editor-rule-ntt"), ntts, r.ntt) {
            out = Some(NoteRules { ntt, ..r });
        }
        let mut bass = r.bass_on;
        if ui.checkbox(&mut bass, label("editor-rule-bass")).changed() {
            out = Some(NoteRules { bass_on: bass, ..r });
        }
        let keys: Vec<(PitchClass, &'static str)> = (0..12u8)
            .map(|k| (PitchClass::new(k), note_name(PitchClass::new(k))))
            .collect();
        let mut high_key = r.high_key;
        egui::ComboBox::from_label(label("editor-rule-high-key"))
            .selected_text(note_name(r.high_key))
            .show_ui(ui, |ui| {
                for (k, n) in &keys {
                    ui.selectable_value(&mut high_key, *k, *n);
                }
            });
        if high_key != r.high_key {
            out = Some(NoteRules { high_key, ..r });
        }
        for (key, value, set) in [
            ("editor-rule-low", r.low, 0),
            ("editor-rule-high", r.high, 1),
        ] {
            let name = label(key);
            let h = held.entry(name.clone()).or_default();
            if let Some(v) = gesture_number(ui, h, u32::from(value), 0..=127, &name) {
                let v = u8::try_from(v).unwrap_or(127);
                out = Some(if set == 0 {
                    NoteRules { low: v, ..r }
                } else {
                    NoteRules { high: v, ..r }
                });
            }
            ui.label(name);
        }
        if let Some(rtr) = choose(ui, f, &label("editor-rule-rtr"), &RTRS, r.rtr) {
            out = Some(NoteRules { rtr, ..r });
        }
    });
    out
}

/// The rules panel for `part` of `section`; sends `SetRules` on a change.
pub(crate) fn show(
    ui: &mut Ui,
    f: &Frame<'_>,
    held: &mut Held,
    section: Section,
    part: u8,
    name: &str,
    rules: ChannelRules,
) {
    let t = f.t;
    let title = t.tr_args("editor-rules", &[("part", Arg::from(name))]);
    egui::CollapsingHeader::new(title)
        .id_salt(("editor-rules", section.index(), part))
        .show(ui, |ui| {
            let mut new = rules;
            ui.horizontal(|ui| {
                for (key, value, low) in [
                    ("editor-middle-low", rules.middle.0, true),
                    ("editor-middle-high", rules.middle.1, false),
                ] {
                    let name = t.tr(key);
                    let h = held.entry(name.clone()).or_default();
                    if let Some(v) = gesture_number(ui, h, u32::from(value), 0..=127, &name) {
                        let v = u8::try_from(v).unwrap_or(127);
                        if low {
                            new.middle.0 = v;
                        } else {
                            new.middle.1 = v;
                        }
                    }
                    ui.label(name);
                }
            });
            for (i, key) in RANGES.iter().enumerate() {
                let range_name = t.tr(key);
                ui.label(egui::RichText::new(&range_name).strong());
                if let Some(r) = rules.rules.get(i).copied()
                    && let Some(changed) = range(ui, f, held, &range_name, r)
                    && let Some(slot) = new.rules.get_mut(i)
                {
                    *slot = changed;
                }
            }
            if new != rules {
                f.send(Command::Editor(EditorEdit::SetRules {
                    section,
                    part,
                    rules: new,
                }));
            }
        });
}
