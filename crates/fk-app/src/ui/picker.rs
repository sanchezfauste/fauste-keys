//! The sound picker (spec §6.2): every source's presets by General MIDI
//! family (program / 8), drum kits apart, with a search field.

use egui::{RichText, ScrollArea};
use fk_engine::conductor::Command;
use fk_engine::snapshot::SourceInfo;
use fk_model::control::SoundChoice;
use fk_model::zones::KeyboardPart;

use super::app::Frame;
use super::fonts;
use super::parts::part_key;
use crate::session::ServiceRequest;

/// A preset of a source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub source: String,
    pub bank: u16,
    pub program: u8,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    /// A General MIDI family, 0–15.
    Gm(u8),
    Drums,
}

const FAMILIES: [&str; 16] = [
    "family-piano",
    "family-chromatic",
    "family-organ",
    "family-guitar",
    "family-bass",
    "family-strings",
    "family-ensemble",
    "family-brass",
    "family-reed",
    "family-pipe",
    "family-synth-lead",
    "family-synth-pad",
    "family-synth-effects",
    "family-ethnic",
    "family-percussive",
    "family-sound-effects",
];

pub fn family_key(f: Family) -> &'static str {
    match f {
        Family::Gm(n) => FAMILIES
            .get(usize::from(n))
            .copied()
            .unwrap_or("family-piano"),
        Family::Drums => "family-drums",
    }
}

pub fn entries(sources: &[SourceInfo]) -> Vec<Entry> {
    sources
        .iter()
        .flat_map(|s| {
            s.presets.iter().map(|(bank, program, name)| Entry {
                source: s.name.clone(),
                bank: *bank,
                program: *program,
                name: name.clone(),
            })
        })
        .collect()
}

/// The entries matching `query` (in the name or the source, any case), by
/// family; a bank whose MSB is in `drum_msbs`, or a SoundFont kit bank,
/// is a drum kit.
pub fn group<'a>(
    entries: &'a [Entry],
    drum_msbs: &[u8],
    query: &str,
) -> Vec<(Family, Vec<&'a Entry>)> {
    let query = query.trim().to_lowercase();
    let mut out: Vec<(Family, Vec<&Entry>)> = Vec::new();
    for e in entries {
        if !query.is_empty()
            && !e.name.to_lowercase().contains(&query)
            && !e.source.to_lowercase().contains(&query)
        {
            continue;
        }
        let msb = u8::try_from(e.bank / 128).unwrap_or(u8::MAX);
        // SoundFont kits (bank 128) are stored at the kit bank.
        let family = if drum_msbs.contains(&msb) || e.bank >= fk_model::soundmap::GM_KIT_BANK {
            Family::Drums
        } else {
            Family::Gm(e.program / 8)
        };
        match out.iter_mut().find(|(f, _)| *f == family) {
            Some((_, list)) => list.push(e),
            None => out.push((family, vec![e])),
        }
    }
    out.sort_by_key(|(f, _)| *f);
    for (_, list) in &mut out {
        list.sort_by(|a, b| (a.bank, a.program, &a.name).cmp(&(b.bank, b.program, &b.name)));
    }
    out
}

/// The picker window's state.
pub(crate) struct Picker {
    pub part: KeyboardPart,
    query: String,
    focused: bool,
}

impl Picker {
    pub(crate) fn new(part: KeyboardPart) -> Picker {
        Picker {
            part,
            query: String::new(),
            focused: false,
        }
    }

    /// Draws the picker; returns whether it stays open.
    pub(crate) fn show(&mut self, ctx: &egui::Context, f: &Frame<'_>) -> bool {
        let t = f.t;
        let part = t.tr(part_key(self.part));
        let title = t.tr_args("picker-title", &[("part", part.as_str().into())]);
        let mut open = true;
        let mut chosen = false;
        let all = entries(&f.snap.sources);
        egui::Window::new(title)
            .id(egui::Id::unique("sound-picker"))
            .open(&mut open)
            .collapsible(false)
            .default_size([360.0, 480.0])
            .show(ctx, |ui| {
                let search_name = t.tr("picker-search");
                let r = ui
                    .horizontal(|ui| {
                        let label = ui.label(&search_name);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.query)
                                .desired_width(f32::INFINITY),
                        )
                        .labelled_by(label.id)
                    })
                    .inner;
                if !self.focused {
                    r.request_focus();
                    self.focused = true;
                }
                // Until the settings screen exists, libraries are added here.
                if ui.button(t.tr("picker-add-sources")).clicked() {
                    f.request(ServiceRequest::AddSources);
                }
                let groups = group(&all, &f.snap.config.sound.drum_bank_msbs, &self.query);
                if all.is_empty() {
                    ui.label(t.tr("picker-no-sources"));
                } else if groups.is_empty() {
                    ui.label(t.tr("picker-no-match"));
                }
                ScrollArea::vertical().show(ui, |ui| {
                    for (family, list) in groups {
                        egui::CollapsingHeader::new(
                            RichText::new(t.tr(family_key(family))).font(fonts::medium(13.0)),
                        )
                        .id_salt(family)
                        .default_open(true)
                        .show(ui, |ui| {
                            for e in list {
                                let label = format!("{:03} {}", u16::from(e.program) + 1, e.name);
                                let r = ui.selectable_label(false, &label).on_hover_text(format!(
                                    "{} · {} · {}",
                                    e.source, e.bank, e.program
                                ));
                                if r.clicked() {
                                    f.send(Command::SetKeyboardSound {
                                        part: self.part,
                                        sound: SoundChoice {
                                            source: e.source.clone(),
                                            bank: e.bank,
                                            program: e.program,
                                        },
                                    });
                                    chosen = true;
                                }
                            }
                        });
                    }
                });
            });
        open && !chosen
    }
}
