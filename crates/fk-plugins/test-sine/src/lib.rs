//! Test Sine: the CLAP instrument the `fk-plugins` and `fk-engine` tests
//! load. One sine voice per key at `velocity · 0.5`, a stereo output,
//! and a state of one byte (a gain step). Three keys misbehave on
//! purpose: key 1 makes the next `process` sleep 50 ms (a missed
//! deadline), key 2 aborts the process (a crash), key 3 hangs it for good;
//! key 4 makes its next state answer take a second.
//! It aborts when `process` runs on the host's main thread. Its window is
//! floating only and imaginary: twenty timer ticks after it is shown, it
//! sets the gain step to 42 (as a player would) and tells the host it
//! closed.
//!
//! Two unlisted variants: `fauste-keys.test-sine-strict` refuses to
//! activate and aborts on a call out of CLAP's life-cycle order;
//! `fauste-keys.test-sine-plain` has no window.
//!
//! Part of `fk-plugins`' `unsafe` exception (CLAUDE.md rule 6): a CLAP
//! plugin is a C ABI.

mod vst3;

use std::cell::UnsafeCell;
use std::f64::consts::TAU;
use std::ffi::{CStr, c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use clap_sys::entry::clap_plugin_entry;
use clap_sys::events::{
    CLAP_EVENT_MIDI, CLAP_EVENT_NOTE_OFF, CLAP_EVENT_NOTE_ON, clap_event_header, clap_event_midi,
    clap_event_note,
};
use clap_sys::ext::gui::{CLAP_EXT_GUI, clap_host_gui, clap_plugin_gui, clap_window};
use clap_sys::ext::state::{CLAP_EXT_STATE, clap_plugin_state};
use clap_sys::ext::thread_check::{CLAP_EXT_THREAD_CHECK, clap_host_thread_check};
use clap_sys::ext::timer_support::{
    CLAP_EXT_TIMER_SUPPORT, clap_host_timer_support, clap_plugin_timer_support,
};
use clap_sys::factory::plugin_factory::{CLAP_PLUGIN_FACTORY_ID, clap_plugin_factory};
use clap_sys::host::clap_host;
use clap_sys::id::clap_id;
use clap_sys::plugin::{clap_plugin, clap_plugin_descriptor};
use clap_sys::process::{CLAP_PROCESS_CONTINUE, clap_process, clap_process_status};
use clap_sys::stream::{clap_istream, clap_ostream};
use clap_sys::version::CLAP_VERSION;

const ID: &CStr = c"fauste-keys.test-sine";
/// Not listed by the factory; see the crate docs.
const STRICT_ID: &CStr = c"fauste-keys.test-sine-strict";
const PLAIN_ID: &CStr = c"fauste-keys.test-sine-plain";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Normal,
    Strict,
    Plain,
}

struct Descriptor(clap_plugin_descriptor);
// SAFETY-free marker: the descriptor only points at static strings.
#[allow(unsafe_code)]
// SAFETY: every pointer in the descriptor points at a `'static` C string
// or array that is never written.
unsafe impl Sync for Descriptor {}

struct Features([*const c_char; 2]);
#[allow(unsafe_code)]
// SAFETY: as for `Descriptor`: static, read-only pointers.
unsafe impl Sync for Features {}

static FEATURES: Features = Features([c"instrument".as_ptr(), std::ptr::null()]);

static DESCRIPTOR: Descriptor = Descriptor(clap_plugin_descriptor {
    clap_version: CLAP_VERSION,
    id: ID.as_ptr(),
    name: c"Test Sine".as_ptr(),
    vendor: c"Fauste Keys tests".as_ptr(),
    url: c"".as_ptr(),
    manual_url: c"".as_ptr(),
    support_url: c"".as_ptr(),
    version: c"1.0.0".as_ptr(),
    description: c"A sine per key, for tests".as_ptr(),
    features: FEATURES.0.as_ptr(),
});

/// The plugin's own data, behind `clap_plugin::plugin_data`. The host
/// calls it from two threads: `audio` is only touched by `activate` and
/// `process` (never at the same time, CLAP), `gui` only on the main
/// thread, and `gain_step` from both.
struct Sine {
    plugin: clap_plugin,
    host: *const clap_host,
    kind: Kind,
    gain_step: AtomicU8,
    slow_save: AtomicBool,
    audio: UnsafeCell<Audio>,
    gui: UnsafeCell<Gui>,
}

struct Audio {
    rate: f64,
    /// Phase per key; `None` when the key is silent.
    voices: [Option<(f64, f64)>; 128],
    sleep: bool,
}

#[derive(Default)]
struct Gui {
    timer: Option<clap_id>,
    shown: bool,
    ticks: u32,
}

#[allow(unsafe_code)]
mod abi {
    use super::*;

    /// The `Sine` behind a `clap_plugin`.
    ///
    /// # Safety
    /// `p` must be a plugin made by `create_plugin` and not destroyed.
    unsafe fn sine<'a>(p: *const clap_plugin) -> &'a Sine {
        // SAFETY: `plugin_data` is the `Box<Sine>` leaked in
        // `create_plugin`, alive until `destroy`.
        unsafe { &*((*p).plugin_data.cast::<Sine>()) }
    }

    /// The audio-side data.
    ///
    /// # Safety
    /// Only from `activate` or `process`, which CLAP never runs at once.
    #[allow(clippy::mut_from_ref)] // an `UnsafeCell`, see the safety rule
    unsafe fn audio(s: &Sine) -> &mut Audio {
        // SAFETY: see above: one caller at a time.
        unsafe { &mut *s.audio.get() }
    }

    /// The window-side data.
    ///
    /// # Safety
    /// Only from main-thread functions (one at a time).
    #[allow(clippy::mut_from_ref)] // an `UnsafeCell`, see the safety rule
    unsafe fn gui(s: &Sine) -> &mut Gui {
        // SAFETY: see above.
        unsafe { &mut *s.gui.get() }
    }

    /// A host extension, if the host has it.
    fn host_ext<T>(s: &Sine, id: &CStr) -> Option<&'static T> {
        // SAFETY: the host outlives the plugin; `get_extension` returns
        // null or a struct of the type CLAP gives `id`, living as long.
        unsafe {
            let host = &*s.host;
            let ext = (host.get_extension?)(s.host, id.as_ptr()).cast::<T>();
            (!ext.is_null()).then(|| &*ext)
        }
    }

    fn on_main_thread(s: &Sine) -> bool {
        host_ext::<clap_host_thread_check>(s, CLAP_EXT_THREAD_CHECK)
            .and_then(|t| t.is_main_thread)
            // SAFETY: a host function with its own host.
            .is_some_and(|f| unsafe { f(s.host) })
    }

    unsafe extern "C" fn init(_p: *const clap_plugin) -> bool {
        true
    }

    unsafe extern "C" fn destroy(p: *const clap_plugin) {
        // SAFETY: `plugin_data` came from `Box::into_raw` and is freed once.
        unsafe { drop(Box::from_raw((*p).plugin_data.cast::<Sine>())) }
    }

    unsafe extern "C" fn activate(p: *const clap_plugin, rate: f64, _min: u32, _max: u32) -> bool {
        // SAFETY: see `sine` and `audio`.
        let s = unsafe { sine(p) };
        unsafe { audio(s) }.rate = rate;
        s.kind != Kind::Strict
    }

    unsafe extern "C" fn nothing(_p: *const clap_plugin) {}

    unsafe extern "C" fn undo(p: *const clap_plugin) {
        // SAFETY: see `sine`. The strict variant never activates, so a
        // deactivate or stop_processing is out of order.
        if unsafe { sine(p) }.kind == Kind::Strict {
            std::process::abort();
        }
    }

    unsafe extern "C" fn start(_p: *const clap_plugin) -> bool {
        true
    }

    fn note(sine: &Sine, s: &mut Audio, key: i16, velocity: Option<f64>) {
        let Ok(k) = usize::try_from(key) else {
            return;
        };
        match velocity {
            Some(_) if k == 2 => std::process::abort(),
            Some(_) if k == 1 => s.sleep = true,
            Some(_) if k == 4 => sine.slow_save.store(true, Ordering::Relaxed),
            Some(_) if k == 3 => loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
            },
            Some(v) => {
                if let Some(slot) = s.voices.get_mut(k) {
                    *slot = Some((0.0, v));
                }
            }
            None => {
                if let Some(slot) = s.voices.get_mut(k) {
                    *slot = None;
                }
            }
        }
    }

    unsafe extern "C" fn process(
        p: *const clap_plugin,
        pr: *const clap_process,
    ) -> clap_process_status {
        // SAFETY: see `sine`; `pr` is valid for the call (CLAP).
        let (sine, pr) = unsafe { (sine(p), &*pr) };
        if on_main_thread(sine) {
            std::process::abort();
        }
        // SAFETY: in `process`; see `audio`.
        let s = unsafe { audio(sine) };
        // SAFETY: the input event list is valid for the call.
        let events = unsafe { &*pr.in_events };
        let n = events.size.map_or(0, |f| unsafe { f(events) });
        for i in 0..n {
            let Some(get) = events.get else { break };
            // SAFETY: index < size, and the header begins a full event of
            // its `type_`.
            let h: *const clap_event_header = unsafe { get(events, i) };
            if h.is_null() {
                continue;
            }
            match unsafe { (*h).type_ } {
                CLAP_EVENT_NOTE_ON => {
                    let e = unsafe { &*h.cast::<clap_event_note>() };
                    note(sine, s, e.key, Some(e.velocity));
                }
                CLAP_EVENT_NOTE_OFF => {
                    let e = unsafe { &*h.cast::<clap_event_note>() };
                    note(sine, s, e.key, None);
                }
                CLAP_EVENT_MIDI => {
                    let e = unsafe { &*h.cast::<clap_event_midi>() };
                    let [status, key, vel] = e.data;
                    match status & 0xF0 {
                        0x90 if vel > 0 => {
                            note(sine, s, i16::from(key), Some(f64::from(vel) / 127.0))
                        }
                        0x80 | 0x90 => note(sine, s, i16::from(key), None),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        if std::mem::take(&mut s.sleep) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let frames = pr.frames_count as usize;
        if pr.audio_outputs_count == 0 || pr.audio_outputs.is_null() {
            return CLAP_PROCESS_CONTINUE;
        }
        // SAFETY: at least one output buffer; its `data32` holds
        // `channel_count` pointers to `frames_count` floats each.
        let out = unsafe { &*pr.audio_outputs };
        let channels = out.channel_count as usize;
        let gain = 0.5 * 0.9f64.powi(i32::from(sine.gain_step.load(Ordering::Relaxed)));
        let rate = if s.rate > 0.0 { s.rate } else { 48_000.0 };
        for f in 0..frames {
            let mut x = 0.0;
            for (key, v) in s.voices.iter_mut().enumerate() {
                if let Some((phase, vel)) = v {
                    x += phase.sin() * *vel * gain;
                    let hz = 440.0 * 2f64.powf((key as f64 - 69.0) / 12.0);
                    *phase = (*phase + TAU * hz / rate) % TAU;
                }
            }
            for c in 0..channels {
                // SAFETY: `c < channel_count` and `f < frames_count`.
                unsafe { *(*out.data32.add(c)).add(f) = x as f32 };
            }
        }
        CLAP_PROCESS_CONTINUE
    }

    unsafe extern "C" fn save(p: *const clap_plugin, stream: *const clap_ostream) -> bool {
        // SAFETY: see `sine`; the stream is valid for the call.
        let (s, stream) = unsafe { (sine(p), &*stream) };
        if s.slow_save.swap(false, Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        let byte = [s.gain_step.load(Ordering::Relaxed)];
        stream
            .write
            .is_some_and(|w| unsafe { w(stream, byte.as_ptr().cast(), 1) } == 1)
    }

    unsafe extern "C" fn load(p: *const clap_plugin, stream: *const clap_istream) -> bool {
        // SAFETY: see `save`.
        let (s, stream) = unsafe { (sine(p), &*stream) };
        let mut byte = [0u8];
        let ok = stream
            .read
            .is_some_and(|r| unsafe { r(stream, byte.as_mut_ptr().cast(), 1) } == 1);
        if ok {
            s.gain_step.store(byte[0], Ordering::Relaxed);
        }
        ok
    }

    static STATE: clap_plugin_state = clap_plugin_state {
        save: Some(save),
        load: Some(load),
    };

    unsafe extern "C" fn floating_only(
        _p: *const clap_plugin,
        _api: *const c_char,
        floating: bool,
    ) -> bool {
        floating
    }

    unsafe extern "C" fn no_api(
        _p: *const clap_plugin,
        _api: *mut *const c_char,
        _floating: *mut bool,
    ) -> bool {
        false
    }

    unsafe extern "C" fn gui_create(
        p: *const clap_plugin,
        _api: *const c_char,
        floating: bool,
    ) -> bool {
        // SAFETY: main thread; see `sine` and `gui`.
        let s = unsafe { sine(p) };
        if !floating {
            return false;
        }
        let Some(register) = host_ext::<clap_host_timer_support>(s, CLAP_EXT_TIMER_SUPPORT)
            .and_then(|t| t.register_timer)
        else {
            return false;
        };
        let mut id: clap_id = 0;
        // SAFETY: a host function with its own host and an out pointer.
        if !unsafe { register(s.host, 10, &mut id) } {
            return false;
        }
        *unsafe { gui(s) } = Gui {
            timer: Some(id),
            ..Gui::default()
        };
        true
    }

    unsafe extern "C" fn gui_destroy(p: *const clap_plugin) {
        // SAFETY: main thread; see `sine` and `gui`.
        let s = unsafe { sine(p) };
        let g = unsafe { gui(s) };
        if let (Some(id), Some(unregister)) = (
            g.timer.take(),
            host_ext::<clap_host_timer_support>(s, CLAP_EXT_TIMER_SUPPORT)
                .and_then(|t| t.unregister_timer),
        ) {
            // SAFETY: a host function with its own host.
            unsafe { unregister(s.host, id) };
        }
        g.shown = false;
    }

    unsafe extern "C" fn gui_no(_p: *const clap_plugin) -> bool {
        false
    }

    unsafe extern "C" fn gui_scale(_p: *const clap_plugin, _scale: f64) -> bool {
        false
    }

    unsafe extern "C" fn gui_size(_p: *const clap_plugin, _w: *mut u32, _h: *mut u32) -> bool {
        false
    }

    unsafe extern "C" fn gui_hints(
        _p: *const clap_plugin,
        _h: *mut clap_sys::ext::gui::clap_gui_resize_hints,
    ) -> bool {
        false
    }

    unsafe extern "C" fn gui_set_size(_p: *const clap_plugin, _w: u32, _h: u32) -> bool {
        false
    }

    unsafe extern "C" fn gui_window(_p: *const clap_plugin, _w: *const clap_window) -> bool {
        false
    }

    unsafe extern "C" fn gui_title(_p: *const clap_plugin, _t: *const c_char) {}

    unsafe extern "C" fn gui_show(p: *const clap_plugin) -> bool {
        // SAFETY: main thread; see `sine` and `gui`.
        let g = unsafe { gui(sine(p)) };
        g.shown = true;
        g.ticks = 0;
        true
    }

    unsafe extern "C" fn gui_hide(p: *const clap_plugin) -> bool {
        // SAFETY: main thread; see `sine` and `gui`.
        unsafe { gui(sine(p)) }.shown = false;
        true
    }

    static GUI: clap_plugin_gui = clap_plugin_gui {
        is_api_supported: Some(floating_only),
        get_preferred_api: Some(no_api),
        create: Some(gui_create),
        destroy: Some(gui_destroy),
        set_scale: Some(gui_scale),
        get_size: Some(gui_size),
        can_resize: Some(gui_no),
        get_resize_hints: Some(gui_hints),
        adjust_size: Some(gui_size),
        set_size: Some(gui_set_size),
        set_parent: Some(gui_window),
        set_transient: Some(gui_window),
        suggest_title: Some(gui_title),
        show: Some(gui_show),
        hide: Some(gui_hide),
    };

    unsafe extern "C" fn on_timer(p: *const clap_plugin, _id: clap_id) {
        // SAFETY: main thread; see `sine` and `gui`.
        let s = unsafe { sine(p) };
        let g = unsafe { gui(s) };
        if !g.shown {
            return;
        }
        g.ticks += 1;
        if g.ticks < 20 {
            return;
        }
        g.shown = false;
        s.gain_step.store(42, Ordering::Relaxed);
        if let Some(closed) = host_ext::<clap_host_gui>(s, CLAP_EXT_GUI).and_then(|h| h.closed) {
            // SAFETY: a host function with its own host, on the main thread.
            unsafe { closed(s.host, false) };
        }
    }

    static TIMER: clap_plugin_timer_support = clap_plugin_timer_support {
        on_timer: Some(on_timer),
    };

    unsafe extern "C" fn get_extension(p: *const clap_plugin, id: *const c_char) -> *const c_void {
        // SAFETY: the host passes a C string; see `sine`.
        let (id, s) = unsafe { (CStr::from_ptr(id), sine(p)) };
        let windowed = s.kind == Kind::Normal;
        if id == CLAP_EXT_STATE {
            (&raw const STATE).cast()
        } else if id == CLAP_EXT_GUI && windowed {
            (&raw const GUI).cast()
        } else if id == CLAP_EXT_TIMER_SUPPORT && windowed {
            (&raw const TIMER).cast()
        } else {
            std::ptr::null()
        }
    }

    unsafe extern "C" fn count(_f: *const clap_plugin_factory) -> u32 {
        1
    }

    unsafe extern "C" fn descriptor(
        _f: *const clap_plugin_factory,
        index: u32,
    ) -> *const clap_plugin_descriptor {
        if index == 0 {
            &DESCRIPTOR.0
        } else {
            std::ptr::null()
        }
    }

    unsafe extern "C" fn create_plugin(
        _f: *const clap_plugin_factory,
        host: *const clap_host,
        id: *const c_char,
    ) -> *const clap_plugin {
        // SAFETY: the host passes a C string.
        if id.is_null() {
            return std::ptr::null();
        }
        // SAFETY: a non-null C string from the host.
        let id = unsafe { CStr::from_ptr(id) };
        let kind = if id == ID {
            Kind::Normal
        } else if id == STRICT_ID {
            Kind::Strict
        } else if id == PLAIN_ID {
            Kind::Plain
        } else {
            return std::ptr::null();
        };
        let sine = Box::into_raw(Box::new(Sine {
            plugin: clap_plugin {
                desc: &DESCRIPTOR.0,
                plugin_data: std::ptr::null_mut(),
                init: Some(init),
                destroy: Some(destroy),
                activate: Some(activate),
                deactivate: Some(undo),
                start_processing: Some(start),
                stop_processing: Some(undo),
                reset: Some(nothing),
                process: Some(process),
                get_extension: Some(get_extension),
                on_main_thread: Some(nothing),
            },
            host,
            kind,
            gain_step: AtomicU8::new(0),
            slow_save: AtomicBool::new(false),
            audio: UnsafeCell::new(Audio {
                rate: 48_000.0,
                voices: [None; 128],
                sleep: false,
            }),
            gui: UnsafeCell::new(Gui::default()),
        }));
        // SAFETY: `sine` was just allocated; the plugin struct lives inside
        // it, so its address is stable until `destroy`.
        unsafe {
            (*sine).plugin.plugin_data = sine.cast();
            &(*sine).plugin
        }
    }

    pub(super) static FACTORY: clap_plugin_factory = clap_plugin_factory {
        get_plugin_count: Some(count),
        get_plugin_descriptor: Some(descriptor),
        create_plugin: Some(create_plugin),
    };

    pub(super) unsafe extern "C" fn entry_init(_path: *const c_char) -> bool {
        true
    }

    pub(super) unsafe extern "C" fn entry_deinit() {}

    pub(super) unsafe extern "C" fn get_factory(id: *const c_char) -> *const c_void {
        // SAFETY: the host passes a C string.
        if !id.is_null() && unsafe { CStr::from_ptr(id) } == CLAP_PLUGIN_FACTORY_ID {
            (&raw const FACTORY).cast()
        } else {
            std::ptr::null()
        }
    }
}

/// The CLAP entry point.
#[allow(unsafe_code, non_upper_case_globals)]
// SAFETY: `clap_entry` is the symbol name CLAP hosts look up; no other
// symbol of the library has it.
#[unsafe(no_mangle)]
pub static clap_entry: clap_plugin_entry = clap_plugin_entry {
    clap_version: CLAP_VERSION,
    init: Some(abi::entry_init),
    deinit: Some(abi::entry_deinit),
    get_factory: Some(abi::get_factory),
};
