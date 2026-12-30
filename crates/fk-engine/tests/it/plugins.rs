//! CLAP instrument parts end to end: the conductor runs the Test Sine
//! plugin in the real helper process and the render plays it.

// Setup failures (a temporary folder, a fixture file) end the test.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use assert_no_alloc::assert_no_alloc;
use fk_backends::{AudioCallback, Offline};
use fk_engine::conductor::{Command, Conductor, ConductorHandle};
use fk_engine::loader::{LoadError, Loader};
use fk_engine::snapshot::AppSnapshot;
use fk_engine::{InputEvent, KEYBOARD, Render, RenderSettings};
use fk_midi::MidiMessage;
use fk_model::config::Config;
use fk_model::control::{ControlAction, PluginSound};
use fk_model::soundmap::SoundMap;
use fk_model::zones::KeyboardPart;
use fk_plugins::testing::build_test_artifacts;
use rtrb::Producer;

use crate::support::{SR, sf2_file};

const ID: &str = "fauste-keys.test-sine";
const PLUGIN_BLOCK: usize = 1024;

struct PluginRig {
    c: Conductor,
    h: ConductorHandle,
    r: Render,
    input: Producer<InputEvent>,
    now: Instant,
    dir: tempfile::TempDir,
    /// What happened, for a test that times out.
    diag: Diag,
    /// When the last block started: blocks come no faster than a sound
    /// card's, so one late answer is one miss and not a burst of them.
    last_block: Instant,
}

/// A record of the rig's ticks, printed when a wait times out.
#[derive(Default, Debug)]
struct Diag {
    ticks: u64,
    silent: u64,
    peak: f32,
    slowest_ms: u128,
    total_ms: u128,
    rechosen: u32,
    live_seen: u64,
    events: Vec<String>,
}

impl PluginRig {
    fn new(mut cfg: Config) -> PluginRig {
        cfg.tuning.plugin_deadline_ratio = 0.9;
        if cfg.tuning.plugin_misses_to_drop == Config::default().tuning.plugin_misses_to_drop {
            // A loaded test machine may miss blocks; only the test of
            // misses counts them.
            cfg.tuning.plugin_misses_to_drop = 10_000;
        }
        // Every key on Right 1: keys 1 and 2 are Test Sine's stall and
        // crash keys.
        cfg.arranger.split_point = 0;
        // Large blocks give the helper a deadline of about 19 ms: the
        // tests run many processes at once.
        let mut s = RenderSettings::from_config(&cfg, SR, PLUGIN_BLOCK);
        s.plugin_deadline_ratio = cfg.tuning.plugin_deadline_ratio;
        s.plugin_misses_to_drop = cfg.tuning.plugin_misses_to_drop;
        let (r, handle) = Render::new(&s);
        let (link, input) = handle.split();
        let now = Instant::now();
        let (mut c, h) = Conductor::new(cfg, SoundMap::default_map(), link, Loader::inline(), now);
        c.set_plugin_host(build_test_artifacts().host);
        let mut rig = PluginRig {
            c,
            h,
            r,
            input,
            now,
            dir: tempfile::tempdir().unwrap(),
            diag: Diag::default(),
            last_block: Instant::now(),
        };
        // A sampler sound for the parts to fall back on.
        let gm = rig.dir.path().join("gm.sf2");
        std::fs::write(
            &gm,
            sf2_file(&[(0, 0, "Piano"), (0, 48, "Strings"), (0, 89, "Pad")]),
        )
        .unwrap();
        rig.send(Command::AddSource(gm));
        rig.tick();
        rig.tick();
        rig
    }

    fn send(&mut self, cmd: Command) {
        assert!(self.h.send(cmd));
    }

    fn snap(&self) -> Arc<AppSnapshot> {
        self.h.snapshot.load_full()
    }

    /// A conductor step and a block, returning the block's left channel.
    fn tick(&mut self) -> Vec<f32> {
        self.now += Duration::from_millis(3);
        self.c.step(self.now);
        let period = Duration::from_secs_f64(PLUGIN_BLOCK as f64 / f64::from(SR));
        let next = self.last_block + period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        }
        self.last_block = Instant::now();
        let started = Instant::now();
        let out = Offline {
            rate: SR,
            block: PLUGIN_BLOCK,
            channels: 2,
        }
        .run(&mut self.r, PLUGIN_BLOCK);
        let ms = started.elapsed().as_millis();
        self.c.step(self.now);
        let left: Vec<f32> = out.chunks(2).map(|f| f[0]).collect();
        let peak = left.iter().fold(0f32, |m, x| m.max(x.abs()));
        let snap = self.snap();
        let d = &mut self.diag;
        d.ticks += 1;
        d.total_ms += ms;
        d.slowest_ms = d.slowest_ms.max(ms);
        d.peak = d.peak.max(peak);
        if peak <= 0.01 {
            d.silent += 1;
        }
        if snap.keyboard_plugins_live[0] {
            d.live_seen += 1;
        }
        if d.events.len() < 40 {
            let state = format!(
                "chosen={} live={} notices={}",
                snap.config.sound.keyboard_plugins[0].is_some(),
                snap.keyboard_plugins_live[0],
                snap.messages.len()
            );
            if d.events.last().is_none_or(|l| !l.ends_with(&state)) {
                d.events
                    .push(format!("tick {} ({ms} ms): {state}", d.ticks));
            }
        }
        left
    }

    fn key(&mut self, key: u8, on: bool) {
        let message = if on {
            MidiMessage::NoteOn {
                ch: 0,
                key,
                vel: 100,
            }
        } else {
            MidiMessage::NoteOff { ch: 0, key, vel: 0 }
        };
        assert!(
            self.input
                .push(InputEvent {
                    message,
                    arrival_us: 0
                })
                .is_ok()
        );
    }

    /// Ticks until `done` or a few seconds pass.
    fn until(&mut self, what: &str, mut done: impl FnMut(&mut PluginRig) -> bool) {
        let until = Instant::now() + Duration::from_secs(20);
        while !done(self) {
            assert!(
                Instant::now() < until,
                "never: {what}\n{:#?}\nnotices: {:?}",
                self.diag,
                self.snap().messages
            );
            self.tick();
        }
    }

    fn plugin_plays(&mut self) {
        let choose = |rig: &mut PluginRig| {
            rig.send(Command::SetKeyboardPlugin {
                part: KeyboardPart::Right1,
                plugin: Some(sine_sound(None)),
            });
        };
        choose(self);
        // The part plays the plugin once its process is ready: a note
        // then sounds with no sampler voice. A test with a low miss limit
        // may see the plugin dropped while a loaded machine starts it: it
        // is chosen again.
        self.until("the plugin is live", |rig| {
            rig.snap().keyboard_plugins_live[0]
        });
        self.key(69, true);
        self.until("the plugin sounds", |rig| {
            if rig.snap().config.sound.keyboard_plugins[0].is_none() {
                rig.diag.rechosen += 1;
                choose(rig);
                rig.key(69, false);
                rig.key(69, true);
            }
            rig.tick().iter().any(|x| x.abs() > 0.01) && rig.snap().keyboard_plugins_live[0]
        });
        assert!(
            self.r
                .voices_held()
                .all(|(g, ch, _)| (g, ch) != (KEYBOARD, 0)),
            "the sampler stays silent on a plugin part"
        );
    }

    fn sampler_holds(&self, key: u8) -> bool {
        self.r
            .voices_held()
            .any(|(g, ch, k)| (g, ch, k) == (KEYBOARD, 0, key))
    }
}

fn sine_sound(state: Option<&str>) -> PluginSound {
    PluginSound {
        id: ID.into(),
        path: build_test_artifacts().plugin.to_string_lossy().into_owned(),
        name: "Test Sine".into(),
        state: state.map(str::to_owned),
    }
}

fn rising_crossings(x: &[f32]) -> usize {
    x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
}

fn stopped_notice(rig: &PluginRig) -> bool {
    rig.snap()
        .messages
        .iter()
        .any(|n| n.file == "Test Sine" && n.error == LoadError::PluginStopped)
}

#[test]
fn a_plugin_part_plays_the_plugin() {
    let mut rig = PluginRig::new(Config::default());
    rig.plugin_plays();
    // About a second of the blocks the plugin made in time (a block it
    // misses is silent): 440 Hz, give or take a crossing per block.
    let (mut crossings, mut frames) = (0, 0);
    while frames < SR as usize {
        let block = rig.tick();
        if block.iter().any(|x| x.abs() > 0.01) {
            crossings += rising_crossings(&block);
            frames += block.len();
        }
    }
    let hz = crossings as f64 * f64::from(SR) / frames as f64;
    assert!((415.0..=465.0).contains(&hz), "{hz} Hz");
    rig.key(69, false);
}

#[test]
fn killing_the_host_falls_back_to_the_sampler() {
    let mut rig = PluginRig::new(Config::default());
    rig.plugin_plays();
    // Key 2 aborts the plugin's process.
    rig.key(2, true);
    rig.until("the part falls back", |rig| {
        rig.snap().config.sound.keyboard_plugins[0].is_none()
    });
    assert!(stopped_notice(&rig));
    rig.key(2, false);
    rig.key(72, true);
    rig.until("the sampler plays the part", |rig| rig.sampler_holds(72));
}

#[test]
fn misses_past_the_limit_fall_back() {
    let mut cfg = Config::default();
    cfg.tuning.plugin_misses_to_drop = 3;
    let mut rig = PluginRig::new(cfg);
    rig.plugin_plays();
    // Key 3 hangs the plugin: every block from then on is missed.
    rig.key(3, true);
    rig.until("the part falls back", |rig| {
        rig.snap().config.sound.keyboard_plugins[0].is_none()
    });
    assert!(stopped_notice(&rig));
}

#[test]
fn switching_back_to_the_sampler_ends_the_process() {
    let mut rig = PluginRig::new(Config::default());
    rig.plugin_plays();
    rig.key(69, false);
    rig.send(Command::SetKeyboardPlugin {
        part: KeyboardPart::Right1,
        plugin: None,
    });
    rig.tick();
    rig.key(72, true);
    rig.until("the sampler plays the part", |rig| rig.sampler_holds(72));
    // No notice: nothing failed.
    assert!(!stopped_notice(&rig));
    assert!(rig.snap().messages.is_empty(), "{:?}", rig.snap().messages);
}

#[test]
fn a_plugin_that_does_not_start_falls_back_with_a_notice() {
    let mut rig = PluginRig::new(Config::default());
    rig.send(Command::SetKeyboardPlugin {
        part: KeyboardPart::Right1,
        plugin: Some(PluginSound {
            id: "no.such.id".into(),
            ..sine_sound(None)
        }),
    });
    rig.until("a notice", |rig| {
        rig.snap()
            .messages
            .iter()
            .any(|n| matches!(&n.error, LoadError::PluginFailed(_)))
    });
    assert!(rig.snap().config.sound.keyboard_plugins[0].is_none());
}

#[test]
fn registrations_keep_the_plugin_and_its_state() {
    let mut rig = PluginRig::new(Config::default());
    rig.send(Command::SetBanks(Vec::new()));
    // State one byte: gain step 3.
    rig.send(Command::SetKeyboardPlugin {
        part: KeyboardPart::Right1,
        plugin: Some(sine_sound(Some("Aw=="))),
    });
    rig.until("the plugin is live", |rig| {
        rig.snap().keyboard_plugins_live[0]
    });
    rig.send(Command::StoreRegistration {
        slot: 0,
        name: "Synth".into(),
        chord_loop: false,
    });
    rig.tick();
    let stored = rig.snap().banks[0].slots[0].clone().unwrap();
    assert_eq!(stored.parts[0].plugin, Some(sine_sound(Some("Aw=="))));
    assert_eq!(stored.parts[1].plugin, None);
    rig.send(Command::SetKeyboardPlugin {
        part: KeyboardPart::Right1,
        plugin: None,
    });
    rig.tick();
    rig.send(Command::Control(ControlAction::Registration(0)));
    rig.tick();
    assert_eq!(
        rig.snap().config.sound.keyboard_plugins[0],
        Some(sine_sound(Some("Aw==")))
    );
    rig.until("the plugin is live", |rig| {
        rig.snap().keyboard_plugins_live[0]
    });
    rig.key(69, true);
    rig.until("the recalled plugin sounds", |rig| {
        rig.tick().iter().any(|x| x.abs() > 0.01)
    });
}

#[test]
fn the_render_does_not_allocate_with_a_plugin() {
    let mut rig = PluginRig::new(Config::default());
    rig.plugin_plays();
    let mut buf = vec![0.0f32; PLUGIN_BLOCK * 2];
    let PluginRig { r, input, .. } = &mut rig;
    assert_no_alloc(|| {
        for i in 0..400 {
            let key = 60 + (i % 12) as u8;
            let message = if i % 2 == 0 {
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
            r.process(&mut buf, PLUGIN_BLOCK, 2);
        }
    });
}

#[test]
fn scan_lists_the_test_sine() {
    let a = build_test_artifacts();
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(&a.plugin, dir.path().join("sine.clap")).unwrap();
    let mut cfg = Config::default();
    cfg.plugins.folders = vec![dir.path().to_string_lossy().into_owned()];
    let mut rig = PluginRig::new(cfg);
    let before = rig.snap().plugins_revision;
    rig.send(Command::ScanPlugins);
    rig.tick();
    rig.until("the scan ends", |rig| !rig.snap().plugin_scan_running);
    let snap = rig.snap();
    assert!(
        snap.plugins
            .iter()
            .any(|p| p.id == ID && p.name == "Test Sine"),
        "{:?}",
        snap.plugins
    );
    assert_eq!(snap.plugins_revision, before + 1);
}

#[test]
fn plugin_folders_are_added_once_and_removed() {
    let mut rig = PluginRig::new(Config::default());
    let rev = rig.snap().config_revision;
    for _ in 0..2 {
        rig.send(Command::AddPluginFolder("/p/clap".into()));
    }
    rig.tick();
    assert_eq!(
        rig.snap().config.plugins.folders,
        vec!["/p/clap".to_owned()]
    );
    assert_eq!(rig.snap().config_revision, rev + 1);
    // A settings screen's older copy does not undo it.
    rig.send(Command::SetConfig(Box::default()));
    rig.tick();
    assert_eq!(
        rig.snap().config.plugins.folders,
        vec!["/p/clap".to_owned()]
    );
    rig.send(Command::RemovePluginFolder("/p/clap".into()));
    rig.tick();
    assert!(rig.snap().config.plugins.folders.is_empty());
}

#[test]
fn the_plugin_list_round_trips_through_its_file() {
    use fk_engine::plugins::{PluginEntry, read_list, write_list};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plugins.json");
    assert!(read_list(&path).is_empty());
    let list = vec![PluginEntry {
        id: ID.into(),
        name: "Test Sine".into(),
        vendor: "v".into(),
        path: "/p/sine.clap".into(),
    }];
    write_list(&path, &list).unwrap();
    assert_eq!(read_list(&path), list);
    std::fs::write(&path, b"{ damaged").unwrap();
    assert!(read_list(&path).is_empty());
}

#[test]
fn a_crash_and_its_misses_give_one_notice() {
    let mut cfg = Config::default();
    cfg.tuning.plugin_misses_to_drop = 8;
    let mut rig = PluginRig::new(cfg);
    rig.plugin_plays();
    let before = rig.snap().messages.len();
    rig.key(2, true);
    rig.until("the part falls back", |rig| {
        rig.snap().config.sound.keyboard_plugins[0].is_none()
    });
    // Both the process ending and the render's misses report it.
    for _ in 0..30 {
        rig.tick();
    }
    let notices = rig.snap().messages.len() - before;
    assert_eq!(notices, 1, "{:?}", rig.snap().messages);
}

#[test]
fn a_stale_drop_does_not_end_the_plugin_chosen_since() {
    let mut cfg = Config::default();
    // Room for a slow start on a loaded machine, few enough to run.
    cfg.tuning.plugin_misses_to_drop = 8;
    let mut rig = PluginRig::new(cfg);
    rig.plugin_plays();
    // The plugin hangs and the render drops it, before the conductor
    // hears of it...
    rig.key(3, true);
    for _ in 0..12 {
        Offline {
            rate: SR,
            block: PLUGIN_BLOCK,
            channels: 2,
        }
        .run(&mut rig.r, PLUGIN_BLOCK);
    }
    // ...and another plugin is chosen in the same round.
    let b = sine_sound(Some("AQ=="));
    rig.send(Command::SetKeyboardPlugin {
        part: KeyboardPart::Right1,
        plugin: Some(b.clone()),
    });
    rig.tick();
    assert_eq!(rig.snap().config.sound.keyboard_plugins[0], Some(b));
    rig.until("the new plugin is live", |rig| {
        rig.snap().keyboard_plugins_live[0]
    });
}

#[test]
fn a_missing_helper_keeps_the_choice_and_the_list() {
    use fk_engine::plugins::PluginEntry;
    let mut rig = PluginRig::new(Config::default());
    rig.c
        .set_plugin_host("/no/such/fauste-keys-plugin-host".into());
    let known = PluginEntry {
        id: ID.into(),
        name: "Test Sine".into(),
        vendor: "v".into(),
        path: "/p/sine.clap".into(),
    };
    rig.send(Command::SetPluginList(vec![known.clone()]));
    rig.send(Command::SetKeyboardPlugin {
        part: KeyboardPart::Right1,
        plugin: Some(sine_sound(None)),
    });
    rig.tick();
    let snap = rig.snap();
    assert!(
        snap.messages
            .iter()
            .any(|n| matches!(&n.error, LoadError::PluginFailed(_))),
        "{:?}",
        snap.messages
    );
    // Not the plugin's fault: it is kept for when the helper is back.
    assert_eq!(
        snap.config.sound.keyboard_plugins[0],
        Some(sine_sound(None))
    );
    let revision = snap.plugins_revision;
    rig.send(Command::ScanPlugins);
    rig.tick();
    rig.until("the scan ends", |rig| !rig.snap().plugin_scan_running);
    assert_eq!(*rig.snap().plugins, vec![known]);
    assert_eq!(rig.snap().plugins_revision, revision);
}

#[test]
fn closing_the_window_keeps_the_change() {
    let mut rig = PluginRig::new(Config::default());
    rig.plugin_plays();
    rig.send(Command::SetPluginWindow {
        part: KeyboardPart::Right1,
        open: true,
    });
    // Test Sine's window sets its state to 42 and closes by itself.
    rig.until("the change is kept", |rig| {
        rig.snap().config.sound.keyboard_plugins[0]
            .as_ref()
            .is_some_and(|p| p.state.as_deref() == Some("Kg=="))
    });
    rig.until("the window closes", |rig| {
        !rig.snap().keyboard_plugin_windows[0]
    });
    let kept = rig.snap().config.sound.keyboard_plugins[0].clone().unwrap();
    assert_eq!(kept.state.as_deref(), Some("Kg=="));
    assert!(rig.snap().messages.is_empty(), "{:?}", rig.snap().messages);
}

#[test]
fn a_plugin_without_a_window_gives_a_notice() {
    let mut rig = PluginRig::new(Config::default());
    let plain = PluginSound {
        id: "fauste-keys.test-sine-plain".into(),
        ..sine_sound(None)
    };
    rig.send(Command::SetKeyboardPlugin {
        part: KeyboardPart::Right1,
        plugin: Some(plain),
    });
    rig.until("the plugin is live", |rig| {
        rig.snap().keyboard_plugins_live[0]
    });
    rig.send(Command::SetPluginWindow {
        part: KeyboardPart::Right1,
        open: true,
    });
    rig.until("a notice", |rig| {
        rig.snap()
            .messages
            .iter()
            .any(|n| matches!(&n.error, LoadError::PluginWindow(_)))
    });
    assert!(!rig.snap().keyboard_plugin_windows[0]);
    // The plugin keeps playing.
    assert!(rig.snap().config.sound.keyboard_plugins[0].is_some());
}

#[test]
fn quitting_keeps_the_plugin_state() {
    let mut rig = PluginRig::new(Config::default());
    rig.plugin_plays();
    assert_eq!(
        rig.snap().config.sound.keyboard_plugins[0]
            .clone()
            .unwrap()
            .state,
        None
    );
    rig.send(Command::Shutdown);
    rig.tick();
    let kept = rig.snap().config.sound.keyboard_plugins[0].clone().unwrap();
    assert_eq!(kept.state.as_deref(), Some("AA=="));
}

#[test]
fn a_slow_read_back_keeps_the_last_change() {
    let mut rig = PluginRig::new(Config::default());
    rig.plugin_plays();
    let open = Command::SetPluginWindow {
        part: KeyboardPart::Right1,
        open: true,
    };
    let state = |rig: &PluginRig| {
        rig.snap().config.sound.keyboard_plugins[0]
            .clone()
            .and_then(|p| p.state)
    };
    rig.send(open.clone());
    rig.until("the change is kept", |rig| {
        state(rig).as_deref() == Some("Kg==")
    });
    rig.until("the window closed", |rig| {
        !rig.snap().keyboard_plugin_windows[0]
    });
    // Key 4: Test Sine's next state answer comes too late.
    rig.key(4, true);
    rig.send(open);
    rig.until("the window opens", |rig| {
        rig.snap().keyboard_plugin_windows[0]
    });
    rig.until("the window closes", |rig| {
        !rig.snap().keyboard_plugin_windows[0]
    });
    assert_eq!(state(&rig).as_deref(), Some("Kg=="));
}
