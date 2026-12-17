//! The sound picker (spec §6.2): every source's presets by General MIDI
//! family (program / 8), drum kits apart, with a search field.

use egui::{RichText, ScrollArea};
use fk_engine::conductor::Command;
use fk_engine::plugins::PluginEntry;
use fk_engine::snapshot::SourceInfo;
use fk_model::control::{PluginSound, SoundChoice};
use fk_model::soundmap::Target;
use fk_model::zones::KeyboardPart;

use super::app::Frame;
use super::fonts;
use super::parts::{part_index, part_key};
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

/// Gives keyboard part `part` the preset `e`: a plugin or an organ on
/// the part gives way to it.
pub(crate) fn choose_for_part(f: &Frame<'_>, part: KeyboardPart, e: &Entry) {
    // A sampler sound chosen for a plugin part plays instead of
    // the plugin.
    if f.snap
        .config
        .sound
        .keyboard_plugins
        .get(part_index(part))
        .is_some_and(Option::is_some)
    {
        f.send(Command::SetKeyboardPlugin { part, plugin: None });
    }
    // So does one chosen for an organ part.
    if f.snap
        .organs
        .get(part_index(part))
        .is_some_and(Option::is_some)
    {
        f.send(Command::SetOrgan {
            part,
            settings: None,
        });
    }
    f.send(Command::SetKeyboardSound {
        part,
        sound: SoundChoice {
            source: e.source.clone(),
            bank: e.bank,
            program: e.program,
        },
    });
}

/// A family's icon (filled set) and colour on a part's display.
pub fn family_icon(family: Family) -> (&'static str, egui::Color32) {
    use egui_phosphor::regular as i;
    let (icon, n) = match family {
        Family::Drums => (i::HAND_TAP, 16),
        Family::Gm(n) => (
            match n {
                0 => i::PIANO_KEYS,
                1 => i::BELL,
                2 => i::FADERS,
                3 => i::GUITAR,
                4 => i::WAVE_SINE,
                5 => i::MUSIC_NOTES,
                6 => i::USERS_THREE,
                7 => i::MEGAPHONE,
                8 => i::MEGAPHONE_SIMPLE,
                9 => i::WIND,
                10 => i::WAVE_SAWTOOTH,
                11 => i::CLOUD,
                12 => i::SPARKLE,
                13 => i::GLOBE,
                14 => i::BELL_SIMPLE,
                _ => i::LIGHTNING,
            },
            usize::from(n),
        ),
    };
    (icon, super::theme::family_color(n))
}

fn is(e: &Entry, c: &SoundChoice) -> bool {
    e.source == c.source && e.bank == c.bank && e.program == c.program
}

/// The preset before or after `current` in the picker's order (families
/// in order, then by bank, program and name), across families; `None`
/// past either end. A sound not among them steps to the first preset
/// (forward) or the last.
pub fn step<'a>(
    groups: &[(Family, Vec<&'a Entry>)],
    current: Option<&SoundChoice>,
    forward: bool,
) -> Option<&'a Entry> {
    let all: Vec<&'a Entry> = groups.iter().flat_map(|(_, l)| l.iter().copied()).collect();
    let at = current.and_then(|c| all.iter().position(|e| is(e, c)));
    match (at, forward) {
        (None, true) => all.first().copied(),
        (None, false) => all.last().copied(),
        (Some(i), true) => all.get(i + 1).copied(),
        (Some(i), false) => i.checked_sub(1).and_then(|j| all.get(j).copied()),
    }
}

/// The family of `current` and its place in it (from 1) out of the
/// family's count, when it is one of the presets.
pub fn position(
    groups: &[(Family, Vec<&Entry>)],
    current: &SoundChoice,
) -> Option<(Family, usize, usize)> {
    groups.iter().find_map(|(family, list)| {
        list.iter()
            .position(|e| is(e, current))
            .map(|i| (*family, i + 1, list.len()))
    })
}

/// The plugin instruments whose name or maker contains `query` (case
/// ignored), by name.
pub fn plugins_matching<'a>(all: &'a [PluginEntry], query: &str) -> Vec<&'a PluginEntry> {
    let q = query.trim().to_lowercase();
    let mut out: Vec<&PluginEntry> = all
        .iter()
        .filter(|p| {
            q.is_empty()
                || p.name.to_lowercase().contains(&q)
                || p.vendor.to_lowercase().contains(&q)
        })
        .collect();
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

/// What a chosen sound is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PickFor {
    /// A keyboard part's sound.
    Part(KeyboardPart),
    /// The sound-map entry for a style's bank and program request.
    MapEntry { bank: u16, program: u8 },
}

/// The picker window's state.
pub(crate) struct Picker {
    pub target: PickFor,
    query: String,
    focused: bool,
}

impl Picker {
    pub(crate) fn new(part: KeyboardPart) -> Picker {
        Picker::for_target(PickFor::Part(part))
    }

    pub(crate) fn for_target(target: PickFor) -> Picker {
        Picker {
            target,
            query: String::new(),
            focused: false,
        }
    }

    /// Sends the choice of `e` for this picker's target.
    fn choose(&self, f: &Frame<'_>, e: &Entry) {
        match self.target {
            PickFor::Part(part) => choose_for_part(f, part, e),
            PickFor::MapEntry { bank, program } => {
                let (msb, lsb) = ((bank >> 7) as u8, (bank & 0x7F) as u8);
                let key = (msb, Some(lsb), Some(program));
                // Keep what the rule in effect adjusts (transpose, volume,
                // zones), even when it is a broader one.
                let mut entry = f
                    .snap
                    .sound_map
                    .closest(msb, lsb, program)
                    .cloned()
                    .unwrap_or_default();
                (entry.msb, entry.lsb, entry.program) = key;
                entry.target = Some(Target::Bank {
                    source: e.source.clone(),
                    bank: e.bank,
                    program: e.program,
                });
                f.send(Command::SetMapEntry(entry));
            }
        }
    }

    /// Draws the picker; returns whether it stays open.
    pub(crate) fn show(&mut self, ctx: &egui::Context, f: &Frame<'_>) -> bool {
        let t = f.t;
        let title = match self.target {
            PickFor::Part(p) => {
                let part = t.tr(part_key(p));
                t.tr_args("picker-title", &[("part", part.as_str().into())])
            }
            PickFor::MapEntry { bank, program } => t.tr_args(
                "picker-title-map",
                &[
                    ("bank", bank.into()),
                    ("program", (u16::from(program) + 1).into()),
                ],
            ),
        };
        let mut open = true;
        let mut chosen = false;
        let all = entries(&f.snap.sources);
        egui::Window::new(title)
            .id(egui::Id::unique("sound-picker"))
            .open(&mut open)
            .collapsible(false)
            .default_size([360.0, 480.0])
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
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
                // The first library can be added here; later ones from
                // the settings.
                if all.is_empty() {
                    if ui.button(t.tr("picker-add-sources")).clicked() {
                        f.request(ServiceRequest::AddSources);
                    }
                } else {
                    ui.weak(t.tr("picker-sources-in-settings"));
                }
                let plugins: Vec<&PluginEntry> = match self.target {
                    PickFor::Part(_) => plugins_matching(&f.snap.plugins, &self.query),
                    PickFor::MapEntry { .. } => Vec::new(),
                };
                let groups = group(&all, &f.snap.config.sound.drum_bank_msbs, &self.query);
                if all.is_empty() {
                    ui.label(t.tr("picker-no-sources"));
                } else if groups.is_empty() && plugins.is_empty() {
                    ui.label(t.tr("picker-no-match"));
                }
                ScrollArea::vertical().show(ui, |ui| {
                    // The drawbar organ needs no sound library (Phase 7).
                    if let PickFor::Part(part) = self.target {
                        let current = f.snap.organs.get(part_index(part)).copied().flatten();
                        if ui
                            .selectable_label(current.is_some(), t.tr("picker-organ"))
                            .clicked()
                        {
                            // The organ plays instead of a plugin.
                            if f.snap
                                .config
                                .sound
                                .keyboard_plugins
                                .get(part_index(part))
                                .is_some_and(Option::is_some)
                            {
                                f.send(Command::SetKeyboardPlugin { part, plugin: None });
                            }
                            f.send(Command::SetOrgan {
                                part,
                                settings: Some(current.unwrap_or_default()),
                            });
                            chosen = true;
                        }
                    }
                    if let (PickFor::Part(part), false) = (self.target, plugins.is_empty()) {
                        egui::CollapsingHeader::new(
                            RichText::new(t.tr("picker-plugins")).font(fonts::medium(13.0)),
                        )
                        .id_salt("plugins")
                        .default_open(true)
                        .show(ui, |ui| {
                            for p in &plugins {
                                let r = ui
                                    .selectable_label(false, &p.name)
                                    .on_hover_text(format!("{} · {}", p.vendor, p.path));
                                if r.clicked() {
                                    f.send(Command::SetOrgan {
                                        part,
                                        settings: None,
                                    });
                                    f.send(Command::SetKeyboardPlugin {
                                        part,
                                        plugin: Some(PluginSound {
                                            id: p.id.clone(),
                                            path: p.path.clone(),
                                            name: p.name.clone(),
                                            state: None,
                                        }),
                                    });
                                    chosen = true;
                                }
                            }
                        });
                    }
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
                                    self.choose(f, e);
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
