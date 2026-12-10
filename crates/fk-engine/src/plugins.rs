//! The conductor's side of the CLAP instrument parts (Phase 4 spec §4.5):
//! one helper process per part that plays a plugin, its link file, the
//! process watched each round, and the plugin scan on a thread of its own.
//! The render's side is `plugin_out`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use crossbeam_channel::Receiver;
use fk_model::control::PluginSound;
use fk_plugins::client::{self, HostProcess, HostStatus};
use fk_plugins::link::Link;

pub use fk_plugins::client::{PluginEntry, read_list, write_list};

/// Events one block of a plugin part holds.
const LINK_EVENTS: u32 = 1024;
/// How long one plugin file has to answer a scan.
const SCAN_PER_FILE: Duration = Duration::from_secs(10);
/// Tells each conductor's link folder apart (tests run several).
static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

/// How long a registration waits for a plugin's state.
pub(crate) const STATE_TIMEOUT: Duration = Duration::from_millis(500);

/// The helper next to the running program.
pub fn default_host() -> PathBuf {
    let name = format!("fauste-keys-plugin-host{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join(&name)))
        .unwrap_or_else(|| PathBuf::from(name))
}

/// A part's plugin in its process.
pub(crate) struct PluginPart {
    pub sound: PluginSound,
    host: HostProcess,
    pub link: Arc<Link>,
    /// The render plays it (its process said it is ready).
    pub live: bool,
}

/// What a round found about a part's plugin.
pub(crate) enum PartNews {
    /// Ready: give the render its link.
    Ready(Arc<Link>),
    /// It did not start, or it ended: fall back.
    Failed(Option<String>),
}

pub(crate) struct Plugins {
    host: PathBuf,
    /// Where link files go (made on first use).
    dir: PathBuf,
    rate: u32,
    max_block: usize,
    parts: [Option<PluginPart>; 4],
    next: u64,
    scan: Option<Receiver<Vec<PluginEntry>>>,
}

impl Plugins {
    pub fn new(rate: u32, max_block: usize) -> Plugins {
        Plugins {
            host: default_host(),
            dir: std::env::temp_dir().join(format!(
                "fauste-keys-{}-{}",
                std::process::id(),
                NEXT_DIR.fetch_add(1, Ordering::Relaxed)
            )),
            rate,
            max_block: max_block.max(1),
            parts: [None, None, None, None],
            next: 0,
            scan: None,
        }
    }

    pub fn set_host(&mut self, host: PathBuf) {
        self.host = host;
    }

    /// Whether part `i`'s plugin plays.
    pub fn live(&self, i: usize) -> bool {
        self.parts
            .get(i)
            .and_then(Option::as_ref)
            .is_some_and(|p| p.live)
    }

    /// Ends part `i`'s plugin process, if any; returns whether the render
    /// was playing it.
    pub fn stop(&mut self, i: usize) -> bool {
        let Some(p) = self.parts.get_mut(i).and_then(Option::take) else {
            return false;
        };
        let live = p.live;
        // Its process gets up to 200 ms to quit: not on the conductor.
        let ended = std::thread::Builder::new()
            .name("fk-plugin-end".to_owned())
            .spawn(move || drop(p.host));
        if let Err(e) = ended {
            tracing::warn!("cannot end a plugin process on its own thread: {e}");
        }
        live
    }

    /// Starts `sound` for part `i` in a new process.
    pub fn start(&mut self, i: usize, sound: PluginSound) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        self.next += 1;
        let path = self.dir.join(format!("part{i}-{}.link", self.next));
        let link = Link::create(&path, self.max_block as u32, LINK_EVENTS)
            .map(Arc::new)
            .map_err(|e| e.to_string())?;
        let mut host = HostProcess::spawn(
            &self.host,
            &path,
            Path::new(&sound.path),
            &sound.id,
            f64::from(self.rate),
            self.max_block as u32,
        )
        .map_err(|e| {
            let _ = std::fs::remove_file(&path);
            format!("{}: {e}", self.host.display())
        })?;
        if let Some(bytes) = sound.state.as_deref().and_then(|s| B64.decode(s).ok()) {
            host.send_load(&bytes);
        }
        if let Some(slot) = self.parts.get_mut(i) {
            *slot = Some(PluginPart {
                sound,
                host,
                link,
                live: false,
            });
        }
        Ok(())
    }

    /// Each part's news this round.
    pub fn poll(&mut self) -> Vec<(usize, PartNews)> {
        let mut news = Vec::new();
        for (i, slot) in self.parts.iter_mut().enumerate() {
            let Some(p) = slot else { continue };
            match p.host.poll() {
                HostStatus::Ready if !p.live => {
                    p.live = true;
                    news.push((i, PartNews::Ready(Arc::clone(&p.link))));
                }
                HostStatus::Failed(why) => news.push((i, PartNews::Failed(Some(why)))),
                HostStatus::Exited => news.push((i, PartNews::Failed(None))),
                _ => {}
            }
        }
        news
    }

    /// Part `i`'s plugin as a registration keeps it, with its state now.
    pub fn capture(&mut self, i: usize) -> Option<PluginSound> {
        let p = self.parts.get_mut(i)?.as_mut()?;
        let state = p.host.request_state(STATE_TIMEOUT).map(|b| B64.encode(b));
        Some(PluginSound {
            state: state.or_else(|| p.sound.state.clone()),
            ..p.sound.clone()
        })
    }

    /// Starts a scan of `folders` and the system's plugin folders.
    pub fn start_scan(&mut self, folders: &[String]) -> bool {
        if self.scan.is_some() {
            return false;
        }
        let mut paths: Vec<PathBuf> = folders.iter().map(PathBuf::from).collect();
        paths.extend(client::system_folders());
        let host = self.host.clone();
        let (tx, rx) = crossbeam_channel::bounded(1);
        let spawned = std::thread::Builder::new()
            .name("fk-plugin-scan".to_owned())
            .spawn(move || {
                let _ = tx.send(client::scan(&host, &paths, SCAN_PER_FILE));
            });
        if let Err(e) = spawned {
            tracing::error!("cannot start the plugin scan: {e}");
            return false;
        }
        self.scan = Some(rx);
        true
    }

    pub fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    /// The scan's result once it is done.
    pub fn scan_result(&mut self) -> Option<Vec<PluginEntry>> {
        let found = match self.scan.as_ref()?.try_recv() {
            Ok(found) => found,
            Err(crossbeam_channel::TryRecvError::Empty) => return None,
            Err(crossbeam_channel::TryRecvError::Disconnected) => Vec::new(),
        };
        self.scan = None;
        Some(found)
    }
}

impl Drop for Plugins {
    fn drop(&mut self) {
        for p in &mut self.parts {
            *p = None;
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A link the render let go of: its file goes with it once no one maps it.
pub(crate) fn discard_link(link: Arc<Link>) {
    let path = link.path().to_path_buf();
    if Arc::into_inner(link).is_some() {
        let _ = std::fs::remove_file(path);
    }
}
