//! The loader (spec §2.2): styles and sound sources are read and parsed on
//! their own threads, so a load that takes seconds never holds up the
//! conductor or the audio. A failure, a file over its limit, even a parser
//! panic, comes back as an `Err` with a message.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender};
use fk_style::{Style, parse_style};
use fk_synth::sfz::{DiskFiles, load_sfz};
use fk_synth::{LoadOptions, SoundBank};

#[derive(Clone, Debug)]
pub enum Job {
    Style { path: PathBuf, max_bytes: u64 },
    Source { path: PathBuf, options: LoadOptions },
}

#[derive(Debug)]
pub enum Loaded {
    Style {
        path: PathBuf,
        result: Result<Arc<Style>, String>,
    },
    Source {
        path: PathBuf,
        result: Result<SoundBank, String>,
    },
}

/// Reads at most `max` bytes of `path`; a longer file is refused.
fn read_limited(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err(format!("the file is larger than the limit of {max} bytes"));
    }
    Ok(bytes)
}

pub fn load_style_file(path: &Path, max_bytes: u64) -> Result<Arc<Style>, String> {
    let bytes = read_limited(path, max_bytes)?;
    let max = usize::try_from(max_bytes).unwrap_or(usize::MAX);
    parse_style(&bytes, max)
        .map(Arc::new)
        .map_err(|e| e.to_string())
}

/// A SoundFont (`.sf2`, `.sf3`) or an SFZ instrument (`.sfz`).
pub fn load_source_file(path: &Path, options: &LoadOptions) -> Result<SoundBank, String> {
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
            fk_synth::sf2::load_sf2(&bytes, options).map_err(|e| e.to_string())
        }
        Some("sfz") => load_sfz(path, &DiskFiles, options).map_err(|e| e.to_string()),
        _ => Err("not a sound file (SF2, SF3 or SFZ)".into()),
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
            result: Err("the file could not be read".into()),
        }),
        Job::Source { path, options } => caught(&|| Loaded::Source {
            path: path.clone(),
            result: load_source_file(path, options),
        })
        .unwrap_or_else(|| Loaded::Source {
            path: path.clone(),
            result: Err("the file could not be read".into()),
        }),
    }
}

enum Mode {
    Threads {
        jobs: Option<Sender<Job>>,
        threads: Vec<JoinHandle<()>>,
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
    /// `threads` loader threads (at least one).
    pub fn spawn(threads: usize) -> Loader {
        let (jobs, queue) = crossbeam_channel::unbounded::<Job>();
        let (done, results) = crossbeam_channel::unbounded();
        let handles = (0..threads.max(1))
            .filter_map(|i| {
                let queue = queue.clone();
                let done = done.clone();
                std::thread::Builder::new()
                    .name(format!("fk-loader-{i}"))
                    .spawn(move || {
                        while let Ok(job) = queue.recv() {
                            if done.send(run(job)).is_err() {
                                break;
                            }
                        }
                    })
                    .map_err(|e| tracing::error!("cannot start a loader thread: {e}"))
                    .ok()
            })
            .collect();
        Loader {
            mode: Mode::Threads {
                jobs: Some(jobs),
                threads: handles,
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
                jobs: Some(jobs), ..
            } => {
                if let Err(e) = jobs.send(job) {
                    let _ = self.done.send(run(e.into_inner()));
                }
            }
            Mode::Threads { jobs: None, .. } => {}
            Mode::Inline(q) => q.borrow_mut().push_back(job),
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
        if let Mode::Threads { jobs, threads } = &mut self.mode {
            // Closing the queue ends the threads after their current job.
            jobs.take();
            for t in threads.drain(..) {
                let _ = t.join();
            }
        }
    }
}
