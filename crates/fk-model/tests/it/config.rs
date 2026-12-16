use fk_model::config::Config;
use fk_model::touch::VelocityCurve;

#[test]
fn defaults_validate_without_warnings() {
    let mut c = Config::default();
    assert!(c.validate().is_empty());
    assert_eq!(c.audio.sample_rate, 48_000);
    assert_eq!(c.audio.buffer_frames, 128);
    assert_eq!(c.arranger.split_point, 54);
    assert_eq!(c.sound.max_voices, 256);
    assert_eq!(c.sound.drum_bank_msbs, vec![120, 126, 127]);
    assert_eq!(c.schema_version, Config::SCHEMA_VERSION);
}

#[test]
fn out_of_range_clamps_with_warning() {
    let mut c = Config::default();
    c.audio.buffer_frames = 8;
    let w = c.validate();
    assert_eq!(c.audio.buffer_frames, 16);
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].field, "audio.buffer_frames");
}

#[test]
fn nan_float_resets_to_default() {
    let mut c = Config::default();
    c.arranger.late_fill_threshold = f32::NAN;
    let w = c.validate();
    assert_eq!(c.arranger.late_fill_threshold, 0.75);
    assert_eq!(w[0].field, "arranger.late_fill_threshold");
}

#[test]
fn fixed_touch_out_of_range_clamps() {
    let mut c = Config::default();
    c.midi.touch = VelocityCurve::Fixed(0);
    let w = c.validate();
    assert_eq!(c.midi.touch, VelocityCurve::Fixed(1));
    assert_eq!(w[0].field, "midi.touch");
}

#[test]
fn touch_table_of_wrong_length_is_reset() {
    let mut c = Config::default();
    c.midi.touch = VelocityCurve::Table(vec![1; 10]);
    let w = c.validate();
    assert_eq!(c.midi.touch, VelocityCurve::Normal);
    assert_eq!(w[0].field, "midi.touch");
}

#[test]
fn drum_bank_above_127_is_dropped() {
    let mut c = Config::default();
    c.sound.drum_bank_msbs = vec![127, 200];
    let w = c.validate();
    assert_eq!(c.sound.drum_bank_msbs, vec![127]);
    assert_eq!(w[0].field, "sound.drum_bank_msbs");
}

#[test]
fn serde_round_trip_preserves_config() {
    let mut c = Config::default();
    c.arranger.split_point = 60;
    c.midi.touch = VelocityCurve::Hard;
    let json = serde_json::to_string(&c).unwrap();
    let back: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(back, c);
}

#[test]
fn missing_fields_take_defaults() {
    let c: Config = serde_json::from_str(r#"{"audio":{}}"#).unwrap();
    assert_eq!(c, Config::default());
}

#[test]
fn sfz_text_limit_has_default_and_range() {
    let mut c = Config::default();
    assert_eq!(c.limits.max_sfz_text_bytes, 16 * 1024 * 1024);
    c.limits.max_sfz_text_bytes = 1;
    let w = c.validate();
    assert_eq!(c.limits.max_sfz_text_bytes, 64 * 1024);
    assert!(w.iter().any(|w| w.field == "limits.max_sfz_text_bytes"));
}

#[test]
fn master_chain_settings_have_defaults_and_ranges() {
    let mut c = Config::default();
    assert_eq!(
        (
            c.sound.eq_low_db,
            c.sound.eq_mid_db,
            c.sound.eq_high_db,
            c.sound.limiter_ceiling_db
        ),
        (0.0, 0.0, 0.0, -0.3)
    );
    c.sound.eq_low_db = 40.0;
    c.sound.eq_high_db = f32::NAN;
    c.sound.limiter_ceiling_db = 3.0;
    let w = c.validate();
    assert_eq!(
        (
            c.sound.eq_low_db,
            c.sound.eq_high_db,
            c.sound.limiter_ceiling_db
        ),
        (12.0, 0.0, 0.0)
    );
    assert_eq!(w.len(), 3);
}

#[test]
fn render_queue_capacity_defaults_and_clamps() {
    let mut c = Config::default();
    assert_eq!(c.tuning.render_queue_capacity, 256);
    c.tuning.render_queue_capacity = 4;
    let w = c.validate();
    assert_eq!(c.tuning.render_queue_capacity, 16);
    assert_eq!(w[0].field, "tuning.render_queue_capacity");
    c.tuning.render_queue_capacity = 100_000;
    c.validate();
    assert_eq!(c.tuning.render_queue_capacity, 8192);
}

#[test]
fn log_limits_have_defaults_and_ranges() {
    let mut c = Config::default();
    assert_eq!(
        (
            c.limits.log_file_mb,
            c.limits.log_files,
            c.limits.max_crash_reports
        ),
        (10, 5, 20)
    );
    c.limits.log_file_mb = 0;
    c.limits.log_files = 1000;
    c.limits.max_crash_reports = 0;
    let w = c.validate();
    for f in [
        "limits.log_file_mb",
        "limits.log_files",
        "limits.max_crash_reports",
    ] {
        assert!(w.iter().any(|x| x.field == f), "{f}");
    }
    assert_eq!(
        (
            c.limits.log_file_mb,
            c.limits.log_files,
            c.limits.max_crash_reports
        ),
        (1, 50, 1)
    );
}

#[test]
fn the_interface_refresh_has_a_default_and_a_range() {
    let mut c = Config::default();
    assert_eq!(c.ui.refresh_ms, 33);
    c.ui.refresh_ms = 1;
    let w = c.validate();
    assert!(w.iter().any(|x| x.field == "ui.refresh_ms"));
    assert_eq!(c.ui.refresh_ms, 10);
}

#[test]
fn hysteresis_stays_below_the_threshold() {
    let mut c = Config::default();
    c.controls.switch_threshold = 10;
    c.controls.switch_hysteresis = 30;
    let w = c.validate();
    assert_eq!(c.controls.switch_hysteresis, 9);
    assert!(
        w.iter().any(|w| w.field == "controls.switch_hysteresis"),
        "{w:?}"
    );
}

#[test]
fn library_defaults_and_ranges() {
    let d = fk_model::config::Config::default();
    assert!(d.library.folders.is_empty());
    assert_eq!(d.library.max_results, 500);
    let mut c = d.clone();
    c.library.max_results = 3;
    c.library.folders = (0..70).map(|i| format!("/f{i}")).collect();
    let w = c.validate();
    assert_eq!(c.library.max_results, 10);
    assert_eq!(c.library.folders.len(), 64);
    assert!(w.iter().any(|w| w.field == "library.max_results"));
    assert!(w.iter().any(|w| w.field == "library.folders"));
}

#[test]
fn lyrics_scale_is_validated() {
    let mut c = Config::default();
    assert_eq!(c.ui.lyrics_scale, 2.0);
    c.ui.lyrics_scale = 0.5;
    let w = c.validate();
    assert!(w.iter().any(|x| x.field == "ui.lyrics_scale"));
    assert_eq!(c.ui.lyrics_scale, 1.0);
    c.ui.lyrics_scale = f32::NAN;
    c.validate();
    assert_eq!(c.ui.lyrics_scale, 2.0);
}

#[test]
fn stream_fields_have_defaults_and_ranges() {
    let mut c = Config::default();
    assert_eq!(c.sound.stream_threshold_bytes, 2 << 20);
    assert_eq!(c.sound.stream_preload_frames, 65_536);
    assert_eq!(c.sound.stream_buffer_frames, 16_384);
    c.sound.stream_threshold_bytes = 1024;
    c.sound.stream_preload_frames = 1;
    c.sound.stream_buffer_frames = 1 << 30;
    let w = c.validate();
    for f in [
        "sound.stream_threshold_bytes",
        "sound.stream_preload_frames",
        "sound.stream_buffer_frames",
    ] {
        assert!(w.iter().any(|x| x.field == f), "{f}");
    }
    assert_eq!(c.sound.stream_threshold_bytes, 64 << 10);
    assert_eq!(c.sound.stream_preload_frames, 4096);
    // 262 144 at most, then the ring memory cap for 256 voices.
    assert_eq!(c.sound.stream_buffer_frames, 131_072);
    c.sound.stream_threshold_bytes = 0;
    let w = c.validate();
    assert_eq!(c.sound.stream_threshold_bytes, 0, "0 turns streaming off");
    assert!(w.is_empty(), "{w:?}");
}

#[test]
fn stream_rings_are_bounded_in_memory() {
    let mut c = Config::default();
    c.sound.max_voices = 2048;
    c.sound.stream_buffer_frames = 262_144;
    let w = c.validate();
    let bytes = u64::from(c.sound.max_voices) * u64::from(c.sound.stream_buffer_frames) * 8;
    assert!(bytes <= 256 << 20, "{bytes}");
    assert!(w.iter().any(|x| x.field == "sound.stream_buffer_frames"));
}

#[test]
fn plugin_fields_have_defaults_and_ranges() {
    let mut c = Config::default();
    assert!(c.plugins.folders.is_empty());
    assert_eq!(c.tuning.plugin_deadline_ratio, 0.5);
    assert_eq!(c.tuning.plugin_misses_to_drop, 50);
    assert!(c.sound.keyboard_plugins.iter().all(Option::is_none));
    c.tuning.plugin_deadline_ratio = 2.0;
    c.tuning.plugin_misses_to_drop = 0;
    c.plugins.folders = (0..70).map(|i| format!("/p{i}")).collect();
    let w = c.validate();
    for f in [
        "tuning.plugin_deadline_ratio",
        "tuning.plugin_misses_to_drop",
        "plugins.folders",
    ] {
        assert!(w.iter().any(|x| x.field == f), "{f}");
    }
    assert_eq!(c.tuning.plugin_deadline_ratio, 0.9);
    assert_eq!(c.tuning.plugin_misses_to_drop, 1);
    assert_eq!(c.plugins.folders.len(), 64);
    c.tuning.plugin_deadline_ratio = f32::NAN;
    c.validate();
    assert_eq!(c.tuning.plugin_deadline_ratio, 0.5);
}

#[test]
fn plugin_capacities_have_defaults_and_ranges() {
    let mut c = Config::default();
    assert_eq!(c.tuning.plugin_events_per_block, 1024);
    assert_eq!(c.tuning.plugin_scan_timeout_ms, 10_000);
    assert_eq!(c.limits.plugin_scan_files, 10_000);
    c.tuning.plugin_events_per_block = 1;
    c.tuning.plugin_scan_timeout_ms = 1;
    c.limits.plugin_scan_files = u32::MAX;
    let w = c.validate();
    for f in [
        "tuning.plugin_events_per_block",
        "tuning.plugin_scan_timeout_ms",
        "limits.plugin_scan_files",
    ] {
        assert!(w.iter().any(|x| x.field == f), "{f}");
    }
    assert_eq!(c.tuning.plugin_events_per_block, 64);
    assert_eq!(c.tuning.plugin_scan_timeout_ms, 1000);
    assert_eq!(c.limits.plugin_scan_files, 100_000);
}

#[test]
fn chord_window_has_default_and_range() {
    let mut c = Config::default();
    assert_eq!(c.arranger.chord_window_ms, 50);
    c.arranger.chord_window_ms = 9000;
    let w = c.validate();
    assert_eq!(c.arranger.chord_window_ms, 500);
    assert!(w.iter().any(|w| w.field == "arranger.chord_window_ms"));
}

#[test]
fn recording_defaults_and_ranges() {
    let mut c = Config::default();
    assert_eq!(c.recording.folder, None);
    assert_eq!(c.recording.queue_ms, 2000);
    assert_eq!(c.recording.midi_queue, 16_384);
    c.recording.queue_ms = 10;
    c.recording.midi_queue = 10_000_000;
    let w = c.validate();
    assert_eq!(c.recording.queue_ms, 250);
    assert_eq!(c.recording.midi_queue, 262_144);
    assert!(w.iter().any(|w| w.field == "recording.queue_ms"));
}

#[test]
fn midi_out_defaults_and_ranges() {
    use fk_model::config::MidiOutRoute;
    let mut c = Config::default();
    assert_eq!(c.midi_out.port, None);
    assert_eq!(c.midi_out.groups, [MidiOutRoute::Off; 3]);
    assert!(!c.midi.local_echo);
    c.midi_out.queue = 1;
    let _ = c.validate();
    assert_eq!(c.midi_out.queue, 256);
    // A route a newer version wrote is read leniently elsewhere; known ones load.
    let back: Config =
        serde_json::from_str(r#"{"midi_out":{"groups":["Out","OutOnly","Off"]}}"#).expect("loads");
    assert_eq!(
        back.midi_out.groups,
        [MidiOutRoute::Out, MidiOutRoute::OutOnly, MidiOutRoute::Off]
    );
}

#[test]
fn microphone_defaults_and_ranges() {
    use fk_model::config::{MicChannel, MicCompressor, MicEcho};
    let mut c = Config::default();
    let m = &c.mic;
    assert_eq!(m.device, None);
    assert_eq!(m.channel, MicChannel::First);
    assert_eq!(m.gain_db, 0.0);
    assert_eq!(m.low_cut_hz, None);
    assert_eq!(m.compressor, None);
    assert_eq!(m.echo, None);
    assert_eq!((m.reverb_send, m.chorus_send), (20, 0));
    assert_eq!(m.queue_ms, 40);
    c.mic.gain_db = 99.0;
    c.mic.low_cut_hz = Some(10);
    c.mic.compressor = Some(MicCompressor {
        threshold_db: 5.0,
        ratio: 0.5,
        makeup_db: 30.0,
    });
    c.mic.echo = Some(MicEcho {
        time_ms: 5,
        feedback: 2.0,
        mix: -1.0,
    });
    c.mic.reverb_send = 200;
    c.mic.queue_ms = 1;
    let w = c.validate();
    let m = &c.mic;
    assert_eq!(m.gain_db, 24.0);
    assert_eq!(m.low_cut_hz, Some(40));
    assert_eq!(
        m.compressor,
        Some(MicCompressor {
            threshold_db: 0.0,
            ratio: 1.0,
            makeup_db: 24.0
        })
    );
    assert_eq!(
        m.echo,
        Some(MicEcho {
            time_ms: 20,
            feedback: 0.9,
            mix: 0.0
        })
    );
    assert_eq!(m.reverb_send, 127);
    assert_eq!(m.queue_ms, 5);
    assert!(w.iter().any(|w| w.field == "mic.gain_db"));
}

#[test]
fn score_bars_are_clamped() {
    let mut c = fk_model::config::Config::default();
    assert_eq!(c.score.max_bars, 5000);
    c.score.max_bars = 1;
    c.score.live_bars = 40;
    let w = c.validate();
    assert_eq!((c.score.max_bars, c.score.live_bars), (100, 16));
    assert_eq!(w.len(), 2);
}

#[test]
fn arpeggiator_notes_are_clamped() {
    let mut c = fk_model::config::Config::default();
    assert_eq!(c.arpeggiator.max_notes, 16);
    c.arpeggiator.max_notes = 1000;
    assert_eq!(c.validate().len(), 1);
    assert_eq!(c.arpeggiator.max_notes, 64);
}

#[test]
fn editor_defaults_and_ranges() {
    use fk_model::config::Grid;
    let mut c = fk_model::config::Config::default();
    assert_eq!(
        (c.editor.quantise, c.editor.count_in_bars),
        (Grid::Sixteenth, 1)
    );
    assert_eq!(Grid::Sixteenth.ticks(1920), 480);
    assert_eq!(Grid::EighthTriplet.ticks(1920), 640);
    assert_eq!(Grid::Off.ticks(1920), 0);
    c.editor.count_in_bars = 9;
    assert_eq!(c.validate().len(), 1);
    assert_eq!(c.editor.count_in_bars, 4);
}

#[test]
fn editor_undo_steps_default_and_range() {
    let mut c = fk_model::config::Config::default();
    assert_eq!(c.editor.undo_steps, 200);
    c.editor.undo_steps = 5;
    assert_eq!(c.validate().len(), 1);
    assert_eq!(c.editor.undo_steps, 10);
}

#[test]
fn mixer_limits_are_validated() {
    let mut c = Config::default();
    assert_eq!(c.mixer.remembered_files, 1000);
    assert_eq!(c.tuning.mix_save_delay_ms, 1000);
    c.mixer.remembered_files = 200_000;
    c.tuning.mix_save_delay_ms = 5;
    let w = c.validate();
    assert_eq!(c.mixer.remembered_files, 100_000);
    assert_eq!(c.tuning.mix_save_delay_ms, 100);
    assert!(w.iter().any(|w| w.field == "mixer.remembered_files"));
    assert!(w.iter().any(|w| w.field == "tuning.mix_save_delay_ms"));
}
