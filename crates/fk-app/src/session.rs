//! The running session (spec §2.2): the saved state, the render on the
//! audio device, the conductor, the loader, MIDI input and the services
//! thread. Nothing plays when it starts (rule 10).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::Sender;
use fk_control::{InputHub, MidiSystem, Ports, Sink};
use fk_engine::audio::{AudioOut, AudioTiming, ClockMode, Device};
use fk_engine::conductor::{Command, Conductor, ConductorHandle};
use fk_engine::loader::{LoadError, Loader};
use fk_engine::snapshot::Notice;
use fk_engine::{InputEvent, Render, RenderSettings};
use fk_model::config::Limits;
use fk_store::{AppPaths, LoadedConfig, load_config, load_sound_map};

use crate::services::Services;

/// File dialogs; they block, so they run on the services thread.
pub trait Dialogs: Send {
    /// A style file to open.
    fn open_style(&mut self) -> Option<PathBuf>;
    /// Sound files to add as sources.
    fn add_sources(&mut self) -> Vec<PathBuf>;
}

/// What the interface asks of the services thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServiceRequest {
    OpenStyle,
    AddSources,
    /// Lists the audio hosts and devices into the snapshot.
    ListAudioDevices,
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
    pub dialogs: Box<dyn Dialogs>,
    pub audio_list: Box<dyn AudioList>,
    pub clock: ClockMode,
}

pub struct Session {
    pub handle: ConductorHandle,
    /// The MIDI input hub (the ports feed it).
    pub hub: Arc<InputHub>,
    pub paths: AppPaths,
    requests: Sender<Request>,
    conductor: Option<JoinHandle<()>>,
    services: Option<JoinHandle<()>>,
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
        let (render, render_handle) = Render::new(&settings);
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
        let (requests, mailbox) = crossbeam_channel::unbounded();
        let services = Services::new(
            paths.clone(),
            handle.clone(),
            Arc::clone(&hub),
            ports,
            (devices.dialogs, devices.audio_list),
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
            requests,
            conductor,
            services,
        }
    }

    /// What the interface talks to.
    pub fn controller(&self) -> crate::ui::controller::SessionController {
        crate::ui::controller::SessionController {
            handle: self.handle.clone(),
            requests: self.requests.clone(),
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
    }
}
