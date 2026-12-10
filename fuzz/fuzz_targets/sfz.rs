//! The SFZ text parser must accept any text without panicking (spec §4.4);
//! every include reads the input again, so includes nest to the limit. The
//! loaded instrument (with one sample, `a.wav`) then plays a few notes
//! under the pedals, so the articulation rules meet any opcode values.
#![no_main]

use std::collections::HashMap;
use std::path::PathBuf;

use fk_midi::MidiMessage;
use fk_synth::testing::{MemFiles, WavWriter};
use fk_synth::{Buses, LoadOptions, Synth, SynthSettings};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let _ = fk_synth::sfz::parse_sfz(&text, &mut |_| Some(text.to_string()), 1 << 20);

    let wav = WavWriter::new(44_100, 1).samples(&[0.5; 64]).build();
    let files = MemFiles(HashMap::from([
        (PathBuf::from("/f/i.sfz"), data.to_vec()),
        (PathBuf::from("/f/a.wav"), wav),
    ]));
    let opts = LoadOptions {
        storage: fk_model::config::SampleStorage::F32,
        max_sample_bytes: 1 << 20,
        max_regions: 1000,
        max_sfz_text_bytes: 1 << 16,
        stream_threshold_bytes: 0,
        preload_frames: 0,
    };
    let Ok(bank) = fk_synth::sfz::load_sfz(std::path::Path::new("/f/i.sfz"), &files, &opts)
    else {
        return;
    };
    let Some(preset) = bank.presets.first() else {
        return;
    };
    let mut synth = Synth::new(&SynthSettings {
        sample_rate: 48_000,
        max_voices: 8,
        groups: 1,
        max_block: 64,
        steal_fade_ms: 2.0,
        release_tail_limit_ms: 1000,
        stream_buffer_frames: 0,
        insert_channels: 0,
    });
    synth.set_instrument(0, 0, Some(preset.instrument.clone()));
    let mut buses = Buses::new(64);
    let events = [
        MidiMessage::ControlChange { ch: 0, cc: 64, value: 127 },
        MidiMessage::NoteOn { ch: 0, key: 60, vel: 100 },
        MidiMessage::NoteOn { ch: 0, key: 64, vel: 1 },
        MidiMessage::NoteOff { ch: 0, key: 60, vel: 0 },
        MidiMessage::NoteOn { ch: 0, key: 60, vel: 127 },
        MidiMessage::NoteOff { ch: 0, key: 60, vel: 0 },
        MidiMessage::ControlChange { ch: 0, cc: 64, value: 0 },
        MidiMessage::NoteOff { ch: 0, key: 64, vel: 0 },
        MidiMessage::ControlChange { ch: 0, cc: 121, value: 0 },
    ];
    for e in &events {
        synth.handle(0, e);
        buses.clear(64);
        synth.render(&mut buses, 0, 64);
    }
});
