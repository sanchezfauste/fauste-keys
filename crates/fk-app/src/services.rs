//! The services thread: what may block, kept off the interface and the
//! conductor. It rescans the MIDI ports, saves the configuration when the
//! conductor changed it, applies the switch settings to the input hub,
//! and runs the file dialogs.

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError};
use fk_control::{InputHub, Ports};
use fk_engine::conductor::{Command, ConductorHandle};
use fk_store::{AppPaths, save_config};

use crate::session::{Dialogs, Request, ServiceRequest};

pub(crate) struct Services {
    paths: AppPaths,
    handle: ConductorHandle,
    hub: Arc<InputHub>,
    ports: Ports,
    dialogs: Box<dyn Dialogs>,
    mailbox: Receiver<Request>,
    tick: Duration,
    saved_revision: u64,
    switch: (u8, u8, u16),
    inputs: Option<Vec<String>>,
}

impl Services {
    pub(crate) fn new(
        paths: AppPaths,
        handle: ConductorHandle,
        hub: Arc<InputHub>,
        ports: Ports,
        dialogs: Box<dyn Dialogs>,
        mailbox: Receiver<Request>,
        tick: Duration,
    ) -> Services {
        let snap = handle.snapshot.load_full();
        let c = &snap.config;
        Services {
            switch: (
                c.controls.switch_threshold,
                c.controls.switch_hysteresis,
                c.controls.switch_debounce_ms,
            ),
            inputs: c.midi.inputs.clone(),
            saved_revision: snap.config_revision,
            paths,
            handle,
            hub,
            ports,
            dialogs,
            mailbox,
            tick,
        }
    }

    pub(crate) fn spawn(mut self) -> std::io::Result<JoinHandle<()>> {
        std::thread::Builder::new()
            .name("fk-services".to_owned())
            .spawn(move || {
                loop {
                    match self.mailbox.recv_timeout(self.tick) {
                        Ok(Request::Service(r)) => self.serve(r),
                        Ok(Request::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    self.round(Instant::now());
                }
                self.save();
            })
    }

    fn serve(&mut self, r: ServiceRequest) {
        match r {
            ServiceRequest::OpenStyle => {
                if let Some(path) = self.dialogs.open_style() {
                    self.handle.send(Command::OpenStyle(path));
                }
            }
            ServiceRequest::AddSources => {
                for path in self.dialogs.add_sources() {
                    self.handle.send(Command::AddSource(path));
                }
            }
        }
    }

    fn round(&mut self, now: Instant) {
        if self.ports.rescan(now) {
            self.handle.send(Command::SetPorts(self.ports.status()));
        }
        let snap = self.handle.snapshot.load_full();
        let c = &snap.config;
        let switch = (
            c.controls.switch_threshold,
            c.controls.switch_hysteresis,
            c.controls.switch_debounce_ms,
        );
        if switch != self.switch {
            self.switch = switch;
            self.hub.set_switch(switch.0, switch.1, switch.2);
        }
        if c.midi.inputs != self.inputs {
            self.inputs.clone_from(&c.midi.inputs);
            self.ports.set_inputs(self.inputs.clone());
        }
        self.save();
    }

    /// Saves the configuration if the conductor changed it since.
    fn save(&mut self) {
        let snap = self.handle.snapshot.load_full();
        if snap.config_revision == self.saved_revision {
            return;
        }
        let backups = snap.config.limits.backup_count as usize;
        match save_config(&self.paths.config_file(), &snap.config, backups) {
            Ok(()) => self.saved_revision = snap.config_revision,
            Err(e) => tracing::warn!("cannot save the configuration: {e}"),
        }
    }
}
