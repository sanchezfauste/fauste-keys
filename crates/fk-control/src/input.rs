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

/// What one port holds down.
struct PortState {
    /// Bit k of entry c: key k held on channel c.
    held: [u128; CHANNELS],
    /// The damper pedal (CC64) down, per channel.
    damper: [bool; CHANNELS],
    /// Every controller of every channel, read as a switch.
    switches: Vec<Switch>,
}

impl PortState {
    fn new() -> PortState {
        PortState {
            held: [0; CHANNELS],
            damper: [false; CHANNELS],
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
            MidiMessage::ControlChange { ch, cc: 64, value } => {
                if let Some(d) = self.damper.get_mut(usize::from(ch)) {
                    *d = value >= 64;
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
    input_dropped: AtomicU64,
    control_dropped: AtomicU64,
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
            input_dropped: AtomicU64::new(0),
            control_dropped: AtomicU64::new(0),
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
                if pressed {
                    self.emit(ControlEvent::Action(b.action));
                }
                return;
            }
        }
        state.track(&msg);
        drop(ports);
        self.forward(msg, now_us);
    }

    /// Port `port` went away: a note-off for every key it held, and its
    /// damper pedals up.
    pub fn port_lost(&self, port: usize) {
        let mut ports = self.ports.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(state) = ports.get_mut(port) else {
            return;
        };
        let mut release = Vec::new();
        for (ch, (held, damper)) in (0u8..).zip(state.held.iter().zip(state.damper.iter())) {
            for key in 0..128u8 {
                if held & (1u128 << key) != 0 {
                    release.push(MidiMessage::NoteOff { ch, key, vel: 0 });
                }
            }
            if *damper {
                release.push(MidiMessage::ControlChange {
                    ch,
                    cc: 64,
                    value: 0,
                });
            }
        }
        *state = PortState::new();
        drop(ports);
        for m in release {
            self.forward(m, 0);
        }
    }

    fn forward(&self, msg: MidiMessage, now_us: u64) {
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
