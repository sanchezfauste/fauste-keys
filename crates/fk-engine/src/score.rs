//! What a song's score is drawn from (Phase 7 design §7.2): each
//! channel's notes with the song's meters and keys, gathered once when
//! the song loads, off the UI and the render.

use fk_midi::{Lyrics, MidiMessage, Song, Timebase};
use fk_model::score::{ScoreNote, melody_channel};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SongScore {
    pub ticks_per_quarter: u32,
    /// (tick, numerator, denominator).
    pub meters: Vec<(u64, u8, u8)>,
    /// (tick, fifths).
    pub keys: Vec<(u64, i8)>,
    /// The notes of each of the 16 channels, in start order.
    pub channels: Vec<Vec<ScoreNote>>,
    /// The channel shown first (R56).
    pub melody: Option<u8>,
    /// The song's last tick.
    pub length: u64,
}

impl SongScore {
    /// `None` for a song in SMPTE time, which has no quarter notes.
    pub fn from_song(song: &Song, lyrics: &Lyrics) -> Option<SongScore> {
        let Timebase::Quarter(tpq) = song.timebase else {
            return None;
        };
        let mut channels: Vec<Vec<ScoreNote>> = vec![Vec::new(); 16];
        // The start of each sounding note, by channel and key; a key
        // struck again before it ends ends the note before.
        let mut open = vec![None::<u64>; 16 * 128];
        for e in &song.events {
            match e.msg {
                MidiMessage::NoteOn { ch, key, vel } if vel > 0 => {
                    let slot = close(&mut open, &mut channels, ch, key, e.tick);
                    if let Some(s) = open.get_mut(slot) {
                        *s = Some(e.tick);
                    }
                }
                MidiMessage::NoteOn { ch, key, .. } | MidiMessage::NoteOff { ch, key, .. } => {
                    close(&mut open, &mut channels, ch, key, e.tick);
                }
                _ => {}
            }
        }
        for ch in 0..16u8 {
            for key in 0..128u8 {
                close(&mut open, &mut channels, ch, key, song.length);
            }
        }
        for c in &mut channels {
            c.sort_by_key(|n| (n.start, n.key));
        }
        let listed: Vec<(u8, &[ScoreNote])> = channels
            .iter()
            .enumerate()
            .map(|(i, n)| (i as u8, n.as_slice()))
            .collect();
        let melody = melody_channel(&listed, lyrics.melody, song.bars(), |t| song.position(t).0);
        Some(SongScore {
            ticks_per_quarter: u32::from(tpq),
            meters: song.meters.iter().map(|m| (m.tick, m.num, m.den)).collect(),
            keys: song.keys.iter().map(|k| (k.tick, k.fifths)).collect(),
            melody,
            length: song.length,
            channels,
        })
    }
}

/// Ends the note sounding on `ch` and `key` at `tick`, if any; gives its
/// slot in `open`.
fn close(
    open: &mut [Option<u64>],
    channels: &mut [Vec<ScoreNote>],
    ch: u8,
    key: u8,
    tick: u64,
) -> usize {
    let slot = usize::from(ch & 15) * 128 + usize::from(key & 127);
    if let Some(start) = open.get_mut(slot).and_then(Option::take)
        && let Some(c) = channels.get_mut(usize::from(ch & 15))
    {
        c.push(ScoreNote {
            start,
            end: tick,
            key,
        });
    }
    slot
}
