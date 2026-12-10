//! The services the helper offers a plugin through `clap_host`: thread
//! checks, timers, file descriptors to watch (Unix), main-thread
//! callbacks and the window requests. Plugins call these from their own
//! code, sometimes from the audio thread, so they only lock short-lived
//! mutexes (the helper is not the app's audio thread).

use std::ffi::{CStr, c_char, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use clap_sys::ext::gui::{CLAP_EXT_GUI, clap_host_gui};
use clap_sys::ext::thread_check::{CLAP_EXT_THREAD_CHECK, clap_host_thread_check};
use clap_sys::ext::timer_support::{CLAP_EXT_TIMER_SUPPORT, clap_host_timer_support};
use clap_sys::host::clap_host;
use clap_sys::id::clap_id;
use clap_sys::version::CLAP_VERSION;

/// What a plugin's window asked for since the last look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowNews {
    /// The plugin wants its view this size (pixels).
    Resize(u32, u32),
    /// The plugin's window closed (a floating window's close button, or
    /// the plugin lost it).
    Closed,
}

struct Timer {
    id: clap_id,
    period: Duration,
    next: Instant,
}

/// The helper's side of one plugin, behind `clap_host::host_data`.
pub(super) struct HostData {
    main: ThreadId,
    audio: Mutex<Option<ThreadId>>,
    callback: AtomicBool,
    next_timer: AtomicU32,
    timers: Mutex<Vec<Timer>>,
    #[cfg(unix)]
    fds: Mutex<Vec<(i32, u32)>>,
    news: Mutex<Vec<WindowNews>>,
}

impl HostData {
    /// Made on the plugin's main thread.
    pub(super) fn new() -> HostData {
        HostData {
            main: std::thread::current().id(),
            audio: Mutex::new(None),
            callback: AtomicBool::new(false),
            next_timer: AtomicU32::new(1),
            timers: Mutex::new(Vec::new()),
            #[cfg(unix)]
            fds: Mutex::new(Vec::new()),
            news: Mutex::new(Vec::new()),
        }
    }

    /// Whether the caller runs on the plugin's main thread.
    pub(super) fn is_main(&self) -> bool {
        self.main == std::thread::current().id()
    }

    /// The thread calling `process` from now on (`None`: none).
    pub(super) fn set_audio_thread(&self, t: Option<ThreadId>) {
        if let Ok(mut a) = self.audio.lock() {
            *a = t;
        }
    }

    /// True once since the plugin last asked for a main-thread callback.
    pub(super) fn take_callback(&self) -> bool {
        self.callback.swap(false, Ordering::AcqRel)
    }

    /// The timers due now (each moved to its next time), and how long
    /// until the next one after them.
    pub(super) fn due_timers(&self, now: Instant) -> (Vec<clap_id>, Option<Duration>) {
        let Ok(mut timers) = self.timers.lock() else {
            return (Vec::new(), None);
        };
        let mut due = Vec::new();
        for t in timers.iter_mut() {
            if t.next <= now {
                due.push(t.id);
                t.next += t.period;
                if t.next <= now {
                    t.next = now + t.period;
                }
            }
        }
        let next = timers
            .iter()
            .map(|t| t.next.saturating_duration_since(now))
            .min();
        (due, next)
    }

    /// The file descriptors to watch, with their CLAP flags.
    #[cfg(unix)]
    pub(super) fn fds(&self) -> Vec<(i32, u32)> {
        self.fds.lock().map(|f| f.clone()).unwrap_or_default()
    }

    pub(super) fn take_news(&self) -> Vec<WindowNews> {
        self.news
            .lock()
            .map(|mut n| std::mem::take(&mut *n))
            .unwrap_or_default()
    }

    fn push_news(&self, n: WindowNews) {
        if let Ok(mut news) = self.news.lock() {
            news.push(n);
        }
    }
}

static HOST_NAME: &CStr = c"Fauste Keys";

/// The `clap_host` of a plugin whose host data is `data` (which must
/// outlive the plugin).
pub(super) fn new_host(data: &HostData) -> clap_host {
    clap_host {
        clap_version: CLAP_VERSION,
        host_data: (data as *const HostData).cast_mut().cast(),
        name: HOST_NAME.as_ptr(),
        vendor: c"".as_ptr(),
        url: c"".as_ptr(),
        version: c"1".as_ptr(),
        get_extension: Some(get_extension),
        request_restart: Some(ignore),
        request_process: Some(ignore),
        request_callback: Some(request_callback),
    }
}

/// The host data behind a host the helper made.
#[allow(unsafe_code)]
fn data<'a>(h: *const clap_host) -> Option<&'a HostData> {
    if h.is_null() {
        return None;
    }
    // SAFETY: every `clap_host` handed to a plugin comes from `new_host`,
    // whose `host_data` is a `HostData` that outlives the plugin.
    unsafe { (*h).host_data.cast::<HostData>().as_ref() }
}

#[allow(unsafe_code)]
unsafe extern "C" fn get_extension(_h: *const clap_host, id: *const c_char) -> *const c_void {
    if id.is_null() {
        return std::ptr::null();
    }
    // SAFETY: a plugin passes a C string.
    let id = unsafe { CStr::from_ptr(id) };
    if id == CLAP_EXT_THREAD_CHECK {
        (&raw const THREAD_CHECK).cast()
    } else if id == CLAP_EXT_TIMER_SUPPORT {
        (&raw const TIMERS).cast()
    } else if id == CLAP_EXT_GUI {
        (&raw const GUI).cast()
    } else {
        fd::extension(id)
    }
}

#[allow(unsafe_code)]
unsafe extern "C" fn ignore(_h: *const clap_host) {}

#[allow(unsafe_code)]
unsafe extern "C" fn request_callback(h: *const clap_host) {
    if let Some(d) = data(h) {
        d.callback.store(true, Ordering::Release);
    }
}

#[allow(unsafe_code)]
unsafe extern "C" fn is_main_thread(h: *const clap_host) -> bool {
    data(h).is_some_and(|d| d.main == std::thread::current().id())
}

#[allow(unsafe_code)]
unsafe extern "C" fn is_audio_thread(h: *const clap_host) -> bool {
    data(h).is_some_and(|d| {
        d.audio
            .lock()
            .is_ok_and(|a| *a == Some(std::thread::current().id()))
    })
}

static THREAD_CHECK: clap_host_thread_check = clap_host_thread_check {
    is_main_thread: Some(is_main_thread),
    is_audio_thread: Some(is_audio_thread),
};

#[allow(unsafe_code)]
unsafe extern "C" fn register_timer(h: *const clap_host, period_ms: u32, id: *mut clap_id) -> bool {
    let Some(d) = data(h) else { return false };
    if id.is_null() {
        return false;
    }
    let n = d.next_timer.fetch_add(1, Ordering::Relaxed);
    let period = Duration::from_millis(u64::from(period_ms.max(1)));
    let Ok(mut timers) = d.timers.lock() else {
        return false;
    };
    timers.push(Timer {
        id: n,
        period,
        next: Instant::now() + period,
    });
    // SAFETY: a non-null out pointer from the plugin.
    unsafe { *id = n };
    true
}

#[allow(unsafe_code)]
unsafe extern "C" fn unregister_timer(h: *const clap_host, id: clap_id) -> bool {
    let Some(d) = data(h) else { return false };
    let Ok(mut timers) = d.timers.lock() else {
        return false;
    };
    let before = timers.len();
    timers.retain(|t| t.id != id);
    timers.len() != before
}

static TIMERS: clap_host_timer_support = clap_host_timer_support {
    register_timer: Some(register_timer),
    unregister_timer: Some(unregister_timer),
};

#[allow(unsafe_code)]
unsafe extern "C" fn resize_hints_changed(_h: *const clap_host) {}

#[allow(unsafe_code)]
unsafe extern "C" fn request_resize(h: *const clap_host, width: u32, height: u32) -> bool {
    data(h).is_some_and(|d| {
        d.push_news(WindowNews::Resize(width, height));
        true
    })
}

#[allow(unsafe_code)]
unsafe extern "C" fn request_show_hide(_h: *const clap_host) -> bool {
    false
}

#[allow(unsafe_code)]
unsafe extern "C" fn closed(h: *const clap_host, _was_destroyed: bool) {
    if let Some(d) = data(h) {
        d.push_news(WindowNews::Closed);
    }
}

static GUI: clap_host_gui = clap_host_gui {
    resize_hints_changed: Some(resize_hints_changed),
    request_resize: Some(request_resize),
    request_show: Some(request_show_hide),
    request_hide: Some(request_show_hide),
    closed: Some(closed),
};

#[cfg(unix)]
mod fd {
    use super::*;
    use clap_sys::ext::posix_fd_support::{
        CLAP_EXT_POSIX_FD_SUPPORT, clap_host_posix_fd_support, clap_posix_fd_flags,
    };

    pub(super) fn extension(id: &CStr) -> *const c_void {
        if id == CLAP_EXT_POSIX_FD_SUPPORT {
            (&raw const FDS).cast()
        } else {
            std::ptr::null()
        }
    }

    fn set(h: *const clap_host, fd: i32, flags: Option<clap_posix_fd_flags>, add: bool) -> bool {
        let Some(d) = data(h) else { return false };
        let Ok(mut fds) = d.fds.lock() else {
            return false;
        };
        let at = fds.iter().position(|(f, _)| *f == fd);
        match (at, flags) {
            (Some(i), Some(flags)) if !add => {
                if let Some(e) = fds.get_mut(i) {
                    e.1 = flags;
                }
                true
            }
            (None, Some(flags)) if add => {
                fds.push((fd, flags));
                true
            }
            (Some(i), None) => {
                fds.remove(i);
                true
            }
            _ => false,
        }
    }

    #[allow(unsafe_code)]
    unsafe extern "C" fn register_fd(
        h: *const clap_host,
        fd: i32,
        flags: clap_posix_fd_flags,
    ) -> bool {
        set(h, fd, Some(flags), true)
    }

    #[allow(unsafe_code)]
    unsafe extern "C" fn modify_fd(
        h: *const clap_host,
        fd: i32,
        flags: clap_posix_fd_flags,
    ) -> bool {
        set(h, fd, Some(flags), false)
    }

    #[allow(unsafe_code)]
    unsafe extern "C" fn unregister_fd(h: *const clap_host, fd: i32) -> bool {
        set(h, fd, None, false)
    }

    static FDS: clap_host_posix_fd_support = clap_host_posix_fd_support {
        register_fd: Some(register_fd),
        modify_fd: Some(modify_fd),
        unregister_fd: Some(unregister_fd),
    };
}

#[cfg(not(unix))]
mod fd {
    use super::*;

    pub(super) fn extension(_id: &CStr) -> *const c_void {
        std::ptr::null()
    }
}
