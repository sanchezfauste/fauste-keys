//! Tap tempo (R24): the tempo is the mean interval of the last taps.
//! Allocation-free.

use crate::transport::{TEMPO_MAX, TEMPO_MIN};

/// Most taps averaged.
const MAX_TAPS: usize = 8;

/// The tap times so far.
#[derive(Clone, Debug, Default)]
pub struct TapTempo {
    /// Tap times in µs, oldest first.
    times: [u64; MAX_TAPS],
    count: usize,
}

impl TapTempo {
    /// A pause longer than this starts a new series of taps (µs).
    pub const RESET_US: u64 = 3_000_000;

    pub fn new() -> TapTempo {
        TapTempo::default()
    }

    /// Records a tap at `now_us`. Returns the tempo (BPM × 100) once
    /// `taps` taps (2–8) of the current series have been made.
    pub fn tap(&mut self, now_us: u64, taps: u8) -> Option<u32> {
        let taps = usize::from(taps).clamp(2, MAX_TAPS);
        let last = self
            .count
            .checked_sub(1)
            .and_then(|i| self.times.get(i))
            .copied();
        if last.is_some_and(|l| now_us < l || now_us - l > Self::RESET_US) {
            self.count = 0;
        }
        if self.count == MAX_TAPS {
            self.times.rotate_left(1);
            self.count -= 1;
        }
        if let Some(slot) = self.times.get_mut(self.count) {
            *slot = now_us;
            self.count += 1;
        }
        if self.count < taps {
            return None;
        }
        let first = *self.times.get(self.count - taps)?;
        let span = now_us.checked_sub(first)?;
        let mean = span / (taps as u64 - 1);
        if mean == 0 {
            return None;
        }
        let tempo = (6_000_000_000 + mean / 2) / mean;
        Some(
            u32::try_from(tempo)
                .unwrap_or(TEMPO_MAX)
                .clamp(TEMPO_MIN, TEMPO_MAX),
        )
    }
}
