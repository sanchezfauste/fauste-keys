//! The app's side of the plugin host process: finding plugin files,
//! scanning them through the helper (one process per file, so a plugin
//! that crashes while scanned costs only itself), and running one
//! instrument in a helper process the app watches.
//!
//! The helper's protocol, one line each way:
//! - `scan <file>` prints one JSON [`PluginEntry`] per instrument.
//! - `run --link <file> --plugin <file> --id <id> --rate <hz> --block <n>`
//!   prints `ready` or `error <text>`, then answers stdin's `state` with
//!   `state <base64>` or `state -`, `load <base64>` with `ok` or `error`,
//!   `show` and `hide` with `window shown`, `window closed` or `window
//!   error <text>` (`window closed` also when the user closes it), and
//!   ends on `quit`, on stdin closing, or when the link stops.

use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use serde::{Deserialize, Serialize};

/// One instrument found by a scan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginEntry {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub path: String,
}

/// The plugin list kept from the last scan (a cache: a missing or
/// damaged file is an empty list).
pub fn read_list(path: &Path) -> Vec<PluginEntry> {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Keeps the plugin list, replacing the file whole.
pub fn write_list(path: &Path, list: &[PluginEntry]) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(list).map_err(io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// The folders CLAP and VST3 plugins are installed in on this system,
/// and the ones `CLAP_PATH` names.
pub fn system_folders() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os("CLAP_PATH") {
        out.extend(std::env::split_paths(&p));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        if let Some(h) = &home {
            out.push(h.join("Library/Audio/Plug-Ins/CLAP"));
            out.push(h.join("Library/Audio/Plug-Ins/VST3"));
        }
        out.push(PathBuf::from("/Library/Audio/Plug-Ins/CLAP"));
        out.push(PathBuf::from("/Library/Audio/Plug-Ins/VST3"));
    } else if cfg!(windows) {
        for var in ["COMMONPROGRAMFILES", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var) {
                let base = PathBuf::from(base);
                let base = if var == "LOCALAPPDATA" {
                    base.join("Programs").join("Common")
                } else {
                    base
                };
                out.push(base.join("CLAP"));
                out.push(base.join("VST3"));
            }
        }
    } else {
        if let Some(h) = &home {
            out.push(h.join(".clap"));
            out.push(h.join(".vst3"));
        }
        out.push(PathBuf::from("/usr/lib/clap"));
        out.push(PathBuf::from("/usr/local/lib/clap"));
        out.push(PathBuf::from("/usr/lib/vst3"));
        out.push(PathBuf::from("/usr/local/lib/vst3"));
    }
    out
}

/// The `.clap` files and `.vst3` bundles under `paths` (searched
/// recursively, 16 folders deep), at most `max_files`. A `.clap` folder is
/// a bundle: its library is the file in `Contents/MacOS`. A `.vst3` folder
/// or file is the plugin itself (the helper finds its library).
pub fn find_plugin_files(paths: &[PathBuf], max_files: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack: Vec<(PathBuf, u32)> = paths.iter().rev().map(|p| (p.clone(), 0)).collect();
    while let Some((p, depth)) = stack.pop() {
        if out.len() >= max_files {
            break;
        }
        let is_clap = p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("clap"));
        let is_vst3 = p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("vst3"));
        let Ok(meta) = std::fs::metadata(&p) else {
            continue;
        };
        if is_vst3 {
            out.push(p);
        } else if meta.is_file() {
            if is_clap {
                out.push(p);
            }
        } else if meta.is_dir() && is_clap {
            if let Some(lib) = bundle_library(&p) {
                out.push(lib);
            }
        } else if meta.is_dir() && depth < 16 {
            let Ok(dir) = std::fs::read_dir(&p) else {
                continue;
            };
            let mut children: Vec<PathBuf> = dir.flatten().map(|e| e.path()).collect();
            children.sort();
            stack.extend(children.into_iter().rev().map(|c| (c, depth + 1)));
        }
    }
    out
}

fn bundle_library(bundle: &Path) -> Option<PathBuf> {
    let dir = std::fs::read_dir(bundle.join("Contents").join("MacOS")).ok()?;
    let mut files: Vec<PathBuf> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    files.into_iter().next()
}

/// The instruments in the plugin files under `paths`, each file scanned
/// by its own helper process given `per_file` to answer. Files that fail,
/// crash or time out are left out.
pub fn scan(
    host: &Path,
    paths: &[PathBuf],
    per_file: Duration,
    max_files: usize,
) -> Vec<PluginEntry> {
    find_plugin_files(paths, max_files)
        .iter()
        .flat_map(|f| scan_one(host, f, per_file))
        .collect()
}

fn scan_one(host: &Path, file: &Path, timeout: Duration) -> Vec<PluginEntry> {
    let Ok(mut child) = Command::new(host)
        .arg("scan")
        .arg(file)
        // Held until the scan ends: if the app dies, the helper sees it.
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return Vec::new();
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Vec::new();
    };
    let lines = read_lines(stdout);
    let until = Instant::now() + timeout;
    let mut out = Vec::new();
    loop {
        match lines.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(line) => {
                if let Ok(e) = serde_json::from_str::<PluginEntry>(&line) {
                    out.push(e);
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                let _ = child.kill();
                out.clear();
                break;
            }
        }
    }
    let _ = child.wait();
    out
}

/// A thread that sends each line of `from` to the returned receiver.
fn read_lines(from: impl io::Read + Send + 'static) -> Receiver<String> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(from).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

/// Where a running helper is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostStatus {
    /// Loading the plugin.
    Starting,
    /// Serving the link.
    Ready,
    /// The plugin did not load; the helper ended.
    Failed(String),
    /// The helper ended (crashed, killed, or quit).
    Exited,
}

/// What happened to a plugin's window (`window …` lines, which the
/// helper says at any time).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowNews {
    Shown,
    Closed,
    /// It could not open, and why.
    Failed(String),
}

/// One plugin instance in its own helper process. Dropping it asks the
/// helper to quit and kills it if it does not.
pub struct HostProcess {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    status: HostStatus,
    window: Vec<WindowNews>,
}

impl HostProcess {
    /// Starts the helper `host` on the link file `link` with plugin `id`
    /// from `plugin`.
    pub fn spawn(
        host: &Path,
        link: &Path,
        plugin: &Path,
        id: &str,
        rate: f64,
        block: u32,
    ) -> io::Result<HostProcess> {
        let mut child = Command::new(host)
            .arg("run")
            .arg("--link")
            .arg(link)
            .arg("--plugin")
            .arg(plugin)
            .arg("--id")
            .arg(id)
            .arg("--rate")
            .arg(rate.to_string())
            .arg("--block")
            .arg(block.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("no stdout"))?;
        Ok(HostProcess {
            stdin: child.stdin.take(),
            child,
            lines: read_lines(stdout),
            status: HostStatus::Starting,
            window: Vec::new(),
        })
    }

    fn note(&mut self, line: &str) -> Option<String> {
        if let Some(w) = line.strip_prefix("window ") {
            self.window.push(match w {
                "shown" => WindowNews::Shown,
                "closed" => WindowNews::Closed,
                w => WindowNews::Failed(w.strip_prefix("error ").unwrap_or(w).to_owned()),
            });
            return None;
        }
        match (line, &self.status) {
            ("ready", HostStatus::Starting) => {
                self.status = HostStatus::Ready;
                None
            }
            (l, HostStatus::Starting) if l.starts_with("error") => {
                self.status = HostStatus::Failed(l.trim_start_matches("error").trim().to_owned());
                None
            }
            _ => Some(line.to_owned()),
        }
    }

    /// The helper's status now.
    pub fn poll(&mut self) -> HostStatus {
        while let Ok(line) = self.lines.try_recv() {
            self.note(&line);
        }
        if matches!(self.status, HostStatus::Starting | HostStatus::Ready)
            && !matches!(self.child.try_wait(), Ok(None))
        {
            // Read what it said before it ended (an error line).
            while let Ok(line) = self.lines.recv_timeout(Duration::from_millis(50)) {
                self.note(&line);
            }
            if matches!(self.status, HostStatus::Starting | HostStatus::Ready) {
                self.status = HostStatus::Exited;
            }
        }
        self.status.clone()
    }

    fn send(&mut self, line: &str) -> bool {
        let Some(stdin) = &mut self.stdin else {
            return false;
        };
        writeln!(stdin, "{line}")
            .and_then(|()| stdin.flush())
            .is_ok()
    }

    /// The next answer line starting with `prefix`, within `timeout`.
    fn answer(&mut self, prefix: &str, timeout: Duration) -> Option<String> {
        let until = Instant::now() + timeout;
        loop {
            let line = self
                .lines
                .recv_timeout(until.saturating_duration_since(Instant::now()))
                .ok()?;
            if let Some(line) = self.note(&line)
                && (line == prefix || line.starts_with(&format!("{prefix} ")))
            {
                return Some(line);
            }
        }
    }

    /// The plugin's state, waiting up to `timeout`; `None` when it has
    /// none or does not answer.
    pub fn request_state(&mut self, timeout: Duration) -> Option<Vec<u8>> {
        if !self.send("state") {
            return None;
        }
        let line = self.answer("state", timeout)?;
        let b64 = line.strip_prefix("state ")?;
        if b64 == "-" {
            return None;
        }
        B64.decode(b64).ok()
    }

    /// Restores a state; true when the plugin took it within `timeout`.
    pub fn load_state(&mut self, bytes: &[u8], timeout: Duration) -> bool {
        if !self.send(&format!("load {}", B64.encode(bytes))) {
            return false;
        }
        let until = Instant::now() + timeout;
        loop {
            let Ok(line) = self
                .lines
                .recv_timeout(until.saturating_duration_since(Instant::now()))
            else {
                return false;
            };
            match self.note(&line).as_deref() {
                Some("ok") => return true,
                Some(l) if l.starts_with("error") => return false,
                _ => {}
            }
        }
    }

    /// Sends a state to restore without waiting for the answer (the
    /// plugin takes it before its first block when sent before `ready`).
    pub fn send_load(&mut self, bytes: &[u8]) -> bool {
        self.send(&format!("load {}", B64.encode(bytes)))
    }

    /// Asks the helper to open the plugin's window (or bring it forward);
    /// the answer comes as [`WindowNews`].
    pub fn show_window(&mut self) -> bool {
        self.send("show")
    }

    /// Asks the helper to close the plugin's window; `Closed` follows.
    pub fn hide_window(&mut self) -> bool {
        self.send("hide")
    }

    /// The window news read so far (by `poll` or while waiting for an
    /// answer).
    pub fn take_window_news(&mut self) -> Vec<WindowNews> {
        std::mem::take(&mut self.window)
    }

    /// Closes the helper's stdin, which ends it.
    pub fn close_input(&mut self) {
        self.stdin = None;
    }
}

impl Drop for HostProcess {
    fn drop(&mut self) {
        self.send("quit");
        self.stdin = None;
        let until = Instant::now() + Duration::from_millis(200);
        while Instant::now() < until {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
