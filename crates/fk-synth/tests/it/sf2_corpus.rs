//! Loads the system's SoundFonts (opt-in: `--ignored`; `FK_TEST_SF2`,
//! default `/usr/share/sounds/sf2`).

use std::sync::Arc;

use fk_midi::MidiMessage;
use fk_model::config::SampleStorage;
use fk_synth::sf2::{LoadOptions, load_sf2};
use fk_synth::{Buses, Synth, SynthSettings};

#[test]
#[ignore = "needs SoundFonts on disk"]
fn sf2_corpus_loads_system_soundfonts() {
    let dir = std::env::var("FK_TEST_SF2").unwrap_or_else(|_| "/usr/share/sounds/sf2".into());
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    files.retain(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sf2")));
    files.sort();
    if files.is_empty() {
        println!("no .sf2 files in {dir}; nothing to check");
        return;
    }
    let opts = LoadOptions {
        storage: SampleStorage::I16,
        max_sample_bytes: 4 << 30,
        max_regions: 100_000,
        max_sfz_text_bytes: 1 << 24,
        stream_threshold_bytes: 0,
        preload_frames: 0,
    };
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        let t = std::time::Instant::now();
        let bank = load_sf2(&bytes, &opts).unwrap();
        println!(
            "{}: {} presets, {} warnings, {:?}",
            path.display(),
            bank.presets.len(),
            bank.warnings.len(),
            t.elapsed()
        );
        for w in &bank.warnings {
            println!("  {w:?}");
        }
        assert!(!bank.presets.is_empty());
        let Some(piano) = bank.find(0, 0) else {
            continue;
        };
        assert!(bank.presets.len() >= 128, "a General MIDI bank");
        let mut synth = Synth::new(&SynthSettings {
            sample_rate: 48_000,
            max_voices: 64,
            groups: 1,
            max_block: 512,
            steal_fade_ms: 2.0,
            release_tail_limit_ms: 10_000,
            stream_buffer_frames: 0,
            insert_channels: 0,
        });
        synth.set_instrument(0, 0, Some(Arc::clone(&piano.instrument)));
        synth.handle(
            0,
            &MidiMessage::NoteOn {
                ch: 0,
                key: 60,
                vel: 100,
            },
        );
        let mut buses = Buses::new(512);
        let mut peak = 0.0f32;
        for _ in 0..20 {
            buses.clear(512);
            synth.render(&mut buses, 0, 512);
            peak = buses.dry[0].iter().fold(peak, |a, x| a.max(x.abs()));
        }
        assert!(peak > 1e-3, "program 0 is silent: {peak}");
    }
}
