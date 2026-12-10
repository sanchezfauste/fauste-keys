//! The app's wake-up call to a plugin's host: each request signals it, so
//! the host waits in the kernel instead of polling with sleeps, which wake
//! late on a busy system. A named pipe beside the link file on Unix, a
//! named semaphore on Windows. Signalling never blocks.

use std::io;
use std::path::Path;
use std::time::Duration;

/// One side of a link's wake-up.
#[derive(Debug)]
pub(crate) struct Wake {
    #[cfg(unix)]
    fd: i32,
    /// The app made it, and removes it.
    #[cfg(unix)]
    owner: Option<std::path::PathBuf>,
    #[cfg(windows)]
    handle: isize,
}

#[cfg(unix)]
fn c_path(p: &Path) -> io::Result<std::ffi::CString> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(p.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad path"))
}

#[cfg(unix)]
fn fifo_path(link: &Path) -> std::path::PathBuf {
    link.with_extension("wake")
}

#[cfg(windows)]
fn name(pid: u32, id: u32) -> Vec<u16> {
    format!("Local\\fauste-keys-wake-{pid}-{id}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

impl Wake {
    /// The app's side, for the link file `link` (Windows: by `pid`, `id`).
    #[allow(unsafe_code, unused_variables)]
    pub(crate) fn create(link: &Path, pid: u32, id: u32) -> io::Result<Wake> {
        #[cfg(unix)]
        {
            let path = fifo_path(link);
            let c = c_path(&path)?;
            // SAFETY: a NUL-terminated path; the call has no other input.
            if unsafe { libc::mkfifo(c.as_ptr(), 0o600) } != 0 {
                return Err(io::Error::last_os_error());
            }
            // Read and write: opening never waits for the host, and a write
            // finds a reader even before the host opens its end.
            // SAFETY: as above.
            let fd = unsafe {
                libc::open(
                    c.as_ptr(),
                    libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC,
                )
            };
            if fd < 0 {
                let e = io::Error::last_os_error();
                let _ = std::fs::remove_file(&path);
                return Err(e);
            }
            Ok(Wake {
                fd,
                owner: Some(path),
            })
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Threading::CreateSemaphoreW;
            let n = name(pid, id);
            // SAFETY: a NUL-terminated wide name; default security.
            let h = unsafe { CreateSemaphoreW(std::ptr::null(), 0, 1 << 20, n.as_ptr()) };
            if h.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Wake { handle: h as isize })
        }
    }

    /// The host's side.
    #[allow(unsafe_code, unused_variables)]
    pub(crate) fn open(link: &Path, pid: u32, id: u32) -> io::Result<Wake> {
        #[cfg(unix)]
        {
            let c = c_path(&fifo_path(link))?;
            // SAFETY: a NUL-terminated path.
            let fd = unsafe {
                libc::open(
                    c.as_ptr(),
                    libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC,
                )
            };
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Wake { fd, owner: None })
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Threading::{
                OpenSemaphoreW, SEMAPHORE_MODIFY_STATE, SYNCHRONIZATION_SYNCHRONIZE,
            };
            let n = name(pid, id);
            // SAFETY: a NUL-terminated wide name.
            let h = unsafe {
                OpenSemaphoreW(
                    SEMAPHORE_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE,
                    0,
                    n.as_ptr(),
                )
            };
            if h.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Wake { handle: h as isize })
        }
    }

    /// Wakes the host (the app's side; never blocks or allocates).
    #[allow(unsafe_code)]
    pub(crate) fn signal(&self) {
        #[cfg(unix)]
        {
            let b = 1u8;
            // SAFETY: one byte from a live local; a full pipe (a host far
            // behind) makes the non-blocking write fail, which is fine.
            let _ = unsafe { libc::write(self.fd, (&raw const b).cast(), 1) };
        }
        #[cfg(windows)]
        {
            // SAFETY: our semaphore handle; past its maximum count the call
            // fails, which is fine.
            let _ = unsafe {
                windows_sys::Win32::System::Threading::ReleaseSemaphore(
                    self.handle as windows_sys::Win32::Foundation::HANDLE,
                    1,
                    std::ptr::null_mut(),
                )
            };
        }
    }

    /// Waits until signalled or `timeout` passes (the host's side).
    #[allow(unsafe_code)]
    pub(crate) fn wait(&self, timeout: Duration) {
        let ms = timeout.as_millis().clamp(1, 1000) as i32;
        #[cfg(unix)]
        {
            let mut p = libc::pollfd {
                fd: self.fd,
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: one valid pollfd.
            if unsafe { libc::poll(&mut p, 1, ms) } > 0 {
                let mut buf = [0u8; 64];
                // Drain: every signal so far is answered by this wake.
                // SAFETY: a buffer of ours, of its length; non-blocking.
                while unsafe { libc::read(self.fd, buf.as_mut_ptr().cast(), buf.len()) } > 0 {}
            }
        }
        #[cfg(windows)]
        {
            // SAFETY: our semaphore handle.
            let _ = unsafe {
                windows_sys::Win32::System::Threading::WaitForSingleObject(
                    self.handle as windows_sys::Win32::Foundation::HANDLE,
                    ms as u32,
                )
            };
        }
    }
}

impl Drop for Wake {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            // SAFETY: our descriptor, closed once.
            unsafe { libc::close(self.fd) };
            if let Some(p) = &self.owner {
                let _ = std::fs::remove_file(p);
            }
        }
        #[cfg(windows)]
        {
            // SAFETY: our handle, closed once.
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(
                    self.handle as windows_sys::Win32::Foundation::HANDLE,
                )
            };
        }
    }
}
