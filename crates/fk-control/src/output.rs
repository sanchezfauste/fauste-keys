//! MIDI output (Phase 6 design §6.2, R44–R47): sends what the render
//! routes out, and the echoed keyboard input, to one output port.
//!
//! The render only pushes into a preallocated queue; [`MidiOut`] drains it
//! on its own thread, opens the chosen port, rescans for hot-plug and
//! silences a port it lets go of.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use arc_swap::ArcSwap;
use crossbeam_channel::Receiver;
use fk_midi::MidiMessage;

use crate::ports::PortId;

/// An open output port; dropping it closes the port.
pub trait OutConnection: Send {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String>;
}

/// The system's MIDI outputs (midir in the app, a fake in tests).
pub trait MidiOutSystem: Send {
    fn ports(&mut self) -> Vec<PortId>;
    fn open(&mut self, port: &PortId) -> Result<Box<dyn OutConnection>, String>;
}

/// The handle other threads keep: the port to use, the ports seen, stop.
#[derive(Clone)]
pub struct MidiOutControl {
    wanted: Arc<ArcSwap<Option<String>>>,
    listed: Arc<ArcSwap<Vec<String>>>,
    stop: Arc<AtomicBool>,
}

impl MidiOutControl {
    /// The port to send to; `None` sends nowhere.
    pub fn set_port(&self, port: Option<String>) {
        if **self.wanted.load() != port {
            self.wanted.store(Arc::new(port));
        }
    }

    /// The output ports seen at the last rescan, sorted.
    pub fn ports(&self) -> Vec<String> {
        (**self.listed.load()).clone()
    }

    /// Ends the thread started by [`MidiOut::spawn`].
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }
}

pub struct MidiOut {
    system: Box<dyn MidiOutSystem>,
    render: rtrb::Consumer<MidiMessage>,
    echo: Receiver<MidiMessage>,
    control: MidiOutControl,
    rescan: Duration,
    last: Option<Instant>,
    open: Option<(PortId, Box<dyn OutConnection>)>,
    /// The port whose open failure was already logged.
    failed: Option<String>,
    /// The chosen port as last followed.
    following: Option<String>,
}

/// What a port that is let go of receives: all notes off and the sustain
/// pedal up on every channel (R46).
fn silence(conn: &mut dyn OutConnection) {
    for ch in 0..16u8 {
        for cc in [123u8, 64] {
            let _ = conn.send(&[0xB0 | ch, cc, 0]);
        }
    }
}

impl MidiOut {
    pub fn new(
        system: Box<dyn MidiOutSystem>,
        render: rtrb::Consumer<MidiMessage>,
        echo: Receiver<MidiMessage>,
        rescan: Duration,
    ) -> MidiOut {
        MidiOut {
            system,
            render,
            echo,
            control: MidiOutControl {
                wanted: Arc::new(ArcSwap::from_pointee(None)),
                listed: Arc::new(ArcSwap::from_pointee(Vec::new())),
                stop: Arc::new(AtomicBool::new(false)),
            },
            rescan,
            last: None,
            open: None,
            failed: None,
            following: None,
        }
    }

    pub fn control(&self) -> MidiOutControl {
        self.control.clone()
    }

    /// Follows the chosen port (at once on a change, else at the rescan
    /// interval), then sends everything queued.
    pub fn step(&mut self, now: Instant) {
        let wanted = (**self.control.wanted.load()).clone();
        let changed = wanted != self.following;
        if changed {
            self.following.clone_from(&wanted);
            if let Some((port, mut conn)) = self.open.take() {
                silence(conn.as_mut());
                tracing::info!("MIDI output {:?} closed", port.name);
            }
        }
        let due = self
            .last
            .is_none_or(|t| now.duration_since(t) >= self.rescan);
        if due || changed {
            self.scan(now, wanted.as_deref());
        }
        while let Ok(msg) = self.render.pop() {
            self.send(&msg);
        }
        while let Ok(msg) = self.echo.try_recv() {
            self.send(&msg);
        }
    }

    fn scan(&mut self, now: Instant, wanted: Option<&str>) {
        self.last = Some(now);
        let present = self.system.ports();
        let mut names: Vec<String> = present.iter().map(|p| p.name.clone()).collect();
        names.sort();
        names.dedup();
        if **self.control.listed.load() != names {
            self.control.listed.store(Arc::new(names));
        }
        if let Some((port, _)) = &self.open
            && !present.contains(port)
        {
            tracing::info!("MIDI output {:?} disconnected", port.name);
            self.open = None;
        }
        let Some(name) = wanted else {
            return;
        };
        if self.open.is_some() {
            return;
        }
        let Some(port) = present.into_iter().find(|p| p.name == name) else {
            return;
        };
        match self.system.open(&port) {
            Ok(mut conn) => {
                tracing::info!("MIDI output {name:?} connected");
                // Notes left on the module while the port was away end.
                silence(conn.as_mut());
                self.failed = None;
                self.open = Some((port, conn));
            }
            Err(e) => {
                if self.failed.as_deref() != Some(name) {
                    tracing::warn!("cannot open MIDI output {name:?}: {e}");
                    self.failed = Some(name.to_owned());
                }
            }
        }
    }

    fn send(&mut self, msg: &MidiMessage) {
        let Some((_, conn)) = &mut self.open else {
            return;
        };
        let (bytes, n) = msg.to_bytes();
        if let Err(e) = conn.send(bytes.get(..n).unwrap_or(&bytes)) {
            // The device went away: the next rescan finds it again.
            tracing::warn!("MIDI output lost: {e}");
            self.open = None;
        }
    }

    /// Runs [`MidiOut::step`] every `wake` on its own thread until
    /// [`MidiOutControl::stop`]; the port is silenced on the way out.
    pub fn spawn(mut self, wake: Duration) -> std::io::Result<JoinHandle<()>> {
        std::thread::Builder::new()
            .name("fk-midi-out".to_owned())
            .spawn(move || {
                while !self.control.stop.load(Ordering::Acquire) {
                    self.step(Instant::now());
                    std::thread::sleep(wake);
                }
                if let Some((_, mut conn)) = self.open.take() {
                    silence(conn.as_mut());
                }
            })
    }
}
