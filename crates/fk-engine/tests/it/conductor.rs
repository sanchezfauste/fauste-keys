use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use fk_engine::Render;
use fk_engine::conductor::{Command, Conductor, ConductorHandle};
use fk_engine::loader::Loader;
use fk_midi::MidiMessage;
use fk_model::config::Config;
use fk_model::control::{Binding, ControlAction, ControlEvent, ControlSource, SoundChoice};
use fk_model::section::{Section, Variation};
use fk_model::soundmap::{Fallback, SoundMap};
use fk_model::transport::Request;
use fk_model::zones::KeyboardPart;

use crate::support::{BLOCK, SR, run, settings, sf2_file, style_file};

struct Rig {
    c: Conductor,
    h: ConductorHandle,
    r: Render,
    now: Instant,
    dir: Option<tempfile::TempDir>,
}

impl Rig {
    fn new(cfg: Config) -> Rig {
        let mut s = settings();
        s.queue_capacity = cfg.tuning.render_queue_capacity as usize;
        let (r, handle) = Render::new(&s);
        let (link, _input) = handle.split();
        let now = Instant::now();
        let (c, h) = Conductor::new(cfg, SoundMap::default_map(), link, Loader::inline(), now);
        Rig {
            c,
            h,
            r,
            now,
            dir: tempfile::tempdir().ok(),
        }
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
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
    fn tick(&mut self, ms: u64) {
        self.now += Duration::from_millis(ms);
        self.c.step(self.now);
        run(&mut self.r, BLOCK);
        self.c.step(self.now);
    }

    fn send(&self, cmd: Command) {
        assert!(self.h.send(cmd), "command channel full");
    }

    fn snap(&self) -> std::sync::Arc<fk_engine::snapshot::AppSnapshot> {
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
        controller: 66,
    };
    assert!(rig.h.control.try_send(ControlEvent::Learned(pedal)).is_ok());
    rig.tick(10);
    let want = Binding {
        source: pedal,
        action: ControlAction::Fill,
    };
    let bindings = rig.h.bindings.load_full();
    assert!(bindings.contains(&want));
    // The pedal no longer starts and stops: one action per control.
    assert_eq!(bindings.iter().filter(|b| b.source == pedal).count(), 1);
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
    assert!(
        snap.messages[0].contains("missing.sty"),
        "{}",
        snap.messages[0]
    );
    assert!(snap.style.is_none());
}
