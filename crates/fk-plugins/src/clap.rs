//! A CLAP plugin seen from the host process: scanning a file and running
//! one instrument (its library, entry, factory and plugin) on two threads,
//! as CLAP expects: the main thread owns the [`Instance`] (state, window,
//! timers, callbacks) and the audio thread a [`Processor`] borrowed from
//! it. Only the helper binary and the tests use this; the app talks to
//! plugins through [`crate::client`] and [`crate::link`].

mod host;

pub use host::WindowNews;

use std::ffi::{CStr, CString, c_char, c_void};
use std::fmt;
use std::path::Path;
use std::time::{Duration, Instant};

use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::entry::clap_plugin_entry;
use clap_sys::events::{
    CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_MIDI, CLAP_EVENT_NOTE_OFF, CLAP_EVENT_NOTE_ON,
    clap_event_header, clap_event_midi, clap_event_note, clap_input_events, clap_output_events,
};
use clap_sys::ext::audio_ports::{
    CLAP_EXT_AUDIO_PORTS, clap_audio_port_info, clap_plugin_audio_ports,
};
use clap_sys::ext::gui::{
    CLAP_WINDOW_API_COCOA, CLAP_WINDOW_API_WIN32, CLAP_WINDOW_API_X11, clap_plugin_gui,
    clap_window, clap_window_handle,
};
use clap_sys::ext::state::{CLAP_EXT_STATE, clap_plugin_state};
use clap_sys::ext::timer_support::{CLAP_EXT_TIMER_SUPPORT, clap_plugin_timer_support};
use clap_sys::factory::plugin_factory::{CLAP_PLUGIN_FACTORY_ID, clap_plugin_factory};
use clap_sys::host::clap_host;
use clap_sys::plugin::{clap_plugin, clap_plugin_descriptor};
use clap_sys::process::{CLAP_PROCESS_ERROR, clap_process};
use clap_sys::stream::{clap_istream, clap_ostream};
use clap_sys::version::clap_version_is_compatible;
use libloading::Library;

use crate::link::RawEvent;

/// What went wrong with a plugin file or instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginError(pub String);

impl fmt::Display for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PluginError {}

fn err(s: impl Into<String>) -> PluginError {
    PluginError(s.into())
}

/// One plugin a file offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub vendor: String,
    /// Its features include "instrument".
    pub instrument: bool,
}

/// A loaded library with its entry initialised; deinitialised on drop.
struct Entry {
    entry: *const clap_plugin_entry,
    // Dropped last: the entry and everything from it live in the library.
    _lib: Library,
}

impl Entry {
    #[allow(unsafe_code)]
    fn open(path: &Path) -> Result<Entry, PluginError> {
        // SAFETY: loading a library runs its initialisers. That is what
        // hosting a plugin means, and it happens in the helper process,
        // never in the app, so a misbehaving library only takes the
        // helper down.
        let lib = unsafe { Library::new(path) }.map_err(|e| err(format!("cannot load: {e}")))?;
        // SAFETY: `clap_entry` is a static `clap_plugin_entry` in every CLAP
        // library; a symbol of that name in another library is the
        // file's own fault and is checked for a compatible version next.
        let entry: *const clap_plugin_entry = unsafe {
            *lib.get::<*const clap_plugin_entry>(b"clap_entry\0")
                .map_err(|_| err("not a CLAP plugin (no clap_entry)"))?
        };
        if entry.is_null() {
            return Err(err("null clap_entry"));
        }
        // SAFETY: `entry` points at the library's static entry, alive as
        // long as `lib`.
        let e = unsafe { &*entry };
        if !clap_version_is_compatible(e.clap_version) {
            return Err(err("incompatible CLAP version"));
        }
        let c_path =
            CString::new(path.to_string_lossy().as_bytes()).map_err(|_| err("bad path"))?;
        let init = e.init.ok_or_else(|| err("entry without init"))?;
        // SAFETY: the entry's init with the library's path, once, before
        // anything else (CLAP).
        if !unsafe { init(c_path.as_ptr()) } {
            return Err(err("the plugin entry refused to start"));
        }
        Ok(Entry { entry, _lib: lib })
    }

    #[allow(unsafe_code)]
    fn factory(&self) -> Result<&clap_plugin_factory, PluginError> {
        // SAFETY: see `open`: the entry lives as long as `self`.
        let e = unsafe { &*self.entry };
        let get = e.get_factory.ok_or_else(|| err("entry without factory"))?;
        // SAFETY: a C string id; the factory, if any, lives in the library.
        let f = unsafe { get(CLAP_PLUGIN_FACTORY_ID.as_ptr()) }.cast::<clap_plugin_factory>();
        if f.is_null() {
            return Err(err("no plugin factory"));
        }
        // SAFETY: non-null and static in the library.
        Ok(unsafe { &*f })
    }
}

impl Drop for Entry {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: init succeeded in `open`; deinit once, after every
        // plugin from it was destroyed (`Instance` drops its plugin first).
        let e = unsafe { &*self.entry };
        if let Some(deinit) = e.deinit {
            unsafe { deinit() };
        }
    }
}

/// A C string from a plugin, or empty.
#[allow(unsafe_code)]
fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: CLAP descriptor strings are NUL-terminated and live as long
    // as the library.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

#[allow(unsafe_code)]
fn describe(d: &clap_plugin_descriptor) -> PluginInfo {
    let mut instrument = false;
    let mut f = d.features;
    // SAFETY: `features` is a NULL-terminated array of C strings (CLAP);
    // at most 256 are read in case it is not.
    for _ in 0..256 {
        if f.is_null() {
            break;
        }
        let s = unsafe { *f };
        if s.is_null() {
            break;
        }
        if unsafe { CStr::from_ptr(s) } == c"instrument" {
            instrument = true;
        }
        f = unsafe { f.add(1) };
    }
    PluginInfo {
        id: text(d.id),
        name: text(d.name),
        vendor: text(d.vendor),
        instrument,
    }
}

/// The plugins a file offers.
#[allow(unsafe_code)]
pub fn scan_file(path: &Path) -> Result<Vec<PluginInfo>, PluginError> {
    let entry = Entry::open(path)?;
    let f = entry.factory()?;
    let count = f
        .get_plugin_count
        .ok_or_else(|| err("factory without count"))?;
    let get = f
        .get_plugin_descriptor
        .ok_or_else(|| err("factory without descriptors"))?;
    // SAFETY: factory functions called with the factory itself.
    let n = unsafe { count(f) }.min(1024);
    let mut out = Vec::new();
    for i in 0..n {
        let d = unsafe { get(f, i) };
        if !d.is_null() {
            // SAFETY: a descriptor from the factory, static in the library.
            out.push(describe(unsafe { &*d }));
        }
    }
    Ok(out)
}

/// One event as the plugin reads it.
#[repr(C)]
#[derive(Clone, Copy)]
union ClapEvent {
    header: clap_event_header,
    note: clap_event_note,
    midi: clap_event_midi,
}

/// The block's input events behind `clap_input_events::ctx`.
struct Events {
    list: Vec<ClapEvent>,
}

#[allow(unsafe_code)]
unsafe extern "C" fn events_size(list: *const clap_input_events) -> u32 {
    // SAFETY: `ctx` is the `Events` the instance owns for this call.
    let e = unsafe { &*((*list).ctx as *const Events) };
    e.list.len() as u32
}

#[allow(unsafe_code)]
unsafe extern "C" fn events_get(
    list: *const clap_input_events,
    i: u32,
) -> *const clap_event_header {
    // SAFETY: as in `events_size`.
    let e = unsafe { &*((*list).ctx as *const Events) };
    e.list
        .get(i as usize)
        .map_or(std::ptr::null(), |ev| (ev as *const ClapEvent).cast())
}

#[allow(unsafe_code)]
unsafe extern "C" fn events_push(
    _l: *const clap_output_events,
    _e: *const clap_event_header,
) -> bool {
    true
}

fn header(type_: u16, size: usize, time: u32) -> clap_event_header {
    clap_event_header {
        size: size as u32,
        time,
        space_id: CLAP_CORE_EVENT_SPACE_ID,
        type_,
        flags: 0,
    }
}

/// A MIDI 1.0 message as a CLAP event: notes as note events (every
/// instrument reads those), the rest as MIDI.
fn to_clap(e: &RawEvent) -> Option<ClapEvent> {
    let [status, d1, d2] = e.bytes;
    let note = |type_, velocity: f64| ClapEvent {
        note: clap_event_note {
            header: header(type_, std::mem::size_of::<clap_event_note>(), e.frame),
            note_id: -1,
            port_index: 0,
            channel: i16::from(status & 0x0F),
            key: i16::from(d1 & 0x7F),
            velocity,
        },
    };
    match status & 0xF0 {
        0x90 if d2 > 0 => Some(note(CLAP_EVENT_NOTE_ON, f64::from(d2) / 127.0)),
        0x80 | 0x90 => Some(note(CLAP_EVENT_NOTE_OFF, f64::from(d2) / 127.0)),
        0xA0..=0xE0 => Some(ClapEvent {
            midi: clap_event_midi {
                header: header(
                    CLAP_EVENT_MIDI,
                    std::mem::size_of::<clap_event_midi>(),
                    e.frame,
                ),
                port_index: 0,
                data: e.bytes,
            },
        }),
        _ => None,
    }
}

/// Where an embedded plugin view goes: the native handle of the
/// helper's window.
#[derive(Clone, Copy, Debug)]
pub enum WindowParent {
    X11(std::ffi::c_ulong),
    Win32(isize),
    Cocoa(*mut c_void),
}

/// The window a plugin opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowKind {
    /// A view for the helper's window, of this size (pixels), which the
    /// user may resize when `resizable`.
    Embedded {
        width: u32,
        height: u32,
        resizable: bool,
    },
    /// The plugin's own window, already showing.
    Floating,
}

/// The window API this system embeds plugin views with.
fn platform_api() -> &'static CStr {
    if cfg!(windows) {
        CLAP_WINDOW_API_WIN32
    } else if cfg!(target_os = "macos") {
        CLAP_WINDOW_API_COCOA
    } else {
        CLAP_WINDOW_API_X11
    }
}

/// One loaded and activated plugin. Its `&self` methods are CLAP
/// main-thread calls: call them only on the thread that loaded it.
pub struct Instance {
    plugin: *const clap_plugin,
    name: String,
    max_block: u32,
    /// Channels per output port.
    ports: Vec<u32>,
    /// How far the plugin's life cycle got: only what succeeded is undone.
    active: bool,
    /// A window created and not yet destroyed.
    window: std::sync::atomic::AtomicBool,
    /// A [`Processor`] exists (one at a time).
    processing: std::sync::atomic::AtomicBool,
    // The host and its data outlive the plugin, and the entry outlives
    // them all (fields drop in order, after `drop`).
    host: Box<clap_host>,
    data: Box<host::HostData>,
    entry: Entry,
}

// SAFETY: CLAP lets a plugin be called from its main thread and its audio
// thread at once, and from nowhere else. `Instance`'s `&self` methods that
// call the plugin are main-thread calls and do nothing on any other thread
// than the loading one (`on_main`); `Processor`'s are audio-thread calls,
// and `processor` hands out one at a time. The host data they share is
// behind mutexes and atomics.
#[allow(unsafe_code)]
unsafe impl Sync for Instance {}

impl Instance {
    /// Loads plugin `id` from `path` and activates it at `rate` for
    /// blocks of at most `max_block` frames. Processing starts with the
    /// first block of a [`Processor`].
    #[allow(unsafe_code)]
    pub fn load(path: &Path, id: &str, rate: f64, max_block: u32) -> Result<Instance, PluginError> {
        let entry = Entry::open(path)?;
        let f = entry.factory()?;
        let create = f
            .create_plugin
            .ok_or_else(|| err("factory cannot create"))?;
        let data = Box::new(host::HostData::new());
        let host = Box::new(host::new_host(&data));
        let c_id = CString::new(id).map_err(|_| err("bad plugin id"))?;
        // SAFETY: the factory's create with our host (boxed: its address
        // is stable for the plugin's life) and a C string id.
        let plugin = unsafe { create(f, &*host, c_id.as_ptr()) };
        if plugin.is_null() {
            return Err(err(format!("the file has no plugin {id}")));
        }
        // SAFETY: a plugin's descriptor lives as long as the plugin.
        let name = unsafe { (*plugin).desc.as_ref() }.map_or_else(String::new, |d| text(d.name));
        let mut inst = Instance {
            plugin,
            name,
            max_block: max_block.max(1),
            ports: Vec::new(),
            active: false,
            window: std::sync::atomic::AtomicBool::new(false),
            processing: std::sync::atomic::AtomicBool::new(false),
            host,
            data,
            entry,
        };
        let p = inst.vtable();
        // SAFETY: CLAP's order: init, (ports), activate, each on the plugin
        // it belongs to.
        if !p.init.is_some_and(|init| unsafe { init(plugin) }) {
            return Err(err("the plugin failed to start"));
        }
        inst.ports = inst.output_ports();
        if !p
            .activate
            .is_some_and(|a| unsafe { a(plugin, rate, 1, inst.max_block) })
        {
            return Err(err("the plugin failed to activate"));
        }
        inst.active = true;
        Ok(inst)
    }

    /// Whether the caller is on the plugin's main thread (the loading
    /// one): main-thread calls from elsewhere do nothing.
    fn on_main(&self) -> bool {
        self.data.is_main()
    }

    /// The plugin's name, from its descriptor.
    pub fn name(&self) -> &str {
        &self.name
    }

    #[allow(unsafe_code)]
    fn vtable(&self) -> clap_plugin {
        // SAFETY: `plugin` stays valid until `drop` destroys it.
        unsafe { *self.plugin }
    }

    #[allow(unsafe_code)]
    fn extension<T>(&self, id: &CStr) -> Option<&T> {
        let get = self.vtable().get_extension?;
        // SAFETY: a C string id; the extension struct, when there is one,
        // lives as long as the plugin and has the type CLAP gives that id.
        let ext = unsafe { get(self.plugin, id.as_ptr()) }.cast::<T>();
        (!ext.is_null()).then(|| unsafe { &*ext })
    }

    /// Channels of each output port; one stereo port when the plugin does
    /// not say.
    #[allow(unsafe_code)]
    fn output_ports(&self) -> Vec<u32> {
        let Some(ports) = self.extension::<clap_plugin_audio_ports>(CLAP_EXT_AUDIO_PORTS) else {
            return vec![2];
        };
        let (Some(count), Some(get)) = (ports.count, ports.get) else {
            return vec![2];
        };
        // SAFETY: extension functions on our plugin; `info` is ours.
        let n = unsafe { count(self.plugin, false) }.min(64);
        (0..n)
            .map(|i| {
                let mut info: clap_audio_port_info = unsafe { std::mem::zeroed() };
                if unsafe { get(self.plugin, i, false, &mut info) } {
                    info.channel_count.min(64)
                } else {
                    0
                }
            })
            .collect()
    }

    /// The audio side, for the audio thread; `None` while another one
    /// exists.
    pub fn processor(&self) -> Option<Processor<'_>> {
        use std::sync::atomic::Ordering;
        if self.processing.swap(true, Ordering::AcqRel) {
            return None;
        }
        let block = self.max_block as usize;
        Some(Processor {
            inst: self,
            events: Box::new(Events {
                list: Vec::with_capacity(1024),
            }),
            buffers: self
                .ports
                .iter()
                .flat_map(|&c| (0..c).map(|_| vec![0.0; block]))
                .collect(),
            steady: 0,
            started: false,
        })
    }

    /// Main-thread housekeeping: a requested callback, due timers and
    /// ready file descriptors, waiting up to `wait` for them.
    #[allow(unsafe_code)]
    pub fn tick(&self, wait: Duration) {
        if !self.on_main() {
            std::thread::sleep(wait);
            return;
        }
        let p = self.vtable();
        if self.data.take_callback()
            && let Some(f) = p.on_main_thread
        {
            // SAFETY: a main-thread call on our plugin.
            unsafe { f(self.plugin) };
        }
        let (due, next) = self.data.due_timers(Instant::now());
        if !due.is_empty()
            && let Some(on_timer) = self
                .extension::<clap_plugin_timer_support>(CLAP_EXT_TIMER_SUPPORT)
                .and_then(|t| t.on_timer)
        {
            for id in due {
                // SAFETY: a main-thread call with a timer it registered.
                unsafe { on_timer(self.plugin, id) };
            }
        }
        let wait = next.map_or(wait, |n| n.min(wait));
        self.wait_fds(wait);
    }

    #[cfg(unix)]
    #[allow(unsafe_code)]
    fn wait_fds(&self, wait: Duration) {
        use clap_sys::ext::posix_fd_support::{
            CLAP_EXT_POSIX_FD_SUPPORT, CLAP_POSIX_FD_ERROR, CLAP_POSIX_FD_READ,
            CLAP_POSIX_FD_WRITE, clap_plugin_posix_fd_support,
        };
        let fds = self.data.fds();
        let on_fd = self
            .extension::<clap_plugin_posix_fd_support>(CLAP_EXT_POSIX_FD_SUPPORT)
            .and_then(|e| e.on_fd);
        let Some(on_fd) = on_fd.filter(|_| !fds.is_empty()) else {
            std::thread::sleep(wait);
            return;
        };
        let mut polls: Vec<libc::pollfd> = fds
            .iter()
            .map(|&(fd, flags)| libc::pollfd {
                fd,
                events: if flags & CLAP_POSIX_FD_READ != 0 {
                    libc::POLLIN
                } else {
                    0
                } | if flags & CLAP_POSIX_FD_WRITE != 0 {
                    libc::POLLOUT
                } else {
                    0
                },
                revents: 0,
            })
            .collect();
        let ms = wait.as_millis().min(1000) as libc::c_int;
        // SAFETY: `polls` is a valid array of `len` pollfd structs.
        let n = unsafe { libc::poll(polls.as_mut_ptr(), polls.len() as libc::nfds_t, ms) };
        if n <= 0 {
            return;
        }
        for pf in polls.iter().filter(|pf| pf.revents != 0) {
            let mut flags = 0;
            if pf.revents & libc::POLLIN != 0 {
                flags |= CLAP_POSIX_FD_READ;
            }
            if pf.revents & libc::POLLOUT != 0 {
                flags |= CLAP_POSIX_FD_WRITE;
            }
            if pf.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
                flags |= CLAP_POSIX_FD_ERROR;
            }
            // SAFETY: a main-thread call with a descriptor it registered.
            unsafe { on_fd(self.plugin, pf.fd, flags) };
        }
    }

    #[cfg(not(unix))]
    fn wait_fds(&self, wait: Duration) {
        std::thread::sleep(wait);
    }

    fn gui(&self) -> Option<&clap_plugin_gui> {
        self.extension::<clap_plugin_gui>(clap_sys::ext::gui::CLAP_EXT_GUI)
    }

    /// Whether the plugin has a view the helper can put in its window.
    #[allow(unsafe_code)]
    pub fn can_embed(&self) -> bool {
        if !self.on_main() {
            return false;
        }
        let api = platform_api();
        // SAFETY: a main-thread call on our plugin with a static C string.
        self.gui()
            .and_then(|g| g.is_api_supported)
            .is_some_and(|f| unsafe { f(self.plugin, api.as_ptr(), false) })
    }

    /// Creates the plugin's window: a view to embed when it has one (at
    /// `scale`, the display's scale factor), else its own floating
    /// window, shown. An error when it has neither.
    #[allow(unsafe_code)]
    pub fn create_window(&self, scale: f64) -> Result<WindowKind, PluginError> {
        use std::sync::atomic::Ordering;
        if !self.on_main() {
            return Err(err("not on the plugin's main thread"));
        }
        self.close_window();
        let gui = self.gui().ok_or_else(|| err("the plugin has no window"))?;
        let api = platform_api();
        let supported = |floating: bool| {
            // SAFETY: main-thread calls on our plugin with a static C string.
            gui.is_api_supported
                .is_some_and(|f| unsafe { f(self.plugin, api.as_ptr(), floating) })
        };
        let create = gui.create.ok_or_else(|| err("the plugin has no window"))?;
        // SAFETY (each call below): main-thread calls on our plugin, with
        // a static C string and out pointers of ours.
        if supported(false) && unsafe { create(self.plugin, api.as_ptr(), false) } {
            self.window.store(true, Ordering::Release);
            if api != CLAP_WINDOW_API_COCOA
                && let Some(set_scale) = gui.set_scale
            {
                unsafe { set_scale(self.plugin, scale) };
            }
            let (mut width, mut height) = (0u32, 0u32);
            let sized = gui
                .get_size
                .is_some_and(|f| unsafe { f(self.plugin, &mut width, &mut height) });
            let resizable = gui.can_resize.is_some_and(|f| unsafe { f(self.plugin) });
            let (width, height) = if sized && width > 0 && height > 0 {
                (width.min(16_384), height.min(16_384))
            } else {
                (640, 480)
            };
            return Ok(WindowKind::Embedded {
                width,
                height,
                resizable,
            });
        }
        if supported(true) && unsafe { create(self.plugin, api.as_ptr(), true) } {
            self.window.store(true, Ordering::Release);
            if let (Some(title), Ok(name)) = (gui.suggest_title, CString::new(self.name.as_str())) {
                unsafe { title(self.plugin, name.as_ptr()) };
            }
            if !gui.show.is_some_and(|f| unsafe { f(self.plugin) }) {
                self.close_window();
                return Err(err("the plugin's window did not show"));
            }
            return Ok(WindowKind::Floating);
        }
        Err(err("the plugin has no window for this system"))
    }

    /// Puts an embedded view (from `create_window`) into the helper's
    /// window `parent` and shows it.
    #[allow(unsafe_code)]
    pub fn attach_window(&self, parent: WindowParent) -> Result<(), PluginError> {
        if !self.on_main() {
            return Err(err("not on the plugin's main thread"));
        }
        let gui = self.gui().ok_or_else(|| err("the plugin has no window"))?;
        let (api, specific) = match parent {
            WindowParent::X11(w) => (CLAP_WINDOW_API_X11, clap_window_handle { x11: w }),
            WindowParent::Win32(h) => (
                CLAP_WINDOW_API_WIN32,
                clap_window_handle {
                    win32: h as *mut c_void,
                },
            ),
            WindowParent::Cocoa(v) => (CLAP_WINDOW_API_COCOA, clap_window_handle { cocoa: v }),
        };
        let window = clap_window {
            api: api.as_ptr(),
            specific,
        };
        // SAFETY: main-thread calls on our plugin; `window` lives for the
        // call and names a live native window of the helper's.
        if !gui
            .set_parent
            .is_some_and(|f| unsafe { f(self.plugin, &window) })
        {
            return Err(err("the plugin's view did not attach"));
        }
        if !gui.show.is_some_and(|f| unsafe { f(self.plugin) }) {
            return Err(err("the plugin's window did not show"));
        }
        Ok(())
    }

    /// The user resized the helper's window to `width` × `height`: the
    /// size the plugin takes (it may adjust it), or `None` when it keeps
    /// its own.
    #[allow(unsafe_code)]
    pub fn window_resized(&self, width: u32, height: u32) -> Option<(u32, u32)> {
        if !self.on_main() || width == 0 || height == 0 {
            return None;
        }
        let gui = self.gui()?;
        let (mut w, mut h) = (width, height);
        // SAFETY: main-thread calls on our plugin with out pointers of ours.
        if let Some(adjust) = gui.adjust_size
            && !unsafe { adjust(self.plugin, &mut w, &mut h) }
        {
            (w, h) = (width, height);
        }
        gui.set_size
            .is_some_and(|f| unsafe { f(self.plugin, w, h) })
            .then_some((w, h))
    }

    /// Hides and destroys the plugin's window, if it has one open.
    #[allow(unsafe_code)]
    pub fn close_window(&self) {
        use std::sync::atomic::Ordering;
        if !self.on_main() || !self.window.swap(false, Ordering::AcqRel) {
            return;
        }
        let Some(gui) = self.gui() else { return };
        // SAFETY: main-thread calls on our plugin, whose window was created.
        unsafe {
            if let Some(hide) = gui.hide {
                hide(self.plugin);
            }
            if let Some(destroy) = gui.destroy {
                destroy(self.plugin);
            }
        }
    }

    /// Whether a window is open (created and not closed).
    pub fn window_open(&self) -> bool {
        self.window.load(std::sync::atomic::Ordering::Acquire)
    }

    /// What the plugin's window asked for since the last call.
    pub fn take_window_news(&self) -> Vec<WindowNews> {
        self.data.take_news()
    }

    /// The plugin's saved state; `None` when it has no state extension or
    /// refuses.
    #[allow(unsafe_code)]
    pub fn save_state(&self) -> Option<Vec<u8>> {
        if !self.on_main() {
            return None;
        }
        let state = self.extension::<clap_plugin_state>(CLAP_EXT_STATE)?;
        let save = state.save?;
        let mut out: Vec<u8> = Vec::new();
        let stream = clap_ostream {
            ctx: (&mut out as *mut Vec<u8>).cast(),
            write: Some(write_stream),
        };
        // SAFETY: the stream and its context live for the call.
        unsafe { save(self.plugin, &stream) }.then_some(out)
    }

    /// Restores a state `save_state` gave; false when refused.
    #[allow(unsafe_code)]
    pub fn load_state(&self, bytes: &[u8]) -> bool {
        if !self.on_main() {
            return false;
        }
        let Some(load) = self
            .extension::<clap_plugin_state>(CLAP_EXT_STATE)
            .and_then(|s| s.load)
        else {
            return false;
        };
        let mut cursor = Reader { bytes, at: 0 };
        let stream = clap_istream {
            ctx: (&mut cursor as *mut Reader<'_>).cast(),
            read: Some(read_stream),
        };
        // SAFETY: the stream and its context live for the call.
        unsafe { load(self.plugin, &stream) }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

#[allow(unsafe_code)]
unsafe extern "C" fn write_stream(s: *const clap_ostream, buf: *const c_void, size: u64) -> i64 {
    // SAFETY: `ctx` is the `Vec<u8>` of `save_state`; `buf` holds `size`
    // bytes (CLAP).
    let out = unsafe { &mut *((*s).ctx.cast::<Vec<u8>>()) };
    let n = usize::try_from(size).unwrap_or(0).min(1 << 30);
    if buf.is_null() {
        return -1;
    }
    out.extend_from_slice(unsafe { std::slice::from_raw_parts(buf.cast::<u8>(), n) });
    n as i64
}

#[allow(unsafe_code)]
unsafe extern "C" fn read_stream(s: *const clap_istream, buf: *mut c_void, size: u64) -> i64 {
    // SAFETY: `ctx` is the `Reader` of `load_state`; `buf` has room for
    // `size` bytes (CLAP).
    let r = unsafe { &mut *((*s).ctx.cast::<Reader<'_>>()) };
    let rest = r.bytes.get(r.at..).unwrap_or(&[]);
    let n = rest.len().min(usize::try_from(size).unwrap_or(0));
    if buf.is_null() {
        return -1;
    }
    unsafe { std::ptr::copy_nonoverlapping(rest.as_ptr(), buf.cast::<u8>(), n) };
    r.at += n;
    n as i64
}

impl Drop for Instance {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        self.close_window();
        let p = self.vtable();
        // SAFETY: CLAP's order, undoing only the steps that succeeded (a
        // processor, which stops processing, cannot outlive its instance);
        // destroy is allowed on any plugin the factory created.
        unsafe {
            if let (true, Some(d)) = (self.active, p.deactivate) {
                d(self.plugin);
            }
            if let Some(destroy) = p.destroy {
                destroy(self.plugin);
            }
        }
        let _ = (&self.host, &self.data, &self.entry);
    }
}

/// The audio side of an [`Instance`]: one block at a time, on the audio
/// thread.
pub struct Processor<'a> {
    inst: &'a Instance,
    events: Box<Events>,
    /// One buffer per output channel of every output port.
    buffers: Vec<Vec<f32>>,
    steady: i64,
    started: bool,
}

impl Processor<'_> {
    /// Renders `frames` frames (at most the `max_block` it was loaded
    /// with) with `events`; the first output port's first two channels go
    /// to `l` and `r` (a mono port to both). The first call starts
    /// processing on the calling thread; silence while it refuses.
    #[allow(unsafe_code)]
    pub fn process(&mut self, frames: usize, events: &[RawEvent], l: &mut [f32], r: &mut [f32]) {
        let inst = self.inst;
        let plugin = inst.plugin;
        let block = self.buffers.first().map_or(0, Vec::len);
        let frames = frames.min(block).min(l.len()).min(r.len());
        if !self.started {
            inst.data
                .set_audio_thread(Some(std::thread::current().id()));
            // SAFETY: an audio-thread call on our activated plugin.
            self.started = inst
                .vtable()
                .start_processing
                .is_some_and(|s| unsafe { s(plugin) });
            if !self.started {
                l.iter_mut().take(frames).for_each(|o| *o = 0.0);
                r.iter_mut().take(frames).for_each(|o| *o = 0.0);
                return;
            }
        }
        self.events.list.clear();
        self.events.list.extend(
            events
                .iter()
                .filter(|e| (e.frame as usize) < frames.max(1))
                .filter_map(to_clap),
        );
        for b in &mut self.buffers {
            b.fill(0.0);
        }
        let mut pointers: Vec<*mut f32> = self.buffers.iter_mut().map(|b| b.as_mut_ptr()).collect();
        let mut outputs = Vec::with_capacity(inst.ports.len());
        let mut at = 0;
        for &c in &inst.ports {
            outputs.push(clap_audio_buffer {
                data32: pointers.as_mut_ptr().wrapping_add(at),
                data64: std::ptr::null_mut(),
                channel_count: c,
                latency: 0,
                constant_mask: 0,
            });
            at += c as usize;
        }
        let input = clap_input_events {
            ctx: (&*self.events as *const Events).cast_mut().cast(),
            size: Some(events_size),
            get: Some(events_get),
        };
        let output = clap_output_events {
            ctx: std::ptr::null_mut(),
            try_push: Some(events_push),
        };
        let process = clap_process {
            steady_time: self.steady,
            frames_count: frames as u32,
            transport: std::ptr::null(),
            audio_inputs: std::ptr::null(),
            audio_outputs: outputs.as_mut_ptr(),
            audio_inputs_count: 0,
            audio_outputs_count: outputs.len() as u32,
            in_events: &input,
            out_events: &output,
        };
        self.steady += frames as i64;
        let status = inst
            .vtable()
            .process
            // SAFETY: every pointer in `process` (buffers, port list, event
            // lists and their context) lives until this call returns, and
            // the buffers hold `frames` floats or more.
            .map_or(CLAP_PROCESS_ERROR, |f| unsafe { f(plugin, &process) });
        let (first, second) = (self.buffers.first(), self.buffers.get(1));
        let second = if inst.ports.first().copied().unwrap_or(0) >= 2 {
            second
        } else {
            first
        };
        for (out, src) in [(l, first), (r, second)] {
            match (status == CLAP_PROCESS_ERROR, src) {
                (false, Some(src)) => {
                    for (o, s) in out.iter_mut().zip(src.iter()).take(frames) {
                        *o = if s.is_finite() { *s } else { 0.0 };
                    }
                }
                _ => out.iter_mut().take(frames).for_each(|o| *o = 0.0),
            }
        }
    }
}

impl Drop for Processor<'_> {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        if self.started
            && let Some(stop) = self.inst.vtable().stop_processing
        {
            // SAFETY: an audio-thread call (the processor's own thread)
            // on a plugin that started processing.
            unsafe { stop(self.inst.plugin) };
        }
        self.inst.data.set_audio_thread(None);
        self.inst
            .processing
            .store(false, std::sync::atomic::Ordering::Release);
    }
}
