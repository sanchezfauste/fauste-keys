//! Live values the render publishes every block (spec §2.3), read by the
//! conductor and the UI without locks.

use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};

macro_rules! telemetry {
    (@init) => { Default::default() };
    (@init $init:expr) => { $init };
    ($($(#[$doc:meta])* $name:ident: $atomic:ident => $ty:ty $(= $init:expr)?,)*) => {
        /// The render's counters and live state.
        #[derive(Debug)]
        pub struct Telemetry {
            $($name: $atomic,)*
            touch: KeyTouch,
        }

        /// Before the first block: stopped, nothing pending.
        impl Default for Telemetry {
            fn default() -> Self {
                Telemetry {
                    $($name: $atomic::new(telemetry!(@init $($init)?)),)*
                    touch: KeyTouch::default(),
                }
            }
        }

        impl Telemetry {
            $(
                $(#[$doc])*
                pub fn $name(&self) -> $ty {
                    self.$name.load(Ordering::Relaxed)
                }
            )*
        }

        /// Setters for the render (and, with the `testing` feature, for
        /// interface tests: the module is reachable only through that
        /// feature's re-export).
        pub mod set {
            use super::*;
            $(
                pub fn $name(t: &Telemetry, v: $ty) {
                    t.$name.store(v, Ordering::Relaxed);
                }
            )*

            /// How key `key` (0–127) was struck and is pressed; both 0
            /// when it is up.
            pub fn key_touch(t: &Telemetry, key: u8, velocity: u8, pressure: u8) {
                let i = usize::from(key);
                if let (Some(v), Some(p)) = (t.touch.velocity.get(i), t.touch.pressure.get(i)) {
                    v.store(velocity, Ordering::Relaxed);
                    p.store(pressure, Ordering::Relaxed);
                }
            }
        }
    };
}

telemetry! {
    /// Sounding voices.
    voices: AtomicU32 => u32,
    /// Blocks processed.
    blocks: AtomicU64 => u64,
    /// The last block's processing time over its duration, ‰.
    load_permille: AtomicU32 => u32,
    /// BPM × 100.
    tempo: AtomicU32 => u32,
    /// Bar of the playing section, from 1; 0 when stopped.
    bar: AtomicU32 => u32,
    /// Beat of the bar, from 1; 0 when stopped.
    beat: AtomicU32 => u32,
    /// The playing section's index (`Section::index`), `u32::MAX` when
    /// stopped.
    section: AtomicU32 => u32 = u32::MAX,
    /// The transport's switches as the render holds them
    /// (`TransportView::bits`).
    transport: AtomicU32 => u32,
    /// The section that comes next (`Transport::next`, `Section::index`),
    /// `u32::MAX` when none.
    pending: AtomicU32 => u32 = u32::MAX,
    /// Keys held on the input, 0–63.
    keys_low: AtomicU64 => u64,
    /// Keys held on the input, 64–127.
    keys_high: AtomicU64 => u64,
    /// The input's last pitch bend plus 8192 (0–16383), for the
    /// on-screen pitch wheel; see [`Telemetry::input_bend`].
    input_bend_raw: AtomicU32 => u32 = 8192,
    /// The chord: root · 64 + type index + 1, or 0 for none.
    chord: AtomicU32 => u32,
    /// Commands left in the queue past the per-block budget, summed.
    commands_deferred: AtomicU64 => u64,
    /// Blocks in which a streamed voice wanted frames not read yet.
    stream_underruns: AtomicU64 => u64,
    /// Frames the streaming reader has read, summed.
    stream_frames: AtomicU64 => u64,
    /// Events the full event queue refused.
    events_dropped: AtomicU64 => u64,
    /// Items waiting in the garbage queue.
    garbage_waiting: AtomicU32 => u32,
    /// Instruments the synth's full retire list let go of.
    retire_overflows: AtomicU64 => u64,
    /// Style SysEx messages not applied.
    sysex_ignored: AtomicU64 => u64,
    /// Style events on channels outside 9–16, dropped.
    foreign_channel_events: AtomicU64 => u64,
    /// The song player's state (`SongState as u32`).
    song_state: AtomicU32 => u32,
    /// The song's position in ticks.
    song_tick: AtomicU64 => u64,
    /// The song's bar and beat, from 1; 0 without a song.
    song_bar: AtomicU32 => u32,
    song_beat: AtomicU32 => u32,
    /// The beats in the song's bar (its meter's numerator); 0 without a
    /// song.
    song_beats: AtomicU32 => u32,
    /// The song's tempo at its position, ratio applied, BPM × 100; 0
    /// without a song or under an SMPTE time base.
    song_tempo: AtomicU32 => u32,
    /// Bit n: pad n plays; bit 4 + n: it waits for its beat (Phase 5).
    pads: AtomicU32 => u32,
    /// Recording passes and events a full queue dropped (Phase 6, R41).
    record_dropped: AtomicU64 => u64,
    /// MIDI output messages a full queue dropped (Phase 6, R45).
    midi_out_dropped: AtomicU64 => u64,
    /// The microphone's input peak in the last pass, ‰ of full scale.
    mic_level: AtomicU32 => u32,
    /// Passes the microphone's input was late for (Phase 6, R48).
    mic_underruns: AtomicU64 => u64,
    /// The style parts' volumes as the faders show them (R69): byte p is
    /// part p's.
    style_volumes: AtomicU64 => u64,
    /// The song channels' volumes as the faders show them: byte c is
    /// channel c's (0–7 low, 8–15 high).
    song_volumes_low: AtomicU64 => u64,
    song_volumes_high: AtomicU64 => u64,
    /// The chord loop (`LoopView::bits`).
    chord_loop: AtomicU64 => u64,
}

/// Each input key's note-on velocity and pressure (polyphonic or
/// channel, the stronger), 0 for a key that is up.
#[derive(Debug)]
struct KeyTouch {
    velocity: [AtomicU8; 128],
    pressure: [AtomicU8; 128],
}

impl Default for KeyTouch {
    fn default() -> Self {
        Self {
            velocity: std::array::from_fn(|_| AtomicU8::new(0)),
            pressure: std::array::from_fn(|_| AtomicU8::new(0)),
        }
    }
}

impl Telemetry {
    /// The input's last pitch bend, −8192..=8191, 0 at the centre.
    pub fn input_bend(&self) -> i16 {
        let raw = self.input_bend_raw().min(16_383);
        i16::try_from(i64::from(raw) - 8192).unwrap_or(0)
    }

    /// The note-on velocity of input key `key`; 0 when it is up.
    pub fn key_velocity(&self, key: u8) -> u8 {
        self.touch
            .velocity
            .get(usize::from(key))
            .map_or(0, |v| v.load(Ordering::Relaxed))
    }

    /// The pressure on input key `key` (aftertouch); 0 when it is up.
    pub fn key_pressure(&self, key: u8) -> u8 {
        self.touch
            .pressure
            .get(usize::from(key))
            .map_or(0, |v| v.load(Ordering::Relaxed))
    }

    /// The keys held on the input: key k is bit `k % 64` of `keys()[k / 64]`.
    pub fn keys(&self) -> [u64; 2] {
        [self.keys_low(), self.keys_high()]
    }

    /// Style part `p`'s volume (0–7; 0 past them).
    pub fn style_volume(&self, p: u8) -> u8 {
        byte(self.style_volumes(), p)
    }

    /// Song channel `c`'s volume (0–15; 0 past them).
    pub fn song_volume(&self, c: u8) -> u8 {
        if c < 8 {
            byte(self.song_volumes_low(), c)
        } else {
            byte(self.song_volumes_high(), c - 8)
        }
    }
}

/// Byte `i` (0–7) of `word`; 0 past them.
fn byte(word: u64, i: u8) -> u8 {
    if i < 8 {
        (word >> (u32::from(i) * 8)) as u8
    } else {
        0
    }
}

/// Packs eight volumes, byte i the i-th.
pub(crate) fn pack(volumes: impl Iterator<Item = u8>) -> u64 {
    volumes
        .take(8)
        .enumerate()
        .fold(0, |w, (i, v)| w | (u64::from(v) << (i * 8)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn packed_volumes_come_back() {
        let t = super::Telemetry::default();
        super::set::style_volumes(&t, super::pack([1u8, 2, 3, 4, 5, 6, 7, 127].into_iter()));
        assert_eq!(t.style_volume(7), 127);
        assert_eq!(t.style_volume(2), 3);
        assert_eq!(t.style_volume(8), 0);
        super::set::song_volumes_high(&t, super::pack([9u8; 8].into_iter()));
        assert_eq!(t.song_volume(15), 9);
        assert_eq!(t.song_volume(16), 0);
    }
}
