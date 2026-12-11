//! Recording the performance (Phase 6 design §6.1, R40–R43): a WAV of the
//! mix and a Standard MIDI File of what the synth received.
//!
//! The render only pushes into the [`RecordTap`]'s preallocated queues; a
//! writer thread owned by [`Recording`] drains them to disk.

use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use fk_midi::MidiMessage;

/// The MIDI file's resolution.
pub const TICKS_PER_QUARTER: u32 = 960;
/// The channel groups, one track each: keyboard, accompaniment, song.
pub const GROUPS: usize = 3;

/// A message the synth received, at its frame since the recording began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecEvent {
    pub frame: u64,
    /// 0 keyboard, 1 accompaniment, 2 song.
    pub group: u8,
    pub msg: MidiMessage,
}

/// A channel's sound when recording starts: `(group, channel, bank, program)`.
pub type Setup = (u8, u8, u16, u8);

/// The render's side of a recording: interleaved stereo samples and events.
#[derive(Debug)]
pub struct RecordTap {
    pub audio: rtrb::Producer<f32>,
    pub midi: rtrb::Producer<RecEvent>,
}

/// A 32-bit float stereo WAV whose sizes are set by [`WavWriter::finish`].
pub struct WavWriter {
    file: BufWriter<File>,
}

/// The largest data chunk a WAV can describe, in whole stereo frames.
const MAX_DATA: u64 = (u32::MAX as u64 - 36) / 8 * 8;

impl WavWriter {
    pub fn create(path: &std::path::Path, rate: u32) -> io::Result<WavWriter> {
        let mut file = BufWriter::new(File::create(path)?);
        let channels: u16 = 2;
        let block = channels * 4;
        let mut h = Vec::with_capacity(44);
        h.extend_from_slice(b"RIFF");
        h.extend_from_slice(&36u32.to_le_bytes());
        h.extend_from_slice(b"WAVEfmt ");
        h.extend_from_slice(&16u32.to_le_bytes());
        h.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
        h.extend_from_slice(&channels.to_le_bytes());
        h.extend_from_slice(&rate.to_le_bytes());
        h.extend_from_slice(&(rate * u32::from(block)).to_le_bytes());
        h.extend_from_slice(&block.to_le_bytes());
        h.extend_from_slice(&32u16.to_le_bytes());
        h.extend_from_slice(b"data");
        h.extend_from_slice(&0u32.to_le_bytes());
        file.write_all(&h)?;
        Ok(WavWriter { file })
    }

    /// Appends interleaved stereo samples.
    pub fn write(&mut self, samples: &[f32]) -> io::Result<()> {
        for s in samples {
            self.file.write_all(&s.to_le_bytes())?;
        }
        Ok(())
    }

    /// Flushes and sets the RIFF and data sizes from what reached the
    /// disk, so the file stays readable even after a failed write (what
    /// could not be written is dropped, the rest kept). Sizes past 4 GiB
    /// are capped.
    pub fn finish(self) -> io::Result<()> {
        let (mut file, flushed) = match self.file.into_inner() {
            Ok(f) => (f, Ok(())),
            Err(e) => {
                let err = io::Error::new(e.error().kind(), e.error().to_string());
                let (f, _unwritten) = e.into_inner().into_parts();
                (f, Err(err))
            }
        };
        let len = file.seek(SeekFrom::End(0))?;
        let data = (len.saturating_sub(44) / 8 * 8).min(MAX_DATA) as u32;
        file.seek(SeekFrom::Start(4))?;
        file.write_all(&(data + 36).to_le_bytes())?;
        file.seek(SeekFrom::Start(40))?;
        file.write_all(&data.to_le_bytes())?;
        file.flush()?;
        flushed
    }
}

fn vlq(out: &mut Vec<u8>, mut v: u32) {
    let mut buf = [0u8; 5];
    let mut n = 0;
    loop {
        if let Some(b) = buf.get_mut(n) {
            *b = (v & 0x7F) as u8;
        }
        n += 1;
        v >>= 7;
        if v == 0 || n == buf.len() {
            break;
        }
    }
    for i in (0..n).rev() {
        let b = buf.get(i).copied().unwrap_or(0);
        out.push(if i > 0 { b | 0x80 } else { b });
    }
}

fn chunk(out: &mut Vec<u8>, id: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(id);
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(body);
}

/// A type 1 file: a tempo track, then one track per group (keyboard,
/// accompaniment, song) with a MIDI port meta event. `tempo` is in
/// hundredths of a BPM and holds for the whole file, so ticks are exact
/// frames; `end` is the stop's frame, where sounding notes are ended.
pub fn smf_bytes(setup: &[Setup], tempo: u32, rate: u32, events: &[RecEvent], end: u64) -> Vec<u8> {
    let tempo = u64::from(tempo.max(1));
    let rate = u64::from(rate.max(1));
    let tick = |frame: u64| -> u32 {
        let t = u128::from(frame) * u128::from(tempo) * u128::from(TICKS_PER_QUARTER)
            / (6000 * u128::from(rate));
        u32::try_from(t).unwrap_or(u32::MAX)
    };
    let mut out = Vec::new();
    let mut header = Vec::new();
    header.extend_from_slice(&1u16.to_be_bytes());
    header.extend_from_slice(&(GROUPS as u16 + 1).to_be_bytes());
    header.extend_from_slice(&(TICKS_PER_QUARTER as u16).to_be_bytes());
    chunk(&mut out, b"MThd", &header);

    let us = (6_000_000_000 / tempo).min(0xFF_FFFF) as u32;
    let mut t0 = vec![0x00, 0xFF, 0x51, 0x03];
    t0.extend_from_slice(&us.to_be_bytes()[1..]);
    t0.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
    chunk(&mut out, b"MTrk", &t0);

    for g in 0..GROUPS as u8 {
        let mut body = vec![0x00, 0xFF, 0x21, 0x01, g];
        let mut last = 0u32;
        let mut put = |body: &mut Vec<u8>, at: u32, msg: MidiMessage| {
            let at = at.max(last);
            vlq(body, at - last);
            last = at;
            let (b, n) = msg.to_bytes();
            body.extend_from_slice(b.get(..n).unwrap_or(&b));
        };
        for &(_, ch, bank, program) in setup.iter().filter(|s| s.0 == g) {
            let (msb, lsb) = ((bank >> 7) as u8 & 0x7F, (bank & 0x7F) as u8);
            put(
                &mut body,
                0,
                MidiMessage::ControlChange {
                    ch,
                    cc: 0,
                    value: msb,
                },
            );
            put(
                &mut body,
                0,
                MidiMessage::ControlChange {
                    ch,
                    cc: 32,
                    value: lsb,
                },
            );
            put(&mut body, 0, MidiMessage::ProgramChange { ch, program });
        }
        let mut sounding = [[0u16; 128]; 16];
        let mut mine: Vec<&RecEvent> = events.iter().filter(|e| e.group == g).collect();
        mine.sort_by_key(|e| e.frame);
        for e in mine {
            match e.msg {
                MidiMessage::NoteOn { ch, key, vel } if vel > 0 => {
                    if let Some(n) = sounding
                        .get_mut(usize::from(ch & 0x0F))
                        .and_then(|c| c.get_mut(usize::from(key & 0x7F)))
                    {
                        *n = n.saturating_add(1);
                    }
                }
                MidiMessage::NoteOn { ch, key, .. } | MidiMessage::NoteOff { ch, key, .. } => {
                    if let Some(n) = sounding
                        .get_mut(usize::from(ch & 0x0F))
                        .and_then(|c| c.get_mut(usize::from(key & 0x7F)))
                    {
                        *n = n.saturating_sub(1);
                    }
                }
                _ => {}
            }
            put(&mut body, tick(e.frame), e.msg);
        }
        let stop = tick(end);
        for (ch, keys) in sounding.iter().enumerate() {
            for (key, &n) in keys.iter().enumerate() {
                for _ in 0..n {
                    put(
                        &mut body,
                        stop,
                        MidiMessage::NoteOff {
                            ch: ch as u8,
                            key: key as u8,
                            vel: 0,
                        },
                    );
                }
            }
        }
        let at = stop.max(last);
        vlq(&mut body, at - last);
        body.extend_from_slice(&[0xFF, 0x2F, 0x00]);
        chunk(&mut out, b"MTrk", &body);
    }
    out
}

/// What a finished recording holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Stereo frames written to the WAV.
    pub frames: u64,
}

/// A recording in progress: the writer thread and how to stop it.
pub struct Recording {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<io::Result<Summary>>,
    /// The WAV file, for messages.
    pub wav: PathBuf,
}

/// How long a stop waits for the render to let go of the tap.
const STOP_GRACE: Duration = Duration::from_secs(1);

impl Recording {
    /// Creates both files and starts the writer thread. `capacity` is
    /// `(samples, events)` for the tap's queues.
    pub fn start(
        wav: PathBuf,
        mid: PathBuf,
        rate: u32,
        setup: Vec<Setup>,
        tempo: u32,
        capacity: (usize, usize),
    ) -> io::Result<(Recording, RecordTap)> {
        let mut writer = WavWriter::create(&wav, rate)?;
        let name = wav.clone();
        // Fails early if the MIDI file cannot be created.
        File::create(&mid)?;
        let (audio, mut audio_rx) = rtrb::RingBuffer::<f32>::new(capacity.0.max(2));
        let (midi, mut midi_rx) = rtrb::RingBuffer::<RecEvent>::new(capacity.1.max(1));
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("fk-recorder".to_owned())
            .spawn(move || {
                let mut events = Vec::new();
                let mut samples = 0u64;
                let mut buf = Vec::with_capacity(4096);
                let mut failed = None;
                let mut asked: Option<Instant> = None;
                loop {
                    if asked.is_none() && flag.load(Ordering::Acquire) {
                        asked = Some(Instant::now());
                    }
                    // The recording ends when the render lets go of the tap;
                    // a stop the render never acts on ends it after a grace.
                    let late = asked.is_some_and(|t| t.elapsed() > STOP_GRACE);
                    let done = late || audio_rx.is_abandoned();
                    buf.clear();
                    while let Ok(s) = audio_rx.pop() {
                        buf.push(s);
                        if buf.len() == buf.capacity() {
                            break;
                        }
                    }
                    let got = !buf.is_empty();
                    if got && let Err(e) = writer.write(&buf) {
                        // A full disk: stop here so the conductor can tell.
                        failed = Some(e);
                        break;
                    }
                    samples += buf.len() as u64;
                    while let Ok(e) = midi_rx.pop() {
                        events.push(e);
                    }
                    if (done && !got) || late {
                        break;
                    }
                    if !got {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
                let frames = samples / 2;
                let end = events
                    .iter()
                    .map(|e| e.frame)
                    .max()
                    .unwrap_or(0)
                    .max(frames);
                let bytes = smf_bytes(&setup, tempo, rate, &events, end);
                // Both files are finished whatever happened to the other.
                let midi = std::fs::write(&mid, bytes);
                let wav = writer.finish();
                match (failed, wav, midi) {
                    (Some(e), _, _) | (None, Err(e), _) | (None, Ok(()), Err(e)) => Err(e),
                    (None, Ok(()), Ok(())) => Ok(Summary { frames }),
                }
            })?;
        Ok((
            Recording {
                stop,
                thread,
                wav: name,
            },
            RecordTap { audio, midi },
        ))
    }

    /// Whether the writer thread has ended on its own (a write failed or
    /// the tap is gone).
    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }

    /// Asks the writer to finish once the render lets go of the tap (or
    /// after a grace period), without waiting for it.
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    /// Asks the writer to finish, waits for it and returns what was
    /// written.
    pub fn stop(self) -> io::Result<Summary> {
        self.stop.store(true, Ordering::Release);
        self.thread
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("the recorder thread panicked")))
    }
}
