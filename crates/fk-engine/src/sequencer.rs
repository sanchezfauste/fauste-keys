//! The style sequencer (spec §4.5): walks the playing section's events
//! through each block at the transport's tempo, and applies the section
//! changes the transport decides at bar lines. Allocation-free.

use std::sync::Arc;

use fk_midi::MidiMessage;
use fk_model::config::ArrangerConfig;
use fk_model::section::Section;
use fk_model::transport::{Action, BarLine, Transport};
use fk_style::{SectionData, Style, StyleEvent, StyleEventKind};

use crate::ACCOMPANIMENT;
use crate::command::{Garbage, RenderEvent};
use crate::output::Output;
use crate::parts::{FIRST_CHANNEL, Feel, PARTS, Sounding, is_rhythm, stand_in_transpose};

/// The section being played.
#[derive(Clone, Copy, Debug)]
struct Playing {
    section: Section,
    /// Index into `Style::sections`; `None` plays silent bars.
    data: Option<usize>,
    /// Ticks from the section's start.
    pos: f64,
    /// The next event to play.
    next: usize,
    /// The section's length rounded to whole bars, in ticks.
    len: f64,
}

pub(crate) struct Sequencer {
    style: Option<Arc<Style>>,
    /// Loaded while running: plays from the next section change (R13).
    queued: Option<Arc<Style>>,
    /// Replaced, waiting for room in the garbage queue.
    spare: Option<Arc<Style>>,
    playing: Option<Playing>,
    sounding: Sounding,
    rate: f64,
}

impl Sequencer {
    pub fn new(rate: u32, sounding_per_part: usize) -> Sequencer {
        Sequencer {
            style: None,
            queued: None,
            spare: None,
            playing: None,
            sounding: Sounding::new(sounding_per_part),
            rate: f64::from(rate.max(1)),
        }
    }

    /// Whether loading a style now would let go of one (it then needs room
    /// in the garbage queue), and whether a load must wait anyway.
    pub fn load_needs(&self, running: bool) -> (bool, bool) {
        let releases = if running {
            self.queued.is_some()
        } else {
            self.style.is_some()
        };
        (releases, self.spare.is_some())
    }

    /// A new style (R13). While running it waits for the next section
    /// change; the caller checked [`Self::load_needs`].
    pub fn load(
        &mut self,
        style: Arc<Style>,
        t: &mut Transport,
        cfg: &ArrangerConfig,
        out: &mut Output,
    ) {
        let (available, tempo) = (style.available, style.tempo);
        let old = if t.running() {
            self.queued.replace(style)
        } else {
            self.style.replace(style)
        };
        if let Some(old) = old {
            out.discard(Garbage::Style(old));
        }
        let running = t.running();
        t.load_style(available, tempo, cfg);
        if !running {
            self.setup(0, out);
        }
    }

    /// Sends the style's setup bar to the accompaniment channels (R33):
    /// bank and program changes and controllers; notes are skipped and
    /// SysEx is counted, not applied.
    fn setup(&mut self, frame: usize, out: &mut Output) {
        let Some(style) = self.style.as_deref() else {
            return;
        };
        for ev in &style.setup {
            match &ev.kind {
                StyleEventKind::SysEx(_) => out.counters.sysex_ignored += 1,
                StyleEventKind::Channel(msg) => {
                    if usize::from(msg_channel(msg).wrapping_sub(FIRST_CHANNEL)) >= PARTS {
                        out.counters.foreign_channel_events += 1;
                    } else if !matches!(
                        msg,
                        MidiMessage::NoteOn { .. } | MidiMessage::NoteOff { .. }
                    ) {
                        out.emit(frame, ACCOMPANIMENT, *msg);
                    }
                }
            }
        }
    }

    /// Releases the sounding notes of every part in `parts` (one bit
    /// each).
    pub fn release_parts(&mut self, parts: u8, frame: usize, out: &mut Output) {
        for part in 0..PARTS {
            if parts & (1 << part) != 0 {
                self.sounding.release_part(part, frame, out);
            }
        }
    }

    /// Hands a replaced style to the garbage queue when there is room.
    pub fn tidy(&mut self, out: &mut Output) {
        if self.spare.is_some()
            && out.garbage_room() > 0
            && let Some(old) = self.spare.take()
        {
            out.discard(Garbage::Style(old));
        }
    }

    /// The queued style becomes the playing one (at a section change).
    fn swap_in(&mut self, frame: usize, out: &mut Output) {
        let Some(new) = self.queued.take() else {
            return;
        };
        if let Some(old) = self.style.replace(new) {
            if out.garbage_room() > 0 {
                out.discard(Garbage::Style(old));
            } else if let Some(older) = self.spare.replace(old) {
                // Not reachable: loads wait while a spare is held.
                std::mem::forget(older);
            }
        }
        self.setup(frame, out);
    }

    fn bar_ticks(&self) -> f64 {
        self.style.as_deref().map_or(1920.0, bar_ticks)
    }

    /// Position within the bar, [0, 1); 0 when stopped.
    pub fn bar_fraction(&self) -> f32 {
        let bar = self.bar_ticks();
        self.playing
            .map_or(0.0, |p| ((p.pos % bar) / bar).clamp(0.0, 0.999_999) as f32)
    }

    /// The playing section, its bar and beat (from 1).
    pub fn position(&self) -> Option<(Section, u32, u32)> {
        let p = self.playing?;
        let style = self.style.as_deref()?;
        let bar = bar_ticks(style);
        let beat = beat_ticks(style);
        // A millionth of a tick absorbs the drift of summing ticks per
        // frame, so a position on a beat reads as that beat.
        let pos = p.pos + 1e-6;
        let bar_no = (pos / bar).floor();
        let beat_no = ((pos - bar_no * bar) / beat).floor();
        Some((p.section, bar_no as u32 + 1, beat_no as u32 + 1))
    }

    /// Carries out what the transport decided, at `frame` of the chunk.
    pub fn act(&mut self, action: Action, frame: usize, out: &mut Output) {
        match action {
            Action::None => {}
            Action::Start(s) => {
                self.sounding.release_all(frame, out);
                self.setup(frame, out);
                self.begin(s, 0.0, 0.0, out);
            }
            Action::Stop => self.stop(frame, out),
            Action::Enter {
                section,
                bar_fraction,
            } => {
                self.sounding.release_all(frame, out);
                let at = f64::from(bar_fraction.clamp(0.0, 1.0)) * self.bar_ticks();
                // Events before the entry point are skipped (R20).
                self.begin(section, at, at, out);
            }
        }
    }

    /// Starts `section` at `pos` ticks; its events from tick `from` on
    /// play (a bar-line start overshoots the line by a fraction of a frame,
    /// and the tick-0 events still play).
    fn begin(&mut self, section: Section, pos: f64, from: f64, out: &mut Output) {
        let Some(style) = self.style.as_deref() else {
            self.playing = None;
            return;
        };
        let bar = bar_ticks(style);
        let data = style.sections.iter().position(|d| d.section == section);
        let written = data
            .and_then(|i| style.sections.get(i))
            .map_or(0.0, |d| f64::from(d.length_ticks));
        // Real files are sometimes a few ticks off whole bars: play whole
        // bars, at least one (spec §4.5).
        let len = (written / bar).round().max(1.0) * bar;
        let next = data.and_then(|i| style.sections.get(i)).map_or(0, |d| {
            d.events.partition_point(|e| f64::from(e.tick) < from)
        });
        self.playing = Some(Playing {
            section,
            data,
            pos,
            next,
            len,
        });
        out.event(RenderEvent::SectionChanged(Some(section)));
    }

    fn stop(&mut self, frame: usize, out: &mut Output) {
        self.sounding.release_all(frame, out);
        let was = self.playing.take().is_some();
        self.swap_in(frame, out);
        if was {
            out.event(RenderEvent::SectionChanged(None));
            out.event(RenderEvent::Stopped);
        }
    }

    /// Plays `len` frames of the running section at the transport's tempo.
    pub fn advance(&mut self, len: usize, feel: Feel, t: &mut Transport, out: &mut Output) {
        let mut f = 0;
        while f < len {
            let (Some(p), Some(style)) = (self.playing, self.style.as_deref()) else {
                return;
            };
            let bar = bar_ticks(style);
            let tpf = f64::from(t.tempo()) / 6000.0 * f64::from(style.ticks_per_quarter.max(1))
                / self.rate;
            let boundary = ((p.pos / bar).floor() + 1.0) * bar;
            let to_bar = ((boundary - p.pos) / tpf).ceil().max(1.0);
            let left = len - f;
            let data = p.data.and_then(|i| style.sections.get(i));
            if to_bar > left as f64 {
                let end = p.pos + left as f64 * tpf;
                let mut p = p;
                walk(data, &mut p, end, (f, tpf), feel, &mut self.sounding, out);
                p.pos = end;
                self.playing = Some(p);
                return;
            }
            let mut p = p;
            walk(
                data,
                &mut p,
                boundary,
                (f, tpf),
                feel,
                &mut self.sounding,
                out,
            );
            let to_bar = to_bar as usize;
            // Never a hair short of the line: the next pass would cross it
            // again.
            p.pos = (p.pos + to_bar as f64 * tpf).max(boundary);
            f += to_bar;
            self.playing = Some(p);
            self.bar_line(boundary, f, t, out);
        }
    }

    /// The position crossed the bar line at `boundary` ticks, at `frame`.
    fn bar_line(&mut self, boundary: f64, frame: usize, t: &mut Transport, out: &mut Output) {
        let Some(mut p) = self.playing else {
            return;
        };
        let ended = boundary >= p.len - 0.5;
        let past = (p.pos - boundary).max(0.0);
        match t.bar_line(ended) {
            BarLine::Continue => {
                if ended {
                    p.pos = past;
                    p.next = 0;
                }
                self.playing = Some(p);
            }
            BarLine::Switch(s) => {
                self.sounding.release_all(frame, out);
                self.swap_in(frame, out);
                self.begin(s, past, 0.0, out);
            }
            BarLine::Stop => self.stop(frame, out),
        }
    }
}

/// Plays `data`'s events from `p.next` up to (not including) tick `until`.
fn walk(
    data: Option<&SectionData>,
    p: &mut Playing,
    until: f64,
    (frame, tpf): (usize, f64),
    feel: Feel,
    sounding: &mut Sounding,
    out: &mut Output,
) {
    let Some(data) = data else {
        return;
    };
    while let Some(ev) = data.events.get(p.next) {
        let tick = f64::from(ev.tick);
        if tick >= until || tick >= p.len {
            break;
        }
        let at = frame + ((tick - p.pos) / tpf).ceil().max(0.0) as usize;
        play(ev, at, feel, sounding, out);
        p.next += 1;
    }
}

fn play(ev: &StyleEvent, frame: usize, feel: Feel, sounding: &mut Sounding, out: &mut Output) {
    let msg = match &ev.kind {
        StyleEventKind::Channel(m) => *m,
        StyleEventKind::SysEx(_) => {
            out.counters.sysex_ignored += 1;
            return;
        }
    };
    let ch = msg_channel(&msg);
    let part = usize::from(ch.wrapping_sub(FIRST_CHANNEL));
    if part >= PARTS {
        out.counters.foreign_channel_events += 1;
        return;
    }
    match msg {
        MidiMessage::NoteOn { key, vel, .. } if vel > 0 => {
            if feel.mutes & (1 << part) != 0 {
                return;
            }
            let played = if is_rhythm(part) {
                key
            } else {
                // Without accompaniment or before the first chord only the
                // rhythm plays (R2b, R15).
                let (true, Some(chord)) = (feel.accompaniment, feel.chord) else {
                    return;
                };
                stand_in_transpose(part, key, chord)
            };
            sounding.note_on(part, key, played, vel, frame, out);
        }
        MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
            sounding.note_off(part, key, frame, out);
        }
        other => out.emit(frame, ACCOMPANIMENT, other),
    }
}

pub(crate) fn msg_channel(msg: &MidiMessage) -> u8 {
    match *msg {
        MidiMessage::NoteOff { ch, .. }
        | MidiMessage::NoteOn { ch, .. }
        | MidiMessage::PolyPressure { ch, .. }
        | MidiMessage::ControlChange { ch, .. }
        | MidiMessage::ProgramChange { ch, .. }
        | MidiMessage::ChannelPressure { ch, .. }
        | MidiMessage::PitchBend { ch, .. } => ch,
    }
}

fn bar_ticks(style: &Style) -> f64 {
    let (num, den) = style.time_signature;
    let q = f64::from(style.ticks_per_quarter.max(1));
    (q * 4.0 * f64::from(num.max(1)) / f64::from(den.max(1))).max(1.0)
}

fn beat_ticks(style: &Style) -> f64 {
    let (_, den) = style.time_signature;
    (f64::from(style.ticks_per_quarter.max(1)) * 4.0 / f64::from(den.max(1))).max(1.0)
}
