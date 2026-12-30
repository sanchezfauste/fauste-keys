//! The user configuration (spec §2.4). Every value a user might change lives
//! here with a documented default and a valid range enforced by
//! [`Config::validate`]; out-of-range values are clamped with a warning.

use crate::insert::InsertSettings;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::control::{
    Binding, PluginSound, Shortcut, SoundChoice, default_bindings, default_shortcuts,
};
use crate::touch::{TABLE_LEN, VelocityCurve};

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
const GIB: u64 = 1024 * MIB;

/// A value that `validate` changed, with the reason.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigWarning {
    /// Dotted path of the field, such as `audio.buffer_frames`.
    pub field: &'static str,
    pub message: String,
}

/// The whole configuration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Version of this file's layout; see [`Config::SCHEMA_VERSION`].
    pub schema_version: u32,
    pub audio: AudioConfig,
    pub midi: MidiConfig,
    pub arranger: ArrangerConfig,
    pub sound: SoundConfig,
    pub ui: UiConfig,
    pub controls: ControlsConfig,
    pub library: LibraryConfig,
    pub plugins: PluginsConfig,
    pub registration: RegistrationConfig,
    pub setlists: SetlistConfig,
    pub limits: Limits,
    pub tuning: Tuning,
    pub pads: PadsConfig,
    pub recording: RecordingConfig,
    pub midi_out: MidiOutConfig,
    pub mic: MicConfig,
    pub score: ScoreConfig,
    pub arpeggiator: ArpeggiatorConfig,
    pub editor: EditorConfig,
    pub mixer: MixerConfig,
    pub panel: PanelConfig,
    pub chord_loop: ChordLoopConfig,
}

/// Which input channel the microphone is read from (Phase 6, R48).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MicChannel {
    /// The first channel.
    #[default]
    First,
    /// The mean of the first two channels.
    Mix,
}

/// The voice's compressor (R49).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MicCompressor {
    /// dB, −60..=0. Default −20.
    pub threshold_db: f32,
    /// 1..=20. Default 3.
    pub ratio: f32,
    /// dB, 0..=24. Default 0.
    pub makeup_db: f32,
}

impl Default for MicCompressor {
    fn default() -> Self {
        Self {
            threshold_db: -20.0,
            ratio: 3.0,
            makeup_db: 0.0,
        }
    }
}

/// The voice's echo (R49).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MicEcho {
    /// ms, 20..=2000. Default 350.
    pub time_ms: u32,
    /// 0..=0.9. Default 0.3.
    pub feedback: f32,
    /// The repeats' level against the voice, 0..=1. Default 0.25.
    pub mix: f32,
}

impl Default for MicEcho {
    fn default() -> Self {
        Self {
            time_ms: 350,
            feedback: 0.3,
            mix: 0.25,
        }
    }
}

/// The shortest note value the score writes; each comes with its
/// triplets (eighth notes write eighth-note triplets; sixteenths write
/// eighth-note triplets too; thirty-seconds write sixteenth-note
/// triplets).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quantum {
    Eighth,
    #[default]
    Sixteenth,
    ThirtySecond,
}

/// A note grid: what recorded notes snap to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Grid {
    Off,
    Quarter,
    QuarterTriplet,
    Eighth,
    EighthTriplet,
    #[default]
    Sixteenth,
    SixteenthTriplet,
    ThirtySecond,
    ThirtySecondTriplet,
}

impl Grid {
    pub const ALL: [Grid; 9] = [
        Grid::Off,
        Grid::Quarter,
        Grid::QuarterTriplet,
        Grid::Eighth,
        Grid::EighthTriplet,
        Grid::Sixteenth,
        Grid::SixteenthTriplet,
        Grid::ThirtySecond,
        Grid::ThirtySecondTriplet,
    ];

    /// The grid's step at `ticks_per_quarter`; 0 when off.
    pub fn ticks(self, ticks_per_quarter: u16) -> u32 {
        let q = u32::from(ticks_per_quarter);
        match self {
            Grid::Off => 0,
            Grid::Quarter => q,
            Grid::QuarterTriplet => q * 2 / 3,
            Grid::Eighth => q / 2,
            Grid::EighthTriplet => q / 3,
            Grid::Sixteenth => q / 4,
            Grid::SixteenthTriplet => q / 6,
            Grid::ThirtySecond => q / 8,
            Grid::ThirtySecondTriplet => q / 12,
        }
    }
}

/// What a recorded chord snaps to (R76).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChordGrid {
    Off,
    Quarter,
    #[default]
    Eighth,
    Sixteenth,
}

impl ChordGrid {
    /// The step in [`LOOP_TPQ`](crate::chord_loop::LOOP_TPQ) per quarter
    /// note; 0 when off.
    pub fn step(self) -> u32 {
        let q = crate::chord_loop::LOOP_TPQ;
        match self {
            ChordGrid::Off => 0,
            ChordGrid::Quarter => q,
            ChordGrid::Eighth => q / 2,
            ChordGrid::Sixteenth => q / 4,
        }
    }
}

/// The chord loop (R75–R80).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChordLoopConfig {
    /// The bars a recording may last. Default 64; 1..=256.
    pub max_bars: u32,
    /// What recorded chords snap to. Default eighths.
    pub quantise: ChordGrid,
}

impl Default for ChordLoopConfig {
    fn default() -> Self {
        Self {
            max_bars: 64,
            quantise: ChordGrid::Eighth,
        }
    }
}

/// The style editor (Phase 7 design §7.4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorConfig {
    /// What recorded notes snap to. Default sixteenths.
    pub quantise: Grid,
    /// Bars of clicks before recording starts. Default 1; 0..=4.
    pub count_in_bars: u32,
    /// Changes the editor can undo. Default 200; 10..=10000.
    pub undo_steps: u32,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            quantise: Grid::Sixteenth,
            count_in_bars: 1,
            undo_steps: 200,
        }
    }
}

/// The arpeggiators (Phase 7 design §7.3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArpeggiatorConfig {
    /// Keys an arpeggiator holds; more are ignored. Default 16; 4..=64.
    pub max_notes: u32,
}

impl Default for ArpeggiatorConfig {
    fn default() -> Self {
        Self { max_notes: 16 }
    }
}

/// The score views (Phase 7 design §7.2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScoreConfig {
    /// Bars the live staff shows. Default 4; 1..=16.
    pub live_bars: u8,
    /// The shortest note the score writes. Default `Sixteenth`; one of
    /// `Eighth`, `Sixteenth`, `ThirtySecond`.
    pub quantum: Quantum,
    /// Whether the song's score is shown (kept across starts). Default
    /// off.
    pub show_song: bool,
    /// Whether the live staff is shown (kept across starts). Default off.
    pub show_live: bool,
    /// The most bars of a song the score writes. Default 5000;
    /// 100..=100 000.
    pub max_bars: u32,
}

impl Default for ScoreConfig {
    fn default() -> Self {
        Self {
            live_bars: 4,
            quantum: Quantum::Sixteenth,
            show_song: false,
            show_live: false,
            max_bars: 5000,
        }
    }
}

/// The microphone (Phase 6 design §6.3). It is muted at every start
/// (rule 10); switching it on is not a setting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MicConfig {
    /// The input device; `None` opens no microphone.
    pub device: Option<String>,
    pub channel: MicChannel,
    /// Input gain, dB. Default 0; −24..=24.
    pub gain_db: f32,
    /// The low cut's corner, Hz; `None` = off. 40..=300.
    pub low_cut_hz: Option<u32>,
    /// `None` = off.
    pub compressor: Option<MicCompressor>,
    /// `None` = off.
    pub echo: Option<MicEcho>,
    /// Sends to the global reverb and chorus, 0..=127. Defaults 20 and 0.
    pub reverb_send: u8,
    pub chorus_send: u8,
    /// Input the render may hold, ms. Default 40; 5..=500.
    pub queue_ms: u32,
}

impl Default for MicConfig {
    fn default() -> Self {
        Self {
            device: None,
            channel: MicChannel::First,
            gain_db: 0.0,
            low_cut_hz: None,
            compressor: None,
            echo: None,
            reverb_send: 20,
            chorus_send: 0,
            queue_ms: 40,
        }
    }
}

/// Where a channel group's messages go (Phase 6, R44).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MidiOutRoute {
    /// Heard inside the app only.
    #[default]
    Off,
    /// Sent to the MIDI output and heard inside the app.
    Out,
    /// Sent to the MIDI output only: an external module replaces the
    /// app's sound.
    OutOnly,
}

/// The MIDI output (Phase 6 design §6.2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MidiOutConfig {
    /// The output port's name; `None` sends nowhere.
    pub port: Option<String>,
    /// Each channel group's route: keyboard, accompaniment, song.
    /// Default all `Off`.
    pub groups: [MidiOutRoute; 3],
    /// Messages the render may queue for the port. Default 4096;
    /// 256..=65 536.
    pub queue: u32,
}

impl Default for MidiOutConfig {
    fn default() -> Self {
        Self {
            port: None,
            groups: [MidiOutRoute::Off; 3],
            queue: 4096,
        }
    }
}

/// Recording the performance (Phase 6 design §6.1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordingConfig {
    /// Where recordings go; `None` = a `Recordings` folder in the app's
    /// data folder.
    pub folder: Option<String>,
    /// Audio the render may queue ahead of the disk, ms. Default 2000;
    /// 250..=10 000.
    pub queue_ms: u32,
    /// MIDI events the render may queue ahead of the disk. Default
    /// 16 384; 1024..=262 144.
    pub midi_queue: u32,
}

impl Default for RecordingConfig {
    fn default() -> Self {
        Self {
            folder: None,
            queue_ms: 2000,
            midi_queue: 16_384,
        }
    }
}

/// The four phrase pads (Phase 5 design §5.4).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PadsConfig {
    /// Each pad's Standard MIDI File; none by default.
    pub files: [Option<String>; 4],
    /// The pad repeats its phrase until stopped. Default off.
    pub looped: [bool; 4],
    /// The pad plays its phrase as written, not moved to the chord
    /// (R38). Default off: phrases follow the chord.
    pub fixed: [bool; 4],
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            audio: AudioConfig::default(),
            midi: MidiConfig::default(),
            arranger: ArrangerConfig::default(),
            sound: SoundConfig::default(),
            ui: UiConfig::default(),
            controls: ControlsConfig::default(),
            library: LibraryConfig::default(),
            plugins: PluginsConfig::default(),
            registration: RegistrationConfig::default(),
            setlists: SetlistConfig::default(),
            limits: Limits::default(),
            tuning: Tuning::default(),
            pads: PadsConfig::default(),
            recording: RecordingConfig::default(),
            midi_out: MidiOutConfig::default(),
            mic: MicConfig::default(),
            score: ScoreConfig::default(),
            arpeggiator: ArpeggiatorConfig::default(),
            editor: EditorConfig::default(),
            mixer: MixerConfig::default(),
            panel: PanelConfig::default(),
            chord_loop: ChordLoopConfig::default(),
        }
    }
}

/// Audio output.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    /// Audio host (system API); `None` = the platform default.
    pub host: Option<String>,
    /// Output device; `None` = the host's default device.
    pub device: Option<String>,
    /// Sample rate in Hz. Default 48 000; 22 050..=192 000.
    pub sample_rate: u32,
    /// Frames per device buffer. Default 128; 16..=4096.
    pub buffer_frames: u32,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            host: None,
            device: None,
            sample_rate: 48_000,
            buffer_frames: 128,
        }
    }
}

/// MIDI input.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MidiConfig {
    /// Input port names to open; `None` = every port.
    pub inputs: Option<Vec<String>>,
    /// Touch response. Default `Normal`; `Fixed(v)` with v in 1..=127; a
    /// table must have 128 entries.
    pub touch: VelocityCurve,
    /// Semitones added to every incoming key. Default 0; −24..=24.
    pub input_transpose: i8,
    /// How often ports are rescanned for hot-plug, in ms. Default 2000;
    /// 250..=60 000.
    pub rescan_ms: u32,
    /// Forwards the keyboard input, as played, to the MIDI output port
    /// (Phase 6, R47). Default off.
    pub local_echo: bool,
}

impl Default for MidiConfig {
    fn default() -> Self {
        Self {
            inputs: None,
            touch: VelocityCurve::Normal,
            input_transpose: 0,
            rescan_ms: 2000,
            local_echo: false,
        }
    }
}

/// How chords are read from the keys (spec §3.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChordMode {
    #[default]
    SingleFinger,
    Fingered,
    /// Chords from every held key, after a short window (R9).
    FullKeyboard,
}

/// Arranger behaviour (spec §3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArrangerConfig {
    /// Default `SingleFinger` (which also reads full chords, R8).
    pub chord_mode: ChordMode,
    /// Lowest key of the right-hand zone. Default 54 (F#3); 0..=127.
    pub split_point: u8,
    /// Default on.
    pub sync_start: bool,
    /// Default off.
    pub sync_stop: bool,
    /// A fill plays when the variation changes (the panel's AUTO FILL).
    /// Default off: FILL A–D play a fill on purpose (R73).
    pub fill_on_change: bool,
    /// Fraction of a bar after which a fill waits for the next bar (R20).
    /// Default 0.75; 0.0..=1.0.
    pub late_fill_threshold: f32,
    /// Taps averaged by tap tempo. Default 4; 2..=8.
    pub tap_taps: u8,
    /// Tapping while stopped starts the style. Default on.
    pub tap_starts: bool,
    /// Keep the tempo when another style loads. Default off.
    pub tempo_hold: bool,
    /// Keep the chord when the left hand lets go. Default on.
    pub left_hold: bool,
    /// The lowest chord-zone key is the bass note. Default off.
    pub bass_inversion: bool,
    /// Start/Stop while running plays the ending. Default off.
    pub stop_with_ending: bool,
    /// `SingleFinger` and `FullKeyboard`: how long after the last
    /// key-down the held keys are read, so a chord struck over a few
    /// milliseconds is read once (R8, R9). Default 50 ms; 0..=500.
    pub chord_window_ms: u16,
    /// How long before the first key of a chord an accompaniment note may
    /// have attacked and still attack again on the new chord (R83).
    /// Default 80 ms; 0..=500, 0 for never.
    pub late_chord_ms: u16,
    /// Harmony and echo on Right 1 (Phase 5, R35–R37).
    pub harmony: HarmonyConfig,
}

/// Harmony and echo on Right 1's melody (Phase 5 design §5.3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HarmonyConfig {
    /// Default off.
    pub enabled: bool,
    /// Default `Duet`.
    pub kind: crate::harmony::HarmonyType,
    /// Harmony velocity, % of the melody's. Default 80; 0..=100.
    pub volume: u8,
    /// Echo repeats per note. Default 3; 1..=8.
    pub echo_repeats: u8,
    /// Echo spacing. Default an eighth.
    pub echo_value: crate::harmony::EchoValue,
}

impl Default for HarmonyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            kind: crate::harmony::HarmonyType::Duet,
            volume: 80,
            echo_repeats: 3,
            echo_value: crate::harmony::EchoValue::Eighth,
        }
    }
}

impl Default for ArrangerConfig {
    fn default() -> Self {
        Self {
            chord_mode: ChordMode::SingleFinger,
            split_point: 54,
            sync_start: true,
            sync_stop: false,
            fill_on_change: false,
            late_fill_threshold: 0.75,
            tap_taps: 4,
            tap_starts: true,
            tempo_hold: false,
            left_hold: true,
            bass_inversion: false,
            stop_with_ending: false,
            chord_window_ms: 50,
            late_chord_ms: 80,
            harmony: HarmonyConfig::default(),
        }
    }
}

/// How decoded samples are kept in memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SampleStorage {
    #[default]
    F32,
    I16,
}

/// The shared reverb's character (spec §4.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReverbType {
    Room,
    #[default]
    Hall,
    Stage,
    Plate,
}

/// The shared modulation effect (spec §4.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChorusType {
    #[default]
    Chorus,
    Flanger,
}

/// Sound generation (spec §4.3, §4.4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundConfig {
    /// Sound library files (SF2, SF3, SFZ), in priority order.
    pub sources: Vec<String>,
    /// Size of the voice pool. Default 256; 16..=2048.
    pub max_voices: u32,
    /// Default 0.8; 0.0..=1.0.
    pub master_volume: f32,
    /// Bank MSB values that select a drum or sound-effect kit. Default
    /// `[120, 126, 127]`; each 0..=127.
    pub drum_bank_msbs: Vec<u8>,
    /// Default `F32`.
    pub sample_storage: SampleStorage,
    /// Default `Hall`.
    pub reverb_type: ReverbType,
    /// Default `Chorus`.
    pub chorus_type: ChorusType,
    /// Master EQ low shelf (200 Hz) gain. Default 0; −12.0..=12.0 dB.
    pub eq_low_db: f32,
    /// Master EQ mid peak (1 kHz) gain. Default 0; −12.0..=12.0 dB.
    pub eq_mid_db: f32,
    /// Master EQ high shelf (5 kHz) gain. Default 0; −12.0..=12.0 dB.
    pub eq_high_db: f32,
    /// The limiter's output ceiling. Default −0.3; −6.0..=0.0 dBFS.
    pub limiter_ceiling_db: f32,
    /// The sound of each keyboard part (Right 1, Right 2, Right 3, Left);
    /// `None` = the General MIDI default for the part.
    pub keyboard: [Option<SoundChoice>; 4],
    /// A CLAP or VST3 instrument per keyboard part, played instead of the sampler
    /// sound (which stays as the fallback). Default none.
    pub keyboard_plugins: [Option<PluginSound>; 4],
    /// The insert effect of each keyboard part (Right 1, Right 2, Right 3,
    /// Left). Default none; parameters and mix 0–1.
    pub inserts: [InsertSettings; 4],
    /// A PCM WAV sample larger than this once decoded streams from disk.
    /// Default 2 MiB; 0 (never) or 64 KiB..=1 GiB.
    pub stream_threshold_bytes: u64,
    /// Frames of a streamed sample kept in memory. Default 65 536;
    /// 4 096..=1 048 576.
    pub stream_preload_frames: u32,
    /// Frames of each voice's streaming buffer. Default 16 384;
    /// 4 096..=262 144.
    pub stream_buffer_frames: u32,
}

impl Default for SoundConfig {
    fn default() -> Self {
        Self {
            sources: Vec::new(),
            max_voices: 256,
            master_volume: 0.8,
            drum_bank_msbs: vec![120, 126, 127],
            sample_storage: SampleStorage::F32,
            reverb_type: ReverbType::Hall,
            chorus_type: ChorusType::Chorus,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.0,
            limiter_ceiling_db: -0.3,
            keyboard: [None, None, None, None],
            inserts: [InsertSettings::default(); 4],
            keyboard_plugins: [None, None, None, None],
            stream_threshold_bytes: 2 << 20,
            stream_preload_frames: 65_536,
            stream_buffer_frames: 16_384,
        }
    }
}

/// The interface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    /// A locale tag; `None` = follow the system.
    pub language: Option<String>,
    /// Default 1.0; 0.5..=3.0.
    pub scale: f32,
    /// How often the screen redraws to follow what is played (held keys,
    /// bar, chord), in ms. Default 33; 10..=1000.
    pub refresh_ms: u32,
    /// Messages kept for the status bar. Default 20; 1..=200.
    pub max_messages: u32,
    /// The full-screen stage view. Default off.
    pub stage_mode: bool,
    /// The size of the lyrics on the stage view, times the main screen's.
    /// Default 2.0; 1.0..=4.0.
    pub lyrics_scale: f32,
    /// The computer keyboard plays notes (letters as piano keys; letter
    /// shortcuts rest meanwhile). Default off.
    pub computer_keyboard_notes: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            language: None,
            scale: 1.0,
            refresh_ms: 33,
            max_messages: 20,
            stage_mode: false,
            lyrics_scale: 2.0,
            computer_keyboard_notes: false,
        }
    }
}

/// The library of styles and songs (Phase 2 design §2.1, Phase 3 §3.3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryConfig {
    /// Folders scanned for styles and MIDI songs. Default none; at most 64.
    /// Schema 2 called it `style_folders`.
    pub folders: Vec<String>,
    /// Most rows a search returns. Default 500; 10..=5000.
    pub max_results: u32,
}

impl Default for LibraryConfig {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            max_results: 500,
        }
    }
}

/// CLAP and VST3 instrument plugins (Phase 4 design §4.5, Phase 7 §7.1).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginsConfig {
    /// Folders scanned for plugins besides the system's CLAP and VST3
    /// folders.
    /// Default none; at most 64.
    pub folders: Vec<String>,
}

/// The part mixer (part mixer design).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MixerConfig {
    /// Style and song files whose volume overrides are remembered; 0 keeps
    /// none. Default 1000; 0..=100 000.
    pub remembered_files: u32,
}

impl Default for MixerConfig {
    fn default() -> Self {
        Self {
            remembered_files: 1000,
        }
    }
}

/// The panel as the player left it (R74).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelConfig {
    /// The panel is kept when the application closes and returns, stopped,
    /// at the next start. Default true.
    pub restore_at_start: bool,
}

impl Default for PanelConfig {
    fn default() -> Self {
        Self {
            restore_at_start: true,
        }
    }
}

/// Registration banks (Phase 2 design §2.2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RegistrationConfig {
    /// Slots shown in each bank. Default 8; 1..=16.
    pub slots_per_bank: u32,
    /// The groups recall leaves alone. Default none.
    pub freeze: Vec<crate::registration::FreezeGroup>,
}

impl Default for RegistrationConfig {
    fn default() -> Self {
        Self {
            slots_per_bank: 8,
            freeze: Vec::new(),
        }
    }
}

/// Setlists (Phase 2 design §2.3).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SetlistConfig {
    /// The name of the setlist in use; empty or unknown = the first.
    pub active: String,
}

/// Folders a library may scan.
pub const MAX_LIBRARY_FOLDERS: usize = 64;

/// Bindings, shortcuts and switches (spec §4.6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlsConfig {
    /// Default: soft pedal → next variation, sostenuto → start/stop.
    pub bindings: Vec<Binding>,
    /// Computer keys, one per action (Settings › Controls).
    pub shortcuts: Vec<Shortcut>,
    /// A CC used as a switch turns on at this value. Default 64; 1..=127.
    pub switch_threshold: u8,
    /// …and off below threshold minus this. Default 8; 0..=32.
    pub switch_hysteresis: u8,
    /// A switch turned off presses again only this long after, so a
    /// bouncing contact counts once. Default 40; 0..=500.
    pub switch_debounce_ms: u16,
}

impl Default for ControlsConfig {
    fn default() -> Self {
        Self {
            bindings: default_bindings(),
            shortcuts: default_shortcuts(),
            switch_threshold: 64,
            switch_hysteresis: 8,
            switch_debounce_ms: 40,
        }
    }
}

/// Resource guards (config file only).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    /// Default 8 MiB; 64 KiB..=64 MiB.
    pub max_style_file_bytes: u64,
    /// Default 16 MiB; 64 KiB..=256 MiB.
    pub max_smf_bytes: u64,
    /// Default 4 GiB; 64 MiB..=64 GiB.
    pub max_sample_memory_bytes: u64,
    /// Regions one sound file (SF2 or SFZ) may make. Default 100 000;
    /// 1000..=1 000 000.
    pub max_sfz_regions: u32,
    /// Bytes of SFZ text one instrument may read, its includes counted.
    /// Default 16 MiB; 64 KiB..=256 MiB.
    pub max_sfz_text_bytes: u64,
    /// Default 3; 0..=20.
    pub backup_count: u32,
    /// Size of one log file in MiB before it rotates. Default 10; 1..=100.
    pub log_file_mb: u32,
    /// Log files kept. Default 5; 1..=50.
    pub log_files: u32,
    /// Crash reports kept. Default 20; 1..=200.
    pub max_crash_reports: u32,
    /// Files a plugin scan looks at. Default 10 000; 100..=100 000.
    pub plugin_scan_files: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_style_file_bytes: 8 * MIB,
            max_smf_bytes: 16 * MIB,
            max_sample_memory_bytes: 4 * GIB,
            max_sfz_regions: 100_000,
            max_sfz_text_bytes: 16 * MIB,
            backup_count: 3,
            log_file_mb: 10,
            log_files: 5,
            max_crash_reports: 20,
            plugin_scan_files: 10_000,
        }
    }
}

/// Engine internals (config file only, advanced).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuning {
    /// Render commands applied per block. Default 64; 1..=1024.
    pub max_commands_per_block: u32,
    /// Capacity of the MIDI input queue. Default 1024; 64..=65 536.
    pub midi_queue_capacity: u32,
    /// Fade of a stolen voice, ms. Default 2.0; 0.5..=50.0.
    pub voice_steal_fade_ms: f32,
    /// Longest release tail, ms. Default 10 000; 100..=60 000.
    pub release_tail_limit_ms: u32,
    /// Conductor tick, ms. Default 10; 1..=100.
    pub conductor_tick_ms: u32,
    /// Sounding notes tracked per accompaniment part. Default 64; 8..=512.
    pub sounding_notes_per_part: u32,
    /// Capacity of the render's command, event and garbage queues. Default
    /// 256; 16..=8192.
    pub render_queue_capacity: u32,
    /// A device that asks for no block for this long is lost. Default 500;
    /// 50..=10 000 ms.
    pub watchdog_ms: u32,
    /// A device just opened has this long to ask for its first block before
    /// the watchdog applies. Default 3000; 100..=30 000 ms.
    pub audio_start_grace_ms: u32,
    /// How often a lost device is retried. Default 2000; 250..=60 000 ms.
    pub reconnect_interval_ms: u32,
    /// Threads that load files. Default 1; 1..=8.
    pub loader_threads: u32,
    /// Capacity of the conductor's command channel and its retry list.
    /// Default 256; 16..=8192.
    pub conductor_queue_capacity: u32,
    /// The share of a block's duration the render waits for a plugin.
    /// Default 0.5; 0.1..=0.9.
    pub plugin_deadline_ratio: f32,
    /// Blocks a plugin may miss in a row before its part falls back to
    /// the sampler. Default 50; 1..=10 000.
    pub plugin_misses_to_drop: u32,
    /// Events one block of a plugin part holds, and the events kept while
    /// a plugin is busy. Default 1024; 64..=65 536.
    pub plugin_events_per_block: u32,
    /// How long one plugin file has to answer a scan. Default 10 000;
    /// 1000..=120 000 ms.
    pub plugin_scan_timeout_ms: u32,
    /// How long the part mixer's faders, and the panel (R74), rest before
    /// they are saved. Default 1000; 100..=10 000 ms.
    pub mix_save_delay_ms: u32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            max_commands_per_block: 64,
            midi_queue_capacity: 1024,
            voice_steal_fade_ms: 2.0,
            release_tail_limit_ms: 10_000,
            conductor_tick_ms: 10,
            sounding_notes_per_part: 64,
            render_queue_capacity: 256,
            watchdog_ms: 500,
            audio_start_grace_ms: 3000,
            reconnect_interval_ms: 2000,
            loader_threads: 1,
            conductor_queue_capacity: 256,
            plugin_deadline_ratio: 0.5,
            plugin_misses_to_drop: 50,
            plugin_events_per_block: 1024,
            plugin_scan_timeout_ms: 10_000,
            mix_save_delay_ms: 1000,
        }
    }
}

/// Most memory the streaming rings may take (all voices together).
pub const MAX_STREAM_RING_BYTES: u64 = 256 << 20;

impl Config {
    /// The layout version this build writes.
    /// 2: default shortcuts added since 1 are merged into older files.
    pub const SCHEMA_VERSION: u32 = 4;

    /// Clamps every value into its range and returns what changed.
    pub fn validate(&mut self) -> Vec<ConfigWarning> {
        let mut w = Vec::new();
        let d = Config::default();

        let a = &mut self.audio;
        clamp_to(
            &mut a.sample_rate,
            22_050,
            192_000,
            "audio.sample_rate",
            &mut w,
        );
        clamp_to(
            &mut a.buffer_frames,
            16,
            4096,
            "audio.buffer_frames",
            &mut w,
        );

        let m = &mut self.midi;
        validate_touch(&mut m.touch, &mut w);
        clamp_to(
            &mut m.input_transpose,
            -24,
            24,
            "midi.input_transpose",
            &mut w,
        );
        clamp_to(&mut m.rescan_ms, 250, 60_000, "midi.rescan_ms", &mut w);

        let r = &mut self.arranger;
        clamp_to(&mut r.split_point, 0, 127, "arranger.split_point", &mut w);
        clamp_finite(
            &mut r.late_fill_threshold,
            (0.0, 1.0, d.arranger.late_fill_threshold),
            "arranger.late_fill_threshold",
            &mut w,
        );
        clamp_to(&mut r.tap_taps, 2, 8, "arranger.tap_taps", &mut w);
        clamp_to(
            &mut r.chord_window_ms,
            0,
            500,
            "arranger.chord_window_ms",
            &mut w,
        );
        clamp_to(
            &mut r.late_chord_ms,
            0,
            500,
            "arranger.late_chord_ms",
            &mut w,
        );
        clamp_to(
            &mut r.harmony.volume,
            0,
            100,
            "arranger.harmony.volume",
            &mut w,
        );
        clamp_to(
            &mut r.harmony.echo_repeats,
            1,
            8,
            "arranger.harmony.echo_repeats",
            &mut w,
        );

        let l = &mut self.library;
        clamp_to(&mut l.max_results, 10, 5000, "library.max_results", &mut w);
        if l.folders.len() > MAX_LIBRARY_FOLDERS {
            l.folders.truncate(MAX_LIBRARY_FOLDERS);
            w.push(ConfigWarning {
                field: "library.folders",
                message: format!("more than {MAX_LIBRARY_FOLDERS} folders; the rest dropped"),
            });
        }

        let p = &mut self.plugins;
        if p.folders.len() > MAX_LIBRARY_FOLDERS {
            p.folders.truncate(MAX_LIBRARY_FOLDERS);
            w.push(ConfigWarning {
                field: "plugins.folders",
                message: format!("more than {MAX_LIBRARY_FOLDERS} folders; the rest dropped"),
            });
        }

        let g = &mut self.registration;
        clamp_to(
            &mut g.slots_per_bank,
            1,
            16,
            "registration.slots_per_bank",
            &mut w,
        );
        let before = g.freeze.len();
        let mut seen = Vec::with_capacity(before);
        g.freeze.retain(|f| {
            let new = !seen.contains(f);
            seen.push(*f);
            new
        });
        if g.freeze.len() != before {
            w.push(ConfigWarning {
                field: "registration.freeze",
                message: "groups listed twice; kept once".to_owned(),
            });
        }

        let s = &mut self.sound;
        clamp_to(&mut s.max_voices, 16, 2048, "sound.max_voices", &mut w);
        if s.stream_threshold_bytes != 0 {
            clamp_to(
                &mut s.stream_threshold_bytes,
                64 << 10,
                1 << 30,
                "sound.stream_threshold_bytes",
                &mut w,
            );
        }
        clamp_to(
            &mut s.stream_preload_frames,
            4096,
            1 << 20,
            "sound.stream_preload_frames",
            &mut w,
        );
        clamp_to(
            &mut s.stream_buffer_frames,
            4096,
            262_144,
            "sound.stream_buffer_frames",
            &mut w,
        );
        if s.inserts
            .iter_mut()
            .fold(false, |any, i| i.sanitize() | any)
        {
            w.push(ConfigWarning {
                field: "sound.inserts",
                message: "insert values out of 0–1 were brought into range".to_owned(),
            });
        }
        // The rings take max_voices · frames · 8 bytes, allocated at start.
        let ring_frames = (MAX_STREAM_RING_BYTES / (u64::from(s.max_voices.max(1)) * 8)) as u32;
        if s.stream_buffer_frames > ring_frames {
            w.push(ConfigWarning {
                field: "sound.stream_buffer_frames",
                message: format!(
                    "{} frames per voice for {} voices pass {} MiB; set to {ring_frames}",
                    s.stream_buffer_frames,
                    s.max_voices,
                    MAX_STREAM_RING_BYTES >> 20
                ),
            });
            s.stream_buffer_frames = ring_frames;
        }
        clamp_finite(
            &mut s.master_volume,
            (0.0, 1.0, d.sound.master_volume),
            "sound.master_volume",
            &mut w,
        );
        for (value, field) in [
            (&mut s.eq_low_db, "sound.eq_low_db"),
            (&mut s.eq_mid_db, "sound.eq_mid_db"),
            (&mut s.eq_high_db, "sound.eq_high_db"),
        ] {
            clamp_finite(value, (-12.0, 12.0, 0.0), field, &mut w);
        }
        clamp_finite(
            &mut s.limiter_ceiling_db,
            (-6.0, 0.0, d.sound.limiter_ceiling_db),
            "sound.limiter_ceiling_db",
            &mut w,
        );
        let before = s.drum_bank_msbs.len();
        s.drum_bank_msbs.retain(|msb| *msb <= 127);
        if s.drum_bank_msbs.len() != before {
            w.push(ConfigWarning {
                field: "sound.drum_bank_msbs",
                message: "values above 127 dropped".to_owned(),
            });
        }

        clamp_finite(
            &mut self.ui.scale,
            (0.5, 3.0, d.ui.scale),
            "ui.scale",
            &mut w,
        );
        clamp_to(&mut self.ui.refresh_ms, 10, 1000, "ui.refresh_ms", &mut w);
        clamp_finite(
            &mut self.ui.lyrics_scale,
            (1.0, 4.0, d.ui.lyrics_scale),
            "ui.lyrics_scale",
            &mut w,
        );

        let l = &mut self.limits;
        clamp_to(
            &mut l.plugin_scan_files,
            100,
            100_000,
            "limits.plugin_scan_files",
            &mut w,
        );
        clamp_to(
            &mut l.max_style_file_bytes,
            64 * KIB,
            64 * MIB,
            "limits.max_style_file_bytes",
            &mut w,
        );
        clamp_to(
            &mut l.max_smf_bytes,
            64 * KIB,
            256 * MIB,
            "limits.max_smf_bytes",
            &mut w,
        );
        clamp_to(
            &mut l.max_sample_memory_bytes,
            64 * MIB,
            64 * GIB,
            "limits.max_sample_memory_bytes",
            &mut w,
        );
        clamp_to(
            &mut l.max_sfz_regions,
            1000,
            1_000_000,
            "limits.max_sfz_regions",
            &mut w,
        );
        clamp_to(
            &mut l.max_sfz_text_bytes,
            64 * KIB,
            256 * MIB,
            "limits.max_sfz_text_bytes",
            &mut w,
        );
        clamp_to(&mut l.backup_count, 0, 20, "limits.backup_count", &mut w);
        clamp_to(&mut l.log_file_mb, 1, 100, "limits.log_file_mb", &mut w);
        clamp_to(&mut l.log_files, 1, 50, "limits.log_files", &mut w);
        clamp_to(
            &mut l.max_crash_reports,
            1,
            200,
            "limits.max_crash_reports",
            &mut w,
        );

        let t = &mut self.tuning;
        clamp_to(
            &mut t.max_commands_per_block,
            1,
            1024,
            "tuning.max_commands_per_block",
            &mut w,
        );
        clamp_to(
            &mut t.render_queue_capacity,
            16,
            8192,
            "tuning.render_queue_capacity",
            &mut w,
        );
        clamp_to(
            &mut t.midi_queue_capacity,
            64,
            65_536,
            "tuning.midi_queue_capacity",
            &mut w,
        );
        clamp_finite(
            &mut t.plugin_deadline_ratio,
            (0.1, 0.9, d.tuning.plugin_deadline_ratio),
            "tuning.plugin_deadline_ratio",
            &mut w,
        );
        clamp_to(
            &mut t.plugin_events_per_block,
            64,
            65_536,
            "tuning.plugin_events_per_block",
            &mut w,
        );
        clamp_to(
            &mut t.plugin_scan_timeout_ms,
            1000,
            120_000,
            "tuning.plugin_scan_timeout_ms",
            &mut w,
        );
        clamp_to(
            &mut t.plugin_misses_to_drop,
            1,
            10_000,
            "tuning.plugin_misses_to_drop",
            &mut w,
        );
        clamp_finite(
            &mut t.voice_steal_fade_ms,
            (0.5, 50.0, d.tuning.voice_steal_fade_ms),
            "tuning.voice_steal_fade_ms",
            &mut w,
        );
        clamp_to(
            &mut t.release_tail_limit_ms,
            100,
            60_000,
            "tuning.release_tail_limit_ms",
            &mut w,
        );
        clamp_to(
            &mut t.mix_save_delay_ms,
            100,
            10_000,
            "tuning.mix_save_delay_ms",
            &mut w,
        );
        clamp_to(
            &mut self.mixer.remembered_files,
            0,
            100_000,
            "mixer.remembered_files",
            &mut w,
        );
        clamp_to(
            &mut t.conductor_tick_ms,
            1,
            100,
            "tuning.conductor_tick_ms",
            &mut w,
        );
        clamp_to(
            &mut t.sounding_notes_per_part,
            8,
            512,
            "tuning.sounding_notes_per_part",
            &mut w,
        );
        clamp_to(&mut t.watchdog_ms, 50, 10_000, "tuning.watchdog_ms", &mut w);
        clamp_to(
            &mut t.audio_start_grace_ms,
            100,
            30_000,
            "tuning.audio_start_grace_ms",
            &mut w,
        );
        clamp_to(
            &mut t.reconnect_interval_ms,
            250,
            60_000,
            "tuning.reconnect_interval_ms",
            &mut w,
        );
        clamp_to(&mut t.loader_threads, 1, 8, "tuning.loader_threads", &mut w);
        clamp_to(
            &mut t.conductor_queue_capacity,
            16,
            8192,
            "tuning.conductor_queue_capacity",
            &mut w,
        );
        clamp_to(&mut self.ui.max_messages, 1, 200, "ui.max_messages", &mut w);

        let c = &mut self.controls;
        clamp_to(
            &mut c.switch_threshold,
            1,
            127,
            "controls.switch_threshold",
            &mut w,
        );
        clamp_to(
            &mut c.switch_hysteresis,
            0,
            32,
            "controls.switch_hysteresis",
            &mut w,
        );
        // A switch that is on must be able to turn off.
        let most = c.switch_threshold.saturating_sub(1);
        if c.switch_hysteresis > most {
            w.push(ConfigWarning {
                field: "controls.switch_hysteresis",
                message: format!(
                    "{} leaves the switch on forever at threshold {}; using {most}",
                    c.switch_hysteresis, c.switch_threshold
                ),
            });
            c.switch_hysteresis = most;
        }
        clamp_to(
            &mut c.switch_debounce_ms,
            0,
            500,
            "controls.switch_debounce_ms",
            &mut w,
        );

        clamp_to(
            &mut self.midi_out.queue,
            256,
            65_536,
            "midi_out.queue",
            &mut w,
        );

        let m = &mut self.mic;
        clamp_finite(&mut m.gain_db, (-24.0, 24.0, 0.0), "mic.gain_db", &mut w);
        if let Some(hz) = &mut m.low_cut_hz {
            clamp_to(hz, 40, 300, "mic.low_cut_hz", &mut w);
        }
        if let Some(c) = &mut m.compressor {
            let d = MicCompressor::default();
            clamp_finite(
                &mut c.threshold_db,
                (-60.0, 0.0, d.threshold_db),
                "mic.compressor.threshold_db",
                &mut w,
            );
            clamp_finite(
                &mut c.ratio,
                (1.0, 20.0, d.ratio),
                "mic.compressor.ratio",
                &mut w,
            );
            clamp_finite(
                &mut c.makeup_db,
                (0.0, 24.0, d.makeup_db),
                "mic.compressor.makeup_db",
                &mut w,
            );
        }
        if let Some(e) = &mut m.echo {
            let d = MicEcho::default();
            clamp_to(&mut e.time_ms, 20, 2000, "mic.echo.time_ms", &mut w);
            clamp_finite(
                &mut e.feedback,
                (0.0, 0.9, d.feedback),
                "mic.echo.feedback",
                &mut w,
            );
            clamp_finite(&mut e.mix, (0.0, 1.0, d.mix), "mic.echo.mix", &mut w);
        }
        clamp_to(&mut m.reverb_send, 0, 127, "mic.reverb_send", &mut w);
        clamp_to(&mut m.chorus_send, 0, 127, "mic.chorus_send", &mut w);
        clamp_to(&mut m.queue_ms, 5, 500, "mic.queue_ms", &mut w);
        clamp_to(&mut self.score.live_bars, 1, 16, "score.live_bars", &mut w);
        clamp_to(
            &mut self.score.max_bars,
            100,
            100_000,
            "score.max_bars",
            &mut w,
        );
        clamp_to(
            &mut self.arpeggiator.max_notes,
            4,
            64,
            "arpeggiator.max_notes",
            &mut w,
        );
        clamp_to(
            &mut self.chord_loop.max_bars,
            1,
            crate::chord_loop::MAX_BARS,
            "chord_loop.max_bars",
            &mut w,
        );
        clamp_to(
            &mut self.editor.count_in_bars,
            0,
            4,
            "editor.count_in_bars",
            &mut w,
        );
        clamp_to(
            &mut self.editor.undo_steps,
            10,
            10_000,
            "editor.undo_steps",
            &mut w,
        );

        let rec = &mut self.recording;
        clamp_to(&mut rec.queue_ms, 250, 10_000, "recording.queue_ms", &mut w);
        clamp_to(
            &mut rec.midi_queue,
            1024,
            262_144,
            "recording.midi_queue",
            &mut w,
        );

        w
    }
}

fn validate_touch(touch: &mut VelocityCurve, w: &mut Vec<ConfigWarning>) {
    match touch {
        VelocityCurve::Fixed(v) => clamp_to(v, 1, 127, "midi.touch", w),
        VelocityCurve::Table(t) if t.len() != TABLE_LEN || t.iter().any(|v| *v > 127) => {
            w.push(ConfigWarning {
                field: "midi.touch",
                message: format!(
                    "a touch table needs {TABLE_LEN} values from 0 to 127; using Normal"
                ),
            });
            *touch = VelocityCurve::Normal;
        }
        _ => {}
    }
}

fn clamp_finite(
    value: &mut f32,
    (min, max, default): (f32, f32, f32),
    field: &'static str,
    out: &mut Vec<ConfigWarning>,
) {
    if value.is_finite() {
        clamp_to(value, min, max, field, out);
    } else {
        out.push(ConfigWarning {
            field,
            message: format!("{value} is not a number; using {default}"),
        });
        *value = default;
    }
}

fn clamp_to<T: PartialOrd + Copy + fmt::Display>(
    value: &mut T,
    min: T,
    max: T,
    field: &'static str,
    out: &mut Vec<ConfigWarning>,
) {
    let original = *value;
    if original < min {
        *value = min;
    } else if original > max {
        *value = max;
    } else {
        return;
    }
    out.push(ConfigWarning {
        field,
        message: format!("{original} is out of range {min}..={max}; using {}", *value),
    });
}
