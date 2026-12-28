use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use fk_engine::Render;
use fk_engine::conductor::{Command, Conductor, ConductorHandle};
use fk_engine::loader::{LoadError, Loader};
use fk_midi::MidiMessage;
use fk_model::config::Config;
use fk_model::control::{Binding, ControlAction, ControlEvent, ControlSource, SoundChoice};
use fk_model::section::{Section, Variation};
use fk_model::soundmap::{Fallback, SoundMap};
use fk_model::transport::Request;
use fk_model::zones::KeyboardPart;

use crate::support::{BLOCK, SR, run, settings, sf2_file, sf2_file_long, style_file};

pub(crate) struct Rig {
    pub(crate) c: Conductor,
    pub(crate) h: ConductorHandle,
    pub(crate) r: Render,
    /// The MIDI input, as the input thread feeds it.
    pub(crate) input: rtrb::Producer<fk_engine::InputEvent>,
    /// What the render routes to the MIDI output.
    pub(crate) midi_out: Option<rtrb::Consumer<MidiMessage>>,
    now: Instant,
    dir: Option<tempfile::TempDir>,
}

impl Rig {
    pub(crate) fn new(cfg: Config) -> Rig {
        let mut s = settings();
        s.queue_capacity = cfg.tuning.render_queue_capacity as usize;
        let (r, mut handle) = Render::new(&s);
        let midi_out = handle.midi_out.take();
        let (link, input) = handle.split();
        let now = Instant::now();
        let (c, h) = Conductor::new(cfg, SoundMap::default_map(), link, Loader::inline(), now);
        Rig {
            c,
            h,
            r,
            input,
            midi_out,
            now,
            dir: tempfile::tempdir().ok(),
        }
    }

    pub(crate) fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.path(name);
        // A failed write shows up as a failed load in the test.
        let _ = std::fs::write(&p, bytes);
        p
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir
            .as_ref()
            .map(|d| d.path().join(name))
            .unwrap_or_default()
    }

    /// One conductor step and a block of audio, `ms` later.
    pub(crate) fn tick(&mut self, ms: u64) {
        self.now += Duration::from_millis(ms);
        self.c.step(self.now);
        run(&mut self.r, BLOCK);
        self.c.step(self.now);
    }

    pub(crate) fn send(&self, cmd: Command) {
        assert!(self.h.send(cmd), "command channel full");
    }

    pub(crate) fn snap(&self) -> std::sync::Arc<fk_engine::snapshot::AppSnapshot> {
        self.h.snapshot.load_full()
    }
}

fn gm(path: &Path) -> Command {
    Command::AddSource(path.to_path_buf())
}

#[test]
fn a_new_conductor_plays_nothing() {
    let mut rig = Rig::new(Config::default());
    for _ in 0..20 {
        rig.tick(10);
    }
    run(&mut rig.r, SR as usize);
    assert_eq!(rig.r.position(), None);
    assert!(
        !rig.r
            .event_log()
            .iter()
            .any(|e| matches!(e.msg, MidiMessage::NoteOn { .. }))
    );
    assert!(rig.snap().style.is_none());
}

#[test]
fn open_style_hands_it_to_the_render() {
    let mut rig = Rig::new(Config::default());
    let path = rig.file("Waltz.sty", &style_file());
    rig.send(Command::OpenStyle(path.clone()));
    rig.tick(10);
    let snap = rig.snap();
    let style = snap.style.as_ref().unwrap_or_else(|| panic!("no style"));
    assert_eq!(style.name, "Waltz");
    assert_eq!(style.path, path);
    assert!(style.sections.contains(&Section::Main(Variation::A)));
    assert!(snap.loading.is_empty());
    rig.send(Command::Transport(Request::StartStop));
    rig.tick(10);
    assert!(rig.r.position().is_some());
}

#[test]
fn program_change_is_resolved_and_substitutions_reported() {
    let mut rig = Rig::new(Config::default());
    let gm_path = rig.file("gm.sf2", &sf2_file(&[(0, 0, "Piano")]));
    rig.send(gm(&gm_path));
    rig.tick(10);
    let style = rig.file("a.sty", &style_file());
    rig.send(Command::OpenStyle(style));
    for _ in 0..3 {
        rig.tick(10);
    }
    let snap = rig.snap();
    // Program 33 is nowhere: the first sound stands in, and it is reported.
    assert_eq!(snap.substitutions.len(), 1);
    let s = &snap.substitutions[0];
    assert_eq!((s.bank, s.program, s.level), (0, 33, Fallback::FirstSound));
    let part = snap
        .style_sounds
        .iter()
        .find(|p| p.channel == 8)
        .unwrap_or_else(|| panic!("no sound for channel 8"));
    assert_eq!(part.sound.as_deref(), Some("Piano"));
}

#[test]
fn keyboard_sound_choice_installs_and_persists_in_config() {
    let mut rig = Rig::new(Config::default());
    let path = rig.file("gm.sf2", &sf2_file(&[(0, 0, "Piano"), (0, 48, "Strings")]));
    rig.send(gm(&path));
    rig.tick(10);
    // The GM defaults: Right 1 piano, Right 2 strings.
    let snap = rig.snap();
    assert_eq!(snap.keyboard[0].as_deref(), Some("Piano"));
    assert_eq!(snap.keyboard[1].as_deref(), Some("Strings"));
    // Which presets they are is published, but not chosen for the player.
    let programs = snap
        .keyboard_choices
        .each_ref()
        .map(|c| c.as_ref().map(|c| c.program));
    assert_eq!(programs[..2], [Some(0), Some(48)]);
    assert_eq!(snap.config.sound.keyboard, [None, None, None, None]);
    assert_eq!(
        snap.config.sound.sources,
        vec![path.to_string_lossy().into_owned()]
    );
    let rev = snap.config_revision;
    let choice = SoundChoice {
        source: "gm.sf2".into(),
        bank: 0,
        program: 48,
    };
    rig.send(Command::SetKeyboardSound {
        part: KeyboardPart::Right1,
        sound: choice.clone(),
    });
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.keyboard[0].as_deref(), Some("Strings"));
    assert_eq!(snap.keyboard_choices[0].as_ref(), Some(&choice));
    assert_eq!(snap.config.sound.keyboard[0], Some(choice));
    assert!(snap.config_revision > rev);
}

#[test]
fn garbage_is_dropped_on_the_conductor() {
    let mut rig = Rig::new(Config::default());
    let path = rig.file("gm.sf2", &sf2_file(&[(0, 0, "Piano"), (0, 48, "Strings")]));
    rig.send(gm(&path));
    rig.tick(10);
    for program in [48, 0, 48, 0] {
        rig.send(Command::SetKeyboardSound {
            part: KeyboardPart::Right1,
            sound: SoundChoice {
                source: "gm.sf2".into(),
                bank: 0,
                program,
            },
        });
        rig.tick(10);
    }
    rig.tick(10);
    assert_eq!(rig.h.telemetry.garbage_waiting(), 0);
}

#[test]
fn actions_become_requests() {
    let mut rig = Rig::new(Config::default());
    let path = rig.file("a.sty", &style_file());
    rig.send(Command::OpenStyle(path));
    rig.tick(10);
    rig.send(Command::Control(ControlAction::Accompaniment));
    rig.send(Command::Control(ControlAction::TempoUp));
    rig.tick(10);
    assert!(!rig.snap().transport.accompaniment);
    assert_eq!(rig.h.telemetry.tempo(), 12_100);
    rig.send(Command::Control(ControlAction::StartStop));
    rig.tick(10);
    assert!(rig.r.position().is_some());
}

#[test]
fn tap_tempo_sets_the_tempo_after_the_configured_taps() {
    let mut rig = Rig::new(Config::default());
    let path = rig.file("a.sty", &style_file());
    rig.send(Command::OpenStyle(path));
    rig.tick(10);
    let taps = Config::default().arranger.tap_taps;
    for _ in 0..taps {
        rig.send(Command::Control(ControlAction::TapTempo));
        rig.tick(400);
    }
    assert_eq!(rig.h.telemetry.tempo(), 15_000);
}

#[test]
fn learn_records_a_binding_and_publishes_it() {
    let mut rig = Rig::new(Config::default());
    rig.send(Command::Learn(Some(ControlAction::Fill)));
    rig.tick(10);
    assert!(rig.h.learning.load(Ordering::Relaxed));
    assert_eq!(rig.snap().learn, Some(ControlAction::Fill));
    let pedal = ControlSource::Cc {
        channel: None,
        controller: 81,
    };
    assert!(rig.h.control.try_send(ControlEvent::Learned(pedal)).is_ok());
    rig.tick(10);
    let want = Binding {
        source: pedal,
        action: ControlAction::Fill,
    };
    let bindings = rig.h.bindings.load_full();
    assert!(bindings.contains(&want));
    let snap = rig.snap();
    assert!(snap.config.controls.bindings.contains(&want));
    assert_eq!(snap.learn, None);
    assert!(!rig.h.learning.load(Ordering::Relaxed));
}

#[test]
fn a_full_render_queue_retries_then_counts() {
    let mut cfg = Config::default();
    cfg.tuning.render_queue_capacity = 16;
    cfg.tuning.conductor_queue_capacity = 16;
    let mut rig = Rig::new(cfg);
    let vol = || Command::SetPartVolume {
        part: KeyboardPart::Right1,
        value: 90,
    };
    for _ in 0..3 {
        for _ in 0..16 {
            rig.send(vol());
        }
        // The render does not run: its queue fills, then the retry list.
        rig.now += Duration::from_millis(10);
        rig.c.step(rig.now);
    }
    let snap = rig.snap();
    assert_eq!(snap.counters.render_commands_dropped, 16);
    assert_eq!(snap.counters.render_commands_waiting, 16);
    for _ in 0..4 {
        rig.tick(10);
    }
    assert_eq!(rig.snap().counters.render_commands_waiting, 0);
    // The handle counts what its own channel refused.
    for _ in 0..40 {
        let _ = rig.h.send(vol());
    }
    assert!(rig.h.commands_dropped.load(Ordering::Relaxed) > 0);
}

#[test]
fn a_failed_load_becomes_a_message() {
    let mut rig = Rig::new(Config::default());
    let missing = rig.path("missing.sty");
    rig.send(Command::OpenStyle(missing));
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.messages.len(), 1);
    let notice = &snap.messages[0];
    assert_eq!(notice.file, "missing.sty");
    assert!(
        matches!(notice.error, fk_engine::loader::LoadError::NotFound),
        "{notice:?}"
    );
    assert!(snap.style.is_none());
}

#[test]
fn the_snapshot_shows_the_transport_state_of_the_render() {
    let mut rig = Rig::new(Config::default());
    let path = rig.file("a.sty", &style_file());
    rig.send(Command::OpenStyle(path));
    rig.tick(10);
    rig.send(Command::Transport(Request::SetSyncStart(true)));
    rig.tick(10);
    assert!(rig.snap().transport.sync_start);
    // Starting clears sync start in the render; the screen must follow.
    rig.send(Command::Transport(Request::StartStop));
    rig.tick(10);
    assert!(rig.r.position().is_some());
    assert!(!rig.snap().transport.sync_start);
    // Pressed while the style plays, it stops the style and waits for
    // the next chord (R15b).
    rig.send(Command::Control(ControlAction::SyncStart));
    rig.tick(10);
    assert!(rig.snap().transport.sync_start);
    assert!(rig.r.position().is_none());
}

#[test]
fn a_stale_config_keeps_what_the_conductor_changed_since() {
    let mut rig = Rig::new(Config::default());
    // The settings screen's copy, taken before the changes below.
    let mut stale = Config::default();
    stale.ui.max_messages = 7;
    let gm_path = rig.file("gm.sf2", &sf2_file(&[(0, 0, "Piano")]));
    rig.send(gm(&gm_path));
    rig.send(Command::Learn(Some(ControlAction::Fill)));
    rig.tick(10);
    let source = ControlSource::Cc {
        channel: None,
        controller: 80,
    };
    assert!(
        rig.h
            .control
            .try_send(ControlEvent::Learned(source))
            .is_ok()
    );
    rig.tick(10);
    rig.send(Command::SetConfig(Box::new(stale)));
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.config.ui.max_messages, 7);
    assert_eq!(snap.config.sound.sources.len(), 1);
    let learned = Binding {
        source,
        action: ControlAction::Fill,
    };
    assert!(snap.config.controls.bindings.contains(&learned));
    assert!(rig.h.bindings.load().contains(&learned));
}

#[test]
fn bindings_are_edited_through_their_own_command() {
    let mut rig = Rig::new(Config::default());
    rig.send(Command::SetBindings(Vec::new()));
    rig.tick(10);
    assert!(rig.snap().config.controls.bindings.is_empty());
    assert!(rig.h.bindings.load().is_empty());
}

#[test]
fn the_sample_memory_limit_holds_for_sources_loaded_at_start() {
    // Two sources of about 42 MB of samples each, against the smallest
    // limit, 64 MiB: the second gets only what the first left.
    let bytes = sf2_file_long(10_500_000);
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let mut cfg = Config::default();
    for name in ["a.sf2", "b.sf2"] {
        let p = dir.path().join(name);
        std::fs::write(&p, &bytes).unwrap_or_else(|e| panic!("{e}"));
        cfg.sound.sources.push(p.to_string_lossy().into_owned());
    }
    cfg.limits.max_sample_memory_bytes = 64 << 20;
    let mut rig = Rig::new(cfg);
    for _ in 0..4 {
        rig.tick(10);
    }
    let snap = rig.snap();
    // The second loads what fits (spec §4.4), within the limit together.
    assert_eq!(snap.sources.len(), 2);
    let total: u64 = snap.sources.iter().map(|s| s.memory).sum();
    assert!(total <= 64 << 20, "{total} over the limit");
    assert!(snap.loading.is_empty());
}

#[test]
fn a_spawned_conductor_wakes_for_control_events() {
    let rig = Rig::new(Config::default());
    let Rig { c, h, r, .. } = rig;
    let before = h.snapshot.load_full();
    // A tick far longer than the test waits.
    let thread = c.spawn(Duration::from_secs(30));
    assert!(thread.is_ok());
    assert!(
        h.control
            .try_send(ControlEvent::Action(ControlAction::TempoUp))
            .is_ok()
    );
    let until = Instant::now() + Duration::from_secs(5);
    let mut woke = false;
    while Instant::now() < until {
        if !std::sync::Arc::ptr_eq(&before, &h.snapshot.load_full()) {
            woke = true;
            break;
        }
        std::thread::yield_now();
    }
    assert!(woke, "the control event waited for the tick");
    drop(r);
}

struct XrunStream(std::sync::Arc<std::sync::atomic::AtomicU64>);

impl fk_engine::audio::LiveStream for XrunStream {
    fn lost(&self) -> bool {
        false
    }
    fn realtime_denied(&self) -> bool {
        false
    }
    fn xruns(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

struct XrunDevice(std::sync::Arc<std::sync::atomic::AtomicU64>);

impl fk_engine::audio::Device for XrunDevice {
    fn open(
        &mut self,
        rate: u32,
        _cb: Box<dyn fk_backends::AudioCallback>,
    ) -> Result<fk_engine::audio::OpenedStream, fk_engine::audio::OpenError> {
        Ok(fk_engine::audio::OpenedStream {
            rate,
            block: BLOCK,
            stream: Box::new(XrunStream(std::sync::Arc::clone(&self.0))),
        })
    }
}

#[test]
fn the_snapshot_follows_the_audio_counters() {
    use fk_engine::audio::{AudioOut, AudioTiming, ClockMode};
    let mut rig = Rig::new(Config::default());
    let xruns = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let (r, h) = crate::support::render();
    std::mem::forget(h);
    let timing = AudioTiming {
        watchdog: Duration::from_secs(3600),
        reconnect: Duration::from_secs(2),
        start_grace: Duration::from_secs(3600),
    };
    let out = AudioOut::new(
        std::sync::Arc::new(std::sync::Mutex::new(r)),
        Box::new(XrunDevice(std::sync::Arc::clone(&xruns))),
        SR,
        BLOCK,
        timing,
        ClockMode::Manual,
        rig.now,
    );
    rig.c.attach_audio(out);
    rig.tick(10);
    assert_eq!(rig.snap().audio.as_ref().map(|a| a.xruns), Some(0));
    xruns.store(3, Ordering::Relaxed);
    rig.tick(10);
    assert_eq!(rig.snap().audio.as_ref().map(|a| a.xruns), Some(3));
}

#[test]
fn the_snapshot_shows_zones_and_volumes() {
    use fk_model::zones::{PartsMask, ZoneSettings};
    let mut rig = Rig::new(Config::default());
    let mut enabled = PartsMask::default();
    enabled.insert(KeyboardPart::Right1);
    enabled.insert(KeyboardPart::Right2);
    let zones = ZoneSettings {
        split_point: 60,
        accompaniment: true,
        enabled,
    };
    rig.send(Command::SetZones(zones));
    rig.send(Command::SetPartVolume {
        part: KeyboardPart::Right2,
        value: 80,
    });
    rig.send(Command::SetGroupVolume {
        group: 1,
        gain: 0.5,
    });
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.zones, zones);
    assert_eq!(snap.part_volumes, [100, 80, 100, 100]);
    assert_eq!(snap.group_volumes, [1.0, 0.5, 1.0]);
}

#[test]
fn shutdown_ends_the_spawned_conductor() {
    let rig = Rig::new(Config::default());
    let Rig { c, h, r, .. } = rig;
    let thread = c.spawn(Duration::from_millis(10));
    let Ok(thread) = thread else {
        panic!("no thread");
    };
    // Other handles stay alive (the interface holds some).
    let _other = h.clone();
    assert!(h.send(Command::Shutdown));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !thread.is_finished() && Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert!(thread.is_finished());
    drop(r);
}

#[test]
fn shutdown_is_not_lost_when_the_queue_is_full() {
    let mut cfg = Config::default();
    cfg.tuning.conductor_queue_capacity = 16;
    let Rig { c, h, r, .. } = Rig::new(cfg);
    while h.send(Command::SetPorts(Vec::new())) {}
    // The queue is full: a Shutdown command would be refused.
    h.shutdown();
    let Ok(thread) = c.spawn(Duration::from_millis(10)) else {
        panic!("no thread");
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while !thread.is_finished() && Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert!(thread.is_finished());
    drop(r);
}

#[test]
fn a_source_past_the_memory_limit_says_so() {
    // a.sf2 takes 42 MB of the 64 MiB; c.sf2 (a 40 MB file) is larger
    // than what is left plus the room for its headers.
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let mut cfg = Config::default();
    for (name, frames) in [("a.sf2", 10_500_000), ("c.sf2", 20_000_000)] {
        let p = dir.path().join(name);
        std::fs::write(&p, sf2_file_long(frames)).unwrap_or_else(|e| panic!("{e}"));
        cfg.sound.sources.push(p.to_string_lossy().into_owned());
    }
    cfg.limits.max_sample_memory_bytes = 64 << 20;
    let mut rig = Rig::new(cfg);
    // The loads run on the loader's threads: wait until all three ended.
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        rig.tick(10);
        let snap = rig.snap();
        if snap.sources.len() + snap.messages.len() >= 2 || Instant::now() > deadline {
            break;
        }
        std::thread::yield_now();
    }
    let snap = rig.snap();
    let c = snap.messages.iter().find(|n| n.file == "c.sf2");
    assert!(
        matches!(c.map(|n| &n.error), Some(LoadError::OverMemory { limit }) if *limit == 64 << 20),
        "{:?}",
        snap.messages
    );
}

#[test]
fn a_notice_command_is_shown() {
    let mut rig = Rig::new(Config::default());
    assert!(rig.h.send(Command::Notice(fk_engine::snapshot::Notice {
        file: "config.json".into(),
        error: LoadError::Damaged,
    })));
    rig.tick(10);
    let snap = rig.snap();
    assert!(matches!(
        snap.messages.as_slice(),
        [n] if n.file == "config.json" && n.error == LoadError::Damaged
    ));
}

/// Plays unless configured with the device "bad".
struct NamedDevice {
    bad: bool,
    xruns: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl fk_engine::audio::Device for NamedDevice {
    fn configure(&mut self, config: &fk_model::config::AudioConfig) {
        self.bad = config.device.as_deref() == Some("bad");
    }
    fn open(
        &mut self,
        rate: u32,
        _cb: Box<dyn fk_backends::AudioCallback>,
    ) -> Result<fk_engine::audio::OpenedStream, fk_engine::audio::OpenError> {
        if self.bad {
            return Err(fk_engine::audio::OpenError::Unavailable(
                "no such device".into(),
            ));
        }
        Ok(fk_engine::audio::OpenedStream {
            rate,
            block: BLOCK,
            stream: Box::new(XrunStream(std::sync::Arc::clone(&self.xruns))),
        })
    }
}

#[test]
fn restart_to_a_failing_device_and_back() {
    use fk_engine::audio::{AudioOut, AudioStatus, AudioTiming, ClockMode};
    let mut rig = Rig::new(Config::default());
    let (r, h) = crate::support::render();
    std::mem::forget(h);
    let out = AudioOut::new(
        std::sync::Arc::new(std::sync::Mutex::new(r)),
        Box::new(NamedDevice {
            bad: false,
            xruns: std::sync::Arc::default(),
        }),
        SR,
        BLOCK,
        AudioTiming {
            watchdog: Duration::from_secs(3600),
            reconnect: Duration::from_secs(3600),
            start_grace: Duration::from_secs(3600),
        },
        ClockMode::Manual,
        rig.now,
    );
    rig.c.attach_audio(out);
    let status = |rig: &Rig| rig.snap().audio.as_ref().map(|a| a.status.clone());
    let mut cfg = Config::default();
    cfg.audio.device = Some("bad".into());
    rig.send(Command::SetConfig(Box::new(cfg.clone())));
    rig.send(Command::RestartAudio);
    rig.tick(10);
    assert!(
        matches!(status(&rig), Some(AudioStatus::Lost { .. })),
        "{:?}",
        status(&rig)
    );
    // A working device again, long before the retry interval.
    cfg.audio.device = Some("good".into());
    rig.send(Command::SetConfig(Box::new(cfg)));
    rig.send(Command::RestartAudio);
    rig.tick(10);
    assert!(
        matches!(status(&rig), Some(AudioStatus::Running { .. })),
        "{:?}",
        status(&rig)
    );
}

#[test]
fn audio_devices_reach_the_snapshot() {
    use fk_engine::snapshot::AudioHost;
    let mut rig = Rig::new(Config::default());
    let hosts = vec![AudioHost {
        name: "ALSA".into(),
        devices: vec!["default".into()],
        inputs: Vec::new(),
    }];
    rig.send(Command::SetAudioDevices(hosts.clone()));
    rig.tick(10);
    assert_eq!(*rig.snap().audio_devices, *hosts);
}

fn map_to_bright(program: u8) -> fk_model::soundmap::MapEntry {
    use fk_model::soundmap::{MapEntry, Target};
    MapEntry {
        msb: 0,
        lsb: Some(0),
        program: Some(program),
        target: Some(Target::Bank {
            source: "gm.sf2".into(),
            bank: 0,
            program: 1,
        }),
        ..MapEntry::default()
    }
}

#[test]
fn a_map_entry_changes_the_resolution() {
    let mut rig = Rig::new(Config::default());
    let gm_path = rig.file("gm.sf2", &sf2_file(&[(0, 0, "Piano"), (0, 1, "Bright")]));
    rig.send(gm(&gm_path));
    rig.tick(10);
    let style = rig.file("a.sty", &style_file());
    rig.send(Command::OpenStyle(style));
    for _ in 0..3 {
        rig.tick(10);
    }
    let before = rig.snap().sound_map_revision;
    assert_eq!(rig.snap().substitutions.len(), 1);
    rig.send(Command::SetMapEntry(map_to_bright(33)));
    rig.tick(10);
    let snap = rig.snap();
    let part = snap.style_sounds.iter().find(|p| p.channel == 8).unwrap();
    assert_eq!(part.sound.as_deref(), Some("Bright"));
    assert!(snap.substitutions.is_empty(), "{:?}", snap.substitutions);
    assert_eq!(snap.sound_map_revision, before + 1);
    assert!(snap.sound_map.entries.contains(&map_to_bright(33)));
}

#[test]
fn a_map_entry_replaces_the_same_key() {
    let mut rig = Rig::new(Config::default());
    let mut second = map_to_bright(33);
    second.transpose = 12;
    rig.send(Command::SetMapEntry(map_to_bright(33)));
    rig.send(Command::SetMapEntry(second.clone()));
    rig.tick(10);
    let snap = rig.snap();
    let same: Vec<_> = snap
        .sound_map
        .entries
        .iter()
        .filter(|e| e.msb == 0 && e.lsb == Some(0) && e.program == Some(33))
        .collect();
    assert_eq!(same, vec![&second]);
}

#[test]
fn removing_a_source_in_use_falls_back() {
    let mut rig = Rig::new(Config::default());
    let a = rig.file("gm.sf2", &sf2_file(&[(0, 0, "Piano")]));
    let b = rig.file("extra.sf2", &sf2_file(&[(0, 5, "Electric")]));
    rig.send(gm(&a));
    rig.tick(10);
    rig.send(gm(&b));
    for _ in 0..3 {
        rig.tick(10);
    }
    rig.send(Command::SetKeyboardSound {
        part: KeyboardPart::Right1,
        sound: SoundChoice {
            source: "extra.sf2".into(),
            bank: 0,
            program: 5,
        },
    });
    rig.tick(10);
    assert_eq!(rig.snap().keyboard[0].as_deref(), Some("Electric"));
    rig.send(Command::RemoveSource(1));
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.sources.len(), 1);
    assert_eq!(snap.keyboard[0].as_deref(), Some("Piano"));
    let plays = snap.keyboard_choices[0].as_ref().unwrap();
    assert_eq!((plays.source.as_str(), plays.program), ("gm.sf2", 0));
}

/// Telemetry's chord value of C major (root 0, type 0, + 1).
const C_MAJOR: u32 = 1;

pub(crate) fn running(rig: &Rig) -> bool {
    rig.h.telemetry.section() != u32::MAX
}

#[test]
fn preview_plays_and_restores() {
    let mut rig = Rig::new(Config::default());
    let a = rig.file("A.sty", &style_file());
    let b = rig.file("B.sty", &style_file());
    rig.send(Command::OpenStyle(a.clone()));
    rig.tick(10);
    rig.send(Command::Preview(Some(b.clone())));
    rig.tick(10);
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.preview.as_deref(), Some(b.as_path()));
    assert_eq!(snap.style.as_ref().map(|s| s.path.clone()), Some(b));
    assert!(running(&rig));
    assert_eq!(rig.h.telemetry.chord(), C_MAJOR);
    rig.send(Command::Preview(None));
    rig.tick(10);
    rig.tick(10);
    let snap = rig.snap();
    assert!(!running(&rig));
    assert_eq!(rig.h.telemetry.chord(), 0);
    assert_eq!(snap.preview, None);
    assert_eq!(snap.style.as_ref().map(|s| s.path.clone()), Some(a));
}

#[test]
fn preview_is_refused_while_running() {
    let mut rig = Rig::new(Config::default());
    let a = rig.file("A.sty", &style_file());
    let b = rig.file("B.sty", &style_file());
    rig.send(Command::OpenStyle(a.clone()));
    rig.tick(10);
    rig.send(Command::Transport(Request::StartStop));
    rig.tick(10);
    assert!(running(&rig));
    rig.send(Command::Preview(Some(b)));
    rig.tick(10);
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.preview, None);
    assert_eq!(snap.style.as_ref().map(|s| s.path.clone()), Some(a));
}

#[test]
fn loading_during_preview_keeps_the_new_style() {
    let mut rig = Rig::new(Config::default());
    let a = rig.file("A.sty", &style_file());
    let b = rig.file("B.sty", &style_file());
    let c = rig.file("C.sty", &style_file());
    rig.send(Command::OpenStyle(a));
    rig.tick(10);
    rig.send(Command::Preview(Some(b)));
    rig.tick(10);
    rig.tick(10);
    assert!(running(&rig));
    rig.send(Command::OpenStyle(c.clone()));
    rig.tick(10);
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.style.as_ref().map(|s| s.path.clone()), Some(c));
    assert_eq!(snap.preview, None);
    assert_eq!(rig.h.telemetry.chord(), 0);
    assert!(!running(&rig));
}

#[test]
fn open_style_at_sets_the_song_tempo() {
    let mut rig = Rig::new(Config::default());
    let a = rig.file("A.sty", &style_file());
    rig.send(Command::OpenStyleAt {
        path: a,
        tempo: 9000,
    });
    rig.tick(10);
    rig.tick(10);
    assert_eq!(rig.h.telemetry.tempo(), 9000);
}

#[test]
fn open_library_action_counts() {
    let mut rig = Rig::new(Config::default());
    assert_eq!(rig.snap().open_library, 0);
    rig.send(Command::Control(ControlAction::OpenLibrary));
    rig.tick(10);
    rig.send(Command::Control(ControlAction::OpenLibrary));
    rig.tick(10);
    assert_eq!(rig.snap().open_library, 2);
}

#[test]
fn add_library_folder_once() {
    let mut rig = Rig::new(Config::default());
    rig.tick(10);
    let before = rig.snap().config_revision;
    let folder = PathBuf::from("/music/styles");
    rig.send(Command::AddLibraryFolder(folder.clone()));
    rig.tick(10);
    rig.send(Command::AddLibraryFolder(folder));
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.config.library.folders, ["/music/styles"]);
    assert_eq!(snap.config_revision, before + 1);
}

#[test]
fn library_folders_survive_a_stale_config_and_remove_by_command() {
    let mut rig = Rig::new(Config::default());
    let stale = Config::default();
    rig.send(Command::AddLibraryFolder(PathBuf::from("/a")));
    rig.send(Command::AddLibraryFolder(PathBuf::from("/b")));
    rig.tick(10);
    rig.send(Command::SetConfig(Box::new(stale)));
    rig.tick(10);
    assert_eq!(rig.snap().config.library.folders, ["/a", "/b"]);
    let before = rig.snap().config_revision;
    rig.send(Command::RemoveLibraryFolder(PathBuf::from("/a")));
    rig.send(Command::RemoveLibraryFolder(PathBuf::from("/missing")));
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.config.library.folders, ["/b"]);
    assert_eq!(snap.config_revision, before + 1);
}

/// A style with Main A and Main B.
pub(crate) fn two_mains_file() -> Vec<u8> {
    use fk_midi::testing::{SmfWriter, meta};
    let bar: u32 = 480 * 4;
    let events: Vec<(u32, Vec<u8>)> = vec![
        (0, meta(0x51, &[0x07, 0xA1, 0x20])),
        (0, meta(0x58, &[4, 2, 24, 8])),
        (0, meta(0x06, b"SFF1")),
        (0, meta(0x06, b"SInt")),
        (bar, meta(0x06, b"Main A")),
        (0, vec![0x99, 36, 100]),
        (240, vec![0x89, 36, 0]),
        (bar - 240, meta(0x06, b"Main B")),
        (0, vec![0x99, 38, 100]),
        (240, vec![0x89, 38, 0]),
        (bar - 240, meta(0x01, b"")),
    ];
    SmfWriter::new(0, 480).track(&events).build()
}

#[test]
fn a_failed_second_preview_restores_the_first_style() {
    let mut rig = Rig::new(Config::default());
    let r = rig.file("R.sty", &style_file());
    let a = rig.file("A.sty", &style_file());
    let b = rig.file("B.sty", b"not a style at all");
    rig.send(Command::OpenStyle(r.clone()));
    rig.tick(10);
    rig.send(Command::Preview(Some(a)));
    rig.tick(10);
    rig.tick(10);
    assert!(running(&rig));
    rig.send(Command::Preview(Some(b)));
    rig.tick(10);
    rig.tick(10);
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.preview, None);
    assert_eq!(snap.style.as_ref().map(|s| s.path.clone()), Some(r));
    assert!(!running(&rig));
    assert_eq!(rig.h.telemetry.chord(), 0);
}

#[test]
fn ending_a_preview_restores_tempo_and_variation() {
    let mut rig = Rig::new(Config::default());
    let r = rig.file("R.sty", &two_mains_file());
    let a = rig.file("A.sty", &style_file());
    rig.send(Command::OpenStyle(r.clone()));
    rig.tick(10);
    rig.send(Command::Transport(Request::SetTempo(14_000)));
    rig.send(Command::Transport(Request::Variation(Variation::B)));
    rig.tick(10);
    assert_eq!(rig.snap().transport.variation, Variation::B.index());
    rig.send(Command::Preview(Some(a)));
    rig.tick(10);
    rig.tick(10);
    rig.send(Command::Preview(None));
    rig.tick(10);
    rig.tick(10);
    let snap = rig.snap();
    assert_eq!(snap.style.as_ref().map(|s| s.path.clone()), Some(r));
    assert_eq!(rig.h.telemetry.tempo(), 14_000);
    assert_eq!(snap.transport.variation, Variation::B.index());
}
