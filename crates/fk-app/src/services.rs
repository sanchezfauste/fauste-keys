//! The services thread: what may block, kept off the interface and the
//! conductor. It rescans the MIDI ports, saves the configuration when the
//! conductor changed it, applies the switch settings to the input hub,
//! and runs the file dialogs.

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use std::sync::atomic::{AtomicBool, Ordering};

use arc_swap::ArcSwap;
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use fk_control::{InputHub, Ports};
use fk_engine::conductor::{Command, ConductorHandle};
use fk_library::{LibraryHandle, LibraryRequest};
use fk_store::{AppPaths, save_bank, save_config, save_favourites, save_setlist, save_sound_map};

use crate::session::{AudioList, Dialogs, Request, ServiceRequest};

/// What the services thread is given to work with besides the conductor.
pub(crate) struct ServiceParts {
    pub(crate) dialogs: Box<dyn Dialogs>,
    pub(crate) audio_list: Box<dyn AudioList>,
    pub(crate) library: LibraryHandle,
    pub(crate) favourites: Arc<ArcSwap<Vec<String>>>,
    /// The MIDI output thread's handle and the local echo's queue.
    pub(crate) midi_out: fk_control::output::MidiOutControl,
    pub(crate) echo: Sender<fk_midi::MidiMessage>,
}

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
    saved_banks_revision: u64,
    /// The part mixer's memory revision last saved, and the one that
    /// last failed.
    saved_mixes_revision: u64,
    failed_mixes_revision: Option<u64>,
    /// The same for the panel (R74).
    saved_panel_revision: u64,
    failed_panel_revision: Option<u64>,
    saved_plugins_revision: u64,
    /// Each bank file's revision as last saved (or loaded, 0).
    saved_banks: std::collections::HashMap<String, u64>,
    /// The bank files whose save failed at that revision (logged once).
    failed_banks: std::collections::HashMap<String, u64>,
    saved_setlists_revision: u64,
    /// Each setlist file's revision as last saved (or loaded, 0).
    saved_setlists: std::collections::HashMap<String, u64>,
    failed_setlists: std::collections::HashMap<String, u64>,
    switch: (u8, u8, u16),
    inputs: Option<Vec<String>>,
    library: LibraryHandle,
    favourites: Arc<ArcSwap<Vec<String>>>,
    /// The folders of the last rescan sent; `None` before the first.
    scanned: Option<Vec<String>>,
    midi_out: fk_control::output::MidiOutControl,
    echo: Sender<fk_midi::MidiMessage>,
    echo_on: bool,
    /// The output ports as last told to the conductor.
    out_ports: Option<Vec<String>>,
}

impl Services {
    pub(crate) fn new(
        paths: AppPaths,
        handle: ConductorHandle,
        hub: Arc<InputHub>,
        ports: Ports,
        parts: ServiceParts,
        mailbox: Receiver<Request>,
        tick: Duration,
    ) -> Services {
        let ServiceParts {
            dialogs,
            audio_list,
            library,
            favourites,
            midi_out,
            echo,
        } = parts;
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
            saved_banks_revision: snap.banks_revision,
            saved_mixes_revision: snap.mixes_revision,
            failed_mixes_revision: None,
            saved_panel_revision: snap.panel_revision,
            failed_panel_revision: None,
            saved_plugins_revision: snap.plugins_revision,
            saved_banks: std::collections::HashMap::new(),
            failed_banks: std::collections::HashMap::new(),
            saved_setlists_revision: snap.setlists_revision,
            saved_setlists: std::collections::HashMap::new(),
            failed_setlists: std::collections::HashMap::new(),
            dialogs: spawn_dialogs(dialogs, handle.clone(), Arc::clone(&dialog_open)),
            dialog_open,
            audio_list,
            library,
            favourites,
            scanned: None,
            midi_out,
            echo,
            echo_on: false,
            out_ports: None,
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
                self.save_banks();
                self.save_mixes();
                self.save_panel();
                self.save_setlists();
                self.save_plugins();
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
        if let ServiceRequest::ToggleFavourite(path) = r {
            self.toggle_favourite(path);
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
        self.midi_out.set_port(c.midi_out.port.clone());
        if c.midi.local_echo != self.echo_on {
            self.echo_on = c.midi.local_echo;
            self.hub.set_echo(self.echo_on.then(|| self.echo.clone()));
        }
        let listed = self.midi_out.ports();
        if self.out_ports.as_ref() != Some(&listed)
            && self.handle.send(Command::SetOutPorts(listed.clone()))
        {
            self.out_ports = Some(listed);
        }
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
        // The library follows the folder list, from the first round on.
        let folders = &c.library.folders;
        if self.scanned.as_ref() != Some(folders) {
            let sent = self.library.requests.send(LibraryRequest::Rescan {
                roots: folders.iter().map(std::path::PathBuf::from).collect(),
                limits: fk_library::ScanLimits::from_config(c),
            });
            if sent.is_ok() {
                self.scanned = Some(folders.clone());
            }
        }
        self.save();
        self.save_map();
        self.save_banks();
        self.save_mixes();
        self.save_panel();
        self.save_setlists();
        self.save_plugins();
    }

    /// Saves the part mixer's memory when the conductor publishes it (its
    /// faders rested, or the app is quitting with one still moving); a
    /// failure is retried next round, logged once per revision.
    fn save_mixes(&mut self) {
        let snap = self.handle.snapshot.load_full();
        if snap.mixes_revision == self.saved_mixes_revision {
            return;
        }
        let backups = snap.config.limits.backup_count as usize;
        match fk_store::save_mixes(&self.paths.mixes_file(), &snap.mixes, backups) {
            Ok(()) => {
                self.saved_mixes_revision = snap.mixes_revision;
            }
            Err(e) => {
                if self.failed_mixes_revision.replace(snap.mixes_revision)
                    != Some(snap.mixes_revision)
                {
                    tracing::warn!("cannot save the part mixes: {e}");
                }
            }
        }
    }

    /// Saves the panel when the conductor publishes it (it rested, or the
    /// app is quitting), as the mixes are.
    fn save_panel(&mut self) {
        let snap = self.handle.snapshot.load_full();
        if snap.panel_revision == self.saved_panel_revision {
            return;
        }
        let backups = snap.config.limits.backup_count as usize;
        match fk_store::save_panel(&self.paths.panel_file(), &snap.panel, backups) {
            Ok(()) => self.saved_panel_revision = snap.panel_revision,
            Err(e) => {
                if self.failed_panel_revision.replace(snap.panel_revision)
                    != Some(snap.panel_revision)
                {
                    tracing::warn!("cannot save the panel: {e}");
                }
            }
        }
    }

    /// Keeps the plugin list when a scan changed it.
    fn save_plugins(&mut self) {
        let snap = self.handle.snapshot.load_full();
        if snap.plugins_revision == self.saved_plugins_revision {
            return;
        }
        self.saved_plugins_revision = snap.plugins_revision;
        if let Err(e) = fk_engine::plugins::write_list(&self.paths.plugins_file(), &snap.plugins) {
            tracing::warn!("cannot keep the plugin list: {e}");
        }
    }

    /// Adds `path` to the favourites or takes it out, publishes the list
    /// and saves it.
    fn toggle_favourite(&mut self, path: String) {
        let mut list = Vec::clone(&self.favourites.load());
        match list.iter().position(|p| *p == path) {
            Some(i) => {
                list.remove(i);
            }
            None => list.push(path),
        }
        let backups = self.handle.snapshot.load().config.limits.backup_count as usize;
        if let Err(e) = save_favourites(&self.paths.favourites_file(), &list, backups) {
            tracing::warn!("cannot save the favourites: {e}");
        }
        self.favourites.store(Arc::new(list));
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

    /// Saves the registration banks that changed since their last save;
    /// one that fails is retried next round, logged once per revision.
    fn save_banks(&mut self) {
        let snap = self.handle.snapshot.load_full();
        if snap.banks_revision == self.saved_banks_revision {
            return;
        }
        let backups = snap.config.limits.backup_count as usize;
        let dir = self.paths.registrations_dir();
        let mut all_saved = true;
        for b in snap.banks.iter() {
            let saved = self.saved_banks.get(&b.file).copied().unwrap_or(0);
            if b.revision == saved {
                continue;
            }
            match save_bank(&dir, b, backups) {
                Ok(()) => {
                    self.saved_banks.insert(b.file.clone(), b.revision);
                }
                Err(e) => {
                    all_saved = false;
                    if self.failed_banks.insert(b.file.clone(), b.revision) != Some(b.revision) {
                        tracing::warn!("cannot save the registration bank {}: {e}", b.name);
                    }
                }
            }
        }
        if all_saved {
            self.saved_banks_revision = snap.banks_revision;
        }
    }

    /// Saves the setlists that changed since their last save, like the
    /// banks.
    fn save_setlists(&mut self) {
        let snap = self.handle.snapshot.load_full();
        if snap.setlists_revision == self.saved_setlists_revision {
            return;
        }
        let backups = snap.config.limits.backup_count as usize;
        let dir = self.paths.setlists_dir();
        let mut all_saved = true;
        for l in snap.setlists.iter() {
            let saved = self.saved_setlists.get(&l.file).copied().unwrap_or(0);
            if l.revision == saved {
                continue;
            }
            match save_setlist(&dir, l, backups) {
                Ok(()) => {
                    self.saved_setlists.insert(l.file.clone(), l.revision);
                }
                Err(e) => {
                    all_saved = false;
                    if self.failed_setlists.insert(l.file.clone(), l.revision) != Some(l.revision) {
                        tracing::warn!("cannot save the setlist {}: {e}", l.name);
                    }
                }
            }
        }
        if all_saved {
            self.saved_setlists_revision = snap.setlists_revision;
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
                    ServiceRequest::OpenSong => dialogs
                        .open_song()
                        .map(Command::OpenSong)
                        .into_iter()
                        .collect(),
                    ServiceRequest::ListAudioDevices | ServiceRequest::ToggleFavourite(_) => {
                        Vec::new()
                    }
                    ServiceRequest::PickPad(pad) => dialogs
                        .open_song()
                        .map(|p| Command::SetPadFile { pad, file: Some(p) })
                        .into_iter()
                        .collect(),
                    ServiceRequest::AddLibraryFolder => dialogs
                        .pick_folder()
                        .map(Command::AddLibraryFolder)
                        .into_iter()
                        .collect(),
                    ServiceRequest::AddPluginFolder => dialogs
                        .pick_folder()
                        .map(Command::AddPluginFolder)
                        .into_iter()
                        .collect(),
                    ServiceRequest::EditorSaveAs(name) => dialogs
                        .save_style(&name)
                        .map(Command::EditorSave)
                        .into_iter()
                        .collect(),
                    ServiceRequest::EditorOpenSource => dialogs
                        .open_style()
                        .map(Command::EditorOpenSource)
                        .into_iter()
                        .collect(),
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
