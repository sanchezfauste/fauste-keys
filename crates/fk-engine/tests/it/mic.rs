//! The microphone in the render (Phase 6 design §6.3, R48–R50).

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
    }

    struct FakeMic(Arc<Mutex<World>>);
    struct FakeStream;
    impl MicStream for FakeStream {
        fn lost(&self) -> bool {
            false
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
            Ok(Box::new(FakeStream))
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
}
