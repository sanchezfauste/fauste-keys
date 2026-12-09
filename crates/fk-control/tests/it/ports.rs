use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arc_swap::ArcSwap;
use crossbeam_channel::Receiver;
use fk_control::ports::{MidiSystem, PortConnection, PortId, Ports};
use fk_control::{InputHub, Sink};
use fk_midi::MidiMessage;
use fk_model::control::ControlEvent;

#[derive(Default)]
struct World {
    ports: Vec<String>,
    /// The system's identity of a port, when not its name: a device
    /// plugged in again gets a new one.
    ids: Vec<(String, String)>,
    refuse: Vec<String>,
    /// Open connections, by name.
    open: Vec<String>,
    opens: usize,
}

struct FakeSystem(Arc<Mutex<World>>);

struct FakeConnection(Arc<Mutex<World>>, String);

impl PortConnection for FakeConnection {}

impl Drop for FakeConnection {
    fn drop(&mut self) {
        let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner());
        w.open.retain(|n| *n != self.1);
    }
}

impl MidiSystem for FakeSystem {
    fn ports(&mut self) -> Vec<PortId> {
        let w = self.0.lock().unwrap_or_else(|e| e.into_inner());
        w.ports
            .iter()
            .map(|name| PortId {
                name: name.clone(),
                id: w
                    .ids
                    .iter()
                    .find(|(n, _)| n == name)
                    .map_or_else(|| name.clone(), |(_, id)| id.clone()),
            })
            .collect()
    }
    fn open(
        &mut self,
        port: &PortId,
        _number: usize,
        _hub: Arc<InputHub>,
    ) -> Result<Box<dyn PortConnection>, String> {
        let name = port.name.as_str();
        let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if w.refuse.iter().any(|n| n == name) {
            return Err("busy".into());
        }
        w.opens += 1;
        w.open.push(name.to_owned());
        Ok(Box::new(FakeConnection(
            Arc::clone(&self.0),
            name.to_owned(),
        )))
    }
}

struct Rig {
    world: Arc<Mutex<World>>,
    ports: Ports,
    hub: Arc<InputHub>,
    got: Arc<Mutex<Vec<MidiMessage>>>,
    events: Receiver<ControlEvent>,
    now: Instant,
}

fn rig(names: &[&str], inputs: Option<Vec<String>>) -> Rig {
    let world = Arc::new(Mutex::new(World {
        ports: names.iter().map(|n| n.to_string()).collect(),
        ..World::default()
    }));
    let got = Arc::new(Mutex::new(Vec::new()));
    let g = Arc::clone(&got);
    let sink: Sink = Box::new(move |m, _| {
        g.lock().unwrap_or_else(|e| e.into_inner()).push(m);
        true
    });
    let (tx, events) = crossbeam_channel::bounded(64);
    let hub = Arc::new(InputHub::new(
        sink,
        tx.clone(),
        Arc::new(ArcSwap::from_pointee(Vec::new())),
        Arc::new(AtomicBool::new(false)),
        64,
        8,
        40,
    ));
    let ports = Ports::new(
        Box::new(FakeSystem(Arc::clone(&world))),
        Arc::clone(&hub),
        tx,
        inputs,
        Duration::from_millis(2000),
    );
    Rig {
        world,
        ports,
        hub,
        got,
        events,
        now: Instant::now(),
    }
}

impl Rig {
    fn open(&self) -> Vec<String> {
        let mut v = self
            .world
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .open
            .clone();
        v.sort();
        v
    }
    fn rescan_after(&mut self, ms: u64) -> bool {
        self.now += Duration::from_millis(ms);
        self.ports.rescan(self.now)
    }
}

#[test]
fn opens_every_port_but_through_ports() {
    let mut r = rig(&["Midi Through Port-0", "Piano", "Pads"], None);
    assert!(r.rescan_after(0));
    assert_eq!(r.open(), vec!["Pads".to_string(), "Piano".to_string()]);
    let found: Vec<ControlEvent> = r.events.try_iter().collect();
    assert_eq!(found.len(), 2);
    assert!(found.contains(&ControlEvent::PortFound("Piano".into())));
    let mut status = r.ports.status();
    status.sort();
    assert_eq!(
        status,
        vec![("Pads".to_string(), true), ("Piano".to_string(), true)]
    );
}

#[test]
fn honours_the_configured_list() {
    let mut r = rig(
        &["Piano", "Pads"],
        Some(vec!["Piano".into(), "Gone".into()]),
    );
    r.rescan_after(0);
    assert_eq!(r.open(), vec!["Piano".to_string()]);
    // A configured port that is not there shows as disconnected.
    assert!(r.ports.status().contains(&("Gone".to_string(), false)));
}

#[test]
fn a_vanished_port_is_lost_and_reopens_on_return() {
    let mut r = rig(&["Piano"], None);
    r.rescan_after(0);
    let _ = r.events.try_iter().count();
    // A held key on the piano.
    r.hub.receive(0, &[0x90, 60, 100], 1);
    r.world
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ports
        .clear();
    assert!(r.rescan_after(2000));
    assert!(r.open().is_empty());
    assert_eq!(
        r.events.try_iter().collect::<Vec<_>>(),
        vec![ControlEvent::PortLost("Piano".into())]
    );
    assert!(
        r.got
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&MidiMessage::NoteOff {
                ch: 0,
                key: 60,
                vel: 0
            })
    );
    assert_eq!(r.ports.status(), vec![("Piano".to_string(), false)]);
    r.world.lock().unwrap_or_else(|e| e.into_inner()).ports = vec!["Piano".into()];
    assert!(r.rescan_after(2000));
    assert_eq!(r.open(), vec!["Piano".to_string()]);
    assert_eq!(
        r.events.try_iter().collect::<Vec<_>>(),
        vec![ControlEvent::PortFound("Piano".into())]
    );
    assert_eq!(r.world.lock().unwrap_or_else(|e| e.into_inner()).opens, 2);
}

#[test]
fn rescan_waits_for_its_interval() {
    let mut r = rig(&["Piano"], None);
    r.world.lock().unwrap_or_else(|e| e.into_inner()).refuse = vec!["Piano".into()];
    r.rescan_after(0);
    assert!(r.open().is_empty());
    r.world
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .refuse
        .clear();
    assert!(!r.rescan_after(1000));
    assert!(r.open().is_empty());
    assert!(r.rescan_after(1000));
    assert_eq!(r.open(), vec!["Piano".to_string()]);
}

#[test]
fn a_port_plugged_in_again_between_rescans_is_reopened() {
    let mut r = rig(&["Piano"], None);
    r.world.lock().unwrap_or_else(|e| e.into_inner()).ids = vec![("Piano".into(), "1".into())];
    r.rescan_after(0);
    let _ = r.events.try_iter().count();
    r.hub.receive(0, &[0x90, 60, 100], 1);
    // Unplugged and plugged in again before the next rescan.
    r.world.lock().unwrap_or_else(|e| e.into_inner()).ids = vec![("Piano".into(), "2".into())];
    assert!(r.rescan_after(2000));
    assert_eq!(
        r.events.try_iter().collect::<Vec<_>>(),
        vec![
            ControlEvent::PortLost("Piano".into()),
            ControlEvent::PortFound("Piano".into())
        ]
    );
    assert!(
        r.got
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&MidiMessage::NoteOff {
                ch: 0,
                key: 60,
                vel: 0
            })
    );
    assert_eq!(r.world.lock().unwrap_or_else(|e| e.into_inner()).opens, 2);
    assert_eq!(r.open(), vec!["Piano".to_string()]);
}
