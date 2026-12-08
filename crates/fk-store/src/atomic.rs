//! Atomic file replacement with rotating backups (Fauste Player's design).

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(".");
    name.push(suffix);
    PathBuf::from(name)
}

/// The path of the `n`-th backup of `path` (`<path>.bak<n>`, newest = 1).
pub fn backup_path(path: &Path, n: usize) -> PathBuf {
    sibling(path, &format!("bak{n}"))
}

/// Replaces `path` with `bytes` so that a crash at any point leaves either
/// the old or the new content, never a mix, then keeps up to `backups`
/// previous versions.
pub fn write_atomic(path: &Path, bytes: &[u8], backups: usize) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "path has no parent directory")
    })?;
    fs::create_dir_all(dir)?;
    let tmp = sibling(path, "tmp");
    {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    rotate_backups(path, backups)?;
    retry_locked(|| fs::rename(&tmp, path))?;
    sync_dir(dir)
}

const LOCKED_ATTEMPTS: u32 = 5;
const LOCKED_FIRST_WAIT_MS: u64 = 10;

/// On Windows, a file briefly held by a scanner or indexer.
fn is_locked(e: &io::Error) -> bool {
    cfg!(windows)
        && (e.kind() == io::ErrorKind::PermissionDenied
            || matches!(e.raw_os_error(), Some(32 | 33)))
}

/// Runs `op`, retrying a few times while another process holds the file.
fn retry_locked<T>(mut op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut wait = LOCKED_FIRST_WAIT_MS;
    let mut attempt = 1;
    loop {
        match op() {
            Err(e) if is_locked(&e) && attempt < LOCKED_ATTEMPTS => {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                wait *= 2;
                attempt += 1;
            }
            result => return result,
        }
    }
}

fn rotate_backups(path: &Path, backups: usize) -> io::Result<()> {
    if backups == 0 || !path.exists() {
        return Ok(());
    }
    for n in (1..backups).rev() {
        let from = backup_path(path, n);
        if from.exists() {
            retry_locked(|| fs::rename(&from, backup_path(path, n + 1)))?;
        }
    }
    // Copy, not rename: the primary stays until the new one replaces it.
    retry_locked(|| fs::copy(path, backup_path(path, 1)))?;
    Ok(())
}

#[cfg(unix)]
fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
fn sync_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

/// `path` with a `<kind>-<unix seconds>` suffix that no file has yet.
pub(crate) fn unused_sibling(path: &Path, kind: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let first = sibling(path, &format!("{kind}-{stamp}"));
    if !first.exists() {
        return first;
    }
    (2u32..)
        .map(|n| sibling(path, &format!("{kind}-{stamp}-{n}")))
        .find(|candidate| !candidate.exists())
        .unwrap_or(first)
}
