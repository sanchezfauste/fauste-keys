//! A song's lyrics as the player sees them (Phase 3 design §3.2): the
//! syllables a file carries in lyric or text events, decoded, split into
//! lines, with the title, the artist and the credits apart.

use crate::message::MidiMessage;
use crate::smf::{EventKind, MetaEvent, Smf, Track};

/// One syllable (or word) and the tick it is sung at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Syllable {
    pub tick: u64,
    pub text: String,
}

/// A line of lyrics.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LyricLine {
    pub syllables: Vec<Syllable>,
    /// A blank line comes before it (a new verse).
    pub paragraph: bool,
}

impl LyricLine {
    /// The whole line.
    pub fn text(&self) -> String {
        let s: String = self.syllables.iter().map(|s| s.text.as_str()).collect();
        s.trim().to_string()
    }

    /// How many syllables are sung by `tick`.
    pub fn reached(&self, tick: u64) -> usize {
        self.syllables.partition_point(|s| s.tick <= tick)
    }

    fn first_tick(&self) -> u64 {
        self.syllables.first().map_or(0, |s| s.tick)
    }

    fn is_blank(&self) -> bool {
        self.syllables.iter().all(|s| s.text.trim().is_empty())
    }
}

/// The lyrics of a file; empty when it has none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lyrics {
    pub lines: Vec<LyricLine>,
    /// Lines given before the music starts (who wrote or sequenced it).
    pub credits: Vec<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
}

impl Lyrics {
    /// The lyrics `smf` carries. Total: any file gives lyrics or none.
    pub fn from_smf(smf: &Smf) -> Self {
        let mut out = Self::default();
        let source = source(smf);
        let mut b = Builder::default();
        headers(smf, &mut out);
        for (tick, bytes) in source {
            let text = decode_text(bytes);
            if !text.starts_with('@') {
                b.event(tick, &text);
            }
        }
        b.end_line();
        let first_note = first_note(smf);
        for line in b.lines {
            let credit = first_note.is_some_and(|n| line.syllables.iter().all(|s| s.tick < n));
            if credit {
                out.credits.push(line.text());
            } else {
                out.lines.push(line);
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The line being sung at `tick`: the last one whose first syllable
    /// has been reached; `None` before the first.
    pub fn line_at(&self, tick: u64) -> Option<usize> {
        self.lines
            .partition_point(|l| l.first_tick() <= tick)
            .checked_sub(1)
    }
}

/// Text events give lyrics only from a track with at least this many
/// non-blank ones: fewer are a name, a code or a block of untimed text.
const MIN_TEXT_EVENTS: usize = 8;

/// The lyric events of every track when one of them has text; else the
/// text events of the track with the most of them. In tick order.
fn source(smf: &Smf) -> Vec<(u64, &[u8])> {
    let blank = |b: &[u8]| decode_text(b).trim().is_empty();
    let mut lyrics: Vec<(u64, &[u8])> = Vec::new();
    for t in &smf.tracks {
        for e in &t.events {
            if let EventKind::Meta(MetaEvent::Lyric(b)) = &e.kind {
                lyrics.push((e.tick, b));
            }
        }
    }
    if lyrics.iter().any(|(_, b)| !blank(b)) {
        lyrics.sort_by_key(|(t, _)| *t);
        return lyrics;
    }
    let mut best: Vec<(u64, &[u8])> = Vec::new();
    let mut most = MIN_TEXT_EVENTS - 1;
    for t in &smf.tracks {
        let v = texts(t);
        let n = v.iter().filter(|(_, b)| !blank(b)).count();
        if n > most {
            most = n;
            best = v;
        }
    }
    best.sort_by_key(|(t, _)| *t);
    best
}

/// `@T` headers, from the text and lyric events of every track: the
/// title, then the artist.
fn headers(smf: &Smf, out: &mut Lyrics) {
    let mut found: Vec<(u64, String)> = Vec::new();
    for t in &smf.tracks {
        for e in &t.events {
            let bytes = match &e.kind {
                EventKind::Meta(MetaEvent::Text { kind: 1, bytes } | MetaEvent::Lyric(bytes)) => {
                    bytes
                }
                _ => continue,
            };
            if let Some(t) = decode_text(bytes).strip_prefix("@T") {
                let t = t.trim();
                if !t.is_empty() {
                    found.push((e.tick, t.to_string()));
                }
            }
        }
    }
    found.sort_by_key(|(tick, _)| *tick);
    let mut found = found.into_iter().map(|(_, t)| t);
    out.title = found.next();
    out.artist = found.next();
}

fn first_note(smf: &Smf) -> Option<u64> {
    smf.tracks
        .iter()
        .filter_map(|t| {
            t.events.iter().find_map(|e| match e.kind {
                EventKind::Channel(MidiMessage::NoteOn { .. }) => Some(e.tick),
                _ => None,
            })
        })
        .min()
}

/// Splits events into lines.
#[derive(Default)]
struct Builder {
    lines: Vec<LyricLine>,
    line: LyricLine,
    /// Line ends since the last syllable.
    newlines: u32,
    breaks: bool,
    paragraph: bool,
}

impl Builder {
    fn event(&mut self, tick: u64, text: &str) {
        let mut word = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\r' | '\n' => {
                    if c == '\r' && chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    self.syllable(tick, &mut word);
                    self.newlines += 1;
                    self.breaks = true;
                }
                '/' if word.is_empty() => self.breaks = true,
                '\\' if word.is_empty() => {
                    self.breaks = true;
                    self.paragraph = true;
                }
                '_' => word.push(' '),
                c => word.push(c),
            }
        }
        self.syllable(tick, &mut word);
    }

    fn syllable(&mut self, tick: u64, word: &mut String) {
        if word.is_empty() {
            return;
        }
        if self.breaks {
            let paragraph = self.paragraph || self.newlines >= 2;
            self.end_line();
            self.line.paragraph |= paragraph;
        }
        self.newlines = 0;
        self.breaks = false;
        self.paragraph = false;
        self.line.syllables.push(Syllable {
            tick,
            text: std::mem::take(word),
        });
    }

    fn end_line(&mut self) {
        if self.line.is_blank() {
            // Nothing sung: the next line keeps its paragraph mark.
            self.line.syllables.clear();
            return;
        }
        self.lines.push(std::mem::take(&mut self.line));
    }
}

/// Text from a file: UTF-8 when the bytes are valid UTF-8, else
/// Windows-1252 (its five undefined bytes dropped). Control characters
/// other than `\r` and `\n` are dropped.
pub fn decode_text(bytes: &[u8]) -> String {
    let keep = |c: &char| !c.is_control() || *c == '\r' || *c == '\n';
    match std::str::from_utf8(bytes) {
        Ok(s) => s.chars().filter(keep).collect(),
        Err(_) => bytes
            .iter()
            .filter_map(|&b| cp1252(b))
            .filter(keep)
            .collect(),
    }
}

fn cp1252(b: u8) -> Option<char> {
    const HIGH: [u16; 32] = [
        0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
        0x0152, 0, 0x017D, 0, 0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC,
        0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
    ];
    match b {
        0x80..=0x9F => HIGH
            .get(usize::from(b - 0x80))
            .copied()
            .filter(|&u| u != 0)
            .and_then(|u| char::from_u32(u32::from(u))),
        _ => Some(char::from(b)),
    }
}

fn texts(t: &Track) -> Vec<(u64, &[u8])> {
    t.events
        .iter()
        .filter_map(|e| match &e.kind {
            EventKind::Meta(MetaEvent::Text { kind: 1, bytes }) => Some((e.tick, bytes.as_slice())),
            _ => None,
        })
        .collect()
}
