//! The chord loop (R75–R80): the chords played over a style, recorded in
//! whole bars and played again so the left hand is free.
//!
//! [`ChordLooper`] runs on the audio callback: it never allocates or frees.
//! It records into a blank loop made beforehand, and what it lets go of
//! waits in [`ChordLooper::take_gone`] for the caller to send away.

use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize};

use crate::chord::Chord;
use crate::config::ChordLoopConfig;
use crate::section::Section;

/// Units of [`LoopChord::at`] in a quarter note, whatever the style's
/// resolution.
pub const LOOP_TPQ: u32 = 960;

/// The longest loop, in bars: the top of `chord_loop.max_bars`.
pub const MAX_BARS: u32 = 256;

/// Chords a blank loop has room for in each of its bars.
const CHORDS_PER_BAR: usize = 16;

/// Loops that can wait to be sent away: loading one lets go of one, and a
/// recording that ends of two more (the one playing and the one waiting to
/// take over).
const GONE: usize = 4;

/// A chord of a loop, as played: before the transpose (R76).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopChord {
    /// From 0.
    pub bar: u32,
    /// From the bar line, in [`LOOP_TPQ`] per quarter note.
    pub at: u32,
    pub chord: Chord,
}

/// Whole bars of chords, in order of position.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ChordLoop {
    pub bars: u32,
    pub chords: Vec<LoopChord>,
}

impl ChordLoop {
    /// An empty loop with room to record `max_bars`.
    pub fn blank(max_bars: u32) -> ChordLoop {
        let bars = max_bars.clamp(1, MAX_BARS) as usize;
        ChordLoop {
            bars: 0,
            chords: Vec::with_capacity(bars * CHORDS_PER_BAR),
        }
    }

    /// Orders the chords and drops the ones out of range (a file edited by
    /// hand); `false` when no loop is left.
    pub fn sanitize(&mut self) -> bool {
        self.bars = self.bars.min(MAX_BARS);
        let bars = self.bars;
        self.chords.retain(|c| c.bar < bars);
        self.chords.sort_by_key(|c| (c.bar, c.at));
        self.chords.dedup_by_key(|c| (c.bar, c.at));
        // No more than a recording holds: the render looks through them.
        self.chords.truncate(MAX_BARS as usize * CHORDS_PER_BAR);
        !self.chords.is_empty()
    }

    pub fn first_chord(&self) -> Option<Chord> {
        self.chords.first().map(|c| c.chord)
    }

    /// The chord at `at` of `bar`, whose bars last `bar_len`: the last one
    /// up to there that such a bar reaches (R76).
    pub fn chord_at(&self, bar: u32, at: u32, bar_len: u32) -> Option<Chord> {
        let end = self.chords.partition_point(|c| (c.bar, c.at) <= (bar, at));
        self.chords
            .iter()
            .take(end)
            .rev()
            .find(|c| c.at < bar_len)
            .map(|c| c.chord)
    }

    /// Where in `bar` the chord changes next after `at`.
    fn next_change(&self, bar: u32, at: u32, bar_len: u32) -> Option<u32> {
        let from = self.chords.partition_point(|c| (c.bar, c.at) <= (bar, at));
        self.chords
            .get(from)
            .filter(|c| c.bar == bar && c.at < bar_len)
            .map(|c| c.at)
    }
}

/// A loop as a hand-edited file may hold it: chords that cannot be read are
/// dropped, and with none left there is no loop.
pub(crate) fn lenient<'de, D>(d: D) -> Result<Option<ChordLoop>, D::Error>
where
    D: Deserializer<'de>,
{
    let v = serde_json::Value::deserialize(d)?;
    let bars = v.get("bars").and_then(serde_json::Value::as_u64);
    let chords = v.get("chords").and_then(serde_json::Value::as_array);
    let (Some(bars), Some(chords)) = (bars, chords) else {
        return Ok(None);
    };
    let mut l = ChordLoop {
        bars: u32::try_from(bars).unwrap_or(MAX_BARS),
        chords: chords
            .iter()
            .filter_map(|c| LoopChord::deserialize(c).ok())
            .collect(),
    };
    Ok(l.sanitize().then_some(l))
}

/// The two keys of the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopRequest {
    /// *Record chords*.
    Record,
    /// *Chord loop*.
    Loop,
}

/// What the light of a loop key shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopLight {
    #[default]
    Off,
    /// Waiting for a bar line.
    Waiting,
    On,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Recording {
    Off,
    Waiting,
    /// Recording bar `bar` (from 0); `closing`: until the next bar line.
    On {
        bar: u32,
        closing: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Playing {
    Off,
    Waiting,
    /// At `bar` (from 0); `hold`: an intro or an ending plays on the first
    /// chord.
    On {
        bar: u32,
        hold: bool,
    },
}

/// Records and plays the loop (R75–R79). The caller tells it what the style
/// does and asks for the chord. Positions are in [`LOOP_TPQ`] per quarter.
#[derive(Debug)]
pub struct ChordLooper {
    config: ChordLoopConfig,
    current: Option<Arc<ChordLoop>>,
    /// Recalled while the loop plays: takes over at the next bar line.
    next: Option<Arc<ChordLoop>>,
    /// What the next recording is written in; nobody else holds it.
    blank: Option<Arc<ChordLoop>>,
    recorded: Option<Arc<ChordLoop>>,
    gone: [Option<Arc<ChordLoop>>; GONE],
    recording: Recording,
    playing: Playing,
    suspended: bool,
}

/// The section plays on the loop's first chord (R77).
fn holds(s: Section) -> bool {
    matches!(s, Section::Intro(_) | Section::Ending(_))
}

impl ChordLooper {
    pub fn new(config: ChordLoopConfig) -> ChordLooper {
        ChordLooper {
            config,
            current: None,
            next: None,
            blank: Some(Arc::new(ChordLoop::blank(config.max_bars))),
            recorded: None,
            gone: [const { None }; GONE],
            recording: Recording::Off,
            playing: Playing::Off,
            suspended: false,
        }
    }

    pub fn set_config(&mut self, config: ChordLoopConfig) {
        self.config = config;
    }

    /// The loop decides the chord: the keys do not (R78).
    pub fn is_playing(&self) -> bool {
        !self.suspended && matches!(self.playing, Playing::On { .. })
    }

    /// The light of *Record chords*.
    pub fn recording(&self) -> LoopLight {
        match self.recording {
            Recording::Off => LoopLight::Off,
            Recording::Waiting => LoopLight::Waiting,
            Recording::On { .. } => LoopLight::On,
        }
    }

    /// The light of *Chord loop*.
    pub fn looping(&self) -> LoopLight {
        match self.playing {
            Playing::Off => LoopLight::Off,
            Playing::Waiting => LoopLight::Waiting,
            Playing::On { .. } => LoopLight::On,
        }
    }

    /// The bar being recorded or played, from 0.
    pub fn bar(&self) -> u32 {
        match (self.recording, self.playing) {
            (Recording::On { bar, .. }, _) | (_, Playing::On { bar, .. }) => bar,
            _ => 0,
        }
    }

    /// The loop's length in bars; 0 without one.
    pub fn bars(&self) -> u32 {
        self.current.as_ref().map_or(0, |l| l.bars)
    }

    /// A press of one of the keys (R75, R77).
    pub fn request(&mut self, r: LoopRequest) {
        if self.suspended {
            return;
        }
        match (self.recording, r) {
            (Recording::On { bar, .. }, _) => {
                self.recording = Recording::On { bar, closing: true };
            }
            (Recording::Waiting, LoopRequest::Record) => self.recording = Recording::Off,
            (Recording::Off, LoopRequest::Record) => {
                self.recording = Recording::Waiting;
                // The hand gives the chords again, so the first one can be
                // struck ahead of the bar line (R75).
                if matches!(self.playing, Playing::On { .. }) {
                    self.playing = Playing::Off;
                    self.take_over();
                }
            }
            (_, LoopRequest::Loop) => {
                self.recording = Recording::Off;
                self.playing = match self.playing {
                    Playing::Off if self.current.is_some() => Playing::Waiting,
                    _ => Playing::Off,
                };
                if self.playing == Playing::Off {
                    self.take_over();
                }
            }
        }
    }

    /// A recalled loop (R80): at the next bar line when one plays, else
    /// now. It belongs to another tune than a recording waiting or under
    /// way, which ends without being kept. The caller waited for
    /// [`Self::has_unsent`] to be false.
    pub fn load(&mut self, l: Arc<ChordLoop>) {
        self.recording = Recording::Off;
        if matches!(self.playing, Playing::On { .. }) {
            let old = self.next.replace(l);
            self.let_go(old);
        } else {
            let old = self.current.replace(l);
            self.let_go(old);
        }
    }

    /// The loop the next recording is written in; the one it replaces, or
    /// itself while a recording uses the old one, comes back.
    pub fn set_blank(&mut self, l: Arc<ChordLoop>) -> Option<Arc<ChordLoop>> {
        if matches!(self.recording, Recording::On { .. }) && self.blank.is_some() {
            return Some(l);
        }
        self.blank.replace(l)
    }

    /// A preview or the style editor plays: the loop waits, as if the style
    /// had stopped.
    pub fn suspend(&mut self, on: bool) {
        if on && !self.suspended {
            self.stopped();
        }
        self.suspended = on;
    }

    /// The left hand played `chord`, read at `at` of a bar of `bar_len`, and
    /// struck `ago` before (R76).
    pub fn struck(&mut self, chord: Chord, at: u32, ago: u32, bar_len: u32) {
        let Recording::On { bar, .. } = self.recording else {
            return;
        };
        let (bar, at) = match (at.checked_sub(ago), bar.checked_sub(1)) {
            (Some(at), _) => (bar, at),
            (None, Some(before)) => (before, (bar_len + at).saturating_sub(ago)),
            // Struck ahead of the first bar line.
            (None, None) => (0, 0),
        };
        let at = match self.config.quantise.step() {
            0 => at,
            step => (at + step / 2) / step * step,
        };
        let (bar, at) = if at >= bar_len {
            (bar + 1, 0)
        } else {
            (bar, at)
        };
        self.write(LoopChord { bar, at, chord });
    }

    /// The style started with `section`, on `chord`.
    pub fn started(&mut self, section: Section, chord: Option<Chord>) {
        if !self.suspended {
            self.enter(section, chord);
        }
    }

    /// The style crossed a bar line into `section`, `None` when it stopped
    /// there; `chord` is sounding, as played.
    pub fn bar_line(&mut self, section: Option<Section>, chord: Option<Chord>) {
        if self.suspended {
            return;
        }
        if let Recording::On { bar, closing } = self.recording {
            let bars = bar + 1;
            let ends = matches!(section, None | Some(Section::Ending(_)));
            if ends || closing || bars >= self.config.max_bars {
                self.finish(bars, section.filter(|_| !ends));
                if !ends {
                    return;
                }
            } else {
                self.recording = Recording::On { bar: bars, closing };
                return;
            }
        }
        match section {
            Some(s) => self.enter(s, chord),
            None => self.stopped(),
        }
    }

    /// A bar line with no recording under way.
    fn enter(&mut self, section: Section, chord: Option<Chord>) {
        let hold = holds(section);
        if self.recording == Recording::Waiting && !hold && self.begin(chord) {
            return;
        }
        let swapped = self.take_over();
        self.playing = match self.playing {
            Playing::Off => Playing::Off,
            Playing::Waiting => Playing::On { bar: 0, hold },
            Playing::On { hold: was, .. } if swapped || was || hold => Playing::On { bar: 0, hold },
            Playing::On { bar, .. } => Playing::On {
                bar: self.after(bar),
                hold,
            },
        };
    }

    fn after(&self, bar: u32) -> u32 {
        (bar + 1) % self.bars().max(1)
    }

    /// The section went back to its start from `fraction` of a bar: the
    /// loop goes to the nearest bar line (R79).
    pub fn restarted(&mut self, section: Section, fraction: f32, chord: Option<Chord>) {
        let forward = fraction >= 0.5;
        match (self.recording, self.playing) {
            (Recording::On { bar, closing }, _) if forward => {
                let bars = bar + 1;
                if closing || bars >= self.config.max_bars {
                    self.finish(bars, Some(section));
                } else {
                    self.recording = Recording::On { bar: bars, closing };
                }
            }
            (Recording::On { bar, .. }, _) => {
                if let Some(l) = self.blank.as_mut().and_then(Arc::get_mut) {
                    let kept = l.chords.partition_point(|c| c.bar < bar);
                    l.chords.truncate(kept);
                }
                if let Some(chord) = chord {
                    self.write(LoopChord { bar, at: 0, chord });
                }
            }
            (_, Playing::On { bar, hold: false }) if forward => {
                self.playing = Playing::On {
                    bar: self.after(bar),
                    hold: false,
                };
            }
            _ => {}
        }
    }

    /// The style stopped: the bars recorded are kept (R75), and the loop
    /// goes back to its start and waits (R77).
    pub fn stopped(&mut self) {
        if self.suspended {
            return;
        }
        if let Recording::On { bar, .. } = self.recording {
            self.finish(bar, None);
        }
        self.take_over();
        if let Playing::On { .. } = self.playing {
            self.playing = Playing::Waiting;
        }
    }

    /// The loop's chord at `at` of the bar; `None` leaves the chord as it
    /// is.
    pub fn chord_at(&self, at: u32, bar_len: u32) -> Option<Chord> {
        let l = self.current.as_deref().filter(|_| !self.suspended)?;
        match self.playing {
            Playing::On { hold: true, .. } => l.first_chord(),
            Playing::On { bar, .. } => l.chord_at(bar, at, bar_len),
            _ => None,
        }
    }

    /// Where in this bar, after `at`, the loop changes the chord.
    pub fn next_change(&self, at: u32, bar_len: u32) -> Option<u32> {
        let l = self.current.as_deref().filter(|_| !self.suspended)?;
        match self.playing {
            Playing::On { bar, hold: false } => l.next_change(bar, at, bar_len),
            _ => None,
        }
    }

    /// The next chord other than the one the loop plays at `at`, for the
    /// screen.
    pub fn next_chord(&self, at: u32, bar_len: u32) -> Option<Chord> {
        let l = self.current.as_deref()?;
        let Playing::On { bar, hold } = self.playing else {
            return None;
        };
        let here = if hold { (0, 0) } else { (bar, at) };
        let now = self.chord_at(at, bar_len);
        let from = l.chords.partition_point(|c| (c.bar, c.at) <= here);
        l.chords
            .iter()
            .skip(from)
            .chain(l.chords.iter().take(from))
            .find(|c| c.at < bar_len && Some(c.chord) != now)
            .map(|c| c.chord)
    }

    /// A finished recording, once, for the registrations.
    pub fn take_recorded(&mut self) -> Option<Arc<ChordLoop>> {
        self.recorded.take()
    }

    /// Whether a loop let go of, or a recording, waits to be sent away.
    pub fn has_unsent(&self) -> bool {
        self.recorded.is_some() || self.gone.iter().any(Option::is_some)
    }

    /// A loop to free elsewhere.
    pub fn take_gone(&mut self) -> Option<Arc<ChordLoop>> {
        self.gone.iter_mut().find_map(Option::take)
    }

    fn let_go(&mut self, l: Option<Arc<ChordLoop>>) {
        let Some(l) = l else {
            return;
        };
        match self.gone.iter_mut().find(|g| g.is_none()) {
            Some(free) => *free = Some(l),
            // Not reachable (loads and blanks wait while one is here); leaking beats
            // freeing on the audio thread.
            None => std::mem::forget(l),
        }
    }

    /// The recalled loop becomes the one that plays; whether there was one.
    fn take_over(&mut self) -> bool {
        let Some(next) = self.next.take() else {
            return false;
        };
        let old = self.current.replace(next);
        self.let_go(old);
        true
    }

    /// Starts recording on `chord`; `false` with nothing to record in yet.
    fn begin(&mut self, chord: Option<Chord>) -> bool {
        let Some(l) = self.blank.as_mut().and_then(Arc::get_mut) else {
            return false;
        };
        l.chords.clear();
        self.recording = Recording::On {
            bar: 0,
            closing: false,
        };
        self.playing = Playing::Off;
        self.take_over();
        if let Some(chord) = chord {
            self.write(LoopChord {
                bar: 0,
                at: 0,
                chord,
            });
        }
        true
    }

    /// Adds a chord to the recording, over any from its position on; past
    /// the room made beforehand it is left out.
    fn write(&mut self, c: LoopChord) {
        let Some(l) = self.blank.as_mut().and_then(Arc::get_mut) else {
            return;
        };
        let kept = l.chords.partition_point(|k| (k.bar, k.at) < (c.bar, c.at));
        l.chords.truncate(kept);
        if l.chords.len() < l.chords.capacity() {
            l.chords.push(c);
        }
    }

    /// The recording ends with `bars` whole bars and becomes the loop, which
    /// plays into `section`, or stays off without one; with no bar or no
    /// chord the previous one stays.
    fn finish(&mut self, bars: u32, section: Option<Section>) {
        self.recording = Recording::Off;
        let Some(l) = self.blank.as_mut().and_then(Arc::get_mut) else {
            return;
        };
        // One struck ahead of the closing line is the loop coming round.
        let kept = l.chords.partition_point(|c| c.bar < bars);
        l.chords.truncate(kept);
        l.bars = bars;
        if l.chords.is_empty() {
            return;
        }
        let done = self.blank.take();
        let (next, unsent) = (self.next.take(), self.recorded.take());
        self.recorded.clone_from(&done);
        let old = std::mem::replace(&mut self.current, done);
        for l in [old, next, unsent] {
            self.let_go(l);
        }
        self.playing = section.map_or(Playing::Off, |s| Playing::On {
            bar: 0,
            hold: holds(s),
        });
    }
}
