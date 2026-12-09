//! The port service (spec §4.6, §4.7): opens the configured MIDI input
//! ports, rescans for hot-plug at an interval, and reopens a port that
//! comes back. A port that goes away releases what it held. Runs on the
//! services thread; every method takes the current `Instant`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::Sender;
use fk_model::control::ControlEvent;

use crate::input::InputHub;

/// An open port; dropping it closes the port.
pub trait PortConnection: Send {}

/// A port as the system lists it: the name the user sees, and the
/// system's own identity, which changes when the device is plugged in
/// again where the system tells the two apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortId {
    pub name: String,
    pub id: String,
}

/// The system's MIDI inputs (midir in the app, a fake in tests).
pub trait MidiSystem: Send {
    fn ports(&mut self) -> Vec<PortId>;
    /// Opens `port`, feeding `hub` as port number `number`.
    fn open(
        &mut self,
        port: &PortId,
        number: usize,
        hub: Arc<InputHub>,
    ) -> Result<Box<dyn PortConnection>, String>;
}

pub struct Ports {
    system: Box<dyn MidiSystem>,
    hub: Arc<InputHub>,
    control: Sender<ControlEvent>,
    inputs: Option<Vec<String>>,
    rescan: Duration,
    last: Option<Instant>,
    /// A stable number per port name, for the hub's held-note tables.
    numbers: HashMap<String, usize>,
    open: Vec<(PortId, Box<dyn PortConnection>)>,
    /// Ports whose open failure was already logged.
    failed: HashSet<String>,
}

impl Ports {
    /// `inputs`: the port names to open; `None` opens every port but the
    /// system's pass-through ports.
    pub fn new(
        system: Box<dyn MidiSystem>,
        hub: Arc<InputHub>,
        control: Sender<ControlEvent>,
        inputs: Option<Vec<String>>,
        rescan: Duration,
    ) -> Ports {
        Ports {
            system,
            hub,
            control,
            inputs,
            rescan,
            last: None,
            numbers: HashMap::new(),
            open: Vec::new(),
            failed: HashSet::new(),
        }
    }

    /// Changes which ports to open; the next rescan applies it.
    pub fn set_inputs(&mut self, inputs: Option<Vec<String>>) {
        self.inputs = inputs;
        self.last = None;
    }

    fn wanted(&self, name: &str) -> bool {
        match &self.inputs {
            Some(list) => list.iter().any(|n| n == name),
            None => !name.to_ascii_lowercase().contains("through"),
        }
    }

    fn number(&mut self, name: &str) -> usize {
        let next = self.numbers.len();
        *self.numbers.entry(name.to_owned()).or_insert(next)
    }

    /// Opens what appeared and closes what vanished, at most once per
    /// interval; whether anything changed.
    pub fn rescan(&mut self, now: Instant) -> bool {
        // Releases the render refused at a port loss go out as it drains.
        self.hub.retry_pending();
        if self
            .last
            .is_some_and(|t| now.duration_since(t) < self.rescan)
        {
            return false;
        }
        self.last = Some(now);
        let present = self.system.ports();
        let mut changed = false;
        let mut i = 0;
        while let Some((port, _)) = self.open.get(i) {
            // The same name with another identity is a device that was
            // unplugged and plugged in again: its old connection is dead.
            if present.contains(port) && self.wanted(&port.name) {
                i += 1;
                continue;
            }
            let (PortId { name, .. }, conn) = self.open.remove(i);
            drop(conn);
            let n = self.number(&name);
            self.hub.port_lost(n);
            tracing::info!("MIDI input {name:?} disconnected");
            let _ = self.control.try_send(ControlEvent::PortLost(name));
            changed = true;
        }
        for port in present {
            let name = port.name.clone();
            if !self.wanted(&name) || self.open.iter().any(|(p, _)| p.name == name) {
                continue;
            }
            let n = self.number(&name);
            match self.system.open(&port, n, Arc::clone(&self.hub)) {
                Ok(conn) => {
                    tracing::info!("MIDI input {name:?} connected");
                    self.failed.remove(&name);
                    let _ = self.control.try_send(ControlEvent::PortFound(name.clone()));
                    self.open.push((port, conn));
                    changed = true;
                }
                Err(e) => {
                    if self.failed.insert(name.clone()) {
                        tracing::warn!("cannot open MIDI input {name:?}: {e}");
                    }
                }
            }
        }
        changed
    }

    /// Every port seen or configured, and whether it is open.
    pub fn status(&self) -> Vec<(String, bool)> {
        let mut out: Vec<(String, bool)> = self
            .open
            .iter()
            .map(|(p, _)| (p.name.clone(), true))
            .collect();
        let mut add = |n: &String| {
            if !out.iter().any(|(m, _)| m == n) {
                out.push((n.clone(), false));
            }
        };
        for n in self.numbers.keys() {
            add(n);
        }
        if let Some(list) = &self.inputs {
            for n in list {
                add(n);
            }
        }
        out.sort();
        out
    }
}
