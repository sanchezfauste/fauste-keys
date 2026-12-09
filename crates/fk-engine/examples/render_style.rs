//! Renders a style to a WAV file for listening, without an audio device or
//! a MIDI keyboard: the style plays a fixed chord progression (major,
//! minor, sevenths, a diminished chord, roots that move up and down), a
//! variation change with its fill halfway, and its ending.
//!
//! ```sh
//! cargo run --release -p fk-engine --example render_style -- STYLE SOUNDFONT OUT.wav
//! ```
//!
//! It prints the peak level, the notes still held at the end (none means
//! no stuck notes), how many accompaniment notes fit the chord held, and
//! the sound each part got.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use fk_backends::Offline;
use fk_engine::conductor::{Command, Conductor};
use fk_engine::loader::Loader;
use fk_engine::{ACCOMPANIMENT, InputEvent, Render, RenderSettings};
use fk_midi::MidiMessage;
use fk_model::config::Config;
use fk_model::section::Variation;
use fk_model::soundmap::SoundMap;
use fk_model::transport::Request;

const RATE: u32 = 48_000;
const BLOCK: usize = 256;
/// Bars each chord holds.
const BARS_PER_CHORD: u32 = 2;
/// Longest render, in seconds (an ending that never ends stops here).
const MAX_SECONDS: usize = 150;

/// The progression: (name, root pitch class, intervals).
const CHORDS: [(&str, u8, &[u8]); 14] = [
    ("C", 0, &[0, 4, 7]),
    ("Am", 9, &[0, 3, 7]),
    ("F", 5, &[0, 4, 7]),
    ("G7", 7, &[0, 4, 7, 10]),
    ("Cm", 0, &[0, 3, 7]),
    ("Fm7", 5, &[0, 3, 7, 10]),
    ("Bb7", 10, &[0, 4, 7, 10]),
    ("Ebmaj7", 3, &[0, 4, 7, 11]),
    ("Bdim", 11, &[0, 3, 6]),
    ("E7", 4, &[0, 4, 7, 10]),
    ("Am", 9, &[0, 3, 7]),
    ("D7", 2, &[0, 4, 7, 10]),
    ("G7", 7, &[0, 4, 7, 10]),
    ("C", 0, &[0, 4, 7]),
];

/// The chord-zone keys of a chord, below the default split point.
fn keys(root: u8, intervals: &[u8]) -> Vec<u8> {
    let base = 36 + root - if root > 6 { 12 } else { 0 };
    intervals.iter().map(|i| base + i).collect()
}

/// How well the accompaniment's notes fit the chord held.
#[derive(Default)]
struct Fit {
    notes: u32,
    chord_tones: u32,
    /// A major third under a minor chord, a minor third under a major
    /// one, a major seventh under a dominant seventh, a minor seventh
    /// under a major seventh. Notes a table plays untransposed on
    /// purpose (guitar noises, effects) and melodic passing tones count
    /// too: set `FK_FIT_DEBUG` to list them.
    wrong: u32,
}

impl Fit {
    /// Counts the accompaniment note-ons in `r`'s log (melodic parts,
    /// channels 11–16) against the chord (root, intervals), then clears
    /// the log.
    fn take(&mut self, r: &mut Render, root: u8, intervals: &[u8]) {
        let has = |i: u8| intervals.contains(&i);
        for e in r.event_log() {
            let MidiMessage::NoteOn { ch, key, vel } = e.msg else {
                continue;
            };
            if usize::from(e.group) != ACCOMPANIMENT || vel == 0 || ch < 10 {
                continue;
            }
            let i = (key + 12 - root % 12) % 12;
            self.notes += 1;
            if has(i) {
                self.chord_tones += 1;
            }
            let wrong = (i == 4 && has(3) && !has(4))
                || (i == 3 && has(4) && !has(3))
                || (i == 11 && has(10))
                || (i == 10 && has(11));
            if wrong {
                self.wrong += 1;
                if std::env::var_os("FK_FIT_DEBUG").is_some() {
                    eprintln!(
                        "wrong: {:?} chord root {root} {intervals:?} ch {} key {key}",
                        r.position(),
                        ch + 1
                    );
                }
            }
        }
        r.clear_event_log();
    }
}

fn write_wav(path: &PathBuf, samples: &[f32]) -> std::io::Result<()> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, out)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [style, soundfont, out] = args.as_slice() else {
        eprintln!("usage: render_style STYLE SOUNDFONT OUT.wav");
        std::process::exit(2);
    };
    let config = Config::default();
    let mut settings = RenderSettings::from_config(&config, RATE, BLOCK);
    settings.event_log = 1 << 16;
    let (mut render, handle) = Render::new(&settings);
    let (link, mut input) = handle.split();
    let mut now = Instant::now();
    let (mut conductor, ch) =
        Conductor::new(config, SoundMap::default_map(), link, Loader::inline(), now);
    let offline = Offline {
        rate: RATE,
        block: BLOCK,
        channels: 2,
    };
    let block_time = Duration::from_secs_f64(BLOCK as f64 / f64::from(RATE));
    let mut audio: Vec<f32> = Vec::new();
    let mut step = |conductor: &mut Conductor, render: &mut Render, audio: &mut Vec<f32>| {
        now += block_time;
        conductor.step(now);
        audio.extend(offline.run(render, BLOCK));
        conductor.step(now);
    };
    let send = |cmd: Command| {
        if !ch.send(cmd) {
            eprintln!("command queue full");
        }
    };
    let mut press = |keys: &[u8], down: bool| {
        for &key in keys {
            let message = if down {
                MidiMessage::NoteOn {
                    ch: 0,
                    key,
                    vel: 90,
                }
            } else {
                MidiMessage::NoteOff { ch: 0, key, vel: 0 }
            };
            let _ = input.push(InputEvent {
                message,
                arrival_us: 0,
            });
        }
    };

    send(Command::AddSource(PathBuf::from(soundfont)));
    send(Command::OpenStyle(PathBuf::from(style)));
    send(Command::Transport(Request::SetSyncStart(false)));
    for _ in 0..50 {
        step(&mut conductor, &mut render, &mut Vec::new());
    }
    let first = CHORDS[0];
    let mut held = keys(first.1, first.2);
    press(&held, true);
    step(&mut conductor, &mut render, &mut audio);
    send(Command::Transport(Request::StartStop));

    let mut fit = Fit::default();
    let mut bars = 0u32;
    let mut last = None;
    let mut chord = 0usize;
    let mut ending = false;
    let mut stopped_at = None;
    let max_blocks = MAX_SECONDS * RATE as usize / BLOCK;
    for _ in 0..max_blocks {
        step(&mut conductor, &mut render, &mut audio);
        let (_, root, iv) = CHORDS[chord];
        fit.take(&mut render, root, iv);
        let pos = render.position();
        match (pos, last) {
            (Some((s, bar, _)), Some((ls, lbar))) if (s, bar) != (ls, lbar) => bars += 1,
            _ => {}
        }
        last = pos.map(|(s, bar, _)| (s, bar));
        if pos.is_none() && bars > 0 {
            let at = *stopped_at.get_or_insert(audio.len());
            // Two seconds of tail after the style stops.
            if audio.len() - at > 2 * 2 * RATE as usize {
                break;
            }
            continue;
        }
        let due = (bars / BARS_PER_CHORD) as usize;
        if due > chord && due < CHORDS.len() {
            chord = due;
            let (name, root, iv) = CHORDS[chord];
            press(&held, false);
            held = keys(root, iv);
            press(&held, true);
            println!("bar {:3}: {name}", bars + 1);
            if chord == CHORDS.len() / 2 {
                send(Command::Transport(Request::Variation(Variation::B)));
                println!("bar {:3}: Main B (fill)", bars + 1);
            }
        }
        if !ending && bars >= CHORDS.len() as u32 * BARS_PER_CHORD {
            ending = true;
            send(Command::Transport(Request::Ending(Variation::A)));
            println!("bar {:3}: ending", bars + 1);
        }
    }
    if bars == 0 {
        let snap = ch.snapshot.load_full();
        eprintln!("the style never played: {:?}", snap.messages);
        std::process::exit(1);
    }
    press(&held, false);
    for _ in 0..20 {
        step(&mut conductor, &mut render, &mut audio);
    }
    let peak = audio.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let last = audio.len().saturating_sub(2 * RATE as usize);
    let tail = audio
        .get(last..)
        .unwrap_or_default()
        .iter()
        .fold(0.0f32, |m, v| m.max(v.abs()));
    let db = |x: f32| 20.0 * x.max(1e-9).log10();
    let snap = ch.snapshot.load_full();
    let stuck: Vec<_> = render.voices_held().collect();
    println!(
        "{} s, peak {:.1} dBFS, last second {:.1} dBFS, notes still held {} {stuck:?} (releasing {})",
        audio.len() / 2 / RATE as usize,
        db(peak),
        db(tail),
        stuck.len(),
        ch.telemetry.voices()
    );
    println!(
        "fit: {} notes, {:.0} % chord tones, {} wrong thirds or sevenths",
        fit.notes,
        100.0 * f64::from(fit.chord_tones) / f64::from(fit.notes.max(1)),
        fit.wrong
    );
    for s in &snap.style_sounds {
        println!("  {s:?}");
    }
    write_wav(&PathBuf::from(out), &audio)?;
    Ok(())
}
