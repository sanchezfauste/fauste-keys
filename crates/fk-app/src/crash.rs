//! Crash reports (spec §6.4, §7): a panic writes a report file to the log
//! folder, then the previous hook runs as usual. At most
//! `limits.max_crash_reports` files are written per run, so a panic that
//! repeats (and is contained) cannot fill the disk; later panics are only
//! logged.

use std::backtrace::Backtrace;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Writes crash reports into one folder, up to a cap per run.
#[derive(Debug)]
pub struct Reports {
    dir: PathBuf,
    max: usize,
    written: AtomicUsize,
}

impl Reports {
    pub fn new(dir: PathBuf, max: usize) -> Reports {
        Reports {
            dir,
            max,
            written: AtomicUsize::new(0),
        }
    }

    /// Writes one report; `None` past the cap or when the file cannot be
    /// written.
    pub fn write(&self, thread: &str, message: &str, location: &str) -> Option<PathBuf> {
        if self.written.fetch_add(1, Ordering::AcqRel) >= self.max {
            return None;
        }
        let mut report = String::new();
        let _ = writeln!(report, "Fauste Keys crash report");
        let _ = writeln!(report, "version: {}", env!("CARGO_PKG_VERSION"));
        let _ = writeln!(
            report,
            "os: {} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        let _ = writeln!(report, "thread: {thread}");
        let _ = writeln!(report, "message: {message}");
        let _ = writeln!(report, "location: {location}");
        let _ = writeln!(report, "\n{}", Backtrace::force_capture());
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::fs::create_dir_all(&self.dir).ok()?;
        let path = self.dir.join(format!("crash-{stamp}.txt"));
        std::fs::write(&path, report).ok()?;
        Some(path)
    }
}

/// Installs the hook: every panic is logged, and reported while under the
/// cap; then the previous hook runs.
pub fn install_panic_hook(reports: Arc<Reports>) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "non-string panic payload".to_owned());
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let thread = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_owned();
        let _ = reports.write(&thread, &message, &location);
        tracing::error!(%thread, %location, "panic: {message}");
        previous(info);
    }));
}
