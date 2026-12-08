//! Instruments, settings and drivers for render tests.

use std::sync::Arc;

use fk_backends::Offline;
use fk_engine::{Render, RenderCommand, RenderHandle, RenderSettings};
use fk_model::config::{Config, SampleStorage};
use fk_synth::{Instrument, LoopMode, Region, Sample};

pub const SR: u32 = 48_000;
pub const BLOCK: usize = 128;

/// A looping full-scale sine (period 100 frames, root 60) with a short
/// release.
pub fn sine() -> Arc<Instrument> {
    let values: Vec<f32> = (0..4800)
        .map(|i| (2.0 * std::f32::consts::PI * i as f32 / 100.0).sin())
        .collect();
    let sample = Sample::from_f32("sine", SR, 1, &values, SampleStorage::F32);
    let mut r = Region::new(0, 4800);
    r.loop_mode = LoopMode::Continuous;
    r.loop_start = 0;
    r.loop_end = 4800;
    r.amp_env.release = 0.01;
    Arc::new(Instrument::new(
        "sine",
        vec![Arc::new(sample)],
        vec![r],
        None,
    ))
}

/// Default settings with an event log.
pub fn settings() -> RenderSettings {
    let mut s = RenderSettings::from_config(&Config::default(), SR, BLOCK);
    s.event_log = 8192;
    s
}

pub fn render() -> (Render, RenderHandle) {
    Render::new(&settings())
}

/// Renders `frames` stereo frames in blocks of `BLOCK`.
pub fn run(r: &mut Render, frames: usize) -> Vec<f32> {
    Offline {
        rate: SR,
        block: BLOCK,
        channels: 2,
    }
    .run(r, frames)
}

pub fn send(h: &mut RenderHandle, c: RenderCommand) {
    assert!(h.commands.push(c).is_ok(), "command queue full");
}

pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// Ticks per quarter of the test styles.
pub const TPQ: u32 = 480;
/// One 4/4 bar in ticks.
pub const BAR: u32 = 4 * TPQ;
/// One 4/4 bar at 120 BPM in frames.
pub const BAR_FRAMES: u64 = 96_000;
/// The rhythm main part's channel (0-based), never transposed.
pub const RHYTHM: u8 = 9;

/// A note on `ch` from `tick` lasting `len` ticks.
pub fn note(ch: u8, key: u8, tick: u32, len: u32) -> [fk_style::StyleEvent; 2] {
    use fk_style::{StyleEvent, StyleEventKind};
    [
        StyleEvent {
            tick,
            kind: StyleEventKind::Channel(fk_midi::MidiMessage::NoteOn { ch, key, vel: 100 }),
        },
        StyleEvent {
            tick: tick + len,
            kind: StyleEventKind::Channel(fk_midi::MidiMessage::NoteOff { ch, key, vel: 0 }),
        },
    ]
}

/// A 4/4 style at 120 BPM with the given sections (section, length in
/// ticks, events; the events are sorted here).
pub fn style(
    sections: Vec<(fk_model::section::Section, u32, Vec<fk_style::StyleEvent>)>,
) -> Arc<fk_style::Style> {
    style_with_setup(Vec::new(), sections)
}

/// [`style`] with setup events (the bar before the first section).
pub fn style_with_setup(
    setup: Vec<fk_style::StyleEvent>,
    sections: Vec<(fk_model::section::Section, u32, Vec<fk_style::StyleEvent>)>,
) -> Arc<fk_style::Style> {
    let mut available = fk_model::section::SectionSet::default();
    let sections = sections
        .into_iter()
        .map(|(section, length_ticks, mut events)| {
            available.insert(section);
            events.sort_by_key(|e| e.tick);
            fk_style::SectionData {
                section,
                length_ticks,
                events,
            }
        })
        .collect();
    Arc::new(fk_style::Style {
        generation: fk_style::Generation::Sff1,
        ticks_per_quarter: TPQ as u16,
        tempo: 12_000,
        time_signature: (4, 4),
        setup,
        sections,
        available,
        chord_tables: Vec::new(),
        warnings: Vec::new(),
    })
}

/// A one-bar section whose marker note `key` plays at tick 0.
pub fn marked(
    section: fk_model::section::Section,
    key: u8,
) -> (fk_model::section::Section, u32, Vec<fk_style::StyleEvent>) {
    (section, BAR, note(RHYTHM, key, 0, 240).to_vec())
}

/// The frames at which the accompaniment group played note `key`.
pub fn note_frames(r: &Render, key: u8) -> Vec<u64> {
    r.event_log()
        .iter()
        .filter(|e| {
            usize::from(e.group) == fk_engine::ACCOMPANIMENT
                && matches!(e.msg, fk_midi::MidiMessage::NoteOn { key: k, vel, .. } if k == key && vel > 0)
        })
        .map(|e| e.frame)
        .collect()
}

/// Asserts `got` is within one frame of `want`.
pub fn near(got: &[u64], want: &[u64]) {
    assert_eq!(got.len(), want.len(), "{got:?} vs {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(g.abs_diff(*w) <= 1, "{got:?} vs {want:?}");
    }
}
