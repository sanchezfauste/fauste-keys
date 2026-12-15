//! The microphone in the render (Phase 6 design §6.3, R48–R50).

use fk_backends::AudioCallback;
use fk_engine::mic::MicInput;
use fk_engine::{Garbage, RenderCommand};

use crate::support::{BLOCK, peak, render, run, send};

/// A microphone whose queue holds `cap` samples.
fn mic(cap: usize) -> (MicInput, rtrb::Producer<f32>) {
    let (tx, rx) = rtrb::RingBuffer::new(cap);
    (MicInput { samples: rx }, tx)
}

fn sing(tx: &mut rtrb::Producer<f32>, n: usize) {
    for i in 0..n {
        let _ = tx.push(0.5 * (i as f32 * 0.05).sin());
    }
}

#[test]
fn r50_the_voice_is_muted_until_switched_on_but_the_meter_moves() {
    let (mut r, mut h) = render();
    let (m, mut tx) = mic(8 * BLOCK);
    send(&mut h, RenderCommand::SetMicInput(Some(Box::new(m))));
    sing(&mut tx, 4 * BLOCK);
    let out = run(&mut r, 4 * BLOCK);
    assert_eq!(peak(&out), 0.0);
    assert!(h.telemetry.mic_level() > 0);
}

#[test]
fn r48_a_switched_on_voice_is_heard_one_pass_behind() {
    let (mut r, mut h) = render();
    let (m, mut tx) = mic(8 * BLOCK);
    send(&mut h, RenderCommand::SetMicInput(Some(Box::new(m))));
    send(&mut h, RenderCommand::SetMicOn(true));
    let mut heard = 0.0f32;
    for _ in 0..16 {
        sing(&mut tx, BLOCK);
        heard = heard.max(peak(&run(&mut r, BLOCK)));
    }
    assert!(heard > 0.3, "{heard}");
    assert_eq!(h.telemetry.mic_underruns(), 0);
}

#[test]
fn r48_a_late_input_gives_silence_and_counts() {
    let (mut r, mut h) = render();
    let (m, mut tx) = mic(8 * BLOCK);
    send(&mut h, RenderCommand::SetMicInput(Some(Box::new(m))));
    send(&mut h, RenderCommand::SetMicOn(true));
    sing(&mut tx, 8 * BLOCK);
    let _ = run(&mut r, 8 * BLOCK);
    // Nothing more arrives.
    let _ = run(&mut r, 4 * BLOCK);
    assert!(h.telemetry.mic_underruns() > 0);
}

#[test]
fn r48_a_replaced_input_leaves_through_the_garbage_queue() {
    let (mut r, mut h) = render();
    let (m, _tx) = mic(64);
    send(&mut h, RenderCommand::SetMicInput(Some(Box::new(m))));
    let _ = run(&mut r, BLOCK);
    send(&mut h, RenderCommand::SetMicInput(None));
    let _ = run(&mut r, BLOCK);
    assert!(std::iter::from_fn(|| h.garbage.pop().ok()).any(|g| matches!(g, Garbage::Mic(_))));
}

mod conductor {
    use std::sync::{Arc, Mutex};

    use fk_engine::conductor::Command;
    use fk_engine::loader::LoadError;
    use fk_engine::mic::{MicDevice, MicStream};
    use fk_model::config::Config;
    use fk_model::control::ControlAction;

    use crate::conductor::Rig;
    use crate::support::{BLOCK, peak, run};

    #[derive(Default)]
    struct World {
        opens: Vec<(String, u32)>,
        queue: Option<rtrb::Producer<f32>>,
        refuse: Option<String>,
        lost: bool,
    }

    struct FakeMic(Arc<Mutex<World>>);
    struct FakeStream(Arc<Mutex<World>>);
    impl MicStream for FakeStream {
        fn lost(&self) -> bool {
            self.0.lock().unwrap_or_else(|e| e.into_inner()).lost
        }
    }

    impl MicDevice for FakeMic {
        fn open(
            &mut self,
            _host: Option<&str>,
            device: &str,
            rate: u32,
            _mix: bool,
            queue: rtrb::Producer<f32>,
        ) -> Result<Box<dyn MicStream>, String> {
            let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(why) = w.refuse.clone() {
                return Err(why);
            }
            w.opens.push((device.to_owned(), rate));
            w.queue = Some(queue);
            w.lost = false;
            Ok(Box::new(FakeStream(Arc::clone(&self.0))))
        }
    }

    fn rig(device: Option<&str>) -> (Rig, Arc<Mutex<World>>) {
        let mut cfg = Config::default();
        cfg.mic.device = device.map(str::to_owned);
        cfg.mic.reverb_send = 0;
        let world = Arc::new(Mutex::new(World::default()));
        let mut rig = Rig::new(cfg);
        rig.c.attach_mic(Box::new(FakeMic(Arc::clone(&world))));
        (rig, world)
    }

    fn sing(world: &Arc<Mutex<World>>, n: usize) {
        let mut w = world.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(q) = &mut w.queue {
            for i in 0..n {
                let _ = q.push(0.5 * (i as f32 * 0.05).sin());
            }
        }
    }

    #[test]
    fn r50_the_mic_opens_muted_and_the_action_switches_it() {
        let (mut rig, world) = rig(Some("Headset"));
        rig.tick(10);
        assert_eq!(
            world.lock().unwrap_or_else(|e| e.into_inner()).opens,
            vec![("Headset".to_owned(), 48_000)]
        );
        assert!(!rig.snap().mic_on);
        let mut heard = 0.0f32;
        for _ in 0..40 {
            sing(&world, BLOCK);
            heard = heard.max(peak(&run(&mut rig.r, BLOCK)));
        }
        assert_eq!(heard, 0.0);
        rig.send(Command::Control(ControlAction::Mic));
        rig.tick(10);
        assert!(rig.snap().mic_on);
        for _ in 0..40 {
            sing(&world, BLOCK);
            heard = heard.max(peak(&run(&mut rig.r, BLOCK)));
        }
        assert!(heard > 0.1, "{heard}");
    }

    #[test]
    fn r48_a_refused_mic_shows_why() {
        let (mut rig, world) = rig(None);
        world.lock().unwrap_or_else(|e| e.into_inner()).refuse =
            Some("the input cannot record at 48000 Hz".to_owned());
        rig.tick(10);
        let mut cfg = rig.snap().config.as_ref().clone();
        cfg.mic.device = Some("Headset".to_owned());
        rig.send(Command::SetConfig(Box::new(cfg)));
        rig.tick(10);
        rig.tick(10);
        assert!(
            rig.snap()
                .messages
                .iter()
                .any(|n| matches!(&n.error, LoadError::MicFailed(why) if why.contains("48000")))
        );
    }

    #[test]
    fn r50_the_mic_switch_does_nothing_without_a_microphone() {
        let (mut rig, _world) = rig(None);
        rig.tick(10);
        rig.send(Command::Control(ControlAction::Mic));
        rig.tick(10);
        assert!(!rig.snap().mic_on);
    }

    #[test]
    fn r50_another_device_comes_in_muted() {
        let (mut rig, world) = rig(Some("Headset"));
        rig.tick(10);
        rig.send(Command::Control(ControlAction::Mic));
        rig.tick(10);
        assert!(rig.snap().mic_on);
        let mut cfg = rig.snap().config.as_ref().clone();
        cfg.mic.device = Some("Stage".to_owned());
        rig.send(Command::SetConfig(Box::new(cfg)));
        rig.tick(10);
        rig.tick(10);
        assert_eq!(
            world.lock().unwrap_or_else(|e| e.into_inner()).opens.len(),
            2
        );
        assert!(!rig.snap().mic_on);
    }

    #[test]
    fn r50_a_microphone_plugged_back_in_comes_in_muted() {
        let (mut rig, world) = rig(Some("Headset"));
        rig.tick(10);
        rig.send(Command::Control(ControlAction::Mic));
        rig.tick(10);
        world.lock().unwrap_or_else(|e| e.into_inner()).lost = true;
        rig.tick(10);
        rig.tick(4000);
        assert!(world.lock().unwrap_or_else(|e| e.into_inner()).opens.len() >= 2);
        assert!(!rig.snap().mic_on);
    }
}

#[test]
fn r48_input_in_bursts_larger_than_a_quarter_of_the_queue_plays_through() {
    let (mut r, mut h) = render();
    let (m, mut tx) = mic(8 * BLOCK);
    send(&mut h, RenderCommand::SetMicInput(Some(Box::new(m))));
    send(&mut h, RenderCommand::SetMicOn(true));
    for pass in 0..300 {
        // The device delivers seven blocks every seventh pass.
        if pass % 7 == 0 {
            sing(&mut tx, 7 * BLOCK);
        }
        let _ = run(&mut r, BLOCK);
    }
    assert_eq!(h.telemetry.mic_underruns(), 0);
}

#[test]
fn r50_the_voice_chain_runs_without_allocating() {
    use fk_model::config::{MicCompressor, MicConfig, MicEcho};
    let (mut r, mut h) = render();
    let (m, mut tx) = mic(8 * BLOCK);
    send(&mut h, RenderCommand::SetMicInput(Some(Box::new(m))));
    send(&mut h, RenderCommand::SetMicOn(true));
    let cfg = MicConfig {
        low_cut_hz: Some(120),
        compressor: Some(MicCompressor::default()),
        echo: Some(MicEcho::default()),
        ..MicConfig::default()
    };
    send(
        &mut h,
        RenderCommand::SetVoice(fk_synth::fx::VoiceSettings::from(&cfg)),
    );
    let mut buf = vec![0.0f32; BLOCK * 2];
    for pass in 0..40 {
        if pass < 20 {
            sing(&mut tx, BLOCK);
        }
        assert_no_alloc::assert_no_alloc(|| r.process(&mut buf, BLOCK, 2));
    }
    assert!(h.telemetry.mic_underruns() > 0);
}

#[test]
fn r50_switching_the_voice_on_again_brings_back_no_old_repeats() {
    use fk_model::config::{MicConfig, MicEcho};
    let (mut r, mut h) = render();
    let (m, mut tx) = mic(8 * BLOCK);
    send(&mut h, RenderCommand::SetMicInput(Some(Box::new(m))));
    let cfg = MicConfig {
        echo: Some(MicEcho {
            time_ms: 500,
            feedback: 0.8,
            mix: 1.0,
        }),
        reverb_send: 0,
        ..MicConfig::default()
    };
    send(
        &mut h,
        RenderCommand::SetVoice(fk_synth::fx::VoiceSettings::from(&cfg)),
    );
    send(&mut h, RenderCommand::SetMicOn(true));
    for _ in 0..8 {
        sing(&mut tx, BLOCK);
        let _ = run(&mut r, BLOCK);
    }
    send(&mut h, RenderCommand::SetMicOn(false));
    // Silence reaches the input while the voice is off.
    for _ in 0..20 {
        for _ in 0..BLOCK {
            let _ = tx.push(0.0);
        }
        let _ = run(&mut r, BLOCK);
    }
    send(&mut h, RenderCommand::SetMicOn(true));
    let mut heard = 0.0f32;
    for _ in 0..200 {
        for _ in 0..BLOCK {
            let _ = tx.push(0.0);
        }
        heard = heard.max(peak(&run(&mut r, BLOCK)));
    }
    assert!(heard < 1e-3, "{heard}");
}

#[test]
fn r48_a_queue_that_keeps_more_than_it_needs_is_trimmed() {
    let (mut r, mut h) = render();
    let (m, mut tx) = mic(16 * BLOCK);
    send(&mut h, RenderCommand::SetMicInput(Some(Box::new(m))));
    send(&mut h, RenderCommand::SetMicOn(true));
    sing(&mut tx, 14 * BLOCK);
    for _ in 0..100 {
        sing(&mut tx, BLOCK);
        let _ = run(&mut r, BLOCK);
    }
    // At most a few blocks are left waiting.
    assert!(tx.slots() >= 12 * BLOCK, "{}", tx.slots());
    assert_eq!(h.telemetry.mic_underruns(), 0);
}
