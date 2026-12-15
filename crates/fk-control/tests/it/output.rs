//! MIDI output (Phase 6 design §6.2, R44–R47).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fk_control::output::{MidiOut, MidiOutSystem, OutConnection};
use fk_control::ports::PortId;
use fk_midi::MidiMessage;

#[derive(Default)]
struct World {
    ports: Vec<String>,
    /// What each port received, in order.
    sent: Vec<(String, Vec<u8>)>,
}

struct FakeOut(Arc<Mutex<World>>);
struct FakeConn(Arc<Mutex<World>>, String);

impl OutConnection for FakeConn {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if !w.ports.contains(&self.1) {
            return Err("gone".to_owned());
        }
        w.sent.push((self.1.clone(), bytes.to_vec()));
        Ok(())
    }
}

impl MidiOutSystem for FakeOut {
    fn ports(&mut self) -> Vec<PortId> {
        let w = self.0.lock().unwrap_or_else(|e| e.into_inner());
        w.ports
            .iter()
            .map(|n| PortId {
                name: n.clone(),
                id: n.clone(),
            })
            .collect()
    }

    fn open(&mut self, port: &PortId) -> Result<Box<dyn OutConnection>, String> {
        Ok(Box::new(FakeConn(Arc::clone(&self.0), port.name.clone())))
    }
}

const RESCAN: Duration = Duration::from_millis(500);

struct Rig {
    world: Arc<Mutex<World>>,
    out: MidiOut,
    render: rtrb::Producer<MidiMessage>,
    echo: crossbeam_channel::Sender<MidiMessage>,
    now: Instant,
}

fn rig(ports: &[&str]) -> Rig {
    let world = Arc::new(Mutex::new(World {
        ports: ports.iter().map(|s| (*s).to_owned()).collect(),
        ..World::default()
    }));
    let (render, rx) = rtrb::RingBuffer::new(64);
    let (echo, echo_rx) = crossbeam_channel::bounded(64);
    let out = MidiOut::new(Box::new(FakeOut(Arc::clone(&world))), rx, echo_rx, RESCAN);
    Rig {
        world,
        out,
        render,
        echo,
        now: Instant::now(),
    }
}

impl Rig {
    fn step(&mut self, ms: u64) {
        self.now += Duration::from_millis(ms);
        self.out.step(self.now);
    }

    fn sent(&self) -> Vec<(String, Vec<u8>)> {
        std::mem::take(&mut self.world.lock().unwrap_or_else(|e| e.into_inner()).sent)
    }

    /// What was sent, without the silence a port gets when it opens.
    fn notes(&self) -> Vec<(String, Vec<u8>)> {
        self.sent()
            .into_iter()
            .filter(|(_, b)| !matches!(b[..], [s, 123 | 64, 0] if s & 0xF0 == 0xB0))
            .collect()
    }
}

const NOTE: MidiMessage = MidiMessage::NoteOn {
    ch: 9,
    key: 36,
    vel: 100,
};

#[test]
fn r45_messages_go_to_the_chosen_port() {
    let mut r = rig(&["Module", "Other"]);
    r.out.control().set_port(Some("Module".to_owned()));
    r.step(1);
    assert_eq!(
        r.out.control().ports(),
        vec!["Module".to_owned(), "Other".to_owned()]
    );
    assert!(r.render.push(NOTE).is_ok());
    r.step(1);
    assert_eq!(r.notes(), vec![("Module".to_owned(), vec![0x99, 36, 100])]);
}

#[test]
fn r45_without_a_port_messages_are_let_go() {
    let mut r = rig(&["Module"]);
    for _ in 0..100 {
        let _ = r.render.push(NOTE);
        r.step(1);
    }
    assert!(r.sent().is_empty());
    // The queue never stays full.
    assert_eq!(r.render.slots(), 64);
}

#[test]
fn r46_a_port_change_silences_the_old_port() {
    let mut r = rig(&["A", "B"]);
    r.out.control().set_port(Some("A".to_owned()));
    r.step(1);
    let _ = r.render.push(NOTE);
    r.step(1);
    let _ = r.sent();
    r.out.control().set_port(Some("B".to_owned()));
    r.step(1);
    let sent = r.sent();
    for ch in 0..16u8 {
        assert!(
            sent.contains(&("A".to_owned(), vec![0xB0 | ch, 123, 0])),
            "{ch}"
        );
        assert!(
            sent.contains(&("A".to_owned(), vec![0xB0 | ch, 64, 0])),
            "{ch}"
        );
    }
    let _ = r.render.push(NOTE);
    r.step(1);
    assert_eq!(r.notes(), vec![("B".to_owned(), vec![0x99, 36, 100])]);
}

#[test]
fn r45_a_port_that_comes_back_is_opened_again() {
    let mut r = rig(&[]);
    r.out.control().set_port(Some("Module".to_owned()));
    r.step(1);
    r.world
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ports
        .push("Module".to_owned());
    // Not before the rescan interval.
    r.step(100);
    let _ = r.render.push(NOTE);
    r.step(1);
    assert!(r.notes().is_empty());
    r.step(500);
    let _ = r.render.push(NOTE);
    r.step(1);
    assert_eq!(r.notes(), vec![("Module".to_owned(), vec![0x99, 36, 100])]);
}

#[test]
fn r47_echoed_input_goes_out_too() {
    let mut r = rig(&["Module"]);
    r.out.control().set_port(Some("Module".to_owned()));
    r.step(1);
    let on = MidiMessage::NoteOn {
        ch: 0,
        key: 60,
        vel: 80,
    };
    assert!(r.echo.try_send(on).is_ok());
    r.step(1);
    assert_eq!(r.notes(), vec![("Module".to_owned(), vec![0x90, 60, 80])]);
}

#[test]
fn r46_a_port_opened_again_is_silenced_first() {
    let mut r = rig(&["Module"]);
    r.out.control().set_port(Some("Module".to_owned()));
    r.step(1);
    let _ = r.sent();
    // The cable glitches: a send fails, then the port is back.
    r.world
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ports
        .clear();
    let _ = r.render.push(NOTE);
    r.step(1);
    r.world
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ports
        .push("Module".to_owned());
    r.step(600);
    let sent = r.sent();
    assert!(
        sent.contains(&("Module".to_owned(), vec![0xB0, 123, 0])),
        "{sent:?}"
    );
}
