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
    // The rule tests read chords at once, as fingered; the chord-mode tests
    // set their mode.
    s.arranger.chord_mode = fk_model::config::ChordMode::Fingered;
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

/// [`style`] with every section's chord tables changed by `edit` (index =
/// source channel; the defaults route channels 9–16 to the parts).
pub fn routed(
    setup: Vec<fk_style::StyleEvent>,
    sections: Vec<(fk_model::section::Section, u32, Vec<fk_style::StyleEvent>)>,
    edit: impl Fn(&mut [Option<fk_model::transpose::ChannelRules>; 16]),
) -> Arc<fk_style::Style> {
    let mut s = (*style_with_setup(setup, sections)).clone();
    for d in &mut s.sections {
        edit(&mut d.channels);
    }
    Arc::new(s)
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
                channels: fk_style::default_channels(),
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
        presets: Vec::new(),
        extra_chunks: Vec::new(),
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

/// The bytes of a small valid style file: a one-bar `Main A` with one
/// note.
pub fn style_file() -> Vec<u8> {
    use fk_midi::testing::{SmfWriter, meta};
    let tpq: u16 = 480;
    let bar = u32::from(tpq) * 4;
    let events: Vec<(u32, Vec<u8>)> = vec![
        (0, meta(0x51, &[0x07, 0xA1, 0x20])),
        (0, meta(0x58, &[4, 2, 24, 8])),
        (0, meta(0x06, b"SFF1")),
        (0, meta(0x06, b"SInt")),
        // Setup: the bass part asks for program 33.
        (0, vec![0xC8, 33]),
        (bar, meta(0x06, b"Main A")),
        (0, vec![0x99, 36, 100]),
        (240, vec![0x89, 36, 0]),
        (bar - 240, meta(0x01, b"")),
    ];
    SmfWriter::new(0, tpq).track(&events).build()
}

/// A SoundFont with one sine preset at each (bank, program) given.
pub fn sf2_file(presets: &[(u16, u16, &str)]) -> Vec<u8> {
    use fk_synth::testing::Sf2Writer;
    let values: Vec<i16> = (0..2000)
        .map(|i| ((i as f32 / 50.0 * std::f32::consts::TAU).sin() * 16000.0) as i16)
        .collect();
    let mut w = Sf2Writer::new()
        .sample("sine", &values, 44_100, 60, Some((100, 1900)))
        .instrument("i", &[&[(53, 0i16.to_le_bytes())]]);
    for (bank, program, name) in presets {
        w = w.preset(name, *bank, *program, &[&[(41, 0i16.to_le_bytes())]]);
    }
    w.build()
}

/// A SoundFont with one preset whose sample is `frames` long, to fill a
/// memory budget.
pub fn sf2_file_long(frames: usize) -> Vec<u8> {
    use fk_synth::testing::Sf2Writer;
    let values: Vec<i16> = (0..frames).map(|i| ((i % 64) as i16 - 32) * 400).collect();
    let end = frames.saturating_sub(100) as u32;
    Sf2Writer::new()
        .sample("long", &values, 44_100, 60, Some((100, end)))
        .instrument("i", &[&[(53, 0i16.to_le_bytes())]])
        .preset("Long", 0, 0, &[&[(41, 0i16.to_le_bytes())]])
        .build()
}

/// The bytes of a format-0 song at 480 ticks per quarter from
/// `(absolute tick, raw event bytes)`, sorted here.
pub fn song_bytes(events: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut sorted: Vec<(u32, Vec<u8>)> = events.to_vec();
    sorted.sort_by_key(|e| e.0);
    let mut last = 0;
    let deltas: Vec<(u32, Vec<u8>)> = sorted
        .into_iter()
        .map(|(t, b)| {
            let d = t - last;
            last = t;
            (d, b)
        })
        .collect();
    fk_midi::testing::SmfWriter::new(0, 480)
        .track(&deltas)
        .build()
}

/// [`song_bytes`] made ready to play.
#[allow(clippy::unwrap_used)]
pub fn song(events: &[(u32, Vec<u8>)]) -> Arc<fk_midi::Song> {
    Arc::new(fk_midi::Song::from_smf(
        &fk_midi::parse_smf(&song_bytes(events), 1 << 24).unwrap(),
    ))
}

/// A sound table: programs 0..`programs` of bank 0 for melodic channels,
/// each its own sine, and a drum kit (program 0) for channel 10.
pub fn song_sounds(programs: u8) -> Arc<fk_engine::SongSounds> {
    let mut sounds: Vec<fk_engine::SongSound> = (0..programs)
        .map(|program| fk_engine::SongSound {
            percussion_channel: false,
            bank: 0,
            program,
            drum: false,
            instrument: Some(sine()),
            adjust: fk_engine::SoundAdjust::NEUTRAL,
        })
        .collect();
    sounds.push(fk_engine::SongSound {
        percussion_channel: true,
        bank: 0,
        program: 0,
        drum: true,
        instrument: Some(sine()),
        adjust: fk_engine::SoundAdjust::NEUTRAL,
    });
    Arc::new(fk_engine::SongSounds { sounds })
}

/// The frames at which the song group played note `key` (any channel).
pub fn song_note_frames(r: &Render, key: u8) -> Vec<u64> {
    r.event_log()
        .iter()
        .filter(|e| {
            usize::from(e.group) == fk_engine::SONG
                && matches!(e.msg, fk_midi::MidiMessage::NoteOn { key: k, vel, .. } if k == key && vel > 0)
        })
        .map(|e| e.frame)
        .collect()
}

pub fn on(ch: u8, key: u8) -> Vec<u8> {
    vec![0x90 | ch, key, 100]
}

pub fn off(ch: u8, key: u8) -> Vec<u8> {
    vec![0x80 | ch, key, 0]
}

pub fn tempo(us: u32) -> Vec<u8> {
    fk_midi::testing::meta(0x51, &us.to_be_bytes()[1..])
}
