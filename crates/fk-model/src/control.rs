//! Control input (spec §4.6): the actions a pedal, a controller or a
//! computer key can trigger, what binds them, and the switch that turns a
//! continuous controller into presses. Pure: the input thread and the
//! conductor execute it.

use serde::{Deserialize, Serialize};

use crate::section::Variation;
use crate::transport::{Request, TEMPO_MAX, TEMPO_MIN};

/// Something a control can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControlAction {
    StartStop,
    SyncStart,
    SyncStop,
    Variation(Variation),
    NextVariation,
    Fill,
    /// The fill toward a variation, then that variation (R73).
    FillTo(Variation),
    /// The fill when the variation changes (`fill_on_change`) on or off.
    AutoFill,
    Break,
    Intro(Variation),
    Ending(Variation),
    TapTempo,
    TempoUp,
    TempoDown,
    TransposeUp,
    TransposeDown,
    Accompaniment,
    /// Accompaniment part 0–7.
    ToggleMute(u8),
    Panic,
    /// Opens the style library browser (the UI acts on it).
    OpenLibrary,
    /// Recalls registration slot 0–15 of the selected bank, or stores
    /// into it in store mode.
    Registration(u8),
    NextBank,
    PreviousBank,
    /// The next registration slot pressed stores instead of recalling.
    StoreMode,
    /// The next usable entry of the active setlist.
    SetlistNext,
    SetlistPrevious,
    /// Entry 0–15 of the active setlist.
    SetlistSelect(u8),
    /// The full-screen stage view on or off.
    StageMode,
    /// The MIDI song (Phase 3): play or pause, stop, a bar back or
    /// forward, its tempo ratio 1 % up or down.
    SongPlayPause,
    SongStop,
    SongBarBack,
    SongBarForward,
    SongTempoUp,
    SongTempoDown,
    /// Opens the library browser on songs (the UI acts on it).
    OpenSongs,
    /// The rotary-speaker inserts slow or fast (Phase 4).
    RotarySpeed,
    /// Applies the loaded style's keyboard preset 0–3 (Phase 5).
    StylePreset(u8),
    /// Harmony on Right 1 on or off (Phase 5).
    Harmony,
    /// Starts or stops phrase pad 0–3 (Phase 5).
    Pad(u8),
    /// Stops every phrase pad.
    PadsStop,
    /// Starts or stops recording the performance (Phase 6).
    Record,
    /// Switches the microphone's voice on or off (Phase 6).
    Mic,
    /// Drawbar 0–8 (16′ to 1′) of the parts playing the organ (Phase 7):
    /// a continuous target, set from the controller's value.
    Drawbar(u8),
    /// The volume of keyboard part 0–3 (Right 1, Right 2, Right 3, Left):
    /// a continuous target, set from the controller's value.
    PartVolume(u8),
    /// The volume of style part 0–7, an override of the style's (R69).
    StyleVolume(u8),
    /// The volume of song channel 0–15, an override of the song's (R69).
    SongVolume(u8),
    /// *Record chords*: records the chords played into a loop (R75).
    ChordRecord,
    /// The chord loop on or off (R77).
    ChordLoop,
    /// The playing section from its start (R79).
    RestartSection,
}

/// The state the toggles and steps start from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionState {
    /// BPM × 100.
    pub tempo: u32,
    pub accompaniment: bool,
    pub sync_start: bool,
    pub sync_stop: bool,
}

/// One tempo step: 1 BPM.
const TEMPO_STEP: u32 = 100;

impl ControlAction {
    /// Whether the action takes a controller's value rather than a press.
    pub fn is_continuous(&self) -> bool {
        matches!(
            self,
            Self::Drawbar(_) | Self::PartVolume(_) | Self::StyleVolume(_) | Self::SongVolume(_)
        )
    }

    /// The transport request this action makes from `s`; `None` for
    /// `TapTempo`, which the conductor times, and the library and
    /// registration actions, which are not transport requests.
    pub fn request(&self, s: &ActionState) -> Option<Request> {
        Some(match *self {
            Self::StartStop => Request::StartStop,
            Self::SyncStart => Request::SyncStart,
            Self::SyncStop => Request::SetSyncStop(!s.sync_stop),
            Self::Variation(v) => Request::Variation(v),
            Self::NextVariation => Request::NextVariation,
            Self::Fill => Request::Fill,
            Self::FillTo(v) => Request::FillTo(v),
            Self::Break => Request::Break,
            Self::Intro(v) => Request::Intro(v),
            Self::Ending(v) => Request::Ending(v),
            Self::TapTempo
            | Self::OpenLibrary
            | Self::Registration(_)
            | Self::NextBank
            | Self::PreviousBank
            | Self::StoreMode
            | Self::SetlistNext
            | Self::SetlistPrevious
            | Self::SetlistSelect(_)
            | Self::StageMode
            | Self::SongPlayPause
            | Self::SongStop
            | Self::SongBarBack
            | Self::SongBarForward
            | Self::SongTempoUp
            | Self::SongTempoDown
            | Self::OpenSongs
            | Self::RotarySpeed
            | Self::StylePreset(_)
            | Self::Harmony
            | Self::AutoFill
            | Self::Pad(_)
            | Self::PadsStop
            | Self::Record
            | Self::Mic
            | Self::Drawbar(_)
            | Self::PartVolume(_)
            | Self::StyleVolume(_)
            | Self::SongVolume(_)
            | Self::ChordRecord
            | Self::ChordLoop => return None,
            Self::RestartSection => Request::RestartSection,
            Self::TempoUp => Request::SetTempo(
                s.tempo
                    .saturating_add(TEMPO_STEP)
                    .min(TEMPO_MAX.max(s.tempo)),
            ),
            Self::TempoDown => Request::SetTempo(
                s.tempo
                    .saturating_sub(TEMPO_STEP)
                    .max(TEMPO_MIN.min(s.tempo)),
            ),
            Self::TransposeUp => Request::Transpose(1),
            Self::TransposeDown => Request::Transpose(-1),
            Self::Accompaniment => Request::Accompaniment(!s.accompaniment),
            Self::ToggleMute(p) => Request::ToggleMute(p),
            Self::Panic => Request::Panic,
        })
    }
}

/// A control message as the input thread reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlInput {
    Cc {
        channel: u8,
        controller: u8,
        value: u8,
    },
    Note {
        channel: u8,
        key: u8,
        on: bool,
    },
    Program {
        channel: u8,
        program: u8,
    },
}

/// What a binding listens to; `channel: None` is any channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControlSource {
    Cc { channel: Option<u8>, controller: u8 },
    Note { channel: Option<u8>, key: u8 },
    Program { channel: Option<u8>, program: u8 },
}

impl ControlSource {
    pub fn matches(&self, input: &ControlInput) -> bool {
        let ch = |want: Option<u8>, got: u8| want.is_none_or(|w| w == got);
        match (*self, *input) {
            (
                Self::Cc {
                    channel,
                    controller,
                },
                ControlInput::Cc {
                    channel: c,
                    controller: n,
                    ..
                },
            ) => ch(channel, c) && controller == n,
            (
                Self::Note { channel, key },
                ControlInput::Note {
                    channel: c, key: k, ..
                },
            ) => ch(channel, c) && key == k,
            (
                Self::Program { channel, program },
                ControlInput::Program {
                    channel: c,
                    program: p,
                },
            ) => ch(channel, c) && program == p,
            _ => false,
        }
    }

    /// The source that listens to exactly `input` on any channel (what
    /// Learn records).
    pub fn from_input(input: &ControlInput) -> ControlSource {
        match *input {
            ControlInput::Cc { controller, .. } => Self::Cc {
                channel: None,
                controller,
            },
            ControlInput::Note { key, .. } => Self::Note { channel: None, key },
            ControlInput::Program { program, .. } => Self::Program {
                channel: None,
                program,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub source: ControlSource,
    pub action: ControlAction,
}

/// A computer key (named as the UI toolkit names it) and its action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    pub key: String,
    pub action: ControlAction,
}

/// What the input thread tells the conductor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlEvent {
    Action(ControlAction),
    /// A continuous action's controller moved to this value (0–127).
    Value(ControlAction, u8),
    /// The control pressed while learning.
    Learned(ControlSource),
    PortLost(String),
    PortFound(String),
}

/// A sound picked for a keyboard part: a preset of a loaded source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundChoice {
    /// The source's file name.
    pub source: String,
    /// Bank MSB · 128 + LSB.
    pub bank: u16,
    pub program: u8,
}

/// A CLAP instrument plugin chosen for a keyboard part (Phase 4). The
/// part's sampler sound stays as its fallback.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginSound {
    /// The plugin's CLAP id.
    pub id: String,
    /// The plugin file.
    pub path: String,
    /// The name it showed when chosen.
    pub name: String,
    /// The plugin's saved state, base64; `None` starts it fresh.
    pub state: Option<String>,
}

/// A continuous controller read as a switch: on at `threshold` or above,
/// off again only below `threshold − hysteresis`. A press within
/// `debounce` of the last release is a bouncing contact and is ignored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switch {
    on: bool,
    /// When it last turned off, µs.
    released: Option<u64>,
}

impl Switch {
    pub fn new() -> Switch {
        Switch::default()
    }

    /// Whether `value` is a press (the off → on edge).
    /// `now` and `debounce` in µs.
    pub fn update(
        &mut self,
        value: u8,
        threshold: u8,
        hysteresis: u8,
        now: u64,
        debounce: u64,
    ) -> bool {
        if self.on {
            if value < threshold.saturating_sub(hysteresis) {
                self.on = false;
                self.released = Some(now);
            }
            false
        } else if value >= threshold {
            self.on = true;
            // A bounce is on again, held, but not a press: the release
            // that follows must not look like one either.
            self.released
                .is_none_or(|t| now.saturating_sub(t) >= debounce)
        } else {
            false
        }
    }
}

/// The two pedal bindings Phase 1 ships (spec §4.6).
pub fn default_bindings() -> Vec<Binding> {
    vec![
        Binding {
            source: ControlSource::Cc {
                channel: None,
                controller: 67,
            },
            action: ControlAction::NextVariation,
        },
        Binding {
            source: ControlSource::Cc {
                channel: None,
                controller: 66,
            },
            action: ControlAction::StartStop,
        },
    ]
}

/// Another action than `action` that `source` is bound to.
pub fn control_owner(
    bindings: &[Binding],
    source: &ControlSource,
    action: ControlAction,
) -> Option<ControlAction> {
    bindings
        .iter()
        .find(|b| b.source == *source && b.action != action)
        .map(|b| b.action)
}

/// Binds `b`: one control per action and one action per control, so the
/// action's other control and the control's other action are dropped.
pub fn bind_control(bindings: &mut Vec<Binding>, b: Binding) {
    bindings.retain(|x| x.source != b.source && x.action != b.action);
    bindings.push(b);
}

/// Another action than `action` that `key` triggers.
pub fn key_owner(
    shortcuts: &[Shortcut],
    key: &str,
    action: ControlAction,
) -> Option<ControlAction> {
    shortcuts
        .iter()
        .find(|s| s.key == key && s.action != action)
        .map(|s| s.action)
}

/// Binds a key the way [`bind_control`] binds a control.
pub fn bind_key(shortcuts: &mut Vec<Shortcut>, s: Shortcut) {
    shortcuts.retain(|x| x.key != s.key && x.action != s.action);
    shortcuts.push(s);
}

/// The control `action` has by default.
pub fn default_control(action: ControlAction) -> Option<ControlSource> {
    default_bindings()
        .into_iter()
        .find(|b| b.action == action)
        .map(|b| b.source)
}

/// The key `action` has by default.
pub fn default_key(action: ControlAction) -> Option<String> {
    default_shortcuts()
        .into_iter()
        .find(|s| s.action == action)
        .map(|s| s.key)
}

/// The default computer-keyboard shortcuts.
/// The configuration schema whose defaults first gave `action` a
/// shortcut: 1 for the first ones, 2 for the library, registration,
/// setlist and stage keys, 3 for the song keys, 4 for the rotary key. A configuration written before that schema
/// gains the shortcut when it loads (if its key is free).
pub fn shortcut_schema(action: ControlAction) -> u32 {
    use ControlAction as A;
    match action {
        A::OpenLibrary
        | A::Registration(_)
        | A::PreviousBank
        | A::NextBank
        | A::StoreMode
        | A::SetlistNext
        | A::SetlistPrevious
        | A::StageMode => 2,
        A::SongStop | A::SongBarBack | A::SongBarForward | A::OpenSongs => 3,
        A::RotarySpeed => 4,
        _ => 1,
    }
}

pub fn default_shortcuts() -> Vec<Shortcut> {
    use ControlAction as A;
    let list = [
        ("Space", A::StartStop),
        ("F1", A::Variation(Variation::A)),
        ("F2", A::Variation(Variation::B)),
        ("F3", A::Variation(Variation::C)),
        ("F4", A::Variation(Variation::D)),
        ("F5", A::Fill),
        ("F6", A::Break),
        ("F7", A::Intro(Variation::A)),
        ("F8", A::Ending(Variation::A)),
        ("F9", A::TapTempo),
        ("ArrowUp", A::TempoUp),
        ("ArrowDown", A::TempoDown),
        ("ArrowRight", A::TransposeUp),
        ("ArrowLeft", A::TransposeDown),
        ("Escape", A::Panic),
        ("L", A::OpenLibrary),
        ("1", A::Registration(0)),
        ("2", A::Registration(1)),
        ("3", A::Registration(2)),
        ("4", A::Registration(3)),
        ("5", A::Registration(4)),
        ("6", A::Registration(5)),
        ("7", A::Registration(6)),
        ("8", A::Registration(7)),
        ("PageUp", A::PreviousBank),
        ("PageDown", A::NextBank),
        ("S", A::StoreMode),
        ("Period", A::SetlistNext),
        ("Comma", A::SetlistPrevious),
        ("F11", A::StageMode),
        ("Home", A::SongStop),
        ("J", A::SongBarBack),
        ("K", A::SongBarForward),
        ("M", A::OpenSongs),
        ("R", A::RotarySpeed),
    ];
    list.into_iter()
        .map(|(key, action)| Shortcut {
            key: key.to_owned(),
            action,
        })
        .collect()
}
