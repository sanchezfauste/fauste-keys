//! The services thread: what may block, kept off the interface and the
//! conductor. It rescans the MIDI ports, saves the configuration when the
//! conductor changed it, applies the switch settings to the input hub,
//! and runs the file dialogs.

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use std::sync::atomic::{AtomicBool, Ordering};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use fk_control::{InputHub, Ports};
use fk_engine::conductor::{Command, ConductorHandle};
use fk_store::{AppPaths, save_config, save_sound_map};

use crate::session::{AudioList, Dialogs, Request, ServiceRequest};

pub(crate) struct Services {
    paths: AppPaths,
    handle: ConductorHandle,
    hub: Arc<InputHub>,
    ports: Ports,
    dialogs: Sender<ServiceRequest>,
    dialog_open: Arc<AtomicBool>,
    audio_list: Box<dyn AudioList>,
    mailbox: Receiver<Request>,
    tick: Duration,
    saved_revision: u64,
    saved_map_revision: u64,
    /// The revisions whose save failed and was logged: a failing save is
    /// retried each round but logged once.
    failed_revision: Option<u64>,
    failed_map_revision: Option<u64>,
    switch: (u8, u8, u16),
    inputs: Option<Vec<String>>,
}

impl Services {
    pub(crate) fn new(
        paths: AppPaths,
        handle: ConductorHandle,
        hub: Arc<InputHub>,
        ports: Ports,
        (dialogs, audio_list): (Box<dyn Dialogs>, Box<dyn AudioList>),
        mailbox: Receiver<Request>,
        tick: Duration,
    ) -> Services {
        let snap = handle.snapshot.load_full();
        let c = &snap.config;
        let dialog_open = Arc::new(AtomicBool::new(false));
        Services {
            switch: (
                c.controls.switch_threshold,
                c.controls.switch_hysteresis,
                c.controls.switch_debounce_ms,
            ),
            inputs: c.midi.inputs.clone(),
            saved_revision: snap.config_revision,
            saved_map_revision: snap.sound_map_revision,
            failed_revision: None,
            failed_map_revision: None,
            dialogs: spawn_dialogs(dialogs, handle.clone(), Arc::clone(&dialog_open)),
            dialog_open,
            audio_list,
            paths,
            handle,
            hub,
            ports,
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
                self.save_map();
            })
    }

    /// Hands a dialog to the dialog thread; a request while one is open
    /// is dropped (the user is already answering one).
    fn serve(&mut self, r: ServiceRequest) {
        if r == ServiceRequest::ListAudioDevices {
            let hosts = self.audio_list.list();
            if !self.handle.send(Command::SetAudioDevices(hosts)) {
                tracing::warn!("the conductor refused the audio device list");
            }
            return;
        }
        if self.dialog_open.swap(true, Ordering::AcqRel) {
            return;
        }
        if self.dialogs.send(r).is_err() {
            self.dialog_open.store(false, Ordering::Release);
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
        self.save_map();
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
            Err(e) => {
                if self.failed_revision.replace(snap.config_revision) != Some(snap.config_revision)
                {
                    tracing::warn!("cannot save the configuration: {e}");
                }
            }
        }
    }

    /// Saves the sound map if it was edited since.
    fn save_map(&mut self) {
        let snap = self.handle.snapshot.load_full();
        if snap.sound_map_revision == self.saved_map_revision {
            return;
        }
        let backups = snap.config.limits.backup_count as usize;
        match save_sound_map(&self.paths.sound_map_file(), &snap.sound_map, backups) {
            Ok(()) => self.saved_map_revision = snap.sound_map_revision,
            Err(e) => {
                if self.failed_map_revision.replace(snap.sound_map_revision)
                    != Some(snap.sound_map_revision)
                {
                    tracing::warn!("cannot save the sound map: {e}");
                }
            }
        }
    }
}

/// The thread the native dialogs run on. A dialog blocks until the user
/// answers it, so neither the services thread nor quitting waits for one:
/// this thread is never joined, and ends after its dialog once the
/// services thread is gone.
fn spawn_dialogs(
    mut dialogs: Box<dyn Dialogs>,
    handle: ConductorHandle,
    open: Arc<AtomicBool>,
) -> Sender<ServiceRequest> {
    let (tx, rx) = crossbeam_channel::unbounded::<ServiceRequest>();
    let spawned = std::thread::Builder::new()
        .name("fk-dialogs".to_owned())
        .spawn(move || {
            while let Ok(r) = rx.recv() {
                let commands: Vec<Command> = match r {
                    ServiceRequest::OpenStyle => dialogs
                        .open_style()
                        .map(Command::OpenStyle)
                        .into_iter()
                        .collect(),
                    ServiceRequest::ListAudioDevices => Vec::new(),
                    ServiceRequest::AddSources => dialogs
                        .add_sources()
                        .into_iter()
                        .map(Command::AddSource)
                        .collect(),
                };
                for cmd in commands {
                    if !handle.send(cmd) {
                        tracing::warn!("the conductor refused a file chosen in a dialog");
                    }
                }
                open.store(false, Ordering::Release);
            }
        });
    if let Err(e) = spawned {
        tracing::error!("cannot start the dialog thread: {e}");
    }
    tx
}
