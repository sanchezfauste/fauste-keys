//! Live values the render publishes every block (spec §2.3), read by the
//! conductor and the UI without locks.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

macro_rules! telemetry {
    (@init) => { Default::default() };
    (@init $init:expr) => { $init };
    ($($(#[$doc:meta])* $name:ident: $atomic:ident => $ty:ty $(= $init:expr)?,)*) => {
        /// The render's counters and live state.
        #[derive(Debug)]
        pub struct Telemetry {
            $($name: $atomic,)*
        }

        /// Before the first block: stopped, nothing pending.
        impl Default for Telemetry {
            fn default() -> Self {
                Telemetry {
                    $($name: $atomic::new(telemetry!(@init $($init)?)),)*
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
}

impl Telemetry {
    /// The keys held on the input: key k is bit `k % 64` of `keys()[k / 64]`.
    pub fn keys(&self) -> [u64; 2] {
        [self.keys_low(), self.keys_high()]
    }
}
