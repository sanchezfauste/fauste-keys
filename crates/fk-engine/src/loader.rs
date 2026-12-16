//! The loader (spec §2.2): styles and sound sources are read and parsed on
//! their own threads, so a load that takes seconds never holds up the
//! conductor or the audio. A failure, a file over its limit, even a parser
//! panic, comes back as an `Err` with a message.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender};
use fk_midi::{Lyrics, Song, parse_smf};
use fk_style::{Style, parse_style};
use fk_synth::sfz::{DiskFiles, load_sfz};
use fk_synth::{LoadOptions, SoundBank};

#[derive(Clone, Debug)]
pub enum Job {
    Style {
        path: PathBuf,
        max_bytes: u64,
    },
    Song {
        path: PathBuf,
        max_bytes: u64,
    },
    /// A pad's phrase (Phase 5).
    Pad {
        path: PathBuf,
        max_bytes: u64,
    },
    Source {
        path: PathBuf,
        options: LoadOptions,
    },
}

/// Why a file did not load. The detail of `Unreadable` and `Invalid` is
/// the system's or the parser's own text (English, for the log); the app
/// words the rest in the interface language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// Over its size limit, in bytes.
    TooLarge { limit: u64 },
    /// The sample memory limit (`limits.max_sample_memory_bytes`, in
    /// bytes) left no room for it.
    OverMemory { limit: u64 },
    /// The file does not exist.
    NotFound,
    /// The file may not be read.
    PermissionDenied,
    /// A state file (configuration, sound map) was damaged: a copy was
    /// kept and the defaults or a backup are used.
    Damaged,
    /// Not an SF2, SF3 or SFZ file.
    NotASoundFile,
    /// The file could not be read.
    Unreadable(String),
    /// The file was read but is not what it claims to be.
    Invalid(String),
    /// A plugin instrument did not start (the detail says why); its part
    /// plays its sampler sound.
    PluginFailed(String),
    /// A plugin instrument stopped or was too slow; its part plays its
    /// sampler sound.
    PluginStopped,
    /// A plugin's window did not open, and why.
    PluginWindow(String),
    /// A recording could not be made or written (Phase 6), and why; what
    /// was written is kept.
    RecordingFailed(String),
    /// The edited style could not be written (the system's text).
    StyleNotSaved(String),
    /// The microphone could not be opened (Phase 6), and why.
    MicFailed(String),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::TooLarge { limit } => {
                write!(f, "the file is larger than the limit of {limit} bytes")
            }
            LoadError::OverMemory { limit } => {
                write!(f, "the sample memory limit of {limit} bytes is reached")
            }
            LoadError::NotFound => f.write_str("the file does not exist"),
            LoadError::PermissionDenied => f.write_str("no permission to read the file"),
            LoadError::Damaged => f.write_str("damaged; a copy was kept and the defaults are used"),
            LoadError::NotASoundFile => f.write_str("not a sound file (SF2, SF3 or SFZ)"),
            LoadError::Unreadable(e) => write!(f, "cannot read the file: {e}"),
            LoadError::Invalid(e) => write!(f, "{e}"),
            LoadError::PluginFailed(e) => write!(f, "the plugin did not start: {e}"),
            LoadError::PluginStopped => f.write_str("the plugin stopped or was too slow"),
            LoadError::PluginWindow(e) => write!(f, "the plugin's window did not open: {e}"),
            LoadError::RecordingFailed(e) => write!(f, "the recording failed: {e}"),
            LoadError::StyleNotSaved(e) => write!(f, "the style was not saved: {e}"),
            LoadError::MicFailed(e) => write!(f, "the microphone did not open: {e}"),
        }
    }
}

#[derive(Debug)]
pub enum Loaded {
    Style {
        path: PathBuf,
        result: Result<Arc<Style>, LoadError>,
    },
    Source {
        path: PathBuf,
        result: Result<SoundBank, LoadError>,
    },
    Song {
        path: PathBuf,
        result: Result<SongFile, LoadError>,
    },
    Pad {
        path: PathBuf,
        result: Result<Arc<crate::pads::Phrase>, LoadError>,
    },
}

/// A song file made ready to play, with its lyrics.
#[derive(Clone, Debug)]
pub struct SongFile {
    pub song: Arc<Song>,
    pub lyrics: Arc<Lyrics>,
    /// What its score is drawn from; `None` in SMPTE time.
    pub score: Option<Arc<crate::score::SongScore>>,
}

/// Reads at most `max` bytes of `path`; a longer file is refused.
fn io_error(e: std::io::Error) -> LoadError {
    match e.kind() {
        std::io::ErrorKind::NotFound => LoadError::NotFound,
        std::io::ErrorKind::PermissionDenied => LoadError::PermissionDenied,
        _ => LoadError::Unreadable(e.to_string()),
    }
}

fn read_limited(path: &Path, max: u64) -> Result<Vec<u8>, LoadError> {
    let unreadable = io_error;
    let file = std::fs::File::open(path).map_err(unreadable)?;
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.len() as u64 > max {
        return Err(LoadError::TooLarge { limit: max });
    }
    Ok(bytes)
}

pub fn load_style_file(path: &Path, max_bytes: u64) -> Result<Arc<Style>, LoadError> {
    let bytes = read_limited(path, max_bytes)?;
    let max = usize::try_from(max_bytes).unwrap_or(usize::MAX);
    parse_style(&bytes, max)
        .map(Arc::new)
        .map_err(|e| LoadError::Invalid(e.to_string()))
}

/// A Standard MIDI File made ready to play.
pub fn load_song_file(path: &Path, max_bytes: u64) -> Result<SongFile, LoadError> {
    let bytes = read_limited(path, max_bytes)?;
    let max = usize::try_from(max_bytes).unwrap_or(usize::MAX);
    parse_smf(&bytes, max)
        .map(|smf| {
            let song = Song::from_smf(&smf);
            let lyrics = Lyrics::from_smf(&smf);
            SongFile {
                score: crate::score::SongScore::from_song(&song, &lyrics).map(Arc::new),
                song: Arc::new(song),
                lyrics: Arc::new(lyrics),
            }
        })
        .map_err(|e| LoadError::Invalid(e.to_string()))
}

/// A pad's phrase: the first channel with notes of a Standard MIDI File.
pub fn load_pad_file(path: &Path, max_bytes: u64) -> Result<Arc<crate::pads::Phrase>, LoadError> {
    let bytes = read_limited(path, max_bytes)?;
    let max = usize::try_from(max_bytes).unwrap_or(usize::MAX);
    let smf = parse_smf(&bytes, max).map_err(|e| LoadError::Invalid(e.to_string()))?;
    crate::pads::Phrase::from_song(&Song::from_smf(&smf))
        .map(Arc::new)
        .ok_or_else(|| LoadError::Invalid("no notes to play in quarter-note time".into()))
}

/// A SoundFont (`.sf2`, `.sf3`) or an SFZ instrument (`.sfz`).
pub fn load_source_file(path: &Path, options: &LoadOptions) -> Result<SoundBank, LoadError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("sf2" | "sf3") => {
            // Sample data counts against the memory budget; the file
            // itself may hold a little more (names, headers).
            let max = options
                .max_sample_bytes
                .saturating_add(options.max_sfz_text_bytes);
            let bytes = read_limited(path, max)?;
            fk_synth::sf2::load_sf2(&bytes, options).map_err(|e| LoadError::Invalid(e.to_string()))
        }
        Some("sfz") => {
            std::fs::metadata(path).map_err(io_error)?;
            load_sfz(path, &DiskFiles, options).map_err(|e| LoadError::Invalid(e.to_string()))
        }
        _ => Err(LoadError::NotASoundFile),
    }
}

fn run(job: Job) -> Loaded {
    let caught =
        |f: &dyn Fn() -> Loaded| std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok();
    match &job {
        Job::Style { path, max_bytes } => caught(&|| Loaded::Style {
            path: path.clone(),
            result: load_style_file(path, *max_bytes),
        })
        .unwrap_or_else(|| Loaded::Style {
            path: path.clone(),
            result: Err(LoadError::Invalid("the parser failed on this file".into())),
        }),
        Job::Song { path, max_bytes } => caught(&|| Loaded::Song {
            path: path.clone(),
            result: load_song_file(path, *max_bytes),
        })
        .unwrap_or_else(|| Loaded::Song {
            path: path.clone(),
            result: Err(LoadError::Invalid("the parser failed on this file".into())),
        }),
        Job::Pad { path, max_bytes } => caught(&|| Loaded::Pad {
            path: path.clone(),
            result: load_pad_file(path, *max_bytes),
        })
        .unwrap_or_else(|| Loaded::Pad {
            path: path.clone(),
            result: Err(LoadError::Invalid("the parser failed on this file".into())),
        }),
        Job::Source { path, options } => caught(&|| Loaded::Source {
            path: path.clone(),
            result: load_source_file(path, options),
        })
        .unwrap_or_else(|| Loaded::Source {
            path: path.clone(),
            result: Err(LoadError::Invalid("the parser failed on this file".into())),
        }),
    }
}

enum Mode {
    Threads {
        /// Styles have a thread of their own: they load in milliseconds
        /// and must not wait behind a library that takes a minute.
        styles: Option<Sender<Job>>,
        sources: Option<Sender<Job>>,
        threads: Vec<JoinHandle<()>>,
        cancel: Arc<AtomicBool>,
    },
    /// Jobs run on `poll` (tests).
    Inline(RefCell<VecDeque<Job>>),
}

pub struct Loader {
    mode: Mode,
    results: Receiver<Loaded>,
    done: Sender<Loaded>,
}

impl Loader {
    /// `threads` threads for sound sources (at least one), and one for
    /// styles.
    pub fn spawn(threads: usize) -> Loader {
        let (styles, style_queue) = crossbeam_channel::unbounded::<Job>();
        let (sources, source_queue) = crossbeam_channel::unbounded::<Job>();
        let (done, results) = crossbeam_channel::unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let lanes = std::iter::once(("fk-loader-styles".to_owned(), style_queue.clone()))
            .chain((0..threads.max(1)).map(|i| (format!("fk-loader-{i}"), source_queue.clone())));
        let handles = lanes
            .filter_map(|(name, queue)| {
                let done = done.clone();
                let cancel = Arc::clone(&cancel);
                std::thread::Builder::new()
                    .name(name)
                    .spawn(move || worker(&queue, &done, &cancel))
                    .map_err(|e| tracing::error!("cannot start a loader thread: {e}"))
                    .ok()
            })
            .collect();
        Loader {
            mode: Mode::Threads {
                styles: Some(styles),
                sources: Some(sources),
                threads: handles,
                cancel,
            },
            results,
            done,
        }
    }

    pub fn inline() -> Loader {
        let (done, results) = crossbeam_channel::unbounded();
        Loader {
            mode: Mode::Inline(RefCell::new(VecDeque::new())),
            results,
            done,
        }
    }

    pub fn submit(&self, job: Job) {
        match &self.mode {
            Mode::Threads {
                styles, sources, ..
            } => {
                let lane = match job {
                    // Songs load in milliseconds, like styles.
                    Job::Style { .. } | Job::Song { .. } | Job::Pad { .. } => styles,
                    Job::Source { .. } => sources,
                };
                if let Some(lane) = lane
                    && let Err(e) = lane.send(job)
                {
                    let _ = self.done.send(run(e.into_inner()));
                }
            }
            Mode::Inline(q) => q.borrow_mut().push_back(job),
        }
    }

    /// Jobs not started yet will not run.
    pub fn cancel(&self) {
        if let Mode::Threads { cancel, .. } = &self.mode {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// What finished, without waiting.
    pub fn poll(&self) -> Vec<Loaded> {
        if let Mode::Inline(q) = &self.mode {
            let jobs: Vec<Job> = q.borrow_mut().drain(..).collect();
            for job in jobs {
                let _ = self.done.send(run(job));
            }
        }
        self.results.try_iter().collect()
    }

    /// The next result, waiting at most `timeout`.
    pub fn next(&self, timeout: Duration) -> Option<Loaded> {
        if let Mode::Inline(_) = &self.mode {
            return self.poll().into_iter().next();
        }
        self.results.recv_timeout(timeout).ok()
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.cancel();
        if let Mode::Threads {
            styles,
            sources,
            threads,
            ..
        } = &mut self.mode
        {
            // Queued jobs are skipped, and the threads are not waited
            // for: each ends after its current job (its result has nowhere
            // to go), so quitting never waits for a library to load.
            styles.take();
            sources.take();
            threads.clear();
        }
    }
}

fn worker(queue: &Receiver<Job>, done: &Sender<Loaded>, cancel: &AtomicBool) {
    while let Ok(job) = queue.recv() {
        if cancel.load(Ordering::Relaxed) || done.send(run(job)).is_err() {
            break;
        }
    }
}
