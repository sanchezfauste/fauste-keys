//! What the UI reads (spec §2.3): an immutable snapshot the conductor
//! publishes after every change. Live values (bar, beat, chord, voices,
//! load) come from the render's telemetry atomics instead.

use std::path::PathBuf;
use std::sync::Arc;

use fk_model::chord_loop::{ChordLoop, LoopLight};
use fk_model::config::{ArrangerConfig, Config};
use fk_model::control::{Binding, ControlAction, SoundChoice};
use fk_model::registration::{Bank, Registration};
use fk_model::section::Section;
use fk_model::setlist::Setlist;
use fk_model::soundmap::{Fallback, SoundMap};

use fk_model::zones::ZoneSettings;

use fk_plugins::client::PluginEntry;

use crate::audio::AudioReport;
use crate::loader::LoadError;

#[derive(Clone, Debug)]
pub struct AppSnapshot {
    pub config: Arc<Config>,
    /// Grows with every change the conductor makes to `config`, so the
    /// services thread knows when to save it.
    pub config_revision: u64,
    pub style: Option<StyleInfo>,
    /// The sound each style part plays, by accompaniment channel.
    pub style_sounds: Vec<PartSound>,
    pub sources: Vec<SourceInfo>,
    /// Preset name per keyboard part (Right 1, Right 2, Right 3, Left).
    pub keyboard: [Option<String>; 4],
    /// The preset each keyboard part plays, chosen or its default; `None`
    /// when there is no sound for it.
    pub keyboard_choices: [Option<SoundChoice>; 4],
    /// Requests the sound map could not answer exactly.
    pub substitutions: Vec<Substitution>,
    pub loading: Vec<PathBuf>,
    /// Failures to show, oldest first.
    pub messages: Vec<Notice>,
    pub audio: Option<AudioReport>,
    /// MIDI input ports and whether each is connected.
    pub ports: Vec<(String, bool)>,
    /// MIDI output ports seen (Phase 6).
    pub out_ports: Vec<String>,
    /// The microphone's voice is heard (Phase 6); off at every start.
    pub mic_on: bool,
    /// The action waiting for a control to bind (Learn).
    pub learn: Option<ControlAction>,
    /// A learned control that another action has, waiting for the UI to
    /// confirm the move (`ConfirmLearn`), and that other action.
    pub learn_offer: Option<(Binding, ControlAction)>,
    pub transport: TransportView,
    pub counters: Counters,
    /// The split point and the keyboard parts switched on.
    pub zones: ZoneSettings,
    /// CC7 of each keyboard part (Right 1, Right 2, Right 3, Left).
    pub part_volumes: [u8; 4],
    /// The part mixer's overrides of the style parts' and the song
    /// channels' volumes (R69); `None` follows the file.
    pub style_overrides: [Option<u8>; 8],
    pub song_overrides: [Option<u8>; 16],
    /// The overrides remembered per file (R70), and a revision that grows
    /// when they are to be saved.
    pub mixes: Arc<fk_model::mixer::MixMemory>,
    pub mixes_revision: u64,
    /// The panel as last left at rest (R74), and a revision that grows
    /// when it is to be saved.
    pub panel: Arc<fk_model::panel::Panel>,
    pub panel_revision: u64,
    /// Each phrase pad has its phrase loaded (Phase 5).
    pub pads: [bool; 4],
    /// When the recording in progress began (Phase 6).
    pub recording: Option<std::time::Instant>,
    /// The render's `record_dropped` count when the recording began.
    pub record_dropped_base: u64,
    /// The gain of each channel group (keyboard, style, song).
    pub group_volumes: [f32; 3],
    /// The audio hosts and their output devices, once the services thread
    /// listed them (empty before).
    pub audio_devices: Arc<[AudioHost]>,
    /// The sound map in use, and a count of its edits (the services thread
    /// saves it when the count changes).
    pub sound_map: Arc<SoundMap>,
    pub sound_map_revision: u64,
    /// The style a preview plays, once loaded.
    pub preview: Option<PathBuf>,
    /// Grows each time `OpenSongs` runs (the UI opens the browser on songs).
    pub open_songs: u64,
    /// Grows each time `OpenLibrary` runs (the UI opens the browser).
    pub open_library: u64,
    /// The octave of each keyboard part (Right 1, Right 2, Right 3, Left).
    pub octaves: [i8; 4],
    /// Each keyboard part's organ, when it plays one (Phase 7).
    pub organs: [Option<fk_model::organ::OrganSettings>; 4],
    /// Each keyboard part's arpeggiator (Left's is never on).
    pub arps: [fk_model::arpeggio::ArpSettings; 4],
    /// The registration banks (never empty once the session set them).
    pub banks: Arc<Vec<Bank>>,
    /// The selected bank.
    pub bank: usize,
    /// The next registration slot pressed stores instead of recalling.
    pub memory: bool,
    /// Grows with every change to the banks, so the services thread knows
    /// when to save them.
    pub banks_revision: u64,
    /// The bank name and slot last recalled.
    pub recalled: Option<(String, u8)>,
    /// The chord loop, if there is one.
    pub chord_loop: Option<LoopInfo>,
    /// The setlists, and the one in use.
    pub setlists: Arc<Vec<Setlist>>,
    pub setlist: usize,
    /// The entry of the setlist in use last gone to.
    pub setlist_entry: Option<usize>,
    /// Grows with every change to the setlists (to save them).
    pub setlists_revision: u64,
    /// The song loaded.
    pub song: Option<SongInfo>,
    /// The song's tempo ratio, percent.
    pub song_ratio: u16,
    /// The song's muted and soloed channels, bit n = channel n (from 0).
    pub song_mutes: u16,
    pub song_solos: u16,
    /// Which of the style and the song the start/stop and tempo actions
    /// act on.
    pub front: Front,
    /// The rotary inserts' shared speed switch.
    pub rotary_fast: bool,
    /// The style editor, while open (Phase 7).
    pub editor: Option<Arc<crate::editor::EditorView>>,
    /// The CLAP instruments the last scan found.
    pub plugins: Arc<Vec<PluginEntry>>,
    /// Grows when a scan changes `plugins`, so the services thread knows
    /// when to keep the list.
    pub plugins_revision: u64,
    pub plugin_scan_running: bool,
    /// Per keyboard part: its plugin plays (its process is ready); false
    /// while it starts and for a sampler sound.
    pub keyboard_plugins_live: [bool; 4],
    /// Per keyboard part: its plugin's window is open.
    pub keyboard_plugin_windows: [bool; 4],
}

/// The last of the style and the song loaded or started (Phase 3 design
/// §3.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Front {
    #[default]
    Style,
    Song,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SongInfo {
    pub path: PathBuf,
    /// The file name without its extension.
    pub name: String,
    /// The title the file gives, if any.
    pub title: Option<String>,
    pub lyrics: Arc<fk_midi::Lyrics>,
    pub bars: u32,
    /// The 16 channels.
    pub channels: Vec<SongChannel>,
    /// What its score is drawn from; `None` in SMPTE time.
    pub score: Option<Arc<crate::score::SongScore>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SongChannel {
    pub has_notes: bool,
    /// The name of the sound its first note plays.
    pub sound: Option<String>,
}

impl Default for AppSnapshot {
    fn default() -> Self {
        AppSnapshot {
            recording: None,
            record_dropped_base: 0,
            out_ports: Vec::new(),
            mic_on: false,
            config: Arc::default(),
            config_revision: 0,
            style: None,
            style_sounds: Vec::new(),
            sources: Vec::new(),
            keyboard: [None, None, None, None],
            keyboard_choices: [None, None, None, None],
            substitutions: Vec::new(),
            loading: Vec::new(),
            messages: Vec::new(),
            audio: None,
            ports: Vec::new(),
            learn: None,
            learn_offer: None,
            transport: TransportView::default(),
            counters: Counters::default(),
            zones: ZoneSettings::new(ArrangerConfig::default().split_point),
            part_volumes: [DEFAULT_PART_VOLUME; 4],
            style_overrides: [None; 8],
            song_overrides: [None; 16],
            mixes: Arc::default(),
            mixes_revision: 0,
            panel: Arc::default(),
            panel_revision: 0,
            pads: [false; 4],
            group_volumes: [1.0; 3],
            audio_devices: Arc::from([]),
            sound_map: Arc::new(SoundMap::default_map()),
            sound_map_revision: 0,
            preview: None,
            open_library: 0,
            open_songs: 0,
            octaves: [0; 4],
            organs: [None; 4],
            arps: [fk_model::arpeggio::ArpSettings::default(); 4],
            banks: Arc::new(Vec::new()),
            bank: 0,
            memory: false,
            banks_revision: 0,
            recalled: None,
            chord_loop: None,
            setlists: Arc::new(Vec::new()),
            setlist: 0,
            setlist_entry: None,
            setlists_revision: 0,
            song: None,
            song_ratio: 100,
            song_mutes: 0,
            song_solos: 0,
            front: Front::Style,
            rotary_fast: false,
            editor: None,
            plugins: Arc::new(Vec::new()),
            plugins_revision: 0,
            plugin_scan_running: false,
            keyboard_plugins_live: [false; 4],
            keyboard_plugin_windows: [false; 4],
        }
    }
}

/// CC7 a keyboard part starts with (the General MIDI default).
pub const DEFAULT_PART_VOLUME: u8 = 100;

/// A file that did not load, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// The file name, without its folder.
    pub file: String,
    pub error: LoadError,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyleInfo {
    pub path: PathBuf,
    /// The file name without its extension.
    pub name: String,
    pub sections: Vec<Section>,
    /// BPM × 100, as written in the file.
    pub tempo: u32,
    /// How many keyboard presets the style offers (0–4).
    pub presets: u8,
    /// (numerator, denominator), as written in the file; (4, 4) when it
    /// has none.
    pub time_signature: (u8, u8),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PartSound {
    /// 0-based accompaniment channel (8..=15).
    pub channel: u8,
    pub bank: u16,
    pub program: u8,
    /// The preset playing it.
    pub sound: Option<String>,
    pub level: Fallback,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceInfo {
    pub path: PathBuf,
    pub name: String,
    /// (bank, program, name) of every preset.
    pub presets: Vec<(u16, u8, String)>,
    pub memory: u64,
    pub warnings: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Substitution {
    pub bank: u16,
    pub program: u8,
    pub level: Fallback,
}

/// The transport state the conductor asked for (the render's live
/// position is in telemetry).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransportView {
    pub accompaniment: bool,
    pub sync_start: bool,
    pub sync_stop: bool,
    /// Bit p: accompaniment part p muted.
    pub mutes: u8,
    /// Bit p: accompaniment part p soloed (R72).
    pub solos: u8,
    /// Semitones.
    pub transpose: i8,
    /// The Main variation selected (`Variation::index`, 0–3).
    pub variation: u8,
}

impl TransportView {
    /// The view of a transport, as the render holds it.
    pub fn of(t: &fk_model::transport::Transport) -> TransportView {
        TransportView {
            accompaniment: t.accompaniment(),
            sync_start: t.sync_start(),
            sync_stop: t.sync_stop(),
            mutes: t.mutes(),
            solos: t.solos(),
            transpose: t.transpose(),
            variation: t.selected_variation().index(),
        }
    }

    /// Packed for the render's telemetry: bits 0–2 the switches, 3–4 the
    /// variation, 8–15 the mutes, 16–23 the transpose, 24–31 the solos.
    pub fn bits(self) -> u32 {
        u32::from(self.accompaniment)
            | u32::from(self.sync_start) << 1
            | u32::from(self.sync_stop) << 2
            | u32::from(self.variation & 3) << 3
            | u32::from(self.mutes) << 8
            | u32::from(self.transpose as u8) << 16
            | u32::from(self.solos) << 24
    }

    pub fn from_bits(b: u32) -> TransportView {
        TransportView {
            accompaniment: b & 1 != 0,
            sync_start: b & 2 != 0,
            sync_stop: b & 4 != 0,
            variation: ((b >> 3) & 3) as u8,
            mutes: (b >> 8) as u8,
            transpose: (b >> 16) as u8 as i8,
            solos: (b >> 24) as u8,
        }
    }
}

impl Default for TransportView {
    fn default() -> Self {
        TransportView {
            accompaniment: true,
            sync_start: false,
            sync_stop: false,
            mutes: 0,
            solos: 0,
            transpose: 0,
            variation: 0,
        }
    }
}

/// The chord loop as the conductor keeps it for the registrations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopInfo {
    pub chords: Arc<ChordLoop>,
    /// Recorded since the last recall (R80).
    pub fresh: bool,
}

impl LoopInfo {
    /// Whether storing over `slot` keeps the loop unless told otherwise
    /// (R80): it is this tune's, being on, just recorded or already there.
    pub fn stores(&self, looping: LoopLight, slot: Option<&Registration>) -> bool {
        self.fresh
            || looping != LoopLight::Off
            || slot.is_some_and(|r| r.chord_loop.as_ref() == Some(&*self.chords))
    }
}

/// The chord loop as the render plays it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoopView {
    pub recording: LoopLight,
    pub looping: LoopLight,
    /// The bar recorded or played, from 1; 0 when neither.
    pub bar: u32,
    /// The loop's length in bars; 0 without a loop.
    pub bars: u32,
    /// The next chord that differs, as [`Telemetry::chord`] gives it; 0
    /// for none.
    ///
    /// [`Telemetry::chord`]: crate::telemetry::Telemetry::chord
    pub next: u32,
}

impl LoopView {
    /// Packed for the render's telemetry: bits 0–1 and 2–3 the lights,
    /// 4–19 the bar, 20–35 the length, 36–51 the next chord.
    pub fn bits(self) -> u64 {
        let light = |l: LoopLight| match l {
            LoopLight::Off => 0u64,
            LoopLight::Waiting => 1,
            LoopLight::On => 2,
        };
        let field = |v: u32| u64::from(v.min(0xFFFF));
        light(self.recording)
            | light(self.looping) << 2
            | field(self.bar) << 4
            | field(self.bars) << 20
            | field(self.next) << 36
    }

    pub fn from_bits(b: u64) -> LoopView {
        let light = |b: u64| match b & 3 {
            1 => LoopLight::Waiting,
            2 => LoopLight::On,
            _ => LoopLight::Off,
        };
        let field = |b: u64| (b & 0xFFFF) as u32;
        LoopView {
            recording: light(b),
            looping: light(b >> 2),
            bar: field(b >> 4),
            bars: field(b >> 20),
            next: field(b >> 36),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    /// Render commands dropped because the queue and the retry list were
    /// full.
    pub render_commands_dropped: u64,
    /// Render commands waiting for room in the render's queue.
    pub render_commands_waiting: usize,
}

/// An audio host (a system audio layer) and its output devices.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioHost {
    pub name: String,
    pub devices: Vec<String>,
    /// Its input devices, for the microphone (Phase 6).
    pub inputs: Vec<String>,
}
