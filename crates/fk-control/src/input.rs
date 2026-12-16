//! The input hub: every MIDI input port's callback hands its bytes here.
//!
//! A message bound to an action becomes a [`ControlEvent`] for the
//! conductor and does not reach the render; a controller bound as a switch
//! triggers once per press (threshold with hysteresis). While learning, the
//! next press is reported instead. Everything else goes to the render
//! through the sink, and the notes and pedals each port holds are tracked,
//! so a port that goes away leaves no note sounding.
//!
//! Runs on the MIDI threads, never on the audio thread: the short locks
//! here are only contended by other MIDI threads.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use arc_swap::ArcSwap;
use crossbeam_channel::Sender;
use fk_midi::MidiMessage;
use fk_model::control::{Binding, ControlEvent, ControlInput, ControlSource, Switch};

/// The render's side: takes a message and its arrival time in µs;
/// `false` when its queue is full.
pub type Sink = Box<dyn FnMut(MidiMessage, u64) -> bool + Send>;

const CHANNELS: usize = 16;

/// The pedals a lost port lets up: damper, sostenuto, soft.
const PEDALS: [u8; 3] = [64, 66, 67];

/// What one port holds down.
struct PortState {
    /// Bit k of entry c: key k held on channel c.
    held: [u128; CHANNELS],
    /// The damper (CC64), sostenuto (CC66) and soft (CC67) pedals down,
    /// per channel.
    pedals: [[bool; 3]; CHANNELS],
    /// The pitch bend away from centre, per channel.
    bent: [bool; CHANNELS],
    /// Every controller of every channel, read as a switch.
    switches: Vec<Switch>,
}

impl PortState {
    fn new() -> PortState {
        PortState {
            held: [0; CHANNELS],
            pedals: [[false; 3]; CHANNELS],
            bent: [false; CHANNELS],
            switches: vec![Switch::new(); CHANNELS * 128],
        }
    }

    fn track(&mut self, msg: &MidiMessage) {
        match *msg {
            MidiMessage::NoteOn { ch, key, vel } if vel > 0 => {
                if let Some(h) = self.held.get_mut(usize::from(ch)) {
                    *h |= 1u128 << (key & 127);
                }
            }
            MidiMessage::NoteOn { ch, key, .. } | MidiMessage::NoteOff { ch, key, .. } => {
                if let Some(h) = self.held.get_mut(usize::from(ch)) {
                    *h &= !(1u128 << (key & 127));
                }
            }
            MidiMessage::ControlChange { ch, cc, value } => {
                if let Some(i) = PEDALS.iter().position(|&p| p == cc)
                    && let Some(d) = self
                        .pedals
                        .get_mut(usize::from(ch))
                        .and_then(|p| p.get_mut(i))
                {
                    *d = value >= 64;
                }
            }
            MidiMessage::PitchBend { ch, value } => {
                if let Some(b) = self.bent.get_mut(usize::from(ch)) {
                    *b = value != 0;
                }
            }
            _ => {}
        }
    }
}

pub struct InputHub {
    sink: Mutex<Sink>,
    control: Sender<ControlEvent>,
    bindings: Arc<ArcSwap<Vec<Binding>>>,
    learning: Arc<AtomicBool>,
    threshold: AtomicU8,
    hysteresis: AtomicU8,
    debounce_ms: AtomicU16,
    ports: Mutex<Vec<PortState>>,
    /// What the app's own keyboards hold (the on-screen and computer
    /// keyboards, [`InputHub::play`]).
    local: Mutex<PortState>,
    /// Releases the render's queue refused, sent again later.
    pending: Mutex<Vec<MidiMessage>>,
    input_dropped: AtomicU64,
    control_dropped: AtomicU64,
    /// Local echo (Phase 6, R47): what reaches the render is also sent
    /// to the MIDI output.
    echo: Mutex<Option<Sender<MidiMessage>>>,
}

impl InputHub {
    pub fn new(
        sink: Sink,
        control: Sender<ControlEvent>,
        bindings: Arc<ArcSwap<Vec<Binding>>>,
        learning: Arc<AtomicBool>,
        threshold: u8,
        hysteresis: u8,
        debounce_ms: u16,
    ) -> InputHub {
        InputHub {
            sink: Mutex::new(sink),
            control,
            bindings,
            learning,
            threshold: AtomicU8::new(threshold),
            hysteresis: AtomicU8::new(hysteresis),
            debounce_ms: AtomicU16::new(debounce_ms),
            ports: Mutex::new(Vec::new()),
            local: Mutex::new(PortState::new()),
            pending: Mutex::new(Vec::new()),
            input_dropped: AtomicU64::new(0),
            control_dropped: AtomicU64::new(0),
            echo: Mutex::new(None),
        }
    }

    /// Changes the switch threshold, hysteresis and debounce (from the
    /// config).
    pub fn set_switch(&self, threshold: u8, hysteresis: u8, debounce_ms: u16) {
        self.threshold.store(threshold, Ordering::Relaxed);
        self.hysteresis.store(hysteresis, Ordering::Relaxed);
        self.debounce_ms.store(debounce_ms, Ordering::Relaxed);
    }

    /// Messages the render's queue refused.
    pub fn input_dropped(&self) -> u64 {
        self.input_dropped.load(Ordering::Relaxed)
    }

    /// Control events the conductor's channel refused.
    pub fn control_dropped(&self) -> u64 {
        self.control_dropped.load(Ordering::Relaxed)
    }

    /// One message from port `port`, received at `now_us`.
    pub fn receive(&self, port: usize, bytes: &[u8], now_us: u64) {
        self.retry_pending();
        let Some(msg) = MidiMessage::parse(bytes) else {
            return;
        };
        let mut ports = self.ports.lock().unwrap_or_else(PoisonError::into_inner);
        while ports.len() <= port {
            ports.push(PortState::new());
        }
        let Some(state) = ports.get_mut(port) else {
            return;
        };
        if let Some(input) = control_input(&msg) {
            let pressed = match input {
                ControlInput::Cc {
                    channel,
                    controller,
                    value,
                } => state
                    .switches
                    .get_mut(usize::from(channel) * 128 + usize::from(controller & 127))
                    .is_some_and(|s| {
                        s.update(
                            value,
                            self.threshold.load(Ordering::Relaxed),
                            self.hysteresis.load(Ordering::Relaxed),
                            now_us,
                            u64::from(self.debounce_ms.load(Ordering::Relaxed)) * 1000,
                        )
                    }),
                ControlInput::Note { on, .. } => on,
                ControlInput::Program { .. } => true,
            };
            if self.learning.load(Ordering::Relaxed) && pressed {
                self.learning.store(false, Ordering::Relaxed);
                self.emit(ControlEvent::Learned(ControlSource::from_input(&input)));
                return;
            }
            let bindings = self.bindings.load();
            if let Some(b) = bindings.iter().find(|b| b.source.matches(&input)) {
                // A continuous action follows the controller's value; a
                // key or program sets it full.
                if b.action.is_continuous() {
                    match input {
                        ControlInput::Cc { value, .. } => {
                            self.emit(ControlEvent::Value(b.action, value));
                        }
                        _ if pressed => self.emit(ControlEvent::Value(b.action, 127)),
                        _ => {}
                    }
                } else if pressed {
                    self.emit(ControlEvent::Action(b.action));
                }
                return;
            }
        }
        state.track(&msg);
        drop(ports);
        self.forward(msg, now_us);
    }

    /// Port `port` went away: a note-off for every key it held, its pedals
    /// up and its pitch bends centred. What the render's queue refuses is
    /// kept and sent by [`InputHub::retry_pending`].
    pub fn port_lost(&self, port: usize) {
        self.retry_pending();
        let mut ports = self.ports.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(state) = ports.get_mut(port) else {
            return;
        };
        let release = releases(state);
        drop(ports);
        self.send_releases(release);
    }

    /// A message from the app's own keyboards: it reaches the render
    /// whatever is bound, as the player meant a note, and is tracked so
    /// [`InputHub::release_local`] lets it go.
    pub fn play(&self, msg: MidiMessage, now_us: u64) {
        self.retry_pending();
        self.local
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .track(&msg);
        self.forward(msg, now_us);
    }

    /// Lets go of everything the app's own keyboards hold (the window lost
    /// the focus, or the player switched them off).
    pub fn release_local(&self) {
        self.retry_pending();
        let release = releases(&mut self.local.lock().unwrap_or_else(PoisonError::into_inner));
        self.send_releases(release);
    }

    fn send_releases(&self, release: Vec<MidiMessage>) {
        if release.is_empty() {
            return;
        }
        // The module behind the echo lets go too.
        for m in &release {
            self.echo(*m);
        }
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        pending.extend(release);
        self.send_pending(&mut pending);
    }
}

/// A note-off for every key `state` holds, its pedals up and its bends
/// centred; `state` is cleared.
fn releases(state: &mut PortState) -> Vec<MidiMessage> {
    let mut release = Vec::new();
    for (ch, ((held, pedals), bent)) in
        (0u8..).zip(state.held.iter().zip(&state.pedals).zip(&state.bent))
    {
        for key in 0..128u8 {
            if held & (1u128 << key) != 0 {
                release.push(MidiMessage::NoteOff { ch, key, vel: 0 });
            }
        }
        for (&cc, &down) in PEDALS.iter().zip(pedals) {
            if down {
                release.push(MidiMessage::ControlChange { ch, cc, value: 0 });
            }
        }
        if *bent {
            release.push(MidiMessage::PitchBend { ch, value: 0 });
        }
    }
    *state = PortState::new();
    release
}

impl InputHub {
    /// Sends the releases the render's queue refused, in order, until it
    /// refuses again. The port service calls it each round.
    pub fn retry_pending(&self) {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        if !pending.is_empty() {
            self.send_pending(&mut pending);
        }
    }

    fn send_pending(&self, pending: &mut Vec<MidiMessage>) {
        let mut sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        let sent = pending.iter().take_while(|&&m| sink(m, 0)).count();
        pending.drain(..sent);
    }

    /// Starts or stops echoing the input to the MIDI output (R47).
    /// Stopping lets go of what the echo started on the module: all notes
    /// off and the sustain pedal up on every channel.
    pub fn set_echo(&self, echo: Option<Sender<MidiMessage>>) {
        let old = std::mem::replace(
            &mut *self.echo.lock().unwrap_or_else(PoisonError::into_inner),
            echo,
        );
        if let Some(old) = old {
            for ch in 0..CHANNELS as u8 {
                for cc in [123, 64] {
                    let _ = old.try_send(MidiMessage::ControlChange { ch, cc, value: 0 });
                }
            }
        }
    }

    fn echo(&self, msg: MidiMessage) {
        if let Some(echo) = &*self.echo.lock().unwrap_or_else(PoisonError::into_inner) {
            // A full output queue drops: the output is best effort.
            let _ = echo.try_send(msg);
        }
    }

    fn forward(&self, msg: MidiMessage, now_us: u64) {
        self.echo(msg);
        let mut sink = self.sink.lock().unwrap_or_else(PoisonError::into_inner);
        if !sink(msg, now_us) {
            self.input_dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn emit(&self, e: ControlEvent) {
        if self.control.try_send(e).is_err() {
            self.control_dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn control_input(msg: &MidiMessage) -> Option<ControlInput> {
    Some(match *msg {
        MidiMessage::NoteOn { ch, key, vel } => ControlInput::Note {
            channel: ch,
            key,
            on: vel > 0,
        },
        MidiMessage::NoteOff { ch, key, .. } => ControlInput::Note {
            channel: ch,
            key,
            on: false,
        },
        MidiMessage::ControlChange { ch, cc, value } => ControlInput::Cc {
            channel: ch,
            controller: cc,
            value,
        },
        MidiMessage::ProgramChange { ch, program } => ControlInput::Program {
            channel: ch,
            program,
        },
        _ => return None,
    })
}
