//! The part mixer (part mixer design, R69–R70): a volume per style part
//! and song channel that shows the file's own channel volume (CC7) and
//! can override it, remembered per file.

/// A channel's volume before its file sends one: the General MIDI default.
pub const FILE_DEFAULT_VOLUME: u8 = 100;
/// The style parts a style mix holds (accompaniment channels 9–16).
pub const STYLE_PARTS: usize = 8;
/// The channels a song mix holds.
pub const SONG_CHANNELS: usize = 16;
const CHANNELS: usize = 16;
const MAX_VOLUME: u8 = 127;

/// The volumes of one channel group's 16 channels: what the file set and
/// the user's overrides. Allocation-free: the render keeps one per group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelMix {
    file: [u8; CHANNELS],
    over: [Option<u8>; CHANNELS],
}

impl Default for ChannelMix {
    fn default() -> Self {
        Self {
            file: [FILE_DEFAULT_VOLUME; CHANNELS],
            over: [None; CHANNELS],
        }
    }
}

impl ChannelMix {
    /// R69: the file sent CC7 `value` on `ch`; returns the value to play
    /// (the override while one is set). A channel out of range plays the
    /// file's value.
    pub fn file_volume(&mut self, ch: u8, value: u8) -> u8 {
        let i = usize::from(ch);
        if let Some(f) = self.file.get_mut(i) {
            *f = value;
        }
        self.over.get(i).copied().flatten().unwrap_or(value)
    }

    /// Sets or clears the override of `ch` (clamped to 127); returns the
    /// value to play now.
    pub fn set_override(&mut self, ch: u8, value: Option<u8>) -> u8 {
        if let Some(o) = self.over.get_mut(usize::from(ch)) {
            *o = value.map(|v| v.min(MAX_VOLUME));
        }
        self.shown(ch)
    }

    /// The volume the fader shows: the override, else the file's.
    pub fn shown(&self, ch: u8) -> u8 {
        let i = usize::from(ch);
        self.over
            .get(i)
            .copied()
            .flatten()
            .or_else(|| self.file.get(i).copied())
            .unwrap_or(FILE_DEFAULT_VOLUME)
    }
}

/// A fader of the part mixer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum MixTarget {
    /// Style part 0–7.
    Style(u8),
    /// Song channel 0–15.
    Song(u8),
}

/// One file's remembered overrides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MixEntry {
    pub path: String,
    pub volumes: Vec<Option<u8>>,
}

/// The overrides remembered per file (R70), least recently used first.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MixMemory {
    entries: Vec<MixEntry>,
}

impl MixMemory {
    /// A memory from loaded entries (least recent first): a later entry
    /// of a path replaces an earlier one; only the last `limit` stay.
    pub fn from_entries(entries: Vec<MixEntry>, limit: usize) -> MixMemory {
        // Walked from the most recent: the first entry of a path seen is
        // the one that stays, in a time linear in the entries.
        let mut seen = std::collections::HashSet::new();
        let mut kept: Vec<MixEntry> = entries
            .into_iter()
            .rev()
            .filter(|e| seen.insert(e.path.clone()))
            .filter(|e| e.volumes.iter().any(Option::is_some))
            .collect();
        kept.reverse();
        let mut m = MixMemory { entries: kept };
        m.trim(limit);
        m
    }

    /// Keeps only the `limit` most recent files; true when some were
    /// forgotten.
    pub fn set_limit(&mut self, limit: usize) -> bool {
        let before = self.entries.len();
        self.trim(limit);
        self.entries.len() != before
    }

    pub fn entries(&self) -> &[MixEntry] {
        &self.entries
    }

    /// The remembered overrides of `path`, made the most recent.
    pub fn recall(&mut self, path: &str) -> Option<Vec<Option<u8>>> {
        let i = self.entries.iter().position(|e| e.path == path)?;
        let e = self.entries.remove(i);
        let volumes = e.volumes.clone();
        self.entries.push(e);
        Some(volumes)
    }

    /// R70: remembers `volumes` for `path` as the most recent; all `None`
    /// forgets the file.
    pub fn remember(&mut self, path: &str, volumes: &[Option<u8>], limit: usize) {
        self.entries.retain(|e| e.path != path);
        if volumes.iter().any(Option::is_some) {
            self.entries.push(MixEntry {
                path: path.to_owned(),
                volumes: volumes
                    .iter()
                    .map(|v| v.map(|v| v.min(MAX_VOLUME)))
                    .collect(),
            });
        }
        self.trim(limit);
    }

    fn trim(&mut self, limit: usize) {
        let extra = self.entries.len().saturating_sub(limit);
        self.entries.drain(..extra);
    }
}
