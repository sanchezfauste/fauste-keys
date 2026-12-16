//! The style editor's edits (Phase 7 design §7.4, R61–R64): pure
//! functions on an owned [`Style`]. A part is an accompaniment part 0–7,
//! written on source channel 9–16 (index 8 + part). Every edit keeps the
//! chord tables (`chord_tables`) and the routing they give each section
//! (`SectionData::channels`) in step, so the writer saves what plays.

use fk_midi::MidiMessage;
use fk_model::chord::Chord;
use fk_model::section::{Section, SectionSet};
use fk_model::transpose::ChannelRules;

use crate::casm::{ChordTableGroup, RawChordTable, default_channels, route};
use crate::style::{Generation, SectionData, Style, StyleEvent, StyleEventKind};

/// The division of a new style.
pub const NEW_TICKS_PER_QUARTER: u16 = 1920;

/// The parts' names in a new style's chord tables.
const PART_NAMES: [&[u8; 8]; 8] = [
    b"Rhythm 1",
    b"Rhythm 2",
    b"Bass    ",
    b"Chord 1 ",
    b"Chord 2 ",
    b"Pad     ",
    b"Phrase 1",
    b"Phrase 2",
];

/// A new style's sounds (bank MSB, program): drum kits on the rhythm
/// parts, then General MIDI finger bass, piano, nylon guitar, strings,
/// brass and trumpet.
const NEW_SOUNDS: [(u8, u8); 8] = [
    (127, 0),
    (127, 0),
    (0, 33),
    (0, 0),
    (0, 24),
    (0, 48),
    (0, 61),
    (0, 56),
];

/// A note played while recording, in ticks from the section's start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordedNote {
    pub start: u32,
    pub end: u32,
    pub key: u8,
    pub vel: u8,
}

/// Whether a recording takes the place of the part's notes or joins them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecordMode {
    #[default]
    Replace,
    Add,
}

/// A part's sound and mix in the style's setup (R64).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartSetup {
    pub bank_msb: u8,
    pub bank_lsb: u8,
    pub program: u8,
    pub volume: u8,
    pub pan: u8,
    pub reverb: u8,
    pub chorus: u8,
}

impl Default for PartSetup {
    fn default() -> Self {
        Self {
            bank_msb: 0,
            bank_lsb: 0,
            program: 0,
            volume: 100,
            pan: 64,
            reverb: 40,
            chorus: 0,
        }
    }
}

fn channel_of(part: u8) -> u8 {
    8 + (part & 7)
}

/// A bar of the style, in ticks.
pub fn bar_ticks(style: &Style) -> u32 {
    let (num, denom) = style.time_signature;
    u32::from(style.ticks_per_quarter) * 4 * u32::from(num.max(1)) / u32::from(denom.max(1))
}

/// `tick` rounded to the nearest multiple of `grid` (0: as it is).
pub fn quantise(tick: u32, grid: u32) -> u32 {
    if grid == 0 {
        return tick;
    }
    tick.saturating_add(grid / 2) / grid * grid
}

/// A new, empty style: generation 2, `tempo` (BPM × 100), `meter`, and the
/// given sections with their lengths in bars, every part with its default
/// chord table (source chord C major seventh) (R61).
pub fn new_style(tempo: u32, meter: (u8, u8), sections: &[(Section, u32)]) -> Style {
    let mut style = Style {
        generation: Generation::Sff2,
        ticks_per_quarter: NEW_TICKS_PER_QUARTER,
        tempo,
        time_signature: (meter.0.max(1), meter.1.max(1)),
        setup: Vec::new(),
        sections: Vec::new(),
        available: SectionSet::default(),
        chord_tables: Vec::new(),
        presets: Vec::new(),
        extra_chunks: Vec::new(),
        warnings: Vec::new(),
    };
    let bar = bar_ticks(&style);
    for (s, bars) in sections {
        if style.available.contains(*s) {
            continue;
        }
        style.available.insert(*s);
        style.sections.push(SectionData {
            section: *s,
            length_ticks: bar.saturating_mul((*bars).max(1)),
            events: Vec::new(),
            channels: default_channels(),
        });
    }
    sort_sections(&mut style);
    style.chord_tables.push(ChordTableGroup {
        sections: style.sections.iter().map(|d| d.section).collect(),
        tables: (0..8u8)
            .map(|p| {
                let name = PART_NAMES.get(usize::from(p)).copied().copied();
                RawChordTable::encode(
                    channel_of(p),
                    name.unwrap_or(*b"Part    "),
                    &ChannelRules::default_for_part(p),
                )
            })
            .collect(),
    });
    reroute(&mut style);
    for (part, (bank_msb, program)) in NEW_SOUNDS.into_iter().enumerate() {
        set_part_setup(
            &mut style,
            part as u8,
            PartSetup {
                bank_msb,
                program,
                ..PartSetup::default()
            },
        );
    }
    style
}

fn sort_sections(style: &mut Style) {
    style.sections.sort_by_key(|d| d.section.index());
}

fn reroute(style: &mut Style) {
    let mut warnings = Vec::new();
    route(&mut style.sections, &style.chord_tables, &mut warnings);
}

fn is_note(kind: &StyleEventKind, channel: u8) -> bool {
    matches!(
        kind,
        StyleEventKind::Channel(MidiMessage::NoteOn { ch, .. } | MidiMessage::NoteOff { ch, .. })
            if *ch == channel
    )
}

fn on_channel(kind: &StyleEventKind, channel: u8) -> bool {
    matches!(kind, StyleEventKind::Channel(m) if m.channel() == channel)
}

/// Sorts by tick; at one tick note-offs come before note-ons, so a note
/// ending where the next starts never cuts it.
fn sort_events(events: &mut [StyleEvent]) {
    events.sort_by_key(|e| {
        let on = matches!(
            e.kind,
            StyleEventKind::Channel(MidiMessage::NoteOn { vel, .. }) if vel > 0
        );
        (e.tick, on)
    });
}

/// Writes the player's notes into `part` of `section` (R62); a note held
/// past the end ends at the end.
pub fn record(
    style: &mut Style,
    section: Section,
    part: u8,
    notes: &[RecordedNote],
    mode: RecordMode,
) {
    let ch = channel_of(part);
    let Some(data) = style.sections.iter_mut().find(|d| d.section == section) else {
        return;
    };
    if mode == RecordMode::Replace {
        data.events.retain(|e| !is_note(&e.kind, ch));
    }
    let len = data.length_ticks;
    for n in notes {
        if n.start >= len || n.vel == 0 {
            continue;
        }
        let end = n.end.clamp(n.start.saturating_add(1), len);
        let key = n.key & 0x7F;
        data.events.push(StyleEvent {
            tick: n.start,
            kind: StyleEventKind::Channel(MidiMessage::NoteOn {
                ch,
                key,
                vel: n.vel & 0x7F,
            }),
        });
        data.events.push(StyleEvent {
            tick: end,
            kind: StyleEventKind::Channel(MidiMessage::NoteOff { ch, key, vel: 0 }),
        });
    }
    sort_events(&mut data.events);
}

/// The notes of `part` of `section`, paired (a note-on with the next
/// note-off of its key), in start order.
pub fn part_notes(style: &Style, section: Section, part: u8) -> Vec<RecordedNote> {
    let ch = channel_of(part);
    let Some(data) = style.section(section) else {
        return Vec::new();
    };
    let mut open: [Option<(u32, u8)>; 128] = [None; 128];
    let mut out = Vec::new();
    for e in &data.events {
        let StyleEventKind::Channel(m) = e.kind else {
            continue;
        };
        let (key, vel) = match m {
            MidiMessage::NoteOn { ch: c, key, vel } if c == ch => (key, vel),
            MidiMessage::NoteOff { ch: c, key, .. } if c == ch => (key, 0),
            _ => continue,
        };
        let Some(slot) = open.get_mut(usize::from(key & 127)) else {
            continue;
        };
        if let Some((start, v)) = slot.take() {
            out.push(RecordedNote {
                start,
                end: e.tick,
                key,
                vel: v,
            });
        }
        if vel > 0 {
            *slot = Some((e.tick, vel));
        }
    }
    for (key, slot) in open.iter().enumerate() {
        if let Some((start, vel)) = slot {
            out.push(RecordedNote {
                start: *start,
                end: data.length_ticks,
                key: key as u8,
                vel: *vel,
            });
        }
    }
    out.sort_by_key(|n| (n.start, n.key));
    out
}

/// Gives `section` a chord-table group of its own (a copy of the one it
/// shares, or of the defaults) and returns its index.
fn own_group(style: &mut Style, section: Section) -> usize {
    let shared = style
        .chord_tables
        .iter()
        .position(|g| g.sections.contains(&section));
    if let Some(i) = shared
        && style
            .chord_tables
            .get(i)
            .is_some_and(|g| g.sections.len() == 1)
    {
        return i;
    }
    let tables = match shared.and_then(|i| style.chord_tables.get_mut(i)) {
        Some(g) => {
            g.sections.retain(|s| *s != section);
            g.tables.clone()
        }
        // No table yet: the defaults it plays with, written down.
        None => style
            .section(section)
            .map(|d| {
                d.channels
                    .iter()
                    .enumerate()
                    .filter_map(|(c, r)| {
                        let r = (*r)?;
                        let c = c as u8;
                        let name = PART_NAMES.get(usize::from(r.part)).copied().copied();
                        Some(RawChordTable::encode(c, name.unwrap_or(*b"Part    "), &r))
                    })
                    .collect()
            })
            .unwrap_or_default(),
    };
    style.chord_tables.push(ChordTableGroup {
        sections: vec![section],
        tables,
    });
    style.chord_tables.len() - 1
}

/// Puts `table` in `section`'s group in place of its channel's.
fn put_table(style: &mut Style, section: Section, table: RawChordTable) {
    let g = own_group(style, section);
    if let Some(group) = style.chord_tables.get_mut(g) {
        match group
            .tables
            .iter_mut()
            .find(|t| t.source_channel == table.source_channel)
        {
            Some(t) => *t = table,
            None => group.tables.push(table),
        }
    }
    reroute(style);
}

/// The notes of `part` of `section` become exactly `notes` (R66): kept
/// inside the section, each at least a tick long; its other events stay.
pub fn set_part_notes(style: &mut Style, section: Section, part: u8, notes: &[RecordedNote]) {
    record(style, section, part, notes, RecordMode::Replace);
}

/// The rules `part` of `section` plays with.
pub fn part_rules(style: &Style, section: Section, part: u8) -> Option<ChannelRules> {
    style
        .section(section)?
        .channels
        .get(usize::from(channel_of(part)))
        .copied()
        .flatten()
}

/// `part` of `section` plays with `rules` (R67), in a chord table of the
/// section's own.
pub fn set_rules(style: &mut Style, section: Section, part: u8, rules: ChannelRules) {
    if style.section(section).is_none() {
        return;
    }
    let ch = channel_of(part);
    let rules = ChannelRules {
        part: part & 7,
        source_chord: Chord {
            bass: None,
            ..rules.source_chord
        },
        ..rules
    };
    let name = table_name(style, section, ch);
    put_table(style, section, RawChordTable::encode(ch, name, &rules));
}

/// The chord the player records `part` of `section` in (R62).
pub fn set_source_chord(style: &mut Style, section: Section, part: u8, chord: Chord) {
    let ch = channel_of(part);
    let Some(rules) = style
        .section(section)
        .and_then(|d| d.channels.get(usize::from(ch)).copied().flatten())
    else {
        return;
    };
    let rules = ChannelRules {
        source_chord: Chord {
            bass: None,
            ..chord
        },
        ..rules
    };
    let name = table_name(style, section, ch);
    put_table(style, section, RawChordTable::encode(ch, name, &rules));
}

/// The name of `section`'s table for channel `ch`, else the part's.
fn table_name(style: &Style, section: Section, ch: u8) -> [u8; 8] {
    style
        .chord_tables
        .iter()
        .filter(|g| g.sections.contains(&section))
        .flat_map(|g| &g.tables)
        .find(|t| t.source_channel == ch)
        .map(|t| t.name)
        .or_else(|| {
            PART_NAMES
                .get(usize::from(ch.saturating_sub(8)))
                .copied()
                .copied()
        })
        .unwrap_or(*b"Part    ")
}

/// The record `from` routes channel `ch` of `section` with, if any.
fn table_of(from: &Style, section: Section, ch: u8) -> Option<RawChordTable> {
    from.chord_tables
        .iter()
        .filter(|g| g.sections.contains(&section))
        .flat_map(|g| &g.tables)
        .find(|t| t.source_channel == ch)
        .cloned()
}

/// `tick` of a style at `from` ticks a quarter, at `to` ticks a quarter.
fn rescale(tick: u32, from: u16, to: u16) -> u32 {
    if from == to || from == 0 {
        return tick;
    }
    let t = (u64::from(tick) * u64::from(to) + u64::from(from) / 2) / u64::from(from);
    u32::try_from(t).unwrap_or(u32::MAX)
}

fn rescaled(e: &StyleEvent, from: u16, to: u16) -> StyleEvent {
    StyleEvent {
        tick: rescale(e.tick, from, to),
        kind: e.kind.clone(),
    }
}

/// `part` of `from_section` in `from` takes the place of `part` of
/// `section`: its events (cut at the section's end) and its chord table
/// (R63). False when either section is missing.
pub fn copy_part(
    style: &mut Style,
    section: Section,
    part: u8,
    from: &Style,
    from_section: Section,
) -> bool {
    let ch = channel_of(part);
    let Some(src) = from.section(from_section) else {
        return false;
    };
    let tpq = style.ticks_per_quarter;
    let Some(data) = style.sections.iter_mut().find(|d| d.section == section) else {
        return false;
    };
    data.events.retain(|e| !on_channel(&e.kind, ch));
    data.events.extend(
        src.events
            .iter()
            .filter(|e| on_channel(&e.kind, ch) && e.tick <= src.length_ticks)
            .map(|e| rescaled(e, from.ticks_per_quarter, tpq)),
    );
    sort_events(&mut data.events);
    let len = data.length_ticks;
    cut(&mut data.events, len);
    let table = table_of(from, from_section, ch).or_else(|| {
        src.channels
            .get(usize::from(ch))
            .copied()
            .flatten()
            .map(|r| RawChordTable::encode(ch, table_name(from, from_section, ch), &r))
    });
    if let Some(t) = table {
        put_table(style, section, t);
    }
    true
}

/// `from_section` of `from` becomes `as_section` of `style`, replacing it
/// if it exists: events, length and chord tables (R63).
pub fn copy_section(
    style: &mut Style,
    from: &Style,
    from_section: Section,
    as_section: Section,
) -> bool {
    let Some(src) = from.section(from_section) else {
        return false;
    };
    delete_section(style, as_section);
    style.available.insert(as_section);
    let (f, t) = (from.ticks_per_quarter, style.ticks_per_quarter);
    style.sections.push(SectionData {
        section: as_section,
        length_ticks: rescale(src.length_ticks, f, t),
        events: src.events.iter().map(|e| rescaled(e, f, t)).collect(),
        channels: src.channels,
    });
    sort_sections(style);
    let tables: Vec<RawChordTable> = from
        .chord_tables
        .iter()
        .filter(|g| g.sections.contains(&from_section))
        .flat_map(|g| g.tables.iter().cloned())
        .collect();
    let tables = if tables.is_empty() {
        src.channels
            .iter()
            .enumerate()
            .filter_map(|(c, r)| {
                let r = (*r)?;
                let c = c as u8;
                Some(RawChordTable::encode(
                    c,
                    table_name(from, from_section, c),
                    &r,
                ))
            })
            .collect()
    } else {
        tables
    };
    style.chord_tables.push(ChordTableGroup {
        sections: vec![as_section],
        tables,
    });
    reroute(style);
    true
}

/// Clears `part` of `section`: every event on its channel (R63).
pub fn delete_part(style: &mut Style, section: Section, part: u8) {
    let ch = channel_of(part);
    if let Some(d) = style.sections.iter_mut().find(|d| d.section == section) {
        d.events.retain(|e| !on_channel(&e.kind, ch));
    }
}

/// Removes `section` and its place in the chord tables (R63).
pub fn delete_section(style: &mut Style, section: Section) {
    style.sections.retain(|d| d.section != section);
    let mut available = SectionSet::default();
    for d in &style.sections {
        available.insert(d.section);
    }
    style.available = available;
    for g in &mut style.chord_tables {
        g.sections.retain(|s| *s != section);
    }
    style.chord_tables.retain(|g| !g.sections.is_empty());
}

/// Drops events after `len` and ends there the notes still sounding.
fn cut(events: &mut Vec<StyleEvent>, len: u32) {
    let mut open = [[false; 128]; 16];
    for e in events.iter().filter(|e| e.tick < len) {
        if let StyleEventKind::Channel(m) = e.kind {
            let (ch, key, on) = match m {
                MidiMessage::NoteOn { ch, key, vel } => (ch, key, vel > 0),
                MidiMessage::NoteOff { ch, key, .. } => (ch, key, false),
                _ => continue,
            };
            if let Some(slot) = open
                .get_mut(usize::from(ch & 15))
                .and_then(|c| c.get_mut(usize::from(key & 127)))
            {
                *slot = on;
            }
        }
    }
    // Events at the end tick stay only if they end a note.
    events.retain(|e| {
        e.tick < len
            || (e.tick == len
                && matches!(
                    e.kind,
                    StyleEventKind::Channel(
                        MidiMessage::NoteOff { .. } | MidiMessage::NoteOn { vel: 0, .. }
                    )
                ))
    });
    for e in events.iter().filter(|e| e.tick == len) {
        if let StyleEventKind::Channel(
            MidiMessage::NoteOff { ch, key, .. } | MidiMessage::NoteOn { ch, key, .. },
        ) = e.kind
            && let Some(slot) = open
                .get_mut(usize::from(ch & 15))
                .and_then(|c| c.get_mut(usize::from(key & 127)))
        {
            *slot = false;
        }
    }
    for (ch, keys) in open.iter().enumerate() {
        for (key, on) in keys.iter().enumerate() {
            if *on {
                events.push(StyleEvent {
                    tick: len,
                    kind: StyleEventKind::Channel(MidiMessage::NoteOff {
                        ch: ch as u8,
                        key: key as u8,
                        vel: 0,
                    }),
                });
            }
        }
    }
    sort_events(events);
}

/// `section` lasts `bars` bars; a shorter one loses what lay past its end
/// and ends the notes still sounding there (R63).
pub fn set_bars(style: &mut Style, section: Section, bars: u32) {
    let len = bar_ticks(style).saturating_mul(bars.max(1));
    if let Some(d) = style.sections.iter_mut().find(|d| d.section == section) {
        if len < d.length_ticks {
            cut(&mut d.events, len);
        }
        d.length_ticks = len;
    }
}

const BANK_MSB: u8 = 0;
const BANK_LSB: u8 = 32;
const VOLUME: u8 = 7;
const PAN: u8 = 10;
const REVERB: u8 = 91;
const CHORUS: u8 = 93;

/// The part's sound and mix as the setup sets them (the last of each).
pub fn part_setup(style: &Style, part: u8) -> PartSetup {
    let ch = channel_of(part);
    let mut p = PartSetup::default();
    for e in &style.setup {
        match e.kind {
            StyleEventKind::Channel(MidiMessage::ProgramChange { ch: c, program }) if c == ch => {
                p.program = program;
            }
            StyleEventKind::Channel(MidiMessage::ControlChange { ch: c, cc, value }) if c == ch => {
                match cc {
                    BANK_MSB => p.bank_msb = value,
                    BANK_LSB => p.bank_lsb = value,
                    VOLUME => p.volume = value,
                    PAN => p.pan = value,
                    REVERB => p.reverb = value,
                    CHORUS => p.chorus = value,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    p
}

/// Sets the part's sound and mix in the setup, replacing what set them
/// before (R64).
pub fn set_part_setup(style: &mut Style, part: u8, setup: PartSetup) {
    let ch = channel_of(part);
    style.setup.retain(|e| match e.kind {
        StyleEventKind::Channel(MidiMessage::ProgramChange { ch: c, .. }) => c != ch,
        StyleEventKind::Channel(MidiMessage::ControlChange { ch: c, cc, .. }) => {
            c != ch || ![BANK_MSB, BANK_LSB, VOLUME, PAN, REVERB, CHORUS].contains(&cc)
        }
        _ => true,
    });
    let cc = |cc: u8, value: u8| StyleEvent {
        tick: 0,
        kind: StyleEventKind::Channel(MidiMessage::ControlChange {
            ch,
            cc,
            value: value & 0x7F,
        }),
    };
    let new = [
        cc(BANK_MSB, setup.bank_msb),
        cc(BANK_LSB, setup.bank_lsb),
        StyleEvent {
            tick: 0,
            kind: StyleEventKind::Channel(MidiMessage::ProgramChange {
                ch,
                program: setup.program & 0x7F,
            }),
        },
        cc(VOLUME, setup.volume),
        cc(PAN, setup.pan),
        cc(REVERB, setup.reverb),
        cc(CHORUS, setup.chorus),
    ];
    // At the start of the setup, before anything later in it.
    let at = style
        .setup
        .iter()
        .position(|e| e.tick > 0)
        .unwrap_or(style.setup.len());
    style.setup.splice(at..at, new);
}
