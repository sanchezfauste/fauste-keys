#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

//! Fakes for the session: an audio device, a MIDI system and file
//! dialogs the tests control, and file fixtures.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fk_app::session::{Devices, Dialogs};
use fk_backends::AudioCallback;
use fk_control::{InputHub, MidiSystem, PortConnection, PortId};
use fk_engine::audio::{ClockMode, Device, LiveStream, OpenError, OpenedStream};
use fk_engine::snapshot::AppSnapshot;

/// What a test controls and sees of the fake world.
#[derive(Default)]
pub struct World {
    pub audio_present: bool,
    pub callback: Option<Box<dyn AudioCallback>>,
    pub ports: Vec<String>,
    /// MIDI output ports, and the bytes each message sent out held.
    pub out_ports: Vec<String>,
    pub out_sent: Vec<Vec<u8>>,
    pub style_to_open: Option<PathBuf>,
    pub song_to_open: Option<PathBuf>,
    pub folder_to_pick: Option<PathBuf>,
    pub style_to_save: Option<PathBuf>,
    /// While set, a dialog stays open until a message arrives on it.
    pub hold: Option<crossbeam_channel::Receiver<()>>,
    /// Dialogs opened so far.
    pub dialogs_opened: usize,
}

pub type Shared = Arc<Mutex<World>>;

pub fn world() -> Shared {
    Arc::new(Mutex::new(World::default()))
}

pub fn lock(w: &Shared) -> std::sync::MutexGuard<'_, World> {
    w.lock().unwrap_or_else(|e| e.into_inner())
}

struct FakeDevice(Shared);
struct FakeStream(Arc<AtomicBool>);

impl LiveStream for FakeStream {
    fn lost(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    fn realtime_denied(&self) -> bool {
        false
    }
    fn xruns(&self) -> u64 {
        0
    }
}

impl Device for FakeDevice {
    fn open(&mut self, rate: u32, cb: Box<dyn AudioCallback>) -> Result<OpenedStream, OpenError> {
        let mut w = lock(&self.0);
        if !w.audio_present {
            return Err(OpenError::Unavailable("no device".into()));
        }
        w.callback = Some(cb);
        Ok(OpenedStream {
            rate,
            block: 128,
            stream: Box::new(FakeStream(Arc::new(AtomicBool::new(false)))),
        })
    }
}

struct FakeMidi(Shared);
struct FakeConnection;
impl PortConnection for FakeConnection {}

impl MidiSystem for FakeMidi {
    fn ports(&mut self) -> Vec<PortId> {
        lock(&self.0)
            .ports
            .iter()
            .map(|n| PortId {
                name: n.clone(),
                id: n.clone(),
            })
            .collect()
    }
    fn open(
        &mut self,
        _port: &PortId,
        _number: usize,
        _hub: Arc<InputHub>,
    ) -> Result<Box<dyn PortConnection>, String> {
        Ok(Box::new(FakeConnection))
    }
}

struct FakeMidiOut(Shared);
struct FakeOutConnection(Shared);

impl fk_control::output::OutConnection for FakeOutConnection {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        lock(&self.0).out_sent.push(bytes.to_vec());
        Ok(())
    }
}

impl fk_control::output::MidiOutSystem for FakeMidiOut {
    fn ports(&mut self) -> Vec<PortId> {
        lock(&self.0)
            .out_ports
            .iter()
            .map(|n| PortId {
                name: n.clone(),
                id: n.clone(),
            })
            .collect()
    }
    fn open(
        &mut self,
        _port: &PortId,
    ) -> Result<Box<dyn fk_control::output::OutConnection>, String> {
        Ok(Box::new(FakeOutConnection(Arc::clone(&self.0))))
    }
}

/// A system with no audio input to open.
struct NoMic;

impl fk_engine::mic::MicDevice for NoMic {
    fn open(
        &mut self,
        _host: Option<&str>,
        _device: &str,
        _rate: u32,
        _mix: bool,
        _queue: rtrb::Producer<f32>,
    ) -> Result<Box<dyn fk_engine::mic::MicStream>, String> {
        Err("no microphone".to_owned())
    }
}

struct FakeDialogs(Shared);

impl Dialogs for FakeDialogs {
    fn open_style(&mut self) -> Option<PathBuf> {
        let hold = {
            let mut w = lock(&self.0);
            w.dialogs_opened += 1;
            w.hold.clone()
        };
        if let Some(rx) = hold {
            let _ = rx.recv();
        }
        lock(&self.0).style_to_open.clone()
    }
    fn open_song(&mut self) -> Option<PathBuf> {
        lock(&self.0).song_to_open.clone()
    }
    fn add_sources(&mut self) -> Vec<PathBuf> {
        Vec::new()
    }
    fn pick_folder(&mut self) -> Option<PathBuf> {
        lock(&self.0).folder_to_pick.clone()
    }
    fn save_style(&mut self, _name: &str) -> Option<PathBuf> {
        lock(&self.0).style_to_save.clone()
    }
}

pub fn devices(w: &Shared) -> Devices {
    Devices {
        audio: Box::new(FakeDevice(Arc::clone(w))),
        midi: Box::new(FakeMidi(Arc::clone(w))),
        midi_out: Box::new(FakeMidiOut(Arc::clone(w))),
        mic: Box::new(NoMic),
        dialogs: Box::new(FakeDialogs(Arc::clone(w))),
        audio_list: Box::new(FakeAudioList),
        clock: ClockMode::Manual,
    }
}

/// Renders `blocks` blocks through the device callback, if it is open.
pub fn pump(w: &Shared, blocks: usize) {
    let mut world = lock(w);
    let mut buf = vec![0.0f32; 256];
    if let Some(cb) = world.callback.as_mut() {
        for _ in 0..blocks {
            cb.process(&mut buf, 128, 2);
        }
    }
}

/// Waits until `pred` holds for the latest snapshot, at most 10 s.
pub fn wait_for(
    snapshot: &arc_swap::ArcSwap<AppSnapshot>,
    pred: impl Fn(&AppSnapshot) -> bool,
) -> bool {
    until(|| pred(&snapshot.load()))
}

/// Waits until `cond` holds, at most 10 s, yielding between tries.
pub fn until(cond: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if cond() {
            return true;
        }
        std::thread::yield_now();
    }
    cond()
}

/// Writes a config with fast retries and rescans into `home`.
pub fn fast_config(home: &Path, edit: impl FnOnce(&mut fk_model::config::Config)) {
    let mut cfg = fk_model::config::Config::default();
    cfg.tuning.reconnect_interval_ms = 250;
    cfg.midi.rescan_ms = 250;
    edit(&mut cfg);
    let _ = fk_store::save_config(&home.join("config.json"), &cfg, 0);
}

/// A small valid style file: a one-bar `Main A` with one note.
pub fn style_file() -> Vec<u8> {
    use fk_midi::testing::{SmfWriter, meta};
    let tpq: u16 = 480;
    let bar = u32::from(tpq) * 4;
    let events: Vec<(u32, Vec<u8>)> = vec![
        (0, meta(0x51, &[0x07, 0xA1, 0x20])),
        (0, meta(0x58, &[4, 2, 24, 8])),
        (0, meta(0x06, b"SFF1")),
        (0, meta(0x06, b"SInt")),
        (bar, meta(0x06, b"Main A")),
        (0, vec![0x99, 36, 100]),
        (240, vec![0x89, 36, 0]),
        (bar - 240, meta(0x01, b"")),
    ];
    SmfWriter::new(0, tpq).track(&events).build()
}

/// A SoundFont with one sine preset (bank 0, program 0).
pub fn sf2_file() -> Vec<u8> {
    use fk_synth::testing::Sf2Writer;
    let values: Vec<i16> = (0..2000)
        .map(|i| ((i as f32 / 50.0 * std::f32::consts::TAU).sin() * 16000.0) as i16)
        .collect();
    Sf2Writer::new()
        .sample("sine", &values, 44_100, 60, Some((100, 1900)))
        .instrument("i", &[&[(53, 0i16.to_le_bytes())]])
        .preset("Piano", 0, 0, &[&[(41, 0i16.to_le_bytes())]])
        .build()
}

/// Two hosts, as a real system lists them.
pub fn fake_hosts() -> Vec<fk_engine::snapshot::AudioHost> {
    use fk_engine::snapshot::AudioHost;
    vec![
        AudioHost {
            name: "ALSA".into(),
            devices: vec!["default".into(), "USB".into()],
            inputs: vec!["Headset".into()],
        },
        AudioHost {
            name: "JACK".into(),
            devices: vec!["system".into()],
            inputs: Vec::new(),
        },
    ]
}

pub struct FakeAudioList;

impl fk_app::session::AudioList for FakeAudioList {
    fn list(&self) -> Vec<fk_engine::snapshot::AudioHost> {
        fake_hosts()
    }
}
