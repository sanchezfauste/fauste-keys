//! The running session (spec §2.2): the saved state, the render on the
//! audio device, the conductor, the loader, MIDI input and the services
//! thread. Nothing plays when it starts (rule 10).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use arc_swap::ArcSwap;
use crossbeam_channel::Sender;
use fk_control::{InputHub, MidiSystem, Ports, Sink};
use fk_engine::audio::{AudioOut, AudioTiming, ClockMode, Device};
use fk_engine::conductor::{Command, Conductor, ConductorHandle};
use fk_engine::loader::{LoadError, Loader};
use fk_engine::snapshot::Notice;
use fk_engine::{InputEvent, Render, RenderSettings};
use fk_library::{LibraryHandle, LibraryRequest, LibraryView, spawn_library};
use fk_model::config::Limits;
use fk_store::{
    AppPaths, LoadedConfig, load_banks, load_config, load_favourites, load_setlists, load_sound_map,
};

use crate::services::{ServiceParts, Services};

/// File dialogs; they block, so they run on the services thread.
pub trait Dialogs: Send {
    /// A style file to open.
    fn open_style(&mut self) -> Option<PathBuf>;
    /// A MIDI song to open.
    fn open_song(&mut self) -> Option<PathBuf>;
    /// Sound files to add as sources.
    fn add_sources(&mut self) -> Vec<PathBuf>;
    /// A folder to add to the style library.
    fn pick_folder(&mut self) -> Option<PathBuf>;
    /// Where to save an edited style, offered as `name`.
    fn save_style(&mut self, name: &str) -> Option<PathBuf>;
}

/// What the interface asks of the services thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServiceRequest {
    OpenStyle,
    /// Asks for a MIDI song and loads it.
    OpenSong,
    AddSources,
    /// Lists the audio hosts and devices into the snapshot.
    ListAudioDevices,
    /// Asks for a folder and adds it to the style library.
    AddLibraryFolder,
    /// Asks for a folder and adds it to the plugin folders.
    AddPluginFolder,
    /// Asks for a MIDI file for phrase pad n (Phase 5).
    PickPad(u8),
    /// Marks a style path as a favourite, or unmarks it, and saves the list.
    ToggleFavourite(String),
    /// Asks where to save the edited style (offered as the name), then
    /// saves it there (Phase 7).
    EditorSaveAs(String),
    /// Asks for a style for the editor to copy parts and sections from.
    EditorOpenSource,
}

/// Lists the audio hosts and their output devices. It may take a while
/// (a sound server can be slow to answer), so only the services thread
/// calls it.
pub trait AudioList: Send {
    fn list(&self) -> Vec<fk_engine::snapshot::AudioHost>;
}

/// The outside world the session runs on: the real one in the app, fakes
/// in tests.
pub struct Devices {
    pub audio: Box<dyn Device>,
    pub midi: Box<dyn MidiSystem>,
    /// The MIDI outputs (Phase 6).
    pub midi_out: Box<dyn fk_control::output::MidiOutSystem>,
    /// The audio inputs, for the microphone (Phase 6).
    pub mic: Box<dyn fk_engine::mic::MicDevice>,
    pub dialogs: Box<dyn Dialogs>,
    pub audio_list: Box<dyn AudioList>,
    pub clock: ClockMode,
}

pub struct Session {
    pub handle: ConductorHandle,
    /// The MIDI input hub (the ports feed it).
    pub hub: Arc<InputHub>,
    pub paths: AppPaths,
    /// The style library thread.
    pub library: LibraryHandle,
    /// The favourite style paths, as last saved.
    pub favourites: Arc<ArcSwap<Vec<String>>>,
    requests: Sender<Request>,
    conductor: Option<JoinHandle<()>>,
    services: Option<JoinHandle<()>>,
    library_thread: Option<JoinHandle<()>>,
    out_control: fk_control::output::MidiOutControl,
    out_thread: Option<std::thread::JoinHandle<()>>,
}

/// The services thread's mailbox.
pub(crate) enum Request {
    Service(ServiceRequest),
    Quit,
}

impl Session {
    /// Loads the saved state and starts everything. Never fails: a missing
    /// device or port is retried, a damaged file falls back (and is kept).
    pub fn start(paths: AppPaths, devices: Devices) -> Session {
        let loaded = load_config(
            &paths.config_file(),
            Limits::default().backup_count as usize,
        );
        for w in &loaded.warnings {
            tracing::warn!("{w}");
        }
        Session::start_loaded(paths, loaded, devices)
    }

    /// As [`Session::start`], with the configuration already loaded.
    /// A damaged configuration or sound map is shown as a notice.
    pub fn start_loaded(paths: AppPaths, loaded: LoadedConfig, devices: Devices) -> Session {
        let config = loaded.config;
        let map = load_sound_map(&paths.sound_map_file(), config.limits.backup_count as usize);
        for w in &map.warnings {
            tracing::warn!("{w}");
        }
        let damaged: Vec<Notice> = [
            (loaded.quarantined.is_some(), paths.config_file()),
            (map.quarantined.is_some(), paths.sound_map_file()),
        ]
        .into_iter()
        .filter(|(d, _)| *d)
        .map(|(_, p)| Notice {
            file: p
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            error: LoadError::Damaged,
        })
        .collect();
        let now = Instant::now();
        let rate = config.audio.sample_rate;
        let block = config.audio.buffer_frames as usize;
        let settings = RenderSettings::from_config(&config, rate, block);
        let (render, mut render_handle) = Render::new(&settings);
        let out_queue = render_handle
            .midi_out
            .take()
            .unwrap_or_else(|| rtrb::RingBuffer::new(1).1);
        let (link, mut input) = render_handle.split();
        let audio = AudioOut::new(
            Arc::new(Mutex::new(render)),
            devices.audio,
            rate,
            block,
            AudioTiming::from_config(&config.tuning),
            devices.clock,
            now,
        );
        let loader = Loader::spawn(config.tuning.loader_threads as usize);
        let (mut conductor, handle) = Conductor::new(config.clone(), map.map, link, loader, now);
        conductor.attach_audio(audio);
        conductor.set_recordings_dir(paths.recordings_dir());
        conductor.attach_mic(devices.mic);
        for n in damaged {
            let _ = handle.send(Command::Notice(n));
        }
        let tick = Duration::from_millis(u64::from(config.tuning.conductor_tick_ms));
        let conductor = conductor
            .spawn(tick)
            .map_err(|e| tracing::error!("cannot start the conductor: {e}"))
            .ok();
        let sink: Sink = Box::new(move |message, arrival_us| {
            input
                .push(InputEvent {
                    message,
                    arrival_us,
                })
                .is_ok()
        });
        let c = &config.controls;
        let hub = Arc::new(InputHub::new(
            sink,
            handle.control.clone(),
            Arc::clone(&handle.bindings),
            Arc::clone(&handle.learning),
            c.switch_threshold,
            c.switch_hysteresis,
            c.switch_debounce_ms,
        ));
        let ports = Ports::new(
            devices.midi,
            Arc::clone(&hub),
            handle.control.clone(),
            config.midi.inputs.clone(),
            Duration::from_millis(u64::from(config.midi.rescan_ms)),
        );
        let (library, library_thread) = match spawn_library(paths.library_file()) {
            Ok((h, t)) => (h, Some(t)),
            Err(e) => {
                tracing::error!("cannot start the library thread: {e}");
                (dead_library(), None)
            }
        };
        let (list, warnings) = load_favourites(
            &paths.favourites_file(),
            config.limits.backup_count as usize,
        );
        for w in &warnings {
            tracing::warn!("{w}");
        }
        let favourites = Arc::new(ArcSwap::from_pointee(list));
        let (banks, warnings) = load_banks(
            &paths.registrations_dir(),
            config.limits.backup_count as usize,
        );
        for w in &warnings {
            tracing::warn!("{w}");
        }
        if !handle.send(Command::SetBanks(banks)) {
            tracing::warn!("the registration banks could not reach the conductor");
        }
        let (mixes, warnings) = fk_store::load_mixes(
            &paths.mixes_file(),
            config.limits.backup_count as usize,
            config.mixer.remembered_files as usize,
        );
        for w in &warnings {
            tracing::warn!("{w}");
        }
        if !handle.send(Command::SetMixes(mixes)) {
            tracing::warn!("the part mixes could not reach the conductor");
        }
        // After the banks and the mixes, which it leans on.
        let (panel, warnings) =
            fk_store::load_panel(&paths.panel_file(), config.limits.backup_count as usize);
        for w in &warnings {
            tracing::warn!("{w}");
        }
        if !handle.send(Command::RestorePanel(panel.map(Box::new))) {
            tracing::warn!("the panel could not reach the conductor");
        }
        let plugins = fk_engine::plugins::read_list(&paths.plugins_file());
        if !plugins.is_empty() && !handle.send(Command::SetPluginList(plugins)) {
            tracing::warn!("the plugin list could not reach the conductor");
        }
        let (lists, warnings) =
            load_setlists(&paths.setlists_dir(), config.limits.backup_count as usize);
        for w in &warnings {
            tracing::warn!("{w}");
        }
        if !handle.send(Command::SetSetlists(lists)) {
            tracing::warn!("the setlists could not reach the conductor");
        }
        // The MIDI output's own thread: it wakes every millisecond.
        let (echo, echo_rx) = crossbeam_channel::bounded(config.midi_out.queue as usize);
        let midi_out = fk_control::output::MidiOut::new(
            devices.midi_out,
            out_queue,
            echo_rx,
            Duration::from_millis(u64::from(config.midi.rescan_ms)),
        );
        let out_control = midi_out.control();
        let out_thread = midi_out
            .spawn(Duration::from_millis(1))
            .map_err(|e| tracing::error!("cannot start the MIDI output thread: {e}"))
            .ok();
        let (requests, mailbox) = crossbeam_channel::unbounded();
        let services = Services::new(
            paths.clone(),
            handle.clone(),
            Arc::clone(&hub),
            ports,
            ServiceParts {
                dialogs: devices.dialogs,
                audio_list: devices.audio_list,
                library: library.clone(),
                favourites: Arc::clone(&favourites),
                midi_out: out_control.clone(),
                echo,
            },
            mailbox,
            tick,
        )
        .spawn()
        .map_err(|e| tracing::error!("cannot start the services thread: {e}"))
        .ok();
        Session {
            handle,
            hub,
            paths,
            library,
            favourites,
            requests,
            conductor,
            services,
            library_thread,
            out_control,
            out_thread,
        }
    }

    /// What the interface talks to.
    pub fn controller(&self) -> crate::ui::controller::SessionController {
        crate::ui::controller::SessionController {
            handle: self.handle.clone(),
            requests: self.requests.clone(),
            library: self.library.clone(),
            favourites: Arc::clone(&self.favourites),
            hub: Arc::clone(&self.hub),
            started: std::time::Instant::now(),
        }
    }

    /// Asks the services thread; never blocks.
    pub fn request(&self, r: ServiceRequest) -> bool {
        self.requests.send(Request::Service(r)).is_ok()
    }

    /// Saves the configuration and ends the services thread and the
    /// conductor. A library still loading is not waited for.
    pub fn shutdown(mut self) {
        // The conductor first: its last snapshot holds every command sent
        // before, and the services thread saves it as it ends.
        self.handle.shutdown();
        if let Some(t) = self.conductor.take() {
            let _ = t.join();
        }
        let _ = self.requests.send(Request::Quit);
        if let Some(t) = self.services.take() {
            let _ = t.join();
        }
        // After the conductor; the port is silenced as the thread ends.
        self.out_control.stop();
        if let Some(t) = self.out_thread.take() {
            let _ = t.join();
        }
        // A running scan stops at its next step.
        let _ = self.library.requests.send(LibraryRequest::Shutdown);
        if let Some(t) = self.library_thread.take() {
            let _ = t.join();
        }
    }
}

/// A library that answers nothing, when its thread could not start.
fn dead_library() -> LibraryHandle {
    let (requests, _) = crossbeam_channel::unbounded();
    LibraryHandle {
        requests,
        view: Arc::new(ArcSwap::from_pointee(LibraryView::default())),
    }
}
