//! The section transport (spec §3.4, rules R13–R28): what the style plays
//! now and what changes at the next bar line. A plain value with
//! allocation-free methods: the render owns one and calls it on the audio
//! thread; the sequencer reports bar lines, the player's requests arrive
//! as [`Request`]s.

use crate::config::ArrangerConfig;
use crate::section::{BREAK, Section, SectionSet, Variation};

/// Slowest tempo, BPM × 100.
pub const TEMPO_MIN: u32 = 500;
/// Fastest tempo, BPM × 100.
pub const TEMPO_MAX: u32 = 50_000;
/// Accompaniment parts (bits of the mute mask).
pub const ACCOMPANIMENT_PARTS: u8 = 8;
/// Transpose range in semitones.
pub const TRANSPOSE_MAX: i8 = 12;

/// Something the player asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    StartStop,
    /// The Sync Start button: while stopped it arms or disarms sync
    /// start; while running it stops the style at once and arms it, so
    /// the next chord starts it again (R15b).
    SyncStart,
    /// Sync start set to a value, never stopping the style (a recall).
    SetSyncStart(bool),
    SetSyncStop(bool),
    Variation(Variation),
    NextVariation,
    Fill,
    /// The fill toward a variation, then that variation (R73): a FILL A–D
    /// key, whatever `fill_on_change` says.
    FillTo(Variation),
    Break,
    Intro(Variation),
    Ending(Variation),
    Accompaniment(bool),
    /// A change in semitones, added to the current transpose.
    Transpose(i8),
    /// The transpose itself, in semitones (a recall).
    SetTranspose(i8),
    /// BPM × 100.
    SetTempo(u32),
    /// Accompaniment part 0–7.
    ToggleMute(u8),
    /// Solo accompaniment part 0–7 on or off (R72).
    ToggleSolo(u8),
    /// Every part's mute at once, bit p = part p (a recall).
    SetMutes(u8),
    Panic,
    /// Stops at once, with no ending, whatever plays (R34: a song
    /// starting stops the style).
    StopNow,
    /// The playing section from its start, at once (R79).
    RestartSection,
}

/// What the sequencer must do right now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    None,
    /// Play `section` from its first tick now.
    Start(Section),
    /// Stop now, releasing the sounding notes.
    Stop,
    /// Jump into `section` at `bar_fraction` of its first bar (a fill
    /// requested early in the bar, R20).
    Enter {
        section: Section,
        bar_fraction: f32,
    },
    /// The playing section goes back to its start (R79).
    Restart,
}

/// What happens at a bar line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarLine {
    /// Keep playing the current section.
    Continue,
    /// Play this section from its first tick.
    Switch(Section),
    /// Stop.
    Stop,
}

/// The transport's state (spec §3.1).
#[derive(Clone, Debug)]
pub struct Transport {
    available: SectionSet,
    current: Option<Section>,
    pending: Option<Section>,
    /// The main variation the playing fill leads to.
    after_fill: Option<Variation>,
    selected: Variation,
    armed_intro: Option<Variation>,
    selected_ending: Variation,
    sync_start: bool,
    sync_start_before_run: bool,
    sync_stop: bool,
    /// Stopped by sync stop: the next chord restarts the main (R18).
    sync_stopped: bool,
    /// Stop at the next bar line (R17 quick stop, R22 missing ending).
    stop_at_bar: bool,
    accompaniment: bool,
    tempo: u32,
    transpose: i8,
    mutes: u8,
    /// Soloed accompaniment parts, one bit per part (R72).
    solos: u8,
}

impl Transport {
    /// A stopped transport with Main A selected (R28).
    pub fn new(available: SectionSet, style_tempo: u32, cfg: &ArrangerConfig) -> Transport {
        Transport {
            available,
            current: None,
            pending: None,
            after_fill: None,
            selected: Variation::A,
            armed_intro: None,
            selected_ending: Variation::A,
            sync_start: cfg.sync_start,
            sync_start_before_run: cfg.sync_start,
            sync_stop: cfg.sync_stop,
            sync_stopped: false,
            stop_at_bar: false,
            accompaniment: true,
            tempo: style_tempo.clamp(TEMPO_MIN, TEMPO_MAX),
            transpose: 0,
            mutes: 0,
            solos: 0,
        }
    }

    pub fn running(&self) -> bool {
        self.current.is_some()
    }

    pub fn current(&self) -> Option<Section> {
        self.current
    }

    pub fn pending(&self) -> Option<Section> {
        self.pending
    }

    /// The section that comes next, for the screen: the one waiting for
    /// the bar line, or the main a fill in progress leads to.
    pub fn next(&self) -> Option<Section> {
        self.pending.or(self.after_fill.map(Section::Main))
    }

    pub fn selected_variation(&self) -> Variation {
        self.selected
    }

    pub fn armed_intro(&self) -> Option<Variation> {
        self.armed_intro
    }

    pub fn selected_ending(&self) -> Variation {
        self.selected_ending
    }

    pub fn sync_start(&self) -> bool {
        self.sync_start
    }

    pub fn sync_stop(&self) -> bool {
        self.sync_stop
    }

    pub fn accompaniment(&self) -> bool {
        self.accompaniment
    }

    /// BPM × 100.
    pub fn tempo(&self) -> u32 {
        self.tempo
    }

    pub fn transpose(&self) -> i8 {
        self.transpose
    }

    /// Muted accompaniment parts, one bit per part.
    pub fn mutes(&self) -> u8 {
        self.mutes
    }

    /// Soloed accompaniment parts, one bit per part (R72).
    pub fn solos(&self) -> u8 {
        self.solos
    }

    /// The accompaniment parts that do not sound, one bit per part: the
    /// muted ones and, while any part is soloed, every part not soloed
    /// (R72).
    pub fn silenced(&self) -> u8 {
        let unsoloed = if self.solos == 0 { 0 } else { !self.solos };
        self.mutes | unsoloed
    }

    pub fn available(&self) -> SectionSet {
        self.available
    }

    /// Handles a request. `bar_fraction` is the position within the
    /// current bar, in [0, 1); it is ignored while stopped.
    pub fn request(&mut self, r: Request, bar_fraction: f32, cfg: &ArrangerConfig) -> Action {
        match r {
            Request::StartStop => self.start_stop(cfg),
            Request::StopNow => {
                if self.current.is_none() {
                    return Action::None;
                }
                self.halt();
                Action::Stop
            }
            Request::RestartSection => {
                if self.running() {
                    Action::Restart
                } else {
                    Action::None
                }
            }
            Request::SyncStart => {
                if self.current.is_some() {
                    self.halt();
                    self.sync_start = true;
                    Action::Stop
                } else {
                    self.sync_start = !self.sync_start;
                    Action::None
                }
            }
            Request::SetSyncStart(on) => {
                self.sync_start = on;
                Action::None
            }
            Request::SetSyncStop(on) => {
                self.sync_stop = on;
                if !on {
                    self.sync_stopped = false;
                }
                Action::None
            }
            Request::Variation(v) => self.change_variation(v, bar_fraction, cfg, false),
            Request::FillTo(v) => self.change_variation(v, bar_fraction, cfg, true),
            Request::NextVariation => {
                let next = self.next_available(self.heading().unwrap_or(self.selected));
                self.change_variation(next, bar_fraction, cfg, false)
            }
            Request::Fill => self.fill(bar_fraction, cfg),
            Request::Break => self.break_(bar_fraction, cfg),
            Request::Intro(v) => {
                self.intro(v);
                Action::None
            }
            Request::Ending(v) => {
                self.ending(v);
                Action::None
            }
            Request::Accompaniment(on) => {
                self.accompaniment = on;
                if !on {
                    self.sync_stopped = false;
                }
                Action::None
            }
            Request::Transpose(delta) => {
                self.transpose = self
                    .transpose
                    .saturating_add(delta)
                    .clamp(-TRANSPOSE_MAX, TRANSPOSE_MAX);
                Action::None
            }
            Request::SetTranspose(v) => {
                self.transpose = v.clamp(-TRANSPOSE_MAX, TRANSPOSE_MAX);
                Action::None
            }
            Request::SetMutes(m) => {
                // What a registration recalls: it stores no solos (R72).
                self.mutes = m;
                self.solos = 0;
                Action::None
            }
            Request::SetTempo(t) => {
                self.tempo = t.clamp(TEMPO_MIN, TEMPO_MAX);
                Action::None
            }
            Request::ToggleMute(part) => {
                if part < ACCOMPANIMENT_PARTS {
                    self.mutes ^= 1 << part;
                }
                Action::None
            }
            Request::ToggleSolo(part) => {
                if part < ACCOMPANIMENT_PARTS {
                    self.solos ^= 1 << part;
                }
                Action::None
            }
            Request::Panic => {
                if self.running() || self.sync_stopped {
                    self.halt();
                    Action::Stop
                } else {
                    Action::None
                }
            }
        }
    }

    /// A chord-zone key went down (R15, R18).
    pub fn chord_zone_pressed(&mut self) -> Action {
        if !self.accompaniment || self.running() {
            return Action::None;
        }
        if self.sync_stopped && self.sync_stop {
            self.sync_stopped = false;
            // A restart keeps the sync start saved by the first start (R17).
            let saved = self.sync_start_before_run;
            let action = match self.available.main_for(self.selected) {
                Some(v) => self.begin(Section::Main(v)),
                None => Action::None,
            };
            self.sync_start_before_run = saved;
            return action;
        }
        if self.sync_start {
            return self.start();
        }
        Action::None
    }

    /// The last chord-zone key went up (R18).
    pub fn chord_zone_released(&mut self) -> Action {
        if self.running() && self.sync_stop && self.accompaniment {
            self.halt();
            self.sync_stopped = true;
            return Action::Stop;
        }
        Action::None
    }

    /// Any key went down while accompaniment is off (R15).
    pub fn key_pressed(&mut self) -> Action {
        if !self.accompaniment && !self.running() && self.sync_start {
            return self.start();
        }
        Action::None
    }

    /// The sequencer reached a bar line of the playing section;
    /// `section_ended` when it is the section's last bar line.
    pub fn bar_line(&mut self, section_ended: bool) -> BarLine {
        let Some(current) = self.current else {
            return BarLine::Continue;
        };
        if self.stop_at_bar {
            return self.finish();
        }
        if let Section::Ending(_) = current {
            return if section_ended {
                self.finish()
            } else {
                BarLine::Continue
            };
        }
        if current.is_fill() {
            // A fill lasts until the next bar line (R20).
            if let Some(next) = self.pending.take() {
                return self.switch(next);
            }
            let target = self.after_fill.take().unwrap_or(self.selected);
            return match self.available.main_for(target) {
                Some(v) => {
                    self.selected = v;
                    self.switch(Section::Main(v))
                }
                None => self.finish(),
            };
        }
        if let Some(next) = self.pending.take() {
            return self.switch(next);
        }
        if !section_ended {
            return BarLine::Continue;
        }
        match current {
            Section::Intro(_) => match self.available.main_for(self.selected) {
                Some(v) => self.switch(Section::Main(v)),
                None => self.finish(),
            },
            Section::Main(_) => self.switch(current),
            _ => BarLine::Continue,
        }
    }

    /// Another style was loaded (R13).
    pub fn load_style(&mut self, available: SectionSet, style_tempo: u32, cfg: &ArrangerConfig) {
        self.available = available;
        let Some(current) = self.current else {
            self.selected = available.main_for(Variation::A).unwrap_or(Variation::A);
            if !cfg.tempo_hold {
                self.tempo = style_tempo.clamp(TEMPO_MIN, TEMPO_MAX);
            }
            return;
        };
        if let Section::Ending(_) = current {
            // The ending plays out as it is; the new style is ready when it
            // stops.
            return;
        }
        let main_a = available.main_for(Variation::A);
        let fill_target = self.after_fill.unwrap_or(self.selected);
        // What the player already asked for survives the load when the new
        // style allows it.
        self.pending = match self.pending.take() {
            Some(Section::Ending(v)) => {
                if available.contains(Section::Ending(v)) {
                    Some(Section::Ending(v))
                } else {
                    self.stop_at_bar = true;
                    None
                }
            }
            // R13: the same main if the new style has it, else Main A.
            Some(s @ Section::Main(_)) if available.contains(s) => Some(s),
            Some(Section::Main(_)) => main_a.map(Section::Main),
            Some(s @ (Section::Intro(_) | Section::Fill { .. })) if available.contains(s) => {
                Some(s)
            }
            Some(Section::Fill { .. }) => available.main_for(fill_target).map(Section::Main),
            _ => None,
        };
        if self.pending.is_none() && !self.stop_at_bar {
            self.pending = match current {
                s @ (Section::Main(_) | Section::Intro(_)) if available.contains(s) => Some(s),
                Section::Fill { .. } => available
                    .main_for(fill_target)
                    .or(main_a)
                    .map(Section::Main),
                _ => main_a.map(Section::Main),
            };
        }
        if let Some(Section::Main(v)) = self.pending {
            self.selected = v;
        }
        if self.pending.is_none() {
            self.stop_at_bar = true;
        }
    }

    fn start_stop(&mut self, cfg: &ArrangerConfig) -> Action {
        match self.current {
            None => {
                self.sync_stopped = false;
                self.start()
            }
            Some(Section::Ending(_)) => {
                // Cutting the ending short is still a stop by the ending:
                // sync start comes back as it was (R17).
                self.finish();
                Action::Stop
            }
            Some(_) if cfg.stop_with_ending => {
                self.ending(self.selected_ending);
                Action::None
            }
            Some(_) => {
                self.halt();
                Action::Stop
            }
        }
    }

    /// R14: the armed intro if the style has it, else the selected main.
    fn start(&mut self) -> Action {
        let intro = self
            .armed_intro
            .take()
            .map(Section::Intro)
            .filter(|s| self.available.contains(*s));
        let section = intro.or_else(|| self.available.main_for(self.selected).map(Section::Main));
        match section {
            Some(s) => self.begin(s),
            None => Action::None,
        }
    }

    fn begin(&mut self, s: Section) -> Action {
        self.sync_start_before_run = self.sync_start;
        self.sync_start = false;
        self.current = Some(s);
        self.pending = None;
        self.after_fill = None;
        self.stop_at_bar = false;
        if let Section::Main(v) = s {
            self.selected = v;
        }
        Action::Start(s)
    }

    fn switch(&mut self, s: Section) -> BarLine {
        self.current = Some(s);
        if !s.is_fill() {
            self.after_fill = None;
        }
        if let Section::Main(v) = s {
            self.selected = v;
        }
        BarLine::Switch(s)
    }

    /// Stops after an ending or at a bar line, restoring sync start (R17).
    fn finish(&mut self) -> BarLine {
        self.halt();
        self.sync_start = self.sync_start_before_run;
        BarLine::Stop
    }

    fn halt(&mut self) {
        self.current = None;
        self.pending = None;
        self.after_fill = None;
        self.stop_at_bar = false;
        self.sync_stopped = false;
    }

    /// R16, and R73 when `force_fill`: a fill toward `v` whatever
    /// `fill_on_change` says.
    fn change_variation(
        &mut self,
        v: Variation,
        bar_fraction: f32,
        cfg: &ArrangerConfig,
        force_fill: bool,
    ) -> Action {
        self.selected = v;
        let Some(current) = self.current else {
            return Action::None;
        };
        if matches!(current, Section::Intro(_) | Section::Ending(_)) {
            return Action::None;
        }
        let Some(target) = self.available.main_for(v) else {
            return Action::None;
        };
        if matches!(self.pending, Some(Section::Ending(_))) {
            // Only Start/Stop and Panic cancel a pending ending.
            return Action::None;
        }
        if current.is_fill() || self.pending.is_some_and(Section::is_fill) {
            // A fill already plays or waits for the bar line: it now leads
            // to the new target (no second fill).
            self.after_fill = Some(target);
            if matches!(self.pending, Some(Section::Main(_))) {
                self.pending = None;
            }
            return Action::None;
        }
        if (force_fill || cfg.fill_on_change)
            && let Some(fill) = self.available.fill_toward(target)
        {
            return self.place_fill(fill, target, bar_fraction, cfg);
        }
        self.pending = Some(Section::Main(target));
        Action::None
    }

    /// The main variation the style is heading for.
    fn heading(&self) -> Option<Variation> {
        match (self.pending, self.current) {
            (Some(Section::Main(v)), _) => Some(v),
            (Some(Section::Fill { .. }), _) => Some(self.after_fill.unwrap_or(self.selected)),
            (_, Some(Section::Fill { .. })) => Some(self.after_fill.unwrap_or(self.selected)),
            (_, Some(Section::Main(v))) => Some(v),
            _ => None,
        }
    }

    /// R20: a fill toward the variation the style is heading for.
    fn fill(&mut self, bar_fraction: f32, cfg: &ArrangerConfig) -> Action {
        if matches!(self.pending, Some(Section::Ending(_))) {
            return Action::None;
        }
        let Some(target) = self.heading() else {
            return Action::None;
        };
        match self.available.fill_toward(target) {
            Some(fill) => self.place_fill(fill, target, bar_fraction, cfg),
            None => Action::None,
        }
    }

    /// R21: the break, then back to the current variation.
    fn break_(&mut self, bar_fraction: f32, cfg: &ArrangerConfig) -> Action {
        if matches!(self.pending, Some(Section::Ending(_))) {
            return Action::None;
        }
        let Some(target) = self.heading() else {
            return Action::None;
        };
        if !self.available.contains(BREAK) {
            return Action::None;
        }
        self.place_fill(BREAK, target, bar_fraction, cfg)
    }

    /// Plays `fill` now from `bar_fraction` when it is early in the bar,
    /// else from the next bar line; `target` follows it.
    fn place_fill(
        &mut self,
        fill: Section,
        target: Variation,
        bar_fraction: f32,
        cfg: &ArrangerConfig,
    ) -> Action {
        self.after_fill = Some(target);
        if bar_fraction < cfg.late_fill_threshold {
            self.current = Some(fill);
            self.pending = None;
            Action::Enter {
                section: fill,
                bar_fraction: bar_fraction.clamp(0.0, 1.0),
            }
        } else {
            self.pending = Some(fill);
            Action::None
        }
    }

    /// The next main the style has after `from`, wrapping (R16 with
    /// `NextVariation`); `from.next()` when the style has none.
    fn next_available(&self, from: Variation) -> Variation {
        let mut v = from.next();
        for _ in 0..Variation::ALL.len() {
            if self.available.contains(Section::Main(v)) {
                return v;
            }
            v = v.next();
        }
        from.next()
    }

    fn intro(&mut self, v: Variation) {
        match self.current {
            None => {
                self.armed_intro = if self.armed_intro == Some(v) {
                    None
                } else {
                    Some(v)
                };
            }
            // An ending plays out, and a pending ending is only cancelled
            // by Start/Stop or Panic.
            Some(Section::Ending(_)) => {}
            Some(_) if matches!(self.pending, Some(Section::Ending(_))) => {}
            Some(_) => {
                if self.available.contains(Section::Intro(v)) {
                    self.pending = Some(Section::Intro(v));
                }
            }
        }
    }

    fn ending(&mut self, v: Variation) {
        self.selected_ending = v;
        match self.current {
            None => {}
            Some(Section::Ending(_)) => self.stop_at_bar = true,
            Some(_) => {
                if self.available.contains(Section::Ending(v)) {
                    self.pending = Some(Section::Ending(v));
                } else {
                    self.stop_at_bar = true;
                }
            }
        }
    }
}
