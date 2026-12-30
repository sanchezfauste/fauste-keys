//! The style sequencer (spec §4.5): walks the playing section's events
//! through each block at the transport's tempo, and applies the section
//! changes the transport decides at bar lines. Allocation-free.

use std::sync::Arc;

use fk_midi::MidiMessage;
use fk_model::chord::Chord;
use fk_model::chord_loop::{ChordLooper, LOOP_TPQ};
use fk_model::config::ArrangerConfig;
use fk_model::section::Section;
use fk_model::transport::{Action, BarLine, Transport};
use fk_model::transpose::{ChannelRules, Retrigger, correct, retrigger, transpose_note};
use fk_style::{SectionData, Style, StyleEvent, StyleEventKind};

use crate::ACCOMPANIMENT;
use crate::command::{Garbage, RenderEvent};
use crate::keyboard::Keyboard;
use crate::output::Output;
use crate::parts::{FIRST_CHANNEL, Feel, Held, Late, PARTS, Sounding, is_rhythm};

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
    /// Times the section came round to its start.
    laps: u32,
}

/// The chord the accompaniment follows, and the loop that may play it.
pub(crate) struct Chords<'a> {
    pub looper: &'a mut ChordLooper,
    pub keyboard: &'a mut Keyboard,
}

impl Chords<'_> {
    /// The chord sounding, before the transpose.
    pub fn sounding(&self, transpose: i8) -> Option<Chord> {
        let back = transpose.saturating_neg();
        self.keyboard.chord().map(|c| c.transposed(back))
    }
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

    /// The style editor's edit of the playing style (R66, R67): it takes
    /// the place of the style at once, from where the section has reached;
    /// the notes sounding end. The caller checked [`Self::load_needs`].
    pub fn replace(&mut self, style: Arc<Style>, out: &mut Output) {
        self.sounding.release_all(0, out);
        if let Some(old) = self.style.replace(style) {
            out.discard(Garbage::Style(old));
        }
        if let (Some(mut p), Some(style)) = (self.playing, self.style.as_deref()) {
            let bar = bar_ticks(style);
            p.data = style.sections.iter().position(|d| d.section == p.section);
            let data = p.data.and_then(|i| style.sections.get(i));
            let written = data.map_or(0.0, |d| f64::from(d.length_ticks));
            p.len = (written / bar).round().max(1.0) * bar;
            if p.pos >= p.len {
                p.pos = 0.0;
            }
            p.next = data.map_or(0, |d| {
                d.events.partition_point(|e| f64::from(e.tick) < p.pos)
            });
            self.playing = Some(p);
        }
        self.setup(0, out);
    }

    /// Sends the style's setup bar to the accompaniment channels (R33):
    /// bank and program changes and controllers, each source channel to
    /// the part the first section that routes it names (channels 9–16
    /// without one keep their part); notes are skipped and SysEx is
    /// counted, not applied.
    fn setup(&mut self, frame: usize, out: &mut Output) {
        let Some(style) = self.style.as_deref() else {
            return;
        };
        for ev in &style.setup {
            match &ev.kind {
                StyleEventKind::SysEx(_) => out.counters.sysex_ignored += 1,
                StyleEventKind::Channel(msg) => {
                    if matches!(
                        msg,
                        MidiMessage::NoteOn { .. } | MidiMessage::NoteOff { .. }
                    ) {
                        continue;
                    }
                    let src = msg_channel(msg);
                    let routed = style
                        .sections
                        .iter()
                        .find_map(|d| d.channels.get(usize::from(src)).copied().flatten())
                        .map(|r| r.part)
                        .or_else(|| src.checked_sub(FIRST_CHANNEL));
                    match routed {
                        Some(part) if usize::from(part) < PARTS => out.emit(
                            frame,
                            ACCOMPANIMENT,
                            with_channel(*msg, FIRST_CHANNEL + part),
                        ),
                        _ => out.counters.foreign_channel_events += 1,
                    }
                }
            }
        }
    }

    /// The chord changed (R29, R31): each sounding note of the playing
    /// section follows its chord table's mutes and retrigger rule. Clearing
    /// the chord changes nothing (left hold and accompaniment off take
    /// care of it). Notes that attacked just before a `late` one are
    /// corrected (R83).
    pub fn chord_changed(
        &mut self,
        chord: Option<Chord>,
        late: Option<Late>,
        frame: usize,
        out: &mut Output,
    ) {
        let Some(chord) = chord else {
            return;
        };
        let channels = self
            .playing
            .and_then(|p| p.data)
            .and_then(|i| self.style.as_deref()?.sections.get(i))
            .map(|d| &d.channels);
        for part in 0..PARTS {
            self.sounding.retune(part, frame, out, |e| {
                let Some(rules) =
                    channels.and_then(|c| c.get(usize::from(e.src)).copied().flatten())
                else {
                    return Retrigger::Release;
                };
                if !rules.plays(Some(chord)) {
                    Retrigger::Release
                } else if is_rhythm(part) {
                    Retrigger::Keep
                } else if let Some(late) = late.filter(|l| i64::from(e.age) <= i64::from(l.frames))
                {
                    let rule = rules.rules_for(e.source);
                    match correct(e.played, e.source, rules.source_chord, chord, rule) {
                        // One new attack at most for each chord struck.
                        Retrigger::Restrike(k) if late.landing || e.corrected => {
                            Retrigger::Shift(k)
                        }
                        d => d,
                    }
                } else {
                    retrigger(
                        e.played,
                        e.source,
                        rules.source_chord,
                        chord,
                        rules.rules_for(e.source),
                    )
                }
            });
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

    /// Frames from now to the next beat at `tempo` (BPM × 100); 0 on a
    /// beat; `None` when stopped.
    pub fn frames_to_beat(&self, tempo: u32) -> Option<u32> {
        let p = self.playing?;
        let style = self.style.as_deref()?;
        let beat = beat_ticks(style);
        let tpf = f64::from(tempo.max(100)) / 6000.0 * f64::from(style.ticks_per_quarter.max(1))
            / self.rate;
        let into = p.pos % beat;
        if into < 1e-6 {
            return Some(0);
        }
        Some(((beat - into) / tpf.max(1e-9)).ceil() as u32)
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

    /// The playing section, the tick reached in it and how many times it
    /// came round to its start.
    pub fn tick(&self) -> Option<(Section, u32, u32)> {
        let p = self.playing?;
        Some((p.section, p.pos.max(0.0) as u32, p.laps))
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
            Action::Restart => self.restart(frame, out),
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
            laps: 0,
        });
        out.event(RenderEvent::SectionChanged(Some(section)));
    }

    /// The playing section from its first tick (R79).
    fn restart(&mut self, frame: usize, out: &mut Output) {
        self.sounding.release_all(frame, out);
        if let Some(p) = &mut self.playing {
            p.pos = 0.0;
            p.next = 0;
            // The style editor's times go on growing.
            p.laps = p.laps.wrapping_add(1);
        }
    }

    /// Where in its bar the section is and how long the bar lasts, as the
    /// chord loop counts them.
    pub fn loop_position(&self) -> (u32, u32) {
        let (Some(p), Some(style)) = (self.playing, self.style.as_deref()) else {
            return (0, 4 * LOOP_TPQ);
        };
        let (bar, unit) = (bar_ticks(style), loop_ticks(style));
        // A millionth absorbs the rounding of summed ticks, so a chord's
        // own position reads as reached.
        let at = (p.pos % bar) / unit + 1e-6;
        (at.max(0.0) as u32, (bar / unit).round() as u32)
    }

    /// `frames` at `tempo` (BPM × 100), as the chord loop counts.
    pub fn loop_units(&self, frames: u32, tempo: u32) -> u32 {
        let quarters = f64::from(frames) * f64::from(tempo) / 6000.0 / self.rate;
        (quarters * f64::from(LOOP_TPQ)).round() as u32
    }

    /// The loop's chord at this position, if it differs (R77): the
    /// sounding accompaniment follows it.
    fn follow_loop(
        &mut self,
        chords: &mut Chords<'_>,
        transpose: i8,
        frame: usize,
        out: &mut Output,
    ) {
        let (at, bar) = self.loop_position();
        let Some(c) = chords.looper.chord_at(at, bar) else {
            return;
        };
        let c = Some(c.transposed(transpose));
        if chords.keyboard.follow_loop(c) {
            out.event(RenderEvent::ChordChanged(c));
            self.chord_changed(c, None, frame, out);
        }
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

    /// The notes held back that need not wait any more play now (R82), and
    /// those that ended meanwhile keep their length.
    fn play_held(&mut self, feel: Feel, out: &mut Output) {
        self.sounding.end_due(out);
        let data = self.playing.and_then(|p| p.data);
        let data = data.and_then(|i| self.style.as_deref()?.sections.get(i));
        while let Some(h) = self.sounding.next_due(feel.wait) {
            let rules = data.and_then(|d| d.channels.get(usize::from(h.src)).copied().flatten());
            if let Some(rules) = rules {
                attack(&h, &rules, 0, feel, &mut self.sounding, out);
            }
        }
    }

    /// A pass of `frames` is over: the notes grow older.
    pub fn tick_notes(&mut self, frames: usize) {
        self.sounding.tick(frames);
    }

    /// Plays `len` frames of the running section at the transport's tempo.
    /// The chord loop changes the chord on its frame.
    pub fn advance(
        &mut self,
        len: usize,
        mut feel: Feel,
        t: &mut Transport,
        chords: &mut Chords<'_>,
        out: &mut Output,
    ) {
        self.play_held(feel, out);
        let mut f = 0;
        while f < len {
            if t.accompaniment() {
                self.follow_loop(chords, t.transpose(), f, out);
            }
            feel.chord = chords.keyboard.chord();
            let (at, loop_bar) = self.loop_position();
            let change = chords.looper.next_change(at, loop_bar);
            let (Some(p), Some(style)) = (self.playing, self.style.as_deref()) else {
                return;
            };
            let bar = bar_ticks(style);
            let tpf = f64::from(t.tempo()) / 6000.0 * f64::from(style.ticks_per_quarter.max(1))
                / self.rate;
            let start = (p.pos / bar).floor() * bar;
            let boundary = start + bar;
            let to_bar = ((boundary - p.pos) / tpf).ceil().max(1.0);
            let left = len - f;
            let data = p.data.and_then(|i| style.sections.get(i));
            if let Some(change) = change {
                let until = start + f64::from(change) * loop_ticks(style);
                let frames = ((until - p.pos) / tpf).ceil().max(1.0);
                if frames <= left as f64 && frames < to_bar {
                    let mut p = p;
                    walk(data, &mut p, until, (f, tpf), feel, &mut self.sounding, out);
                    p.pos = (p.pos + frames * tpf).max(until);
                    f += frames as usize;
                    self.playing = Some(p);
                    continue;
                }
            }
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
            self.bar_line(boundary, f, t, chords, out);
        }
    }

    /// The position crossed the bar line at `boundary` ticks, at `frame`.
    fn bar_line(
        &mut self,
        boundary: f64,
        frame: usize,
        t: &mut Transport,
        chords: &mut Chords<'_>,
        out: &mut Output,
    ) {
        let Some(mut p) = self.playing else {
            return;
        };
        let ended = boundary >= p.len - 0.5;
        let past = (p.pos - boundary).max(0.0);
        let decided = t.bar_line(ended);
        let section = match decided {
            BarLine::Continue => Some(p.section),
            BarLine::Switch(s) => Some(s),
            BarLine::Stop => None,
        };
        let sounding = chords.sounding(t.transpose());
        chords.looper.bar_line(section, sounding);
        match decided {
            BarLine::Continue => {
                if ended {
                    p.pos = past;
                    p.next = 0;
                    p.laps = p.laps.wrapping_add(1);
                }
                self.playing = Some(p);
            }
            BarLine::Switch(s) => {
                self.sounding.release_all(frame, out);
                self.swap_in(frame, out);
                self.begin(s, past, 0.0, out);
                // The same section again from its start: one more lap.
                if ended
                    && s == p.section
                    && let Some(q) = &mut self.playing
                {
                    q.laps = p.laps.wrapping_add(1);
                }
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
        play(ev, &data.channels, at, feel, sounding, out);
        p.next += 1;
    }
}

fn play(
    ev: &StyleEvent,
    channels: &[Option<ChannelRules>; 16],
    frame: usize,
    feel: Feel,
    sounding: &mut Sounding,
    out: &mut Output,
) {
    let msg = match &ev.kind {
        StyleEventKind::Channel(m) => *m,
        StyleEventKind::SysEx(_) => {
            out.counters.sysex_ignored += 1;
            return;
        }
    };
    let src = msg_channel(&msg);
    // The section's chord table says which part a source channel plays
    // on; a channel it does not route is not played.
    let Some(rules) = channels.get(usize::from(src)).copied().flatten() else {
        out.counters.foreign_channel_events += 1;
        return;
    };
    let part = usize::from(rules.part);
    if part >= PARTS {
        out.counters.foreign_channel_events += 1;
        return;
    }
    match msg {
        MidiMessage::NoteOn { key, vel, .. } if vel > 0 => {
            let waits = feel.wait.is_some() && !is_rhythm(part);
            if waits && sounding.hold(src, key, vel, frame) {
                return;
            }
            attack(
                &Held::now(src, key, vel),
                &rules,
                frame,
                feel,
                sounding,
                out,
            );
        }
        MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
            if !sounding.end_held(part, src, key, frame) {
                sounding.note_off(part, src, key, frame, out);
            }
        }
        other => out.emit(
            frame,
            ACCOMPANIMENT,
            with_channel(other, FIRST_CHANNEL + rules.part),
        ),
    }
}

/// Plays the style's note `h` at `frame`, on the chord of now.
fn attack(
    h: &Held,
    rules: &ChannelRules,
    frame: usize,
    feel: Feel,
    sounding: &mut Sounding,
    out: &mut Output,
) {
    let part = usize::from(rules.part);
    if part >= PARTS || feel.mutes & (1 << part) != 0 || !rules.plays(feel.chord) {
        return;
    }
    let played = if is_rhythm(part) {
        h.key
    } else {
        // Without accompaniment or before the first chord only the rhythm
        // plays (R2b, R15).
        let (true, Some(chord)) = (feel.accompaniment, feel.chord) else {
            return;
        };
        let rule = rules.rules_for(h.key);
        let Some(k) = transpose_note(h.key, rules.source_chord, chord, rule) else {
            return;
        };
        k
    };
    sounding.note_on(part, h.src, h.key, played, h.vel, frame, out);
    sounding.end_later(part, h);
}

/// `msg` on channel `ch`.
fn with_channel(msg: MidiMessage, ch: u8) -> MidiMessage {
    match msg {
        MidiMessage::NoteOff { key, vel, .. } => MidiMessage::NoteOff { ch, key, vel },
        MidiMessage::NoteOn { key, vel, .. } => MidiMessage::NoteOn { ch, key, vel },
        MidiMessage::PolyPressure { key, value, .. } => {
            MidiMessage::PolyPressure { ch, key, value }
        }
        MidiMessage::ControlChange { cc, value, .. } => {
            MidiMessage::ControlChange { ch, cc, value }
        }
        MidiMessage::ProgramChange { program, .. } => MidiMessage::ProgramChange { ch, program },
        MidiMessage::ChannelPressure { value, .. } => MidiMessage::ChannelPressure { ch, value },
        MidiMessage::PitchBend { value, .. } => MidiMessage::PitchBend { ch, value },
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

/// The style's ticks in one unit of the chord loop.
fn loop_ticks(style: &Style) -> f64 {
    f64::from(style.ticks_per_quarter.max(1)) / f64::from(LOOP_TPQ)
}

fn beat_ticks(style: &Style) -> f64 {
    let (_, den) = style.time_signature;
    (f64::from(style.ticks_per_quarter.max(1)) * 4.0 / f64::from(den.max(1))).max(1.0)
}
