//! The log (spec §7): `tracing` into a file in the data folder that
//! rotates by size, `limits.log_file_mb` each, `limits.log_files` kept.
//! The filter is `RUST_LOG`, `info` by default. Nothing logs on the audio
//! thread: the render counts and the conductor reports.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

/// The log file's name in the log folder.
pub const LOG_FILE: &str = "fauste-keys.log";

/// A file that moves to `name.1` (and `name.1` to `name.2`…) when the
/// next write would take it past `max_bytes`; `files` files are kept in
/// all.
pub struct RotatingFile {
    path: PathBuf,
    max_bytes: u64,
    files: u32,
    file: File,
    size: u64,
}

impl RotatingFile {
    pub fn open(path: &Path, max_bytes: u64, files: u32) -> io::Result<RotatingFile> {
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        let size = file.metadata()?.len();
        Ok(RotatingFile {
            path: path.to_path_buf(),
            max_bytes: max_bytes.max(1),
            files: files.max(1),
            file,
            size,
        })
    }

    fn numbered(&self, n: u32) -> PathBuf {
        let mut name = self.path.clone().into_os_string();
        name.push(format!(".{n}"));
        PathBuf::from(name)
    }

    fn rotate(&mut self) -> io::Result<()> {
        self.file.flush()?;
        let last = self.files - 1;
        if last == 0 {
            self.file = File::create(&self.path)?;
            self.size = 0;
            return Ok(());
        }
        let _ = std::fs::remove_file(self.numbered(last));
        for n in (1..last).rev() {
            let _ = std::fs::rename(self.numbered(n), self.numbered(n + 1));
        }
        std::fs::rename(&self.path, self.numbered(1))?;
        self.file = File::create(&self.path)?;
        self.size = 0;
        Ok(())
    }
}

impl Write for RotatingFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.size > 0 && self.size + buf.len() as u64 > self.max_bytes {
            self.rotate()?;
        }
        let n = self.file.write(buf)?;
        self.size += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Keeps the log's writer thread alive; dropping it flushes the log.
pub struct LogGuard(#[allow(dead_code)] WorkerGuard);

/// Starts logging into `dir`. When the folder cannot be written the log
/// goes to standard error instead, and `None` is returned.
pub fn init(dir: &Path, file_mb: u32, files: u32) -> Option<LogGuard> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let file = std::fs::create_dir_all(dir)
        .and_then(|()| RotatingFile::open(&dir.join(LOG_FILE), u64::from(file_mb) << 20, files));
    match file {
        Ok(file) => {
            let (writer, guard) = tracing_appender::non_blocking(file);
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_writer(writer)
                .with_ansi(false)
                .try_init();
            Some(LogGuard(guard))
        }
        Err(e) => {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_writer(io::stderr)
                .try_init();
            tracing::warn!("cannot write the log in {}: {e}", dir.display());
            None
        }
    }
}
