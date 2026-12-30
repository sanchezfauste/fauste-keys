//! The conductor (spec §2.2): owns the application state, turns UI and
//! control commands into render commands, answers the render's program
//! changes through the sound map, drops what the render lets go of, and
//! publishes snapshots. `step` does one round of work at the time it is
//! given, so tests drive it; `spawn` runs it on its own thread.

use fk_model::insert::InsertSettings;
use fk_model::mixer::MixTarget;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use arc_swap::ArcSwap;
use crossbeam_channel::{Receiver, Sender, TrySendError};
use fk_midi::{MidiMessage, Song};
use fk_model::chord::{Chord, ChordType};
use fk_model::chord_loop::{ChordLoop, LoopRequest};
use fk_model::config::Config;
use fk_model::control::{
    ActionState, Binding, ControlAction, ControlEvent, PluginSound, Shortcut, SoundChoice,
    bind_control, control_owner,
};
use fk_model::note::PitchClass;
use fk_model::registration::{Bank, FreezeGroup, PartSettings, Registration, bank_file_name};
use fk_model::section::{Section, Variation};
use fk_model::setlist::{Setlist, SetlistEntry, setlist_file_name};
use fk_model::soundmap::{Fallback, MapEntry, SoundMap, SoundRequest};
use fk_model::tap::TapTempo;
use fk_model::transport::Request;
use fk_model::zones::{KeyboardPart, ZoneSettings};
use fk_plugins::client::PluginEntry;
use fk_synth::LoadOptions;
use fk_synth::LoadWarning;
use fk_synth::fx::EffectSettings;

use crate::audio::{AudioOut, AudioReport};
use crate::command::{RenderCommand, RenderEvent, SoundAdjust};
use crate::loader::{Job, LoadError, Loaded, Loader, SongFile};
use crate::plugins::{PartNews, Plugins};
use crate::render::RenderLink;
use crate::snapshot::{
    AppSnapshot, AudioHost, DEFAULT_PART_VOLUME, Front, LoopInfo, LoopView, Notice, PartSound,
    SongChannel, SongInfo, SourceInfo, StyleInfo, Substitution, TransportView,
};
use crate::song::{SONG_RATIO_MAX, SONG_RATIO_MIN, SongRequest, SongSound, SongSounds, SongState};
use crate::sounds::{Resolution, Sources, resolve_sound};
use crate::telemetry::Telemetry;
use crate::{ACCOMPANIMENT, KEYBOARD, SONG};
use fk_style::Style;

mod editing;
mod panel;

/// The General MIDI program each keyboard part starts with when no sound
/// was chosen: Right 1 piano, Right 2 strings, Right 3 piano, Left pad.
const KEYBOARD_DEFAULTS: [u8; 4] = [0, 48, 0, 89];
/// The chord a preview holds.
const PREVIEW_CHORD: Chord = Chord {
    root: PitchClass::new(0),
    kind: ChordType::Major,
    bass: None,
};

/// What the UI and the services thread ask of the conductor.
#[derive(Clone, Debug)]
pub enum Command {
    Control(ControlAction),
    /// Opens the style editor on a new style (Phase 7, R61): tempo in
    /// BPM × 100, the meter, and the sections with their bars.
    EditorNew {
        tempo: u32,
        meter: (u8, u8),
        sections: Vec<(Section, u32)>,
    },
    /// Opens the style editor on a copy of the loaded style (R61, R65).
    EditorCopy,
    /// Closes the editor; the library style from before comes back.
    EditorClose,
    Editor(crate::editor::EditorEdit),
    /// Loads the style parts and sections are copied from (R63).
    EditorOpenSource(PathBuf),
    /// Starts recording a part, or ends the recording (R62).
    EditorRecord(Option<crate::editor::RecordTarget>),
    /// Writes the edited style to a file (R65).
    EditorSave(PathBuf),
    /// Undoes or redoes the last editor change (R68).
    EditorUndo,
    EditorRedo,
    /// Plays a section of the edited style on its own, or stops (R66).
    EditorPlay(Option<Section>),
    Transport(Request),
    OpenStyle(PathBuf),
    /// Loads a MIDI song, stopped at its start, and puts it in front.
    OpenSong(PathBuf),
    /// The song transport.
    Song(SongRequest),
    /// Puts the style in front (its section buttons on screen) without
    /// changing what plays.
    ShowStyle,
    /// Opens a style and sets the tempo (BPM × 100) once it is loaded: a
    /// song found in the library.
    OpenStyleAt {
        path: PathBuf,
        tempo: u32,
    },
    /// Plays a style over a held C major chord to hear it (`None` stops
    /// and goes back to the style loaded before). Refused while the
    /// transport runs, unless a preview is what runs.
    Preview(Option<PathBuf>),
    /// Adds a folder to the library's style folders (once).
    AddLibraryFolder(PathBuf),
    /// Takes a folder out of the library's style folders.
    RemoveLibraryFolder(PathBuf),
    AddSource(PathBuf),
    RemoveSource(usize),
    SetKeyboardSound {
        part: KeyboardPart,
        sound: SoundChoice,
    },
    /// Adds a folder to the plugin folders (once).
    AddPluginFolder(PathBuf),
    /// Gives phrase pad `pad` a file, or none (Phase 5).
    SetPadFile {
        pad: u8,
        file: Option<PathBuf>,
    },
    /// Takes a folder out of the plugin folders.
    RemovePluginFolder(PathBuf),
    /// A keyboard part plays a CLAP instrument (`None`: its sampler sound).
    SetKeyboardPlugin {
        part: KeyboardPart,
        plugin: Option<PluginSound>,
    },
    /// Opens or closes a keyboard part's plugin window.
    SetPluginWindow {
        part: KeyboardPart,
        open: bool,
    },
    /// Looks for CLAP instruments in the plugin folders and the system's.
    ScanPlugins,
    /// The plugin list as kept from the last scan (at start; not a change
    /// to save).
    SetPluginList(Vec<PluginEntry>),
    SetZones(ZoneSettings),
    /// The registration banks as loaded at start; none gives one empty
    /// bank. Not a change to save.
    SetBanks(Vec<Bank>),
    /// Stores the current set-up in `slot` of the selected bank and ends
    /// store mode.
    StoreRegistration {
        slot: usize,
        name: String,
        /// Keeps the chord loop in it (R80).
        chord_loop: bool,
    },
    /// Adds an empty bank (`Bank N`) and selects it.
    AddBank,
    /// Store mode on or off (the name window's Cancel).
    SetStoreMode(bool),
    /// The setlists as loaded at start; the one in use is found by
    /// `setlists.active`. Not a change to save.
    SetSetlists(Vec<Setlist>),
    /// Adds an empty setlist (`Setlist N`) and makes it the one in use.
    AddSetlist,
    /// Renames the setlist kept in `file` (its file stays). A blank name
    /// is ignored; a name another setlist has (case ignored) gets ` (N)`.
    RenameSetlist {
        file: String,
        name: String,
    },
    /// Sets the note of entry `index` of the setlist kept in `file`.
    SetSetlistNote {
        file: String,
        index: usize,
        note: String,
    },
    /// Sets the stage text of entry `index` of the setlist kept in `file`.
    SetSetlistText {
        file: String,
        index: usize,
        text: String,
    },
    /// Moves an entry of the setlist kept in `file` from one place to
    /// another; the current song follows its entry.
    MoveSetlistEntry {
        file: String,
        from: usize,
        to: usize,
    },
    /// Removes an entry of the setlist kept in `file`; the current song
    /// stays on its entry (none when it is the one removed).
    RemoveSetlistEntry {
        file: String,
        index: usize,
    },
    /// Appends an entry to the setlist kept in `file`.
    AddSetlistEntry {
        file: String,
        entry: SetlistEntry,
    },
    /// Makes setlist `n` the one in use.
    SelectSetlist(usize),
    SetOctave {
        part: KeyboardPart,
        octave: i8,
    },
    /// The drawbar organ a keyboard part plays instead of its sound;
    /// `None` gives it its sound back (Phase 7, R59).
    SetOrgan {
        part: KeyboardPart,
        settings: Option<fk_model::organ::OrganSettings>,
    },
    /// A right-hand part's arpeggiator (Phase 7, R60).
    SetArp {
        part: KeyboardPart,
        settings: fk_model::arpeggio::ArpSettings,
    },
    /// A keyboard part's insert effect.
    SetInsert {
        part: KeyboardPart,
        settings: InsertSettings,
    },
    /// A keyboard part's insert effect while a control is being dragged:
    /// heard and shown, saved by the `SetInsert` that ends the gesture.
    PreviewInsert {
        part: KeyboardPart,
        settings: InsertSettings,
    },
    /// CC7 of a keyboard part, 0–127.
    SetPartVolume {
        part: KeyboardPart,
        value: u8,
    },
    SetGroupVolume {
        group: u8,
        gain: f32,
    },
    /// The part mixer: a style part's or song channel's volume override;
    /// `None` gives it back to the file (R69).
    SetMixVolume {
        target: fk_model::mixer::MixTarget,
        value: Option<u8>,
    },
    /// Clears every override of the style (or, with `song`, of the song)
    /// and forgets the file's mix.
    ResetMix {
        song: bool,
    },
    /// The mixes remembered per file, as loaded at start (R70).
    SetMixes(fk_model::mixer::MixMemory),
    /// The panel as it was last left (`None`: none kept), at start, after
    /// the banks and the mixes: it returns stopped, and changes are saved
    /// from then on (R74).
    RestorePanel(Option<Box<fk_model::panel::Panel>>),
    /// A new configuration; what the render can change live is applied.
    /// The fields the conductor owns (the sound sources, the keyboard
    /// sounds and their insert effects, the bindings and the split point)
    /// are kept: they change
    /// through their own commands, and the settings screen's copy may be
    /// older than the conductor's.
    SetConfig(Box<Config>),
    /// The control bindings, as the settings screen edits them.
    SetBindings(Vec<Binding>),
    /// Starts (or with `None` cancels) learning a control for an action;
    /// `None` also drops a learn offer.
    Learn(Option<ControlAction>),
    /// Applies (true) or drops (false) the learn offer.
    ConfirmLearn(bool),
    /// The computer-keyboard shortcuts as edited.
    SetShortcuts(Vec<Shortcut>),
    /// The MIDI input ports and whether each is connected.
    SetPorts(Vec<(String, bool)>),
    /// The MIDI output ports seen, from the services thread (Phase 6).
    SetOutPorts(Vec<String>),
    /// Ends a spawned conductor (other handles may still exist).
    Shutdown,
    /// Restarts audio on the configured host and device.
    RestartAudio,
    /// Replaces the sound-map entry with the same MSB, LSB and program (or
    /// adds it); every part is resolved again.
    SetMapEntry(MapEntry),
    /// The audio hosts and devices, listed by the services thread.
    SetAudioDevices(Vec<AudioHost>),
    /// A notice from outside the conductor (a damaged state file at
    /// start), shown with the load notices.
    Notice(Notice),
}

/// The other threads' ends of the conductor.
#[derive(Clone)]
pub struct ConductorHandle {
    commands: Sender<Command>,
    /// Control events from the MIDI input thread.
    pub control: Sender<ControlEvent>,
    pub snapshot: Arc<ArcSwap<AppSnapshot>>,
    /// The bindings the input thread matches against.
    pub bindings: Arc<ArcSwap<Vec<Binding>>>,
    /// Whether the input thread should report the next control instead of
    /// acting on it.
    pub learning: Arc<AtomicBool>,
    pub telemetry: Arc<Telemetry>,
    /// Commands refused because the channel was full.
    pub commands_dropped: Arc<AtomicU64>,
    /// Set by `shutdown`.
    stop: Arc<AtomicBool>,
}

impl ConductorHandle {
    /// Sends without waiting; a full channel drops the command and counts
    /// it.
    /// Ends a spawned conductor after the round that publishes what was
    /// sent before. Unlike `send(Command::Shutdown)` it cannot be refused
    /// by a full queue.
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Release);
        // Wakes the conductor now if there is room; the flag is seen at
        // the next tick otherwise.
        let _ = self.commands.try_send(Command::Shutdown);
    }

    pub fn send(&self, cmd: Command) -> bool {
        match self.commands.try_send(cmd) {
            Ok(()) => true,
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => {
                self.commands_dropped.fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }
}

pub struct Conductor {
    config: Config,
    revision: u64,
    sound_map: SoundMap,
    /// The map as the snapshot shows it; replaced on every edit.
    shown_map: Arc<SoundMap>,
    sound_map_revision: u64,
    link: RenderLink,
    loader: Loader,
    commands: Receiver<Command>,
    control: Receiver<ControlEvent>,
    snapshot: Arc<ArcSwap<AppSnapshot>>,
    bindings: Arc<ArcSwap<Vec<Binding>>>,
    learning: Arc<AtomicBool>,
    audio: Option<AudioOut>,
    start: Instant,
    sources: Sources,
    style: Option<StyleInfo>,
    /// The loaded style's keyboard presets.
    presets: Vec<fk_style::StylePreset>,
    /// Each pad's file, as last asked of the loader, and its phrase.
    pad_paths: [Option<PathBuf>; 4],
    phrases: [Option<Arc<crate::pads::Phrase>>; 4],
    /// Each pad's loop and transpose settings as the render has them.
    pad_flags: [(bool, bool); 4],
    /// The recording in progress and when it began (Phase 6, R40).
    recording: Option<(crate::recorder::Recording, Instant)>,
    /// Recordings asked to stop whose writer is finishing their files.
    finishing: Vec<crate::recorder::Recording>,
    out_ports: Vec<String>,
    /// The microphone (Phase 6): the device, its stream, what it was
    /// opened with, whether the voice is heard, and when to try again.
    mic_device: Option<Box<dyn crate::mic::MicDevice>>,
    mic_stream: Option<Box<dyn crate::mic::MicStream>>,
    mic_opened: Option<MicKey>,
    mic_on: bool,
    mic_retry: Option<Instant>,
    /// The render's `record_dropped` count when the recording began.
    record_dropped_base: u64,
    /// Where recordings go when `recording.folder` is not set.
    recordings_dir: PathBuf,
    /// Each (group, channel)'s last bank and program, written at the start
    /// of a recording's MIDI file (R42).
    programs: [[Option<(u16, u8)>; 16]; crate::GROUPS],
    style_sounds: Vec<PartSound>,
    keyboard: [Option<String>; 4],
    keyboard_choices: [Option<SoundChoice>; 4],
    substitutions: Vec<Substitution>,
    reported: HashSet<(u16, u8)>,
    loading: Vec<PathBuf>,
    /// The style a preview is loading.
    preview_loading: Option<PathBuf>,
    /// The style being previewed, once loaded.
    preview: Option<PathBuf>,
    /// The style loaded before the preview began, with its tempo and
    /// Main variation.
    preview_restore: Option<(PathBuf, u32, Variation)>,
    /// Transport requests to send once this style has loaded (a song's
    /// tempo; the state a preview put aside).
    on_load: Option<(PathBuf, Vec<Request>)>,
    /// How many times `OpenSongs` ran.
    open_songs: u64,
    /// How many times `OpenLibrary` ran.
    open_library: u64,
    /// The style last asked for; a load of another one that finishes
    /// later is not used (the last choice wins).
    wanted_style: Option<PathBuf>,
    octaves: [i8; 4],
    /// Each keyboard part's organ and arpeggiator (Phase 7): kept with
    /// registrations, off at start.
    organs: [Option<fk_model::organ::OrganSettings>; 4],
    arps: [fk_model::arpeggio::ArpSettings; 4],
    banks: Vec<Bank>,
    /// The banks as the snapshot shows them; replaced on every change.
    shown_banks: Arc<Vec<Bank>>,
    bank: usize,
    memory: bool,
    banks_revision: u64,
    /// The part mixer (R69, R70): the overrides of the loaded style and
    /// song, the memory per file, its copy for the snapshot, and since
    /// when it waits to be saved.
    style_overrides: [Option<u8>; 8],
    song_overrides: [Option<u8>; 16],
    mixes: fk_model::mixer::MixMemory,
    shown_mixes: Arc<fk_model::mixer::MixMemory>,
    mixes_revision: u64,
    mix_dirty_at: Option<Instant>,
    /// Whether the memory read at start (`SetMixes`) has arrived: until
    /// then nothing is saved, so the file on disk is never replaced by
    /// what this session alone remembered.
    mixes_loaded: bool,
    /// Changed where no time is at hand (a recall): the next round dates it.
    mix_unsaved: bool,
    /// The panel kept for the next start (R74).
    panel: panel::PanelKeeper,
    /// The bank name and slot last recalled.
    recalled: Option<(String, u8)>,
    /// The chord loop the render plays, and whether it was recorded since
    /// the last recall (R80).
    chord_loop: Option<Arc<ChordLoop>>,
    loop_fresh: bool,
    /// Loops sent to the render so far.
    loop_loads: u32,
    /// The loop waits: a preview or the style editor plays.
    loop_suspended: bool,
    setlists: Vec<Setlist>,
    /// The setlists as the snapshot shows them; replaced on every change.
    shown_setlists: Arc<Vec<Setlist>>,
    setlist: usize,
    setlist_entry: Option<usize>,
    setlists_revision: u64,
    /// Sound sources waiting to load, one at a time: each gets the memory
    /// the ones before it left, in the configured order.
    source_queue: VecDeque<PathBuf>,
    source_busy: bool,
    messages: VecDeque<Notice>,
    zones: ZoneSettings,
    part_volumes: [u8; 4],
    group_volumes: [f32; 3],
    audio_devices: Arc<[AudioHost]>,
    ports: Vec<(String, bool)>,
    learn: Option<ControlAction>,
    /// A learned control another action has, and that action.
    learn_offer: Option<(Binding, ControlAction)>,
    /// The transport as last published, to notice the render's changes.
    shown: TransportView,
    /// The audio report as last published (counters change without a
    /// change of status).
    shown_audio: Option<AudioReport>,
    tap: TapTempo,
    retry: VecDeque<RenderCommand>,
    dropped: u64,
    changed: bool,
    shutdown: bool,
    /// Set through `ConductorHandle::shutdown`.
    stop: Arc<AtomicBool>,
    song: Option<SongInfo>,
    /// The song loaded, to resolve its sounds again.
    song_data: Option<Arc<Song>>,
    /// The song last asked for (the last choice wins).
    wanted_song: Option<PathBuf>,
    /// A recalled registration's song settings, applied once that song
    /// has loaded: path, ratio, mutes, solos.
    on_song_load: Option<(PathBuf, u16, u16, u16)>,
    song_ratio: u16,
    song_mutes: u16,
    song_solos: u16,
    front: Front,
    rotary_fast: bool,
    /// The style editor, while open (Phase 7).
    editor: Option<crate::editor::Editor>,
    editor_view: Option<Arc<crate::editor::EditorView>>,
    /// The loaded style, for the editor to copy.
    loaded_style: Option<Arc<Style>>,
    /// An insert previewed during a drag and not saved yet.
    insert_unsaved: bool,
    plugins: Plugins,
    plugin_list: Arc<Vec<PluginEntry>>,
    plugins_revision: u64,
}

/// What the microphone was opened with.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MicKey {
    host: Option<String>,
    device: String,
    mix: bool,
    queue_ms: u32,
}

impl Conductor {
    pub fn new(
        mut config: Config,
        sound_map: SoundMap,
        link: RenderLink,
        loader: Loader,
        now: Instant,
    ) -> (Conductor, ConductorHandle) {
        for w in config.validate() {
            tracing::warn!("{}: {}", w.field, w.message);
        }
        let cap = config.tuning.conductor_queue_capacity as usize;
        let (tx, commands) = crossbeam_channel::bounded(cap);
        let (control_tx, control) = crossbeam_channel::bounded(cap);
        let bindings = Arc::new(ArcSwap::from_pointee(config.controls.bindings.clone()));
        let learning = Arc::new(AtomicBool::new(false));
        let snapshot = Arc::new(ArcSwap::from_pointee(AppSnapshot::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let handle = ConductorHandle {
            commands: tx,
            control: control_tx,
            snapshot: Arc::clone(&snapshot),
            bindings: Arc::clone(&bindings),
            learning: Arc::clone(&learning),
            telemetry: Arc::clone(&link.telemetry),
            commands_dropped: Arc::new(AtomicU64::new(0)),
            stop: Arc::clone(&stop),
        };
        let split = config.arranger.split_point;
        let (link_rate, link_block) = (link.sample_rate, link.max_block);
        let mut c = Conductor {
            config,
            revision: 0,
            shown_map: Arc::new(sound_map.clone()),
            sound_map_revision: 0,
            sound_map,
            link,
            loader,
            commands,
            control,
            snapshot,
            bindings,
            learning,
            stop,
            audio: None,
            start: now,
            sources: Sources::default(),
            style: None,
            presets: Vec::new(),
            pad_paths: Default::default(),
            phrases: Default::default(),
            pad_flags: [(false, true); 4],
            style_sounds: Vec::new(),
            keyboard: [None, None, None, None],
            keyboard_choices: [None, None, None, None],
            substitutions: Vec::new(),
            reported: HashSet::new(),
            loading: Vec::new(),
            preview_loading: None,
            preview: None,
            preview_restore: None,
            on_load: None,
            open_library: 0,
            open_songs: 0,
            wanted_style: None,
            octaves: [0; 4],
            organs: [None; 4],
            arps: [fk_model::arpeggio::ArpSettings::default(); 4],
            banks: vec![Bank::new("Bank 1")],
            shown_banks: Arc::new(vec![Bank::new("Bank 1")]),
            bank: 0,
            memory: false,
            banks_revision: 0,
            style_overrides: [None; 8],
            song_overrides: [None; 16],
            mixes: fk_model::mixer::MixMemory::default(),
            shown_mixes: Arc::default(),
            mixes_revision: 0,
            mix_dirty_at: None,
            mixes_loaded: false,
            mix_unsaved: false,
            panel: panel::PanelKeeper::default(),
            recalled: None,
            chord_loop: None,
            loop_fresh: false,
            loop_loads: 0,
            loop_suspended: false,
            setlists: Vec::new(),
            shown_setlists: Arc::new(Vec::new()),
            setlist: 0,
            setlist_entry: None,
            setlists_revision: 0,
            source_queue: VecDeque::new(),
            source_busy: false,
            messages: VecDeque::new(),
            zones: ZoneSettings::new(split),
            part_volumes: [DEFAULT_PART_VOLUME; 4],
            group_volumes: [1.0; 3],
            audio_devices: Arc::from([]),
            ports: Vec::new(),
            learn: None,
            learn_offer: None,
            shown: TransportView::default(),
            shown_audio: None,
            tap: TapTempo::new(),
            retry: VecDeque::new(),
            dropped: 0,
            changed: true,
            shutdown: false,
            song: None,
            song_data: None,
            wanted_song: None,
            on_song_load: None,
            song_ratio: 100,
            song_mutes: 0,
            song_solos: 0,
            front: Front::Style,
            rotary_fast: false,
            editor: None,
            editor_view: None,
            loaded_style: None,
            insert_unsaved: false,
            plugins: Plugins::new(link_rate, link_block),
            plugin_list: Arc::new(Vec::new()),
            plugins_revision: 0,
            recording: None,
            finishing: Vec::new(),
            out_ports: Vec::new(),
            mic_device: None,
            mic_stream: None,
            mic_opened: None,
            mic_on: false,
            mic_retry: None,
            record_dropped_base: 0,
            recordings_dir: PathBuf::from("Recordings"),
            programs: [[None; 16]; crate::GROUPS],
        };
        c.sync_pads();
        // The render starts with every group off the output.
        if c.config.midi_out.groups != fk_model::config::MidiOutConfig::default().groups {
            c.send(RenderCommand::SetMidiOut(c.config.midi_out.groups));
        }
        let sources: Vec<PathBuf> = c.config.sound.sources.iter().map(PathBuf::from).collect();
        for path in sources {
            c.load_source(path);
        }
        for part in KeyboardPart::ALL {
            c.start_plugin(part);
        }
        c.publish();
        (c, handle)
    }

    /// The plugin host helper to run (the one next to the program by
    /// default). Parts already playing a plugin keep their process.
    pub fn set_plugin_host(&mut self, host: PathBuf) {
        self.plugins.set_host(host);
    }

    /// The device output; the conductor steps it with every round.
    pub fn attach_audio(&mut self, audio: AudioOut) {
        self.audio = Some(audio);
        self.changed = true;
    }

    /// One round of work; whether anything changed.
    pub fn step(&mut self, now: Instant) -> bool {
        self.flush();
        while let Ok(cmd) = self.commands.try_recv() {
            self.command(cmd, now);
        }
        while let Ok(e) = self.control.try_recv() {
            self.control_event(e, now);
        }
        for loaded in self.loader.poll() {
            self.loaded(loaded);
        }
        while let Ok(e) = self.link.events.pop() {
            self.render_event(e);
        }
        self.editor_follow_transport();
        self.save_mixes_when_rested(now);
        self.save_panel_when_rested(now);
        self.poll_plugins();
        if self
            .recording
            .as_ref()
            .is_some_and(|(r, _)| r.is_finished())
        {
            // The writer stopped on its own: a write failed.
            self.finish_recording();
        }
        self.poll_finishing(false);
        self.follow_mic(now);
        // Dropped here, never on the audio thread.
        while let Ok(g) = self.link.garbage.pop() {
            match g {
                crate::Garbage::PluginLink(link) => crate::plugins::discard_link(link),
                crate::Garbage::RecordedLoop(l, loads) => self.loop_recorded(l, loads),
                _ => {}
            }
        }
        if self.transport() != self.shown {
            self.changed = true;
        }
        if let Some(audio) = &mut self.audio {
            audio.step(now);
        }
        if self.audio.as_ref().map(AudioOut::report) != self.shown_audio {
            self.changed = true;
        }
        self.flush();
        let changed = self.changed;
        if changed {
            self.publish();
        }
        changed
    }

    /// Runs the conductor every `tick` (sooner when a command or a control
    /// event arrives)
    /// until every handle is gone.
    pub fn spawn(mut self, tick: Duration) -> std::io::Result<JoinHandle<()>> {
        std::thread::Builder::new()
            .name("fk-conductor".to_owned())
            .spawn(move || {
                loop {
                    // A pedal wakes the conductor as a command does: a tap
                    // is timed when it arrives, not at the next tick.
                    crossbeam_channel::select! {
                        recv(self.commands) -> cmd => match cmd {
                            Ok(cmd) => self.command(cmd, Instant::now()),
                            Err(_) => break,
                        },
                        recv(self.control) -> e => {
                            if let Ok(e) = e {
                                self.control_event(e, Instant::now());
                            }
                        },
                        default(tick) => {}
                    }
                    // The round publishes what came before a shutdown.
                    self.step(Instant::now());
                    if self.shutdown {
                        break;
                    }
                    if self.stop.load(Ordering::Acquire) {
                        // Commands sent before the stop may have arrived
                        // after this round took its commands: one more
                        // round applies and publishes them.
                        self.step(Instant::now());
                        // The flag can arrive without its command, which
                        // publishes what the player was still changing.
                        if !self.shutdown {
                            self.command(Command::Shutdown, Instant::now());
                            self.step(Instant::now());
                        }
                        break;
                    }
                }
                // Quitting while recording keeps the files (R43).
                self.finish_recording();
                self.poll_finishing(true);
            })
    }

    fn command(&mut self, cmd: Command, now: Instant) {
        self.changed = true;
        match cmd {
            Command::Control(a) => self.action(a, now),
            Command::EditorNew {
                tempo,
                meter,
                sections,
            } => self.editor_new(tempo, meter, &sections),
            Command::EditorCopy => self.editor_copy(),
            Command::EditorClose => self.editor_close(),
            Command::Editor(e) => self.editor_edit(e),
            Command::EditorOpenSource(p) => self.editor_open_source(p),
            Command::EditorRecord(t) => self.editor_record(t),
            Command::EditorSave(p) => self.editor_save(p),
            Command::EditorUndo => self.editor_undo(false),
            Command::EditorRedo => self.editor_undo(true),
            Command::EditorPlay(s) => self.editor_play(s),
            Command::Transport(r) => {
                if r == Request::StartStop || (is_section_request(r) && !self.song_playing()) {
                    self.front = Front::Style;
                }
                self.request(r);
            }
            Command::OpenStyle(path) => {
                self.end_preview(false);
                self.front = Front::Style;
                self.open_style(path);
            }
            Command::OpenSong(path) => {
                self.on_song_load = None;
                self.open_song(path);
            }
            Command::Song(r) => self.song_request(r),
            Command::ShowStyle => self.front = Front::Style,
            Command::OpenStyleAt { path, tempo } => {
                self.end_preview(false);
                self.on_load = Some((path.clone(), vec![Request::SetTempo(tempo)]));
                self.open_style(path);
            }
            Command::Preview(Some(path)) => self.start_preview(path),
            Command::Preview(None) => self.end_preview(true),
            Command::AddLibraryFolder(path) => {
                let p = path.to_string_lossy().into_owned();
                if !self.config.library.folders.contains(&p) {
                    self.config.library.folders.push(p);
                    self.revision += 1;
                }
            }
            Command::RemoveLibraryFolder(path) => {
                let p = path.to_string_lossy();
                let folders = &mut self.config.library.folders;
                let before = folders.len();
                folders.retain(|f| *f != p);
                if folders.len() != before {
                    self.revision += 1;
                }
            }
            Command::SetPadFile { pad, file } => {
                let mut cfg = self.config.clone();
                if let Some(slot) = cfg.pads.files.get_mut(usize::from(pad)) {
                    *slot = file.map(|p| p.to_string_lossy().into_owned());
                }
                self.set_config(cfg);
            }
            Command::AddPluginFolder(path) => {
                let p = path.to_string_lossy().into_owned();
                if !self.config.plugins.folders.contains(&p) {
                    self.config.plugins.folders.push(p);
                    self.revision += 1;
                }
            }
            Command::RemovePluginFolder(path) => {
                let p = path.to_string_lossy();
                let folders = &mut self.config.plugins.folders;
                let before = folders.len();
                folders.retain(|f| *f != p);
                if folders.len() != before {
                    self.revision += 1;
                }
            }
            Command::AddSource(path) => self.load_source(path),
            Command::RemoveSource(i) => {
                if let Some(s) = self.sources.remove(i) {
                    let p = s.path.to_string_lossy().into_owned();
                    self.config.sound.sources.retain(|x| *x != p);
                    self.revision += 1;
                    self.resolve_all();
                }
            }
            Command::SetKeyboardSound { part, sound } => {
                let i = part_index(part);
                if let Some(slot) = self.config.sound.keyboard.get_mut(i) {
                    *slot = Some(sound);
                    self.revision += 1;
                }
                self.install_keyboard(part);
            }
            Command::SetKeyboardPlugin { part, plugin } => self.set_keyboard_plugin(part, plugin),
            Command::SetPluginWindow { part, open } => {
                self.plugins.set_window(part_index(part), open);
            }
            Command::ScanPlugins => {
                let c = &self.config;
                self.plugins.start_scan(
                    &c.plugins.folders,
                    Duration::from_millis(u64::from(c.tuning.plugin_scan_timeout_ms)),
                    c.limits.plugin_scan_files as usize,
                );
            }
            Command::SetPluginList(list) => self.plugin_list = Arc::new(list),
            Command::SetZones(z) => self.set_zones(z),
            Command::SetBanks(banks) => {
                self.banks = if banks.is_empty() {
                    vec![Bank::new("Bank 1")]
                } else {
                    banks
                };
                self.bank = 0;
                self.shown_banks = Arc::new(self.banks.clone());
            }
            Command::StoreRegistration {
                slot,
                name,
                chord_loop,
            } => self.store(slot, name, chord_loop),
            Command::SetStoreMode(on) => self.memory = on,
            Command::SetSetlists(lists) => {
                let active = &self.config.setlists.active;
                self.setlist = lists.iter().position(|l| l.name == *active).unwrap_or(0);
                self.setlists = lists;
                self.setlist_entry = None;
                self.shown_setlists = Arc::new(self.setlists.clone());
            }
            Command::AddSetlist => {
                let used = |n: &str, lists: &[Setlist]| {
                    let file = setlist_file_name(n).to_lowercase();
                    lists.iter().any(|l| {
                        l.name.to_lowercase() == n.to_lowercase() || l.file.to_lowercase() == file
                    })
                };
                let name = (1..)
                    .map(|n| format!("Setlist {n}"))
                    .find(|n| !used(n, &self.setlists))
                    .unwrap_or_default();
                self.setlists.push(Setlist::new(name));
                self.select_setlist(self.setlists.len() - 1);
                self.setlist_entry = None;
                self.setlists_changed();
            }
            Command::RenameSetlist { file, name } => {
                let name = name.trim();
                if let Some(at) = self.setlist_at(&file)
                    && !name.is_empty()
                {
                    let taken = |n: &str| {
                        self.setlists
                            .iter()
                            .enumerate()
                            .any(|(k, l)| k != at && l.name.to_lowercase() == n.to_lowercase())
                    };
                    let name = std::iter::once(name.to_owned())
                        .chain((2..).map(|k| format!("{name} ({k})")))
                        .find(|n| !taken(n))
                        .unwrap_or_default();
                    if let Some(l) = self.setlists.get_mut(at) {
                        l.name = name;
                    }
                    if at == self.setlist {
                        self.select_setlist(at);
                    }
                    self.setlist_edited(at);
                }
            }
            Command::SetSetlistNote { file, index, note } => {
                if let Some(at) = self.setlist_at(&file)
                    && let Some(e) = self
                        .setlists
                        .get_mut(at)
                        .and_then(|l| l.entries.get_mut(index))
                {
                    e.note = note;
                    self.setlist_edited(at);
                }
            }
            Command::SetSetlistText { file, index, text } => {
                if let Some(at) = self.setlist_at(&file)
                    && let Some(e) = self
                        .setlists
                        .get_mut(at)
                        .and_then(|l| l.entries.get_mut(index))
                {
                    e.text = text;
                    self.setlist_edited(at);
                }
            }
            Command::MoveSetlistEntry { file, from, to } => {
                if let Some(at) = self.setlist_at(&file)
                    && let Some(l) = self.setlists.get_mut(at)
                    && from < l.entries.len()
                    && to < l.entries.len()
                    && from != to
                {
                    let e = l.entries.remove(from);
                    l.entries.insert(to, e);
                    if at == self.setlist {
                        self.setlist_entry = self.setlist_entry.map(|c| {
                            if c == from {
                                to
                            } else {
                                let c = c - usize::from(c > from);
                                c + usize::from(c >= to)
                            }
                        });
                    }
                    self.setlist_edited(at);
                }
            }
            Command::RemoveSetlistEntry { file, index } => {
                if let Some(at) = self.setlist_at(&file)
                    && let Some(l) = self.setlists.get_mut(at)
                    && index < l.entries.len()
                {
                    l.entries.remove(index);
                    if at == self.setlist {
                        self.setlist_entry = self.setlist_entry.and_then(|c| match c.cmp(&index) {
                            std::cmp::Ordering::Less => Some(c),
                            std::cmp::Ordering::Equal => None,
                            std::cmp::Ordering::Greater => Some(c - 1),
                        });
                    }
                    self.setlist_edited(at);
                }
            }
            Command::AddSetlistEntry { file, entry } => {
                if let Some(at) = self.setlist_at(&file)
                    && let Some(l) = self.setlists.get_mut(at)
                {
                    l.entries.push(entry);
                    self.setlist_edited(at);
                }
            }
            Command::SelectSetlist(n) => {
                if n < self.setlists.len() {
                    self.select_setlist(n);
                    self.setlist_entry = None;
                }
            }
            Command::AddBank => {
                let used = |n: &str, banks: &[Bank]| {
                    let file = bank_file_name(n).to_lowercase();
                    banks.iter().any(|b| {
                        b.name.to_lowercase() == n.to_lowercase() || b.file.to_lowercase() == file
                    })
                };
                let name = (1..)
                    .map(|n| format!("Bank {n}"))
                    .find(|n| !used(n, &self.banks))
                    .unwrap_or_default();
                self.banks.push(Bank::new(name));
                self.bank = self.banks.len() - 1;
                self.banks_changed();
            }
            Command::SetOctave { part, octave } => self.set_octave(part, octave),
            Command::SetOrgan { part, settings } => self.set_organ(part, settings),
            Command::SetArp { part, settings } => self.set_arp(part, settings),
            Command::SetPartVolume { part, value } => self.set_part_volume(part, value),
            Command::SetMixVolume { target, value } => self.set_mix_volume(target, value, now),
            Command::ResetMix { song } => self.reset_mix(song, now),
            Command::SetMixes(m) => {
                self.mixes = m;
                self.mixes_loaded = true;
                self.mixes
                    .set_limit(self.config.mixer.remembered_files as usize);
                self.shown_mixes = Arc::new(self.mixes.clone());
            }
            Command::RestorePanel(p) => self.restore_panel(p.map(|p| *p), now),
            Command::SetInsert { part, settings } => self.set_insert(part, settings),
            Command::PreviewInsert { part, settings } => self.preview_insert(part, settings),
            Command::SetGroupVolume { group, gain } => {
                self.set_group_volume(group, gain);
            }
            Command::SetConfig(cfg) => self.set_config(*cfg),
            Command::Learn(a) => {
                self.learn = a;
                self.learning.store(a.is_some(), Ordering::Relaxed);
                if a.is_none() {
                    self.learn_offer = None;
                }
            }
            Command::ConfirmLearn(yes) => {
                if let Some((b, _)) = self.learn_offer.take()
                    && yes
                {
                    self.bind(b);
                }
            }
            Command::SetShortcuts(list) => {
                self.config.controls.shortcuts = list;
                self.revision += 1;
            }
            Command::SetPorts(p) => self.ports = p,
            Command::SetOutPorts(p) => self.out_ports = p,
            // `spawn` ends after this round; a stepped conductor goes on.
            Command::Shutdown => {
                // What the player changed in a plugin survives the quit.
                for i in 0..KeyboardPart::ALL.len() {
                    if self.plugins.live(i) {
                        self.keep_plugin_state(i);
                    }
                }
                // A fader still moving is saved with the rest.
                if self.mix_dirty_at.is_some() || self.mix_unsaved {
                    self.mix_unsaved = false;
                    self.mix_dirty_at = None;
                    self.publish_mixes();
                }
                self.save_panel_now(now);
                self.shutdown = true;
            }
            Command::SetMapEntry(entry) => self.set_map_entry(entry),
            Command::RestartAudio => {
                if let Some(audio) = &mut self.audio {
                    audio.restart(&self.config.audio, now);
                }
            }
            Command::SetAudioDevices(hosts) => {
                self.audio_devices = hosts.into();
                self.changed = true;
            }
            Command::Notice(n) => {
                tracing::warn!("{}: {}", n.file, n.error);
                self.push_notice(n);
            }
            Command::SetBindings(b) => {
                self.bindings.store(Arc::new(b.clone()));
                self.config.controls.bindings = b;
                self.revision += 1;
            }
        }
    }

    fn control_event(&mut self, e: ControlEvent, now: Instant) {
        self.changed = true;
        match e {
            ControlEvent::Action(a) => self.action(a, now),
            ControlEvent::Value(ControlAction::Drawbar(d), v) => self.drawbar(d, v),
            ControlEvent::Value(ControlAction::StyleVolume(p), v) => {
                self.set_mix_volume(MixTarget::Style(p), Some(v), now);
            }
            ControlEvent::Value(ControlAction::SongVolume(c), v) => {
                self.set_mix_volume(MixTarget::Song(c), Some(v), now);
            }
            ControlEvent::Value(ControlAction::PartVolume(i), v) => {
                if let Some(part) = KeyboardPart::ALL.get(usize::from(i)) {
                    self.set_part_volume(*part, v);
                }
            }
            ControlEvent::Value(..) => {}
            ControlEvent::Learned(source) => {
                let Some(action) = self.learn.take() else {
                    return;
                };
                self.learning.store(false, Ordering::Relaxed);
                let b = Binding { source, action };
                // A control another action has waits for the UI to ask.
                match control_owner(&self.config.controls.bindings, &source, action) {
                    Some(other) => self.learn_offer = Some((b, other)),
                    None => self.bind(b),
                }
            }
            ControlEvent::PortLost(name) => self.port(name, false),
            ControlEvent::PortFound(name) => self.port(name, true),
        }
    }

    fn bind(&mut self, b: Binding) {
        let list = &mut self.config.controls.bindings;
        bind_control(list, b);
        self.bindings.store(Arc::new(list.clone()));
        self.revision += 1;
    }

    fn port(&mut self, name: String, connected: bool) {
        match self.ports.iter_mut().find(|(n, _)| *n == name) {
            Some(p) => p.1 = connected,
            None => self.ports.push((name, connected)),
        }
    }

    fn action(&mut self, a: ControlAction, now: Instant) {
        if self.front == Front::Song && self.song.is_some() {
            match a {
                ControlAction::StartStop => {
                    self.song_request(SongRequest::PlayPause);
                    return;
                }
                ControlAction::TempoUp => {
                    self.song_request(SongRequest::SetTempoRatio(self.song_ratio + 1));
                    return;
                }
                ControlAction::TempoDown => {
                    self.song_request(SongRequest::SetTempoRatio(
                        self.song_ratio.saturating_sub(1),
                    ));
                    return;
                }
                _ => {}
            }
        }
        if is_section_action(a) && !self.song_playing() {
            self.front = Front::Style;
        }
        let song = match a {
            ControlAction::SongPlayPause => Some(SongRequest::PlayPause),
            ControlAction::SongStop => Some(SongRequest::Stop),
            ControlAction::SongBarBack => Some(SongRequest::BarBack),
            ControlAction::SongBarForward => Some(SongRequest::BarForward),
            ControlAction::SongTempoUp => Some(SongRequest::SetTempoRatio(self.song_ratio + 1)),
            ControlAction::SongTempoDown => Some(SongRequest::SetTempoRatio(
                self.song_ratio.saturating_sub(1),
            )),
            _ => None,
        };
        if let Some(r) = song {
            if self.song.is_some() {
                self.song_request(r);
            }
            return;
        }
        match a {
            ControlAction::OpenLibrary => {
                self.open_library += 1;
                return;
            }
            ControlAction::OpenSongs => {
                self.open_songs += 1;
                return;
            }
            ControlAction::Registration(slot) => {
                let slot = usize::from(slot);
                if self.memory {
                    let name = self
                        .style
                        .as_ref()
                        .map_or_else(|| format!("Registration {}", slot + 1), |s| s.name.clone());
                    let keeps = self.stores_loop(slot);
                    self.store(slot, name, keeps);
                } else {
                    self.recall(slot);
                }
                return;
            }
            ControlAction::NextBank => {
                self.bank = (self.bank + 1) % self.banks.len().max(1);
                return;
            }
            ControlAction::PreviousBank => {
                let n = self.banks.len().max(1);
                self.bank = (self.bank + n - 1) % n;
                return;
            }
            ControlAction::SetlistNext => {
                let from = self.setlist_entry.map_or(0, |e| e + 1);
                let len = self.active_entries().len();
                if let Some(n) = (from..len).find(|n| self.usable(*n)) {
                    self.go_to_entry(n);
                }
                return;
            }
            ControlAction::SetlistPrevious => {
                if let Some(e) = self.setlist_entry
                    && let Some(n) = (0..e).rev().find(|n| self.usable(*n))
                {
                    self.go_to_entry(n);
                }
                return;
            }
            ControlAction::SetlistSelect(n) => {
                let n = usize::from(n);
                if self.usable(n) {
                    self.go_to_entry(n);
                } else {
                    tracing::info!("setlist entry {} cannot be played", n + 1);
                }
                return;
            }
            ControlAction::Pad(n) => {
                self.send(RenderCommand::Pad(crate::pads::PadRequest::Press(n)));
                return;
            }
            ControlAction::PadsStop => {
                self.send(RenderCommand::Pad(crate::pads::PadRequest::StopAll));
                return;
            }
            ControlAction::Mic => {
                // Nothing to hear without an open microphone.
                if self.mic_stream.is_none() && !self.mic_on {
                    return;
                }
                self.mic_on = !self.mic_on;
                self.send(RenderCommand::SetMicOn(self.mic_on));
                return;
            }
            ControlAction::Record => {
                if self.recording.is_some() {
                    self.finish_recording();
                } else {
                    self.start_recording(now);
                }
                return;
            }
            ControlAction::Harmony => {
                let mut cfg = self.config.clone();
                cfg.arranger.harmony.enabled = !cfg.arranger.harmony.enabled;
                self.set_config(cfg);
                return;
            }
            ControlAction::AutoFill => {
                let mut cfg = self.config.clone();
                cfg.arranger.fill_on_change = !cfg.arranger.fill_on_change;
                self.set_config(cfg);
                return;
            }
            ControlAction::ChordRecord => {
                self.press_loop(LoopRequest::Record);
                return;
            }
            ControlAction::ChordLoop => {
                self.press_loop(LoopRequest::Loop);
                return;
            }
            ControlAction::StylePreset(n) => {
                self.apply_preset(usize::from(n));
                return;
            }
            ControlAction::RotarySpeed => {
                self.rotary_fast = !self.rotary_fast;
                self.send(RenderCommand::SetRotaryFast(self.rotary_fast));
                self.changed = true;
                return;
            }
            ControlAction::StageMode => {
                self.config.ui.stage_mode = !self.config.ui.stage_mode;
                self.revision += 1;
                return;
            }
            ControlAction::StoreMode => {
                self.memory = !self.memory;
                return;
            }
            _ => {}
        }
        if a == ControlAction::TapTempo {
            let us = now.duration_since(self.start).as_micros();
            let us = u64::try_from(us).unwrap_or(u64::MAX);
            if let Some(tempo) = self.tap.tap(us, self.config.arranger.tap_taps) {
                self.request(Request::SetTempo(tempo));
            }
            return;
        }
        // The render owns the switches (a start clears sync start, an
        // ending restores it): act on what it holds.
        let t = self.transport();
        let state = ActionState {
            tempo: self.link.telemetry.tempo(),
            accompaniment: t.accompaniment,
            sync_start: t.sync_start,
            sync_stop: t.sync_stop,
        };
        if let Some(r) = a.request(&state) {
            self.request(r);
        }
    }

    fn request(&mut self, r: Request) {
        self.send(RenderCommand::Transport(r));
    }

    fn song_playing(&self) -> bool {
        SongState::from_u32(self.link.telemetry.song_state()) == SongState::Playing
    }

    fn song_request(&mut self, r: SongRequest) {
        if self.song.is_none() {
            return;
        }
        let r = match r {
            SongRequest::PlayPause => {
                self.front = Front::Song;
                r
            }
            SongRequest::SetTempoRatio(ratio) => {
                let ratio = ratio.clamp(SONG_RATIO_MIN, SONG_RATIO_MAX);
                self.song_ratio = ratio;
                SongRequest::SetTempoRatio(ratio)
            }
            SongRequest::SetMute(ch, on) => {
                set_bit(&mut self.song_mutes, ch, on);
                r
            }
            SongRequest::SetSolo(ch, on) => {
                set_bit(&mut self.song_solos, ch, on);
                r
            }
            _ => r,
        };
        self.send(RenderCommand::Song(r));
    }

    /// Resolves every sound `song` asks for; with each channel's sound
    /// name.
    fn song_sounds(&mut self, song: &Song) -> (Arc<SongSounds>, Vec<SongChannel>) {
        let mut sounds: Vec<SongSound> = Vec::new();
        let mut names: Vec<((bool, u16, u8), Option<String>)> = Vec::new();
        for (ch, bank, program) in song.programs() {
            let perc = ch == 9;
            if sounds
                .iter()
                .any(|s| s.percussion_channel == perc && s.bank == bank && s.program == program)
            {
                continue;
            }
            let msb = (bank >> 7) as u8;
            let req = SoundRequest {
                msb,
                lsb: (bank & 0x7F) as u8,
                program,
                drum: perc,
            };
            let drum = perc || self.config.sound.drum_bank_msbs.contains(&msb);
            let r = resolve_sound(
                &self.sound_map,
                &req,
                &self.config.sound.drum_bank_msbs,
                &self.sources,
            );
            self.note_substitution(bank, program, r.level);
            let name = r.sound.and_then(|s| self.sources.describe(s)).map(|d| d.1);
            sounds.push(SongSound {
                percussion_channel: perc,
                bank,
                program,
                drum,
                instrument: r.instrument,
                adjust: r.adjust,
            });
            names.push(((perc, bank, program), name));
        }
        let channels = (0u8..)
            .zip(song.channels.iter())
            .map(|(ch, info)| SongChannel {
                has_notes: info.has_notes,
                sound: names
                    .iter()
                    .find(|(k, _)| *k == (ch == 9, info.bank, info.program))
                    .and_then(|(_, n)| n.clone()),
            })
            .collect();
        (Arc::new(SongSounds { sounds }), channels)
    }

    fn note_substitution(&mut self, bank: u16, program: u8, level: Fallback) {
        if !matches!(level, Fallback::Exact | Fallback::SameMsbProgram)
            && self.reported.insert((bank, program))
        {
            self.substitutions.push(Substitution {
                bank,
                program,
                level,
            });
        }
    }

    fn song_loaded(&mut self, path: PathBuf, result: Result<SongFile, LoadError>) {
        self.loading.retain(|p| *p != path);
        match result {
            Ok(_) if self.wanted_song.as_ref().is_some_and(|w| *w != path) => {
                tracing::debug!("{} loaded too late; not used", path.display());
            }
            Ok(SongFile {
                song,
                lyrics,
                score,
            }) => {
                let (sounds, channels) = self.song_sounds(&song);
                self.song = Some(SongInfo {
                    name: stem(&path),
                    title: lyrics.title.clone(),
                    lyrics,
                    path,
                    bars: song.bars(),
                    channels,
                    score,
                });
                self.song_ratio = 100;
                self.song_mutes = 0;
                self.song_solos = 0;
                self.front = Front::Song;
                self.send(RenderCommand::LoadSong {
                    song: Arc::clone(&song),
                    sounds,
                });
                self.apply_mix(true);
                self.song_data = Some(song);
                if let Some((p, ratio, mutes, solos)) = self.on_song_load.take()
                    && self.song.as_ref().is_some_and(|s| s.path == p)
                {
                    self.apply_song_settings(ratio, mutes, solos);
                }
            }
            Err(e) => self.message(&path, &e),
        }
    }

    /// The song's sounds again (the sources or the sound map changed).
    fn resolve_song(&mut self) {
        let Some(song) = self.song_data.clone() else {
            return;
        };
        let (sounds, channels) = self.song_sounds(&song);
        if let Some(info) = &mut self.song {
            info.channels = channels;
        }
        self.send(RenderCommand::SetSongSounds(sounds));
    }

    /// The transport's switches as the render last published them.
    fn transport(&self) -> TransportView {
        TransportView::from_bits(self.link.telemetry.transport())
    }

    fn set_config(&mut self, mut cfg: Config) {
        let old = &self.config;
        cfg.sound.sources.clone_from(&old.sound.sources);
        cfg.sound.keyboard.clone_from(&old.sound.keyboard);
        cfg.sound.inserts = old.sound.inserts;
        cfg.sound
            .keyboard_plugins
            .clone_from(&old.sound.keyboard_plugins);
        cfg.controls.bindings.clone_from(&old.controls.bindings);
        cfg.controls.shortcuts.clone_from(&old.controls.shortcuts);
        cfg.setlists.active.clone_from(&old.setlists.active);
        cfg.arranger.split_point = old.arranger.split_point;
        cfg.library.folders.clone_from(&old.library.folders);
        cfg.plugins.folders.clone_from(&old.plugins.folders);
        for w in cfg.validate() {
            tracing::warn!("{}: {}", w.field, w.message);
        }
        if cfg.mixer.remembered_files != self.config.mixer.remembered_files
            && self.mixes.set_limit(cfg.mixer.remembered_files as usize)
        {
            self.mix_unsaved = true;
        }
        if cfg.arranger != self.config.arranger {
            self.send(RenderCommand::SetArranger(cfg.arranger.clone()));
        }
        if cfg.chord_loop != self.config.chord_loop {
            self.send(RenderCommand::SetLoopConfig(cfg.chord_loop));
            self.send_loop_blank(cfg.chord_loop.max_bars);
        }
        if cfg.midi.touch != self.config.midi.touch {
            self.send(RenderCommand::SetTouch(Box::new(cfg.midi.touch.clone())));
        }
        if cfg.sound != self.config.sound {
            self.send(RenderCommand::SetEffects(EffectSettings::from_config(&cfg)));
        }
        if cfg.mic != self.config.mic {
            self.send(RenderCommand::SetVoice(fk_synth::fx::VoiceSettings::from(
                &cfg.mic,
            )));
        }
        if cfg.midi_out.groups != self.config.midi_out.groups {
            self.send(RenderCommand::SetMidiOut(cfg.midi_out.groups));
        }
        let pads_changed = cfg.pads != self.config.pads;
        self.config = cfg;
        self.revision += 1;
        if pads_changed {
            self.sync_pads();
        }
    }

    /// Loads the pad files that changed and gives every pad its settings.
    fn sync_pads(&mut self) {
        for n in 0..crate::pads::PADS {
            let wanted = self
                .config
                .pads
                .files
                .get(n)
                .cloned()
                .flatten()
                .map(PathBuf::from);
            let Some(asked) = self.pad_paths.get_mut(n) else {
                continue;
            };
            let flags = (
                self.config.pads.looped.get(n).copied().unwrap_or(false),
                !self.config.pads.fixed.get(n).copied().unwrap_or(false),
            );
            let mut send = self.pad_flags.get(n) != Some(&flags);
            if *asked != wanted {
                send = true;
                asked.clone_from(&wanted);
                if let Some(phrase) = self.phrases.get_mut(n) {
                    *phrase = None;
                }
                if let Some(path) = wanted {
                    self.loading.push(path.clone());
                    self.loader.submit(Job::Pad {
                        path,
                        max_bytes: self.config.limits.max_smf_bytes,
                    });
                }
            }
            if send {
                self.send_pad(n);
            }
        }
        self.changed = true;
    }

    /// Pad `n`'s phrase and settings to the render.
    fn send_pad(&mut self, n: usize) {
        let p = &self.config.pads;
        let (looped, transpose) = (
            p.looped.get(n).copied().unwrap_or(false),
            !p.fixed.get(n).copied().unwrap_or(false),
        );
        if let Some(f) = self.pad_flags.get_mut(n) {
            *f = (looped, transpose);
        }
        let cmd = RenderCommand::SetPad {
            pad: n as u8,
            phrase: self.phrases.get(n).cloned().flatten(),
            looped,
            transpose,
        };
        self.send(cmd);
    }

    /// Pad `n`'s sound: its phrase's program through the sound map, on
    /// keyboard channel 5 + n.
    fn install_pad(&mut self, n: usize) {
        let Some(phrase) = self.phrases.get(n).cloned().flatten() else {
            return;
        };
        let req = SoundRequest {
            msb: (phrase.bank >> 7) as u8,
            lsb: (phrase.bank & 0x7F) as u8,
            program: phrase.program,
            drum: phrase.drum,
        };
        let sound = self
            .sound_map
            .resolve(&req, &self.config.sound.drum_bank_msbs, &self.sources)
            .sound;
        self.send(RenderCommand::SetInstrument {
            group: KEYBOARD as u8,
            channel: crate::pads::FIRST_CHANNEL + n as u8,
            instrument: sound.and_then(|s| self.sources.instrument(s)),
            adjust: SoundAdjust::NEUTRAL,
        });
    }

    fn pad_loaded(&mut self, path: PathBuf, result: Result<Arc<crate::pads::Phrase>, LoadError>) {
        self.loading.retain(|p| *p != path);
        for n in 0..crate::pads::PADS {
            if self.pad_paths.get(n).cloned().flatten().as_ref() != Some(&path) {
                continue;
            }
            match &result {
                Ok(phrase) => {
                    if let Some(slot) = self.phrases.get_mut(n) {
                        *slot = Some(phrase.clone());
                    }
                    self.install_pad(n);
                }
                Err(e) => tracing::warn!("pad {}: {}: {e:?}", n + 1, path.display()),
            }
            self.send_pad(n);
        }
        self.changed = true;
    }

    fn load_source(&mut self, path: PathBuf) {
        self.loading.push(path.clone());
        self.source_queue.push_back(path);
        self.next_source();
    }

    fn next_source(&mut self) {
        if self.source_busy {
            return;
        }
        let Some(path) = self.source_queue.pop_front() else {
            return;
        };
        self.source_busy = true;
        let left = self
            .config
            .limits
            .max_sample_memory_bytes
            .saturating_sub(self.sources.memory());
        let mut options = LoadOptions::from_config(&self.config);
        options.max_sample_bytes = left;
        self.loader.submit(Job::Source { path, options });
    }

    fn set_zones(&mut self, z: ZoneSettings) {
        self.zones = z;
        self.config.arranger.split_point = z.split_point;
        self.revision += 1;
        self.send(RenderCommand::SetZones(z));
    }

    fn set_octave(&mut self, part: KeyboardPart, octave: i8) {
        let octave = octave.clamp(-2, 2);
        if let Some(o) = self.octaves.get_mut(part_index(part)) {
            *o = octave;
        }
        self.send(RenderCommand::SetOctave { part, octave });
    }

    fn set_organ(&mut self, part: KeyboardPart, settings: Option<fk_model::organ::OrganSettings>) {
        let settings = settings.map(|mut s| {
            s.sanitize();
            s
        });
        if let Some(o) = self.organs.get_mut(part_index(part)) {
            if *o == settings {
                return;
            }
            *o = settings;
        }
        self.send(RenderCommand::SetOrgan { part, settings });
    }

    fn set_arp(&mut self, part: KeyboardPart, settings: fk_model::arpeggio::ArpSettings) {
        if part == KeyboardPart::Left {
            return;
        }
        let mut settings = settings;
        settings.sanitize();
        if let Some(a) = self.arps.get_mut(part_index(part)) {
            if *a == settings {
                return;
            }
            *a = settings;
        }
        self.send(RenderCommand::SetArp { part, settings });
    }

    /// A drawbar controller moved: drawbar `d` of every part playing the
    /// organ follows it (R59).
    fn drawbar(&mut self, d: u8, value: u8) {
        let level = ((u32::from(value.min(127)) * 8 + 63) / 127) as u8;
        for part in KeyboardPart::ALL {
            let Some(Some(mut o)) = self.organs.get(part_index(part)).copied() else {
                continue;
            };
            if let Some(bar) = o.drawbars.get_mut(usize::from(d)) {
                *bar = level;
            }
            self.set_organ(part, Some(o));
        }
    }

    fn set_insert(&mut self, part: KeyboardPart, settings: InsertSettings) {
        let changed = self.apply_insert(part, settings);
        // A gesture's previews already changed it: save now.
        if changed || std::mem::take(&mut self.insert_unsaved) {
            self.revision += 1;
        }
    }

    /// Sets the insert without saving the configuration (a drag).
    fn preview_insert(&mut self, part: KeyboardPart, settings: InsertSettings) {
        if self.apply_insert(part, settings) {
            self.insert_unsaved = true;
            self.changed = true;
        }
    }

    /// Stores and sends a part's insert; whether it changed.
    fn apply_insert(&mut self, part: KeyboardPart, mut settings: InsertSettings) -> bool {
        settings.sanitize();
        match self.config.sound.inserts.get_mut(part_index(part)) {
            Some(i) if *i != settings => {
                *i = settings;
                self.send(RenderCommand::SetInsert { part, settings });
                true
            }
            _ => false,
        }
    }

    /// The path whose mix the style (or song) faders change; none for the
    /// style editor's style, which plays its own volumes.
    fn mix_path(&self, song: bool) -> Option<String> {
        let path = if song {
            self.song.as_ref().map(|s| &s.path)
        } else if self.editor.is_some() {
            None
        } else {
            self.style.as_ref().map(|s| &s.path)
        };
        path.filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_string_lossy().into_owned())
    }

    /// The render group and first channel of the style (or song) faders.
    fn mix_channels(song: bool) -> (u8, u8) {
        if song {
            (crate::SONG as u8, 0)
        } else {
            (ACCOMPANIMENT as u8, 8)
        }
    }

    /// A style or song was loaded: its remembered overrides apply, and
    /// the previous file's are cleared (R70).
    pub(crate) fn apply_mix(&mut self, song: bool) {
        let recalled = self
            .mix_path(song)
            .and_then(|p| self.mixes.recall(&p))
            .unwrap_or_default();
        let (group, first) = Self::mix_channels(song);
        let overrides: &mut [Option<u8>] = if song {
            &mut self.song_overrides
        } else {
            &mut self.style_overrides
        };
        let mut sends = Vec::with_capacity(overrides.len());
        for (i, o) in overrides.iter_mut().enumerate() {
            *o = recalled.get(i).copied().flatten();
            sends.push(RenderCommand::SetMixVolume {
                group,
                channel: first + i as u8,
                value: *o,
            });
        }
        for c in sends {
            self.send(c);
        }
    }

    /// A fader moved (R69): the render plays it, and the file's mix is
    /// remembered and saved once the faders rest.
    fn set_mix_volume(&mut self, target: MixTarget, value: Option<u8>, now: Instant) {
        let value = value.map(|v| v.min(127));
        let (song, index) = match target {
            MixTarget::Style(p) => (false, p),
            MixTarget::Song(c) => (true, c),
        };
        let slot = if song {
            self.song_overrides.get_mut(usize::from(index))
        } else {
            self.style_overrides.get_mut(usize::from(index))
        };
        let Some(slot) = slot else {
            return;
        };
        *slot = value;
        let (group, first) = Self::mix_channels(song);
        self.send(RenderCommand::SetMixVolume {
            group,
            channel: first + index,
            value,
        });
        self.mix_changed(song, now);
    }

    /// Clears the style's (or song's) overrides and forgets its mix.
    fn reset_mix(&mut self, song: bool, now: Instant) {
        let n = if song { 16u8 } else { 8 };
        for i in 0..n {
            let target = if song {
                MixTarget::Song(i)
            } else {
                MixTarget::Style(i)
            };
            self.set_mix_volume(target, None, now);
        }
        self.mix_changed(song, now);
    }

    /// The overrides of the loaded style (or song) changed: remember them.
    fn mix_changed(&mut self, song: bool, now: Instant) {
        self.changed = true;
        let Some(path) = self.mix_path(song) else {
            return;
        };
        let limit = self.config.mixer.remembered_files as usize;
        let overrides: &[Option<u8>] = if song {
            &self.song_overrides
        } else {
            &self.style_overrides
        };
        self.mixes.remember(&path, overrides, limit);
        self.mix_dirty_at = Some(now);
    }

    /// R71: a registration's mix becomes the remembered mix of its style
    /// and song (the loaded ones when it keeps them), and applies at once
    /// to a file already loaded; the load applies it otherwise.
    fn recall_mix(&mut self, reg: &Registration) {
        let limit = self.config.mixer.remembered_files as usize;
        let sets = [
            (
                false,
                reg.style_volumes.as_ref().map(<[Option<u8>; 8]>::as_slice),
                reg.style.clone(),
            ),
            (
                true,
                reg.song_volumes.as_ref().map(<[Option<u8>; 16]>::as_slice),
                reg.song.clone(),
            ),
        ];
        for (song, volumes, path) in sets {
            let Some(volumes) = volumes else {
                continue;
            };
            let loaded = self.mix_path(song);
            let Some(path) = path.or_else(|| loaded.clone()) else {
                continue;
            };
            self.mixes.remember(&path, volumes, limit);
            self.mix_unsaved = true;
            if loaded.as_deref() == Some(path.as_str()) {
                self.apply_mix(song);
            }
        }
    }

    /// Saves the mixes once the faders have rested for the configured
    /// delay: one write per gesture, from the mouse or a controller.
    fn save_mixes_when_rested(&mut self, now: Instant) {
        if std::mem::take(&mut self.mix_unsaved) {
            self.mix_dirty_at = Some(now);
        }
        let delay = Duration::from_millis(u64::from(self.config.tuning.mix_save_delay_ms));
        if let Some(at) = self.mix_dirty_at
            && now.saturating_duration_since(at) >= delay
        {
            self.mix_dirty_at = None;
            self.publish_mixes();
        }
    }

    /// Publishes the memory for the services thread to save: once per
    /// gesture, as copying a large memory on every fader move would cost;
    /// never before the memory read at start arrived.
    fn publish_mixes(&mut self) {
        if !self.mixes_loaded {
            return;
        }
        self.shown_mixes = Arc::new(self.mixes.clone());
        self.mixes_revision += 1;
        self.changed = true;
    }

    fn set_part_volume(&mut self, part: KeyboardPart, value: u8) {
        let value = value.min(127);
        if let Some(v) = self.part_volumes.get_mut(part_index(part)) {
            *v = value;
        }
        self.send(RenderCommand::Channel {
            group: KEYBOARD as u8,
            msg: MidiMessage::ControlChange {
                ch: part_index(part) as u8,
                cc: 7,
                value,
            },
        });
    }

    fn set_group_volume(&mut self, group: u8, gain: f32) {
        if let Some(g) = self.group_volumes.get_mut(usize::from(group)) {
            *g = gain;
        }
        self.send(RenderCommand::SetGroupVolume { group, gain });
    }

    /// The selected bank changed: it is saved next round.
    fn banks_changed(&mut self) {
        if let Some(b) = self.banks.get_mut(self.bank) {
            b.revision += 1;
        }
        self.banks_revision += 1;
        self.shown_banks = Arc::new(self.banks.clone());
    }

    /// Whether `slot` is one of the slots a bank shows.
    fn slot_in_range(&self, slot: usize) -> bool {
        let ok = slot < self.config.registration.slots_per_bank as usize;
        if !ok {
            tracing::info!("registration slot {} is not in use", slot + 1);
        }
        ok
    }

    /// Keeps the current set-up in `slot` of the selected bank.
    fn store(&mut self, slot: usize, name: String, chord_loop: bool) {
        self.memory = false;
        if !self.slot_in_range(slot) {
            return;
        }
        let mut reg = self.capture(name);
        if chord_loop {
            reg.chord_loop = self.chord_loop.as_deref().cloned();
        }
        let Some(bank) = self.banks.get_mut(self.bank) else {
            return;
        };
        if bank.slots.len() <= slot {
            bank.slots.resize(slot + 1, None);
        }
        if let Some(s) = bank.slots.get_mut(slot) {
            *s = Some(reg);
        }
        self.banks_changed();
    }

    /// The current set-up as a registration.
    fn capture(&mut self, name: String) -> Registration {
        let t = self.transport();
        let song_front = self.front == Front::Song && self.song.is_some();
        let plugins: [Option<PluginSound>; 4] = std::array::from_fn(|i| {
            self.plugins
                .capture(i)
                .or_else(|| self.config.sound.keyboard_plugins.get(i).cloned().flatten())
        });
        let parts = std::array::from_fn(|i| PartSettings {
            sound: self.config.sound.keyboard.get(i).cloned().flatten(),
            volume: self
                .part_volumes
                .get(i)
                .copied()
                .unwrap_or(DEFAULT_PART_VOLUME),
            octave: self.octaves.get(i).copied().unwrap_or(0),
            on: KeyboardPart::ALL
                .get(i)
                .is_some_and(|p| self.zones.enabled.contains(*p)),
            insert: self
                .config
                .sound
                .inserts
                .get(i)
                .copied()
                .unwrap_or_default(),
            plugin: plugins.get(i).cloned().flatten(),
            organ: self.organs.get(i).copied().flatten(),
            arp: self.arps.get(i).copied().unwrap_or_default(),
        });
        let s = &self.config.sound;
        Registration {
            name,
            style: self
                .style
                .as_ref()
                .map(|s| s.path.to_string_lossy().into_owned()),
            tempo: self.link.telemetry.tempo(),
            variation: Variation::from_index(t.variation).unwrap_or(Variation::A),
            sync_start: t.sync_start,
            sync_stop: t.sync_stop,
            accompaniment: t.accompaniment,
            transpose: t.transpose,
            mutes: t.mutes,
            parts,
            split_point: self.zones.split_point,
            left_chords: self.zones.accompaniment,
            chord_mode: self.config.arranger.chord_mode,
            harmony: self.config.arranger.harmony.enabled,
            pads: self.config.pads.files.clone(),
            harmony_type: self.config.arranger.harmony.kind,
            reverb_type: s.reverb_type,
            chorus_type: s.chorus_type,
            eq_low_db: s.eq_low_db,
            eq_mid_db: s.eq_mid_db,
            eq_high_db: s.eq_high_db,
            song: song_front
                .then(|| {
                    self.song
                        .as_ref()
                        .map(|s| s.path.to_string_lossy().into_owned())
                })
                .flatten(),
            song_tempo_ratio: if song_front { self.song_ratio } else { 100 },
            song_mutes: if song_front { self.song_mutes } else { 0 },
            song_solos: if song_front { self.song_solos } else { 0 },
            // Without a style there is no mix to keep (R71).
            style_volumes: self.style.is_some().then_some(self.style_overrides),
            song_volumes: song_front.then_some(self.song_overrides),
            chord_loop: None,
        }
    }

    /// The chord loop the render just recorded and plays: kept for the
    /// registrations; the next recording needs a blank (R75).
    /// A recording ended, unless a recall since then replaces it: `loads`
    /// is the last loop the render had by then.
    fn loop_recorded(&mut self, l: Arc<ChordLoop>, loads: u32) {
        if loads == self.loop_loads {
            self.chord_loop = Some(l);
            self.loop_fresh = true;
            self.changed = true;
        }
        self.send_loop_blank(self.config.chord_loop.max_bars);
    }

    fn send_loop_blank(&mut self, max_bars: u32) {
        let blank = Arc::new(ChordLoop::blank(max_bars));
        self.send(RenderCommand::SetLoopBlank(blank));
    }

    /// A kept chord loop comes back (R80).
    fn load_loop(&mut self, l: ChordLoop) {
        let l = Arc::new(l);
        self.chord_loop = Some(Arc::clone(&l));
        self.changed = true;
        self.loop_loads = self.loop_loads.wrapping_add(1);
        self.send(RenderCommand::LoadChordLoop(l, self.loop_loads));
    }

    /// Whether storing a registration keeps the chord loop unless told
    /// otherwise (R80).
    fn stores_loop(&self, slot: usize) -> bool {
        let looping = LoopView::from_bits(self.link.telemetry.chord_loop()).looping;
        let slot = self
            .banks
            .get(self.bank)
            .and_then(|b| b.slots.get(slot)?.as_ref());
        self.loop_info().is_some_and(|l| l.stores(looping, slot))
    }

    fn loop_info(&self) -> Option<LoopInfo> {
        self.chord_loop.as_ref().map(|l| LoopInfo {
            chords: Arc::clone(l),
            fresh: self.loop_fresh,
        })
    }

    /// A press of one of the loop's keys; the loop is the style's, so with a
    /// song in front they do nothing.
    fn press_loop(&mut self, r: LoopRequest) {
        if self.front == Front::Style {
            self.send(RenderCommand::ChordLoop(r));
        }
    }

    /// The chord loop waits while a preview or the style editor plays.
    fn sync_loop_suspension(&mut self) {
        let wanted = self.previewing() || self.editor.is_some();
        if wanted != self.loop_suspended {
            self.loop_suspended = wanted;
            self.send(RenderCommand::SuspendLoop(wanted));
        }
    }

    fn setlists_changed(&mut self) {
        self.setlist_edited(self.setlist);
    }

    /// Setlist `at` changed: bump its revision and publish.
    fn setlist_edited(&mut self, at: usize) {
        if let Some(l) = self.setlists.get_mut(at) {
            l.revision += 1;
        }
        self.setlists_revision += 1;
        self.shown_setlists = Arc::new(self.setlists.clone());
    }

    /// The setlist kept in `file`.
    fn setlist_at(&self, file: &str) -> Option<usize> {
        self.setlists.iter().position(|l| l.file == file)
    }

    /// Makes setlist `n` the one in use, remembered by name.
    fn select_setlist(&mut self, n: usize) {
        self.setlist = n;
        if let Some(name) = self.setlists.get(n).map(|l| l.name.clone())
            && self.config.setlists.active != name
        {
            self.config.setlists.active = name;
            self.revision += 1;
        }
    }

    fn active_entries(&self) -> &[SetlistEntry] {
        self.setlists
            .get(self.setlist)
            .map_or(&[], |l| l.entries.as_slice())
    }

    /// Where entry `n` of the setlist in use points: a bank index and a
    /// slot holding a registration.
    fn entry_target(&self, n: usize) -> Option<(usize, usize)> {
        let e = self.active_entries().get(n)?;
        let bank = self.banks.iter().position(|b| b.name == e.bank)?;
        let slot = usize::from(e.slot);
        let held = self
            .banks
            .get(bank)
            .and_then(|b| b.slots.get(slot))
            .is_some_and(Option::is_some);
        (held && slot < self.config.registration.slots_per_bank as usize).then_some((bank, slot))
    }

    /// The song file entry `n` of the setlist in use loads, if it is a
    /// song entry.
    fn entry_song(&self, n: usize) -> Option<PathBuf> {
        self.active_entries()
            .get(n)?
            .song
            .as_ref()
            .map(PathBuf::from)
    }

    fn usable(&self, n: usize) -> bool {
        match self.entry_song(n) {
            // A song whose file is gone is skipped like a missing slot.
            Some(p) => p.is_file(),
            None => self.entry_target(n).is_some(),
        }
    }

    /// Goes to entry `n`: loads its song cued, or selects its bank and
    /// recalls its slot.
    fn go_to_entry(&mut self, n: usize) {
        if let Some(p) = self.entry_song(n) {
            if p.is_file() {
                self.setlist_entry = Some(n);
                self.on_song_load = None;
                self.open_song(p);
            }
            return;
        }
        let Some((bank, slot)) = self.entry_target(n) else {
            return;
        };
        self.setlist_entry = Some(n);
        self.bank = bank;
        self.recall(slot);
    }

    /// Sets up the keyboard parts as the style's preset `n` says: each
    /// part's sound (through the sound map, replacing a plugin; a sound
    /// that resolves to nothing leaves the part as it is) and volume; the
    /// accompaniment goes on. Which parts are on is left alone: the
    /// preset's sounds do not say it (Phase 5 design §5.2). Nothing happens
    /// during a style preview, whose presets are not the loaded style's.
    fn apply_preset(&mut self, n: usize) {
        if self.previewing() {
            return;
        }
        let Some(preset) = self.presets.get(n).copied() else {
            return;
        };
        self.request(Request::Accompaniment(true));
        for (i, part) in KeyboardPart::ALL.into_iter().enumerate() {
            let Some(p) = preset.parts.get(i).copied().flatten() else {
                continue;
            };
            let req = SoundRequest {
                msb: (p.bank >> 7) as u8,
                lsb: (p.bank & 0x7F) as u8,
                program: p.program,
                drum: false,
            };
            let choice = self
                .sound_map
                .resolve(&req, &self.config.sound.drum_bank_msbs, &self.sources)
                .sound
                .and_then(|s| self.sources.choice(s));
            if let Some(choice) = choice {
                if self
                    .config
                    .sound
                    .keyboard_plugins
                    .get(i)
                    .is_some_and(Option::is_some)
                {
                    self.set_keyboard_plugin(part, None);
                }
                if let Some(slot) = self.config.sound.keyboard.get_mut(i)
                    && slot.as_ref() != Some(&choice)
                {
                    *slot = Some(choice);
                    self.revision += 1;
                    self.install_keyboard(part);
                }
            }
            self.set_part_volume(part, p.volume);
        }
    }

    /// Applies `slot` of the selected bank, leaving the frozen groups
    /// alone. Never starts or stops the style.
    fn recall(&mut self, slot: usize) {
        if !self.slot_in_range(slot) {
            return;
        }
        let Some(reg) = self
            .banks
            .get(self.bank)
            .and_then(|b| b.slots.get(slot))
            .cloned()
            .flatten()
        else {
            tracing::info!("registration slot {} is empty", slot + 1);
            return;
        };
        self.recalled = self
            .banks
            .get(self.bank)
            .map(|b| (b.name.clone(), u8::try_from(slot).unwrap_or(u8::MAX)));
        let freeze = self.config.registration.freeze.clone();
        let frozen = |g: FreezeGroup| freeze.contains(&g);
        // The registration's style replaces a previewed one; with none to
        // load, the style from before the preview comes back.
        self.end_preview(frozen(FreezeGroup::Style) || reg.style.is_none());
        let (style, sounds, split, transpose, effects) = (
            !frozen(FreezeGroup::Style),
            !frozen(FreezeGroup::Sounds),
            !frozen(FreezeGroup::Split),
            !frozen(FreezeGroup::Transpose),
            !frozen(FreezeGroup::Effects),
        );
        self.request(Request::SetSyncStart(reg.sync_start));
        self.request(Request::SetSyncStop(reg.sync_stop));
        self.request(Request::Accompaniment(reg.accompaniment));
        if style {
            self.recall_mix(&reg);
            // Absolute: a second recall in the same round must not undo
            // this one (the transport view lags the requests sent).
            self.request(Request::SetMutes(reg.mutes));
            let then = vec![
                Request::SetTempo(reg.tempo),
                Request::Variation(reg.variation),
            ];
            match reg.style.as_ref().map(PathBuf::from) {
                Some(p) if self.style.as_ref().map(|s| &s.path) != Some(&p) => {
                    self.on_load = Some((p.clone(), then));
                    self.open_style(p);
                }
                _ => {
                    // The loaded style stays: a load still on its way (an
                    // earlier recall or open) must not replace it.
                    self.on_load = None;
                    self.wanted_style = self.style.as_ref().map(|s| s.path.clone());
                    for r in then {
                        self.request(r);
                    }
                }
            }
        }
        if style {
            self.recall_song(&reg);
            if let Some(l) = reg.chord_loop.clone() {
                self.load_loop(l);
            }
        }
        self.loop_fresh = false;
        if transpose {
            self.request(Request::SetTranspose(reg.transpose));
        }
        let mut zones = self.zones;
        if sounds {
            for (i, part) in KeyboardPart::ALL.into_iter().enumerate() {
                let Some(p) = reg.parts.get(i) else {
                    continue;
                };
                if let Some(k) = self.config.sound.keyboard.get_mut(i)
                    && *k != p.sound
                {
                    k.clone_from(&p.sound);
                    self.revision += 1;
                    self.install_keyboard(part);
                }
                if self.config.sound.keyboard_plugins.get(i) != Some(&p.plugin) {
                    self.set_keyboard_plugin(part, p.plugin.clone());
                }
                self.set_part_volume(part, p.volume);
                self.set_octave(part, p.octave);
                self.set_insert(part, p.insert);
                self.set_organ(part, p.organ);
                self.set_arp(part, p.arp);
                if p.on {
                    zones.enabled.insert(part);
                } else {
                    zones.enabled.remove(part);
                }
            }
        }
        if split {
            zones.split_point = reg.split_point;
            zones.accompaniment = reg.left_chords;
        }
        if zones != self.zones {
            self.set_zones(zones);
        }
        let mut cfg = self.config.clone();
        if split {
            cfg.arranger.chord_mode = reg.chord_mode;
        }
        if style {
            for (file, kept) in cfg.pads.files.iter_mut().zip(&reg.pads) {
                if kept.is_some() {
                    file.clone_from(kept);
                }
            }
        }
        if sounds {
            cfg.arranger.harmony.enabled = reg.harmony;
            cfg.arranger.harmony.kind = reg.harmony_type;
        }
        if effects {
            cfg.sound.reverb_type = reg.reverb_type;
            cfg.sound.chorus_type = reg.chorus_type;
            cfg.sound.eq_low_db = reg.eq_low_db;
            cfg.sound.eq_mid_db = reg.eq_mid_db;
            cfg.sound.eq_high_db = reg.eq_high_db;
        }
        if cfg != self.config {
            self.set_config(cfg);
        }
    }

    fn open_song(&mut self, path: PathBuf) {
        if self.editor.as_ref().is_some_and(|e| e.recording.is_some()) {
            tracing::info!(
                "{}: not opened while the style editor records",
                path.display()
            );
            return;
        }
        // A song and a style preview never play together.
        self.end_preview(true);
        if self.wanted_song.as_ref() == Some(&path) && self.loading.contains(&path) {
            // Already on its way: that load takes the newest settings.
            return;
        }
        self.wanted_song = Some(path.clone());
        self.loading.push(path.clone());
        self.loader.submit(Job::Song {
            path,
            max_bytes: self.config.limits.max_smf_bytes,
        });
    }

    /// A registration's song ratio, mutes and solos on the loaded song.
    fn apply_song_settings(&mut self, ratio: u16, mutes: u16, solos: u16) {
        self.song_request(SongRequest::SetTempoRatio(ratio));
        for ch in 0..16u8 {
            let bit = 1u16 << ch;
            if (self.song_mutes & bit != 0) != (mutes & bit != 0) {
                self.song_request(SongRequest::SetMute(ch, mutes & bit != 0));
            }
            if (self.song_solos & bit != 0) != (solos & bit != 0) {
                self.song_request(SongRequest::SetSolo(ch, solos & bit != 0));
            }
        }
    }

    /// The song part of a recall (the style group not frozen): the
    /// registration's song loads cued and comes to the front; without
    /// one, the style comes to the front unless a song is playing.
    fn recall_song(&mut self, reg: &Registration) {
        let settings = (reg.song_tempo_ratio, reg.song_mutes, reg.song_solos);
        match reg.song.as_ref().map(PathBuf::from) {
            Some(p) if self.song.as_ref().is_some_and(|s| s.path == p) => {
                self.on_song_load = None;
                self.wanted_song = Some(p);
                self.apply_song_settings(settings.0, settings.1, settings.2);
                self.front = Front::Song;
            }
            Some(p) => {
                self.on_song_load = Some((p.clone(), settings.0, settings.1, settings.2));
                self.open_song(p);
            }
            None => {
                // A song still loading for an earlier recall is not wanted
                // any more: the loaded one stays.
                self.on_song_load = None;
                self.wanted_song = self.song.as_ref().map(|s| s.path.clone());
                if !self.song_playing() {
                    self.front = Front::Style;
                }
            }
        }
    }

    fn open_style(&mut self, path: PathBuf) {
        if self.editor.is_some() {
            // The editor owns the style until it closes (R61).
            tracing::info!(
                "{}: not opened while the style editor is open",
                path.display()
            );
            return;
        }
        self.wanted_style = Some(path.clone());
        self.loading.push(path.clone());
        self.loader.submit(Job::Style {
            path,
            max_bytes: self.config.limits.max_style_file_bytes,
        });
    }

    fn previewing(&self) -> bool {
        self.preview.is_some() || self.preview_loading.is_some()
    }

    fn start_preview(&mut self, path: PathBuf) {
        if self.editor.is_some() {
            tracing::info!(
                "preview of {} refused: the style editor is open",
                path.display()
            );
            return;
        }
        let running = self.link.telemetry.section() != u32::MAX;
        if running && !self.previewing() {
            tracing::info!(
                "preview of {} refused: the style is playing",
                path.display()
            );
            return;
        }
        if self.previewing() {
            // Another preview: silence the one playing, keep the style to
            // go back to.
            self.request(Request::Panic);
            self.send(RenderCommand::SetChord(None));
            self.preview = None;
        } else {
            let tempo = self.link.telemetry.tempo();
            let variation =
                Variation::from_index(self.transport().variation).unwrap_or(Variation::A);
            self.preview_restore = self
                .style
                .as_ref()
                .map(|s| (s.path.clone(), tempo, variation));
        }
        self.preview_loading = Some(path.clone());
        self.sync_loop_suspension();
        self.open_style(path);
    }

    /// Stops a preview; with `restore`, the style loaded before it comes
    /// back.
    fn end_preview(&mut self, restore: bool) {
        if !self.previewing() {
            return;
        }
        self.request(Request::Panic);
        self.send(RenderCommand::SetChord(None));
        self.preview = None;
        self.preview_loading = None;
        self.sync_loop_suspension();
        let before = self.preview_restore.take();
        if restore && let Some((p, tempo, variation)) = before {
            self.on_load = Some((
                p.clone(),
                vec![Request::SetTempo(tempo), Request::Variation(variation)],
            ));
            self.open_style(p);
        }
    }

    fn loaded(&mut self, l: Loaded) {
        self.changed = true;
        match l {
            Loaded::Style { path, result } => {
                let Some((path, result)) = self.editor_source_loaded(path, result) else {
                    return;
                };
                self.loading.retain(|p| *p != path);
                match result {
                    Ok(_) if self.wanted_style.as_ref().is_some_and(|w| *w != path) => {
                        // Asked for, then replaced by a later choice.
                        tracing::debug!("{} loaded too late; not used", path.display());
                        if self.on_load.as_ref().is_some_and(|(p, _)| *p == path) {
                            self.on_load = None;
                        }
                    }
                    Ok(style) => {
                        self.style = Some(StyleInfo {
                            name: stem(&path),
                            path: path.clone(),
                            sections: style.sections.iter().map(|s| s.section).collect(),
                            tempo: style.tempo,
                            presets: u8::try_from(style.presets.len()).unwrap_or(u8::MAX),
                            time_signature: style.time_signature,
                        });
                        if self.preview_loading.as_ref() != Some(&path) && self.editor.is_none() {
                            self.panel.style = Some(path.to_string_lossy().into_owned());
                        }
                        self.presets.clone_from(&style.presets);
                        self.loaded_style = Some(Arc::clone(&style));
                        self.style_sounds.clear();
                        self.substitutions.clear();
                        self.reported.clear();
                        self.send(RenderCommand::LoadStyle(style));
                        self.apply_mix(false);
                        if let Some((_, requests)) = self.on_load.take_if(|(p, _)| *p == path) {
                            for r in requests {
                                self.request(r);
                            }
                        }
                        if self.preview_loading.as_ref() == Some(&path) {
                            self.preview_loading = None;
                            self.preview = Some(path);
                            self.send(RenderCommand::SetChord(Some(PREVIEW_CHORD)));
                            self.request(Request::StartStop);
                        }
                    }
                    Err(e) => {
                        if self.preview_loading.as_ref() == Some(&path) {
                            // The preview cannot play: end it and put back
                            // the style from before it.
                            self.end_preview(true);
                        }
                        if self.on_load.as_ref().is_some_and(|(p, _)| *p == path) {
                            self.on_load = None;
                        }
                        self.message(&path, &e);
                    }
                }
            }
            Loaded::Song { path, result } => self.song_loaded(path, result),
            Loaded::Pad { path, result } => self.pad_loaded(path, result),
            Loaded::Source { path, result } => {
                self.loading.retain(|p| *p != path);
                self.source_busy = false;
                match result {
                    Ok(bank) => {
                        for w in &bank.warnings {
                            tracing::warn!("{}: {w:?}", path.display());
                        }
                        // Loaded without the samples past the memory limit:
                        // the user hears gaps, so say why.
                        if bank
                            .warnings
                            .iter()
                            .any(|w| matches!(w, LoadWarning::MemoryLimit { .. }))
                        {
                            let limit = self.config.limits.max_sample_memory_bytes;
                            self.message(&path, &LoadError::OverMemory { limit });
                        }
                        let p = path.to_string_lossy().into_owned();
                        if !self.config.sound.sources.contains(&p) {
                            self.config.sound.sources.push(p);
                            self.revision += 1;
                        }
                        self.sources.add(path, bank);
                        self.resolve_all();
                    }
                    // A SoundFont is read up to the memory left: too large
                    // means the sample memory limit is reached.
                    Err(LoadError::TooLarge { .. }) => {
                        let limit = self.config.limits.max_sample_memory_bytes;
                        self.message(&path, &LoadError::OverMemory { limit });
                    }
                    Err(e) => self.message(&path, &e),
                }
                // After the source above counts against the memory.
                self.next_source();
            }
        }
    }

    fn message(&mut self, path: &Path, e: &LoadError) {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        tracing::warn!("{name}: {e}");
        self.push_notice(Notice {
            file: name,
            error: e.clone(),
        });
    }

    fn push_notice(&mut self, n: Notice) {
        self.changed = true;
        self.messages.push_back(n);
        while self.messages.len() > self.config.ui.max_messages as usize {
            self.messages.pop_front();
        }
    }

    fn set_keyboard_plugin(&mut self, part: KeyboardPart, plugin: Option<PluginSound>) {
        if let Some(slot) = self.config.sound.keyboard_plugins.get_mut(part_index(part)) {
            *slot = plugin;
            self.revision += 1;
        }
        self.start_plugin(part);
    }

    /// Ends the part's plugin process, if any, and starts the one the
    /// configuration names; the render plays it once its process is
    /// ready.
    fn start_plugin(&mut self, part: KeyboardPart) {
        let i = part_index(part);
        if self.plugins.stop(i) {
            self.send(RenderCommand::SetPlugin { part, link: None });
        }
        let Some(sound) = self.config.sound.keyboard_plugins.get(i).cloned().flatten() else {
            return;
        };
        let events = self.config.tuning.plugin_events_per_block;
        if let Err(why) = self.plugins.start(i, sound, events) {
            // The helper or its link, not the plugin: the choice is kept
            // for the next start.
            self.plugin_notice(part, Some(why));
        }
    }

    fn plugin_name(&self, i: usize) -> String {
        self.config
            .sound
            .keyboard_plugins
            .get(i)
            .cloned()
            .flatten()
            .map_or_else(String::new, |p| p.name)
    }

    /// Part `i`'s plugin state now goes into its choice, so what the
    /// player changed in its window survives a restart.
    fn keep_plugin_state(&mut self, i: usize) {
        // Only a fresh answer: a plugin too slow to answer keeps what
        // was kept before.
        let Some((id, state)) = self.plugins.fresh_state(i) else {
            return;
        };
        if let Some(Some(chosen)) = self.config.sound.keyboard_plugins.get_mut(i)
            && chosen.id == id
            && chosen.state.as_ref() != Some(&state)
        {
            chosen.state = Some(state);
            self.revision += 1;
        }
    }

    fn plugin_notice(&mut self, part: KeyboardPart, why: Option<String>) {
        let i = part_index(part);
        let name = self.plugin_name(i);
        tracing::warn!(
            "plugin {name} on part {i}: {}",
            why.as_deref().unwrap_or("stopped or too slow")
        );
        self.push_notice(Notice {
            file: name,
            error: why.map_or(LoadError::PluginStopped, LoadError::PluginFailed),
        });
    }

    /// The part's plugin did not start (`why`) or ended: it plays its
    /// sampler sound again.
    fn plugin_failed(&mut self, part: KeyboardPart, why: Option<String>) {
        let i = part_index(part);
        self.plugin_notice(part, why);
        if self.plugins.stop(i) {
            self.send(RenderCommand::SetPlugin { part, link: None });
        }
        if let Some(slot) = self.config.sound.keyboard_plugins.get_mut(i) {
            *slot = None;
            self.revision += 1;
        }
    }

    fn poll_plugins(&mut self) {
        for (i, news) in self.plugins.poll() {
            let Some(part) = KeyboardPart::ALL.get(i).copied() else {
                continue;
            };
            self.changed = true;
            match news {
                PartNews::Ready(link) => self.send(RenderCommand::SetPlugin {
                    part,
                    link: Some(link),
                }),
                PartNews::Failed(why) => self.plugin_failed(part, why),
                PartNews::WindowShown => {}
                PartNews::WindowClosed => self.keep_plugin_state(i),
                PartNews::WindowFailed(why) => {
                    let name = self.plugin_name(i);
                    tracing::warn!("plugin {name} on part {i}: no window: {why}");
                    self.push_notice(Notice {
                        file: name,
                        error: LoadError::PluginWindow(why),
                    });
                }
            }
        }
        if let Some(found) = self.plugins.scan_result() {
            self.changed = true;
            if *self.plugin_list != found {
                self.plugin_list = Arc::new(found);
                self.plugins_revision += 1;
            }
        }
    }

    fn render_event(&mut self, e: RenderEvent) {
        if let RenderEvent::EditorNote { tick, lap, msg } = e {
            self.editor_note(tick, lap, msg);
            return;
        }
        if let RenderEvent::EditorTapEnded(at) = e {
            self.editor_recorded(at);
            return;
        }
        if let RenderEvent::PluginDropped(part) = e {
            // Only the plugin the render plays now: one chosen since the
            // render dropped the old one is not live yet.
            if self.plugins.live(part_index(part)) {
                self.changed = true;
                self.plugin_failed(part, None);
            }
            return;
        }
        if let RenderEvent::ProgramChange {
            group,
            channel,
            bank,
            program,
        } = e
            && let Some(slot) = self
                .programs
                .get_mut(usize::from(group))
                .and_then(|g| g.get_mut(usize::from(channel)))
        {
            *slot = Some((bank, program));
        }
        if let RenderEvent::ProgramChange {
            group,
            channel,
            bank,
            program,
        } = e
            && usize::from(group) == ACCOMPANIMENT
        {
            self.changed = true;
            self.resolve_part(group, channel, bank, program);
        }
    }

    /// Answers a part's program change through the sound map.
    fn resolve_part(&mut self, group: u8, channel: u8, bank: u16, program: u8) {
        let req = SoundRequest {
            msb: (bank >> 7) as u8,
            lsb: (bank & 0x7F) as u8,
            program,
            drum: usize::from(group) == SONG && channel == 9,
        };
        let r = resolve_sound(
            &self.sound_map,
            &req,
            &self.config.sound.drum_bank_msbs,
            &self.sources,
        );
        self.note_substitution(bank, program, r.level);
        if usize::from(group) == ACCOMPANIMENT {
            let sound = r.sound.and_then(|s| self.sources.describe(s)).map(|d| d.1);
            let entry = PartSound {
                channel,
                bank,
                program,
                sound,
                level: r.level,
            };
            match self.style_sounds.iter_mut().find(|p| p.channel == channel) {
                Some(p) => *p = entry,
                None => {
                    self.style_sounds.push(entry);
                    self.style_sounds.sort_by_key(|p| p.channel);
                }
            }
        }
        self.install(group, channel, r);
    }

    fn install(&mut self, group: u8, channel: u8, r: Resolution) {
        self.send(RenderCommand::SetInstrument {
            group,
            channel,
            instrument: r.instrument,
            adjust: r.adjust,
        });
    }

    fn install_keyboard(&mut self, part: KeyboardPart) {
        let i = part_index(part);
        let chosen = self
            .config
            .sound
            .keyboard
            .get(i)
            .cloned()
            .flatten()
            .and_then(|c| self.sources.find_choice(&c));
        let sound = chosen.or_else(|| {
            let req = SoundRequest {
                msb: 0,
                lsb: 0,
                program: KEYBOARD_DEFAULTS.get(i).copied().unwrap_or(0),
                drum: false,
            };
            self.sound_map
                .resolve(&req, &self.config.sound.drum_bank_msbs, &self.sources)
                .sound
        });
        if let Some(slot) = self.keyboard_choices.get_mut(i) {
            *slot = sound.and_then(|s| self.sources.choice(s));
        }
        if let Some(slot) = self.keyboard.get_mut(i) {
            *slot = sound.and_then(|s| self.sources.describe(s)).map(|d| d.1);
        }
        self.send(RenderCommand::SetInstrument {
            group: KEYBOARD as u8,
            channel: i as u8,
            instrument: sound.and_then(|s| self.sources.instrument(s)),
            adjust: SoundAdjust::NEUTRAL,
        });
    }

    fn set_map_entry(&mut self, entry: MapEntry) {
        let key = (entry.msb, entry.lsb, entry.program);
        let entries = &mut self.sound_map.entries;
        match entries
            .iter_mut()
            .find(|e| (e.msb, e.lsb, e.program) == key)
        {
            Some(e) => *e = entry,
            None => entries.push(entry),
        }
        for w in self.sound_map.validate() {
            tracing::warn!("sound map: {w}");
        }
        self.shown_map = Arc::new(self.sound_map.clone());
        self.sound_map_revision += 1;
        self.changed = true;
        self.resolve_all();
    }

    /// After the sources change: every keyboard part and style part again.
    fn resolve_all(&mut self) {
        for part in KeyboardPart::ALL {
            self.install_keyboard(part);
        }
        for n in 0..crate::pads::PADS {
            self.install_pad(n);
        }
        let parts: Vec<(u8, u16, u8)> = self
            .style_sounds
            .iter()
            .map(|p| (p.channel, p.bank, p.program))
            .collect();
        self.substitutions.clear();
        self.reported.clear();
        for (channel, bank, program) in parts {
            self.resolve_part(ACCOMPANIMENT as u8, channel, bank, program);
        }
        self.resolve_song();
    }

    /// Queues a render command; one the render's queue refuses waits in
    /// the retry list, and past its capacity it is dropped and counted.
    fn send(&mut self, cmd: RenderCommand) {
        if self.retry.is_empty() {
            match self.link.commands.push(cmd) {
                Ok(()) => {}
                Err(rtrb::PushError::Full(cmd)) => self.wait(cmd),
            }
        } else {
            self.wait(cmd);
        }
    }

    fn wait(&mut self, cmd: RenderCommand) {
        if self.retry.len() < self.config.tuning.conductor_queue_capacity as usize {
            self.retry.push_back(cmd);
        } else {
            // Dropped on this thread; its assets with it.
            self.dropped += 1;
            self.changed = true;
        }
    }

    fn flush(&mut self) {
        while let Some(cmd) = self.retry.pop_front() {
            if let Err(rtrb::PushError::Full(cmd)) = self.link.commands.push(cmd) {
                self.retry.push_front(cmd);
                break;
            }
            self.changed = true;
        }
    }

    /// The microphone's device (Phase 6); opened as configured from the
    /// next step on.
    pub fn attach_mic(&mut self, device: Box<dyn crate::mic::MicDevice>) {
        self.mic_device = Some(device);
        self.mic_opened = None;
    }

    /// Opens, reopens or closes the microphone to follow the settings; a
    /// device lost or refused is tried again every few seconds.
    fn follow_mic(&mut self, now: Instant) {
        let want = self.config.mic.device.clone().map(|device| MicKey {
            host: self.config.audio.host.clone(),
            device,
            mix: self.config.mic.channel == fk_model::config::MicChannel::Mix,
            queue_ms: self.config.mic.queue_ms,
        });
        let lost = self.mic_stream.as_ref().is_some_and(|s| s.lost());
        let changed = want != self.mic_opened;
        let retry =
            self.mic_stream.is_none() && want.is_some() && self.mic_retry.is_some_and(|t| now >= t);
        if !changed && !lost && !retry {
            return;
        }
        if changed || lost {
            // Another microphone, or one plugged back in, is never heard by
            // itself: it may be near a speaker (rule 10).
            self.mute_mic();
        }
        if self.mic_stream.take().is_some() || changed {
            self.send(RenderCommand::SetMicInput(None));
        }
        if lost && !changed {
            tracing::warn!("microphone lost; trying again");
            self.mic_retry = Some(now + Duration::from_secs(3));
            return;
        }
        self.mic_opened.clone_from(&want);
        self.mic_retry = None;
        let (Some(key), Some(device)) = (want, self.mic_device.as_mut()) else {
            return;
        };
        let rate = self.link.sample_rate;
        let cap = ((u64::from(rate) * u64::from(key.queue_ms) / 1000) as usize)
            .max(4 * self.link.max_block);
        let (tx, rx) = rtrb::RingBuffer::new(cap);
        match device.open(key.host.as_deref(), &key.device, rate, key.mix, tx) {
            Ok(stream) => {
                tracing::info!("microphone {:?} open", key.device);
                self.mic_stream = Some(stream);
                self.send(RenderCommand::SetMicInput(Some(Box::new(
                    crate::mic::MicInput { samples: rx },
                ))));
            }
            Err(why) => {
                // Told once per choice, retried quietly.
                if !retry {
                    tracing::warn!("microphone {:?}: {why}", key.device);
                    self.push_notice(Notice {
                        file: key.device.clone(),
                        error: LoadError::MicFailed(why),
                    });
                }
                self.mic_retry = Some(now + Duration::from_secs(3));
            }
        }
    }

    fn mute_mic(&mut self) {
        if self.mic_on {
            self.mic_on = false;
            self.changed = true;
            self.send(RenderCommand::SetMicOn(false));
        }
    }

    /// Where recordings go: `recording.folder`, else the app's folder.
    pub fn set_recordings_dir(&mut self, dir: PathBuf) {
        self.recordings_dir = dir;
    }

    fn start_recording(&mut self, now: Instant) {
        let dir = self
            .config
            .recording
            .folder
            .as_ref()
            .map_or_else(|| self.recordings_dir.clone(), PathBuf::from);
        let stamp = jiff::ZonedDateTime::now()
            .strftime("%Y-%m-%d %H-%M-%S")
            .to_string();
        let free = |n: u32| {
            let name = if n == 0 {
                stamp.clone()
            } else {
                format!("{stamp} ({})", n + 1)
            };
            (
                dir.join(format!("{name}.wav")),
                dir.join(format!("{name}.mid")),
            )
        };
        let (wav, mid) = (0..1000)
            .map(free)
            .find(|(w, m)| !w.exists() && !m.exists())
            .unwrap_or_else(|| free(0));
        let setup: Vec<crate::recorder::Setup> = self
            .programs
            .iter()
            .enumerate()
            .flat_map(|(g, chs)| {
                chs.iter()
                    .enumerate()
                    .filter_map(move |(ch, p)| p.map(|(b, pr)| (g as u8, ch as u8, b, pr)))
            })
            .collect();
        let rate = self.link.sample_rate;
        let r = &self.config.recording;
        let samples = (u64::from(rate) * u64::from(r.queue_ms) / 1000 * 2) as usize;
        let started = std::fs::create_dir_all(&dir).and_then(|()| {
            crate::recorder::Recording::start(
                wav.clone(),
                mid,
                rate,
                setup,
                self.link.telemetry.tempo(),
                (samples, r.midi_queue as usize),
            )
        });
        match started {
            Ok((rec, tap)) => {
                tracing::info!("recording to {}", wav.display());
                self.record_dropped_base = self.link.telemetry.record_dropped();
                self.send(RenderCommand::Record(Some(Box::new(tap))));
                self.recording = Some((rec, now));
                self.changed = true;
            }
            Err(e) => self.recording_failed(&wav, &e),
        }
    }

    /// Stops the recording, if any; its writer finishes the files (R43)
    /// once the render lets go of the tap, without holding up the
    /// conductor.
    pub fn finish_recording(&mut self) {
        let Some((rec, _)) = self.recording.take() else {
            return;
        };
        self.changed = true;
        self.send(RenderCommand::Record(None));
        rec.request_stop();
        self.finishing.push(rec);
    }

    /// Reports the recordings whose files are finished; with `wait`, waits
    /// for all of them (on quitting).
    pub fn poll_finishing(&mut self, wait: bool) {
        let mut i = 0;
        while i < self.finishing.len() {
            if !wait && self.finishing.get(i).is_some_and(|r| !r.is_finished()) {
                i += 1;
                continue;
            }
            let rec = self.finishing.swap_remove(i);
            let wav = rec.wav.clone();
            let dropped = self
                .link
                .telemetry
                .record_dropped()
                .saturating_sub(self.record_dropped_base);
            match rec.stop() {
                Ok(s) => tracing::info!(
                    "recording {} finished: {} frames, {dropped} passes or events dropped",
                    wav.display(),
                    s.frames
                ),
                Err(e) => self.recording_failed(&wav, &e),
            }
        }
    }

    fn recording_failed(&mut self, path: &Path, e: &std::io::Error) {
        tracing::warn!("recording {}: {e}", path.display());
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.push_notice(Notice {
            file,
            error: LoadError::RecordingFailed(e.to_string()),
        });
    }

    fn publish(&mut self) {
        self.changed = false;
        self.shown = self.transport();
        self.shown_audio = self.audio.as_ref().map(AudioOut::report);
        let snap = AppSnapshot {
            recording: self.recording.as_ref().map(|(_, at)| *at),
            record_dropped_base: self.record_dropped_base,
            out_ports: self.out_ports.clone(),
            mic_on: self.mic_on,
            config: Arc::new(self.config.clone()),
            config_revision: self.revision,
            style: self.style.clone(),
            style_sounds: self.style_sounds.clone(),
            sources: self
                .sources
                .list()
                .iter()
                .map(|s| SourceInfo {
                    path: s.path.clone(),
                    name: s.name.clone(),
                    presets: s
                        .bank
                        .presets
                        .iter()
                        .map(|p| (p.bank, p.program, p.name.clone()))
                        .collect(),
                    memory: s.memory,
                    warnings: s.bank.warnings.len(),
                })
                .collect(),
            keyboard: self.keyboard.clone(),
            keyboard_choices: self.keyboard_choices.clone(),
            substitutions: self.substitutions.clone(),
            loading: self.loading.clone(),
            preview: self.preview.clone(),
            open_library: self.open_library,
            open_songs: self.open_songs,
            octaves: self.octaves,
            organs: self.organs,
            arps: self.arps,
            banks: Arc::clone(&self.shown_banks),
            bank: self.bank,
            memory: self.memory,
            banks_revision: self.banks_revision,
            recalled: self.recalled.clone(),
            chord_loop: self.loop_info(),
            setlists: Arc::clone(&self.shown_setlists),
            setlist: self.setlist,
            setlist_entry: self.setlist_entry,
            setlists_revision: self.setlists_revision,
            song: self.song.clone(),
            song_ratio: self.song_ratio,
            song_mutes: self.song_mutes,
            song_solos: self.song_solos,
            front: self.front,
            rotary_fast: self.rotary_fast,
            editor: self.editor_view.clone(),
            plugins: Arc::clone(&self.plugin_list),
            plugins_revision: self.plugins_revision,
            plugin_scan_running: self.plugins.scanning(),
            keyboard_plugins_live: std::array::from_fn(|i| self.plugins.live(i)),
            keyboard_plugin_windows: std::array::from_fn(|i| self.plugins.window_open(i)),
            messages: self.messages.iter().cloned().collect(),
            zones: self.zones,
            part_volumes: self.part_volumes,
            style_overrides: self.style_overrides,
            song_overrides: self.song_overrides,
            mixes: Arc::clone(&self.shown_mixes),
            mixes_revision: self.mixes_revision,
            panel: Arc::clone(&self.panel.shown),
            panel_revision: self.panel.revision,
            pads: std::array::from_fn(|n| self.phrases.get(n).is_some_and(Option::is_some)),
            group_volumes: self.group_volumes,
            audio_devices: Arc::clone(&self.audio_devices),
            sound_map: Arc::clone(&self.shown_map),
            sound_map_revision: self.sound_map_revision,
            audio: self.shown_audio.clone(),
            ports: self.ports.clone(),
            learn: self.learn,
            learn_offer: self.learn_offer,
            transport: self.shown,
            counters: crate::snapshot::Counters {
                render_commands_dropped: self.dropped,
                render_commands_waiting: self.retry.len(),
            },
        };
        self.snapshot.store(Arc::new(snap));
    }
}

fn part_index(part: KeyboardPart) -> usize {
    KeyboardPart::ALL
        .iter()
        .position(|p| *p == part)
        .unwrap_or(0)
}

fn set_bit(bits: &mut u16, ch: u8, on: bool) {
    let bit = 1u16 << (ch & 15);
    if on {
        *bits |= bit;
    } else {
        *bits &= !bit;
    }
}

/// The actions that play a style section.
fn is_section_action(a: ControlAction) -> bool {
    matches!(
        a,
        ControlAction::Variation(_)
            | ControlAction::NextVariation
            | ControlAction::Fill
            | ControlAction::FillTo(_)
            | ControlAction::Break
            | ControlAction::Intro(_)
            | ControlAction::Ending(_)
    )
}

fn is_section_request(r: Request) -> bool {
    matches!(
        r,
        Request::Variation(_)
            | Request::NextVariation
            | Request::Fill
            | Request::Break
            | Request::Intro(_)
            | Request::Ending(_)
    )
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}
