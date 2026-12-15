//! The host's side of VST3: the objects the helper hands a plugin (the
//! host application, the component handler, streams, the event list and
//! parameter changes of a block, the view's frame and, on Linux, its run
//! loop).
//!
//! The event list and the parameter changes are filled and read on the
//! audio thread only, within their preallocated capacity.

#![allow(non_snake_case)]
// The binding enums are `u32` on Unix and `i32` on Windows: the casts are
// needed on one of them.
#![allow(clippy::unnecessary_cast)]

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(all(unix, not(target_os = "macos")))]
use vst3::Steinberg::Linux::{IEventHandlerTrait, ITimerHandlerTrait};
use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;
use vst3::{Class, ComPtr, ComWrapper};

use crate::clap::WindowNews;

/// `IHostApplication`: the host's name; it makes no objects for plugins.
pub(super) struct Host;

impl Class for Host {
    type Interfaces = (IHostApplication,);
}

#[allow(unsafe_code)]
impl IHostApplicationTrait for Host {
    unsafe fn getName(&self, name: *mut String128) -> tresult {
        if name.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: checked non-null; a 128-unit array the caller owns.
        let name = unsafe { &mut *name };
        let mut n = 0;
        for (d, s) in name.iter_mut().zip("Fauste Keys".encode_utf16()) {
            *d = s as TChar;
            n += 1;
        }
        if let Some(end) = name.get_mut(n) {
            *end = 0;
        }
        kResultOk
    }

    unsafe fn createInstance(
        &self,
        _cid: *mut TUID,
        _iid: *mut TUID,
        obj: *mut *mut c_void,
    ) -> tresult {
        if !obj.is_null() {
            // SAFETY: checked non-null.
            unsafe { *obj = std::ptr::null_mut() };
        }
        kNotImplemented
    }
}

/// `IComponentHandler`: edits made in the plugin's editor, for the
/// processor's next block.
pub(super) struct Handler {
    edits: Arc<Mutex<Vec<(ParamID, f64)>>>,
}

impl Handler {
    pub(super) fn new(edits: Arc<Mutex<Vec<(ParamID, f64)>>>) -> Handler {
        Handler { edits }
    }
}

impl Class for Handler {
    type Interfaces = (IComponentHandler,);
}

#[allow(unsafe_code)]
impl IComponentHandlerTrait for Handler {
    unsafe fn beginEdit(&self, _id: ParamID) -> tresult {
        kResultOk
    }

    unsafe fn performEdit(&self, id: ParamID, value: ParamValue) -> tresult {
        if let Ok(mut e) = self.edits.lock()
            && e.len() < e.capacity()
        {
            e.push((id, value));
        }
        kResultOk
    }

    unsafe fn endEdit(&self, _id: ParamID) -> tresult {
        kResultOk
    }

    unsafe fn restartComponent(&self, _flags: int32) -> tresult {
        kResultOk
    }
}

/// `IBStream` over bytes in memory.
#[derive(Default)]
pub(super) struct MemStream {
    data: RefCell<Vec<u8>>,
    pos: Cell<usize>,
}

impl MemStream {
    pub(super) fn with(bytes: Vec<u8>) -> MemStream {
        MemStream {
            data: RefCell::new(bytes),
            pos: Cell::new(0),
        }
    }

    pub(super) fn rewind(&self) {
        self.pos.set(0);
    }

    pub(super) fn bytes(&self) -> Vec<u8> {
        self.data.borrow().clone()
    }
}

impl Class for MemStream {
    type Interfaces = (IBStream,);
}

#[allow(unsafe_code)]
impl IBStreamTrait for MemStream {
    unsafe fn read(&self, buffer: *mut c_void, n: int32, read: *mut int32) -> tresult {
        let data = self.data.borrow();
        let pos = self.pos.get().min(data.len());
        let n = usize::try_from(n).unwrap_or(0).min(data.len() - pos);
        if n > 0 {
            if buffer.is_null() {
                return kInvalidArgument;
            }
            let src = data.get(pos..pos + n).unwrap_or(&[]);
            // SAFETY: the caller's buffer holds at least the bytes it
            // asked for, and `n` is no more.
            unsafe { std::ptr::copy_nonoverlapping(src.as_ptr(), buffer.cast::<u8>(), n) };
        }
        self.pos.set(pos + n);
        if !read.is_null() {
            // SAFETY: checked non-null.
            unsafe { *read = n as int32 };
        }
        kResultOk
    }

    unsafe fn write(&self, buffer: *mut c_void, n: int32, written: *mut int32) -> tresult {
        let n = usize::try_from(n).unwrap_or(0);
        if n > 0 && buffer.is_null() {
            return kInvalidArgument;
        }
        let mut data = self.data.borrow_mut();
        let pos = self.pos.get();
        if data.len() < pos + n {
            data.resize(pos + n, 0);
        }
        if let Some(dst) = data.get_mut(pos..pos + n) {
            // SAFETY: the caller's buffer holds `n` bytes.
            let src = unsafe { std::slice::from_raw_parts(buffer.cast::<u8>(), n) };
            dst.copy_from_slice(src);
        }
        self.pos.set(pos + n);
        if !written.is_null() {
            // SAFETY: checked non-null.
            unsafe { *written = n as int32 };
        }
        kResultOk
    }

    unsafe fn seek(&self, pos: int64, mode: int32, result: *mut int64) -> tresult {
        let len = self.data.borrow().len() as i64;
        let base = match mode as u32 {
            m if m == IBStream_::IStreamSeekMode_::kIBSeekSet as u32 => 0,
            m if m == IBStream_::IStreamSeekMode_::kIBSeekCur as u32 => self.pos.get() as i64,
            m if m == IBStream_::IStreamSeekMode_::kIBSeekEnd as u32 => len,
            _ => return kInvalidArgument,
        };
        let to = (base + pos).clamp(0, len);
        self.pos.set(to as usize);
        if !result.is_null() {
            // SAFETY: checked non-null.
            unsafe { *result = to };
        }
        kResultOk
    }

    unsafe fn tell(&self, pos: *mut int64) -> tresult {
        if pos.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: checked non-null.
        unsafe { *pos = self.pos.get() as i64 };
        kResultOk
    }
}

/// `IEventList`: a block's notes, within a fixed capacity.
pub(super) struct EventList {
    events: RefCell<Vec<Event>>,
}

impl EventList {
    pub(super) fn with_capacity(n: usize) -> EventList {
        EventList {
            events: RefCell::new(Vec::with_capacity(n)),
        }
    }

    pub(super) fn clear(&self) {
        self.events.borrow_mut().clear();
    }

    /// A note-on (`Some(velocity)`) or note-off.
    #[allow(unsafe_code)]
    pub(super) fn note(&self, offset: i32, ch: u8, key: u8, velocity: Option<f32>) {
        let mut list = self.events.borrow_mut();
        if list.len() == list.capacity() {
            return;
        }
        // SAFETY: plain data; zero is a valid value of every field.
        let mut e: Event = unsafe { std::mem::zeroed() };
        e.sampleOffset = offset;
        match velocity {
            Some(v) => {
                e.r#type = Event_::EventTypes_::kNoteOnEvent as u16;
                e.__field0.noteOn = NoteOnEvent {
                    channel: i16::from(ch),
                    pitch: i16::from(key),
                    tuning: 0.0,
                    velocity: v,
                    length: 0,
                    noteId: -1,
                };
            }
            None => {
                e.r#type = Event_::EventTypes_::kNoteOffEvent as u16;
                e.__field0.noteOff = NoteOffEvent {
                    channel: i16::from(ch),
                    pitch: i16::from(key),
                    velocity: 0.0,
                    noteId: -1,
                    tuning: 0.0,
                };
            }
        }
        list.push(e);
    }
}

impl Class for EventList {
    type Interfaces = (IEventList,);
}

#[allow(unsafe_code)]
impl IEventListTrait for EventList {
    unsafe fn getEventCount(&self) -> int32 {
        self.events.borrow().len() as int32
    }

    unsafe fn getEvent(&self, index: int32, e: *mut Event) -> tresult {
        let list = self.events.borrow();
        match (
            usize::try_from(index).ok().and_then(|i| list.get(i)),
            e.is_null(),
        ) {
            (Some(ev), false) => {
                // SAFETY: checked non-null; the caller owns the event.
                unsafe { *e = *ev };
                kResultOk
            }
            _ => kInvalidArgument,
        }
    }

    unsafe fn addEvent(&self, _e: *mut Event) -> tresult {
        kResultFalse
    }
}

/// `IParamValueQueue`: one parameter's points in a block.
pub(super) struct ParamQueue {
    id: Cell<ParamID>,
    points: RefCell<Vec<(i32, f64)>>,
}

impl Class for ParamQueue {
    type Interfaces = (IParamValueQueue,);
}

#[allow(unsafe_code)]
impl IParamValueQueueTrait for ParamQueue {
    unsafe fn getParameterId(&self) -> ParamID {
        self.id.get()
    }

    unsafe fn getPointCount(&self) -> int32 {
        self.points.borrow().len() as int32
    }

    unsafe fn getPoint(&self, index: int32, offset: *mut int32, value: *mut f64) -> tresult {
        let points = self.points.borrow();
        let Some((o, v)) = usize::try_from(index).ok().and_then(|i| points.get(i)) else {
            return kInvalidArgument;
        };
        if offset.is_null() || value.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: checked non-null; the caller owns them.
        unsafe {
            *offset = *o;
            *value = *v;
        }
        kResultOk
    }

    unsafe fn addPoint(&self, offset: int32, value: f64, index: *mut int32) -> tresult {
        let mut points = self.points.borrow_mut();
        if points.len() == points.capacity() {
            return kResultFalse;
        }
        points.push((offset, value));
        if !index.is_null() {
            // SAFETY: checked non-null.
            unsafe { *index = points.len() as int32 - 1 };
        }
        kResultOk
    }
}

/// `IParameterChanges`: a block's parameter changes, within a fixed
/// number of parameters and points each.
pub(super) struct ParamChanges {
    queues: Vec<ComWrapper<ParamQueue>>,
    used: Cell<usize>,
}

impl ParamChanges {
    pub(super) fn new(params: usize, points: usize) -> ParamChanges {
        ParamChanges {
            queues: (0..params)
                .map(|_| {
                    ComWrapper::new(ParamQueue {
                        id: Cell::new(0),
                        points: RefCell::new(Vec::with_capacity(points)),
                    })
                })
                .collect(),
            used: Cell::new(0),
        }
    }

    pub(super) fn clear(&self) {
        for q in self.queues.iter().take(self.used.get()) {
            q.points.borrow_mut().clear();
        }
        self.used.set(0);
    }

    /// The queue of `id`, taking a free one for a new parameter.
    fn queue(&self, id: ParamID) -> Option<(usize, &ComWrapper<ParamQueue>)> {
        let used = self.used.get();
        if let Some(found) = self
            .queues
            .iter()
            .take(used)
            .enumerate()
            .find(|(_, q)| q.id.get() == id)
        {
            return Some(found);
        }
        let q = self.queues.get(used)?;
        q.id.set(id);
        self.used.set(used + 1);
        Some((used, q))
    }

    /// A point of `id` at `offset`.
    pub(super) fn add(&self, id: ParamID, offset: i32, value: f64) {
        if let Some((_, q)) = self.queue(id) {
            let mut points = q.points.borrow_mut();
            if points.len() < points.capacity() {
                points.push((offset, value));
            }
        }
    }
}

impl Class for ParamChanges {
    type Interfaces = (IParameterChanges,);
}

#[allow(unsafe_code)]
impl IParameterChangesTrait for ParamChanges {
    unsafe fn getParameterCount(&self) -> int32 {
        self.used.get() as int32
    }

    unsafe fn getParameterData(&self, index: int32) -> *mut IParamValueQueue {
        usize::try_from(index)
            .ok()
            .filter(|i| *i < self.used.get())
            .and_then(|i| self.queues.get(i))
            .and_then(|q| q.as_com_ref::<IParamValueQueue>())
            .map_or(std::ptr::null_mut(), |r| r.as_ptr())
    }

    unsafe fn addParameterData(
        &self,
        id: *const ParamID,
        index: *mut int32,
    ) -> *mut IParamValueQueue {
        if id.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: checked non-null.
        let id = unsafe { *id };
        let Some((i, q)) = self.queue(id) else {
            return std::ptr::null_mut();
        };
        if !index.is_null() {
            // SAFETY: checked non-null.
            unsafe { *index = i as int32 };
        }
        q.as_com_ref::<IParamValueQueue>()
            .map_or(std::ptr::null_mut(), |r| r.as_ptr())
    }
}

/// What a plugin registered with the run loop: descriptors to watch and
/// timers, served on the main thread by [`RunLoop::run`].
#[derive(Default)]
pub(super) struct RunLoop {
    #[cfg(all(unix, not(target_os = "macos")))]
    fds: Mutex<Vec<(ComPtr<Linux::IEventHandler>, i32)>>,
    #[cfg(all(unix, not(target_os = "macos")))]
    timers: Mutex<Vec<(ComPtr<Linux::ITimerHandler>, Duration, Instant)>>,
}

impl RunLoop {
    /// Serves what is due, waiting up to `wait` for a descriptor.
    #[allow(unsafe_code)]
    pub(super) fn run(&self, wait: Duration) {
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let now = Instant::now();
            let timers: Vec<_> = self
                .timers
                .lock()
                .map(|t| {
                    t.iter()
                        .map(|(h, every, next)| (h.clone(), *every, *next))
                        .collect()
                })
                .unwrap_or_default();
            let next = timers.iter().map(|t| t.2).min();
            let wait = next.map_or(wait, |n| wait.min(n.saturating_duration_since(now)));
            let fds: Vec<_> = self.fds.lock().map(|f| f.clone()).unwrap_or_default();
            if fds.is_empty() {
                std::thread::sleep(wait);
            } else {
                let mut polls: Vec<libc::pollfd> = fds
                    .iter()
                    .map(|(_, fd)| libc::pollfd {
                        fd: *fd,
                        events: libc::POLLIN,
                        revents: 0,
                    })
                    .collect();
                let ms = i32::try_from(wait.as_millis()).unwrap_or(i32::MAX);
                // SAFETY: `polls` is a live array of its length.
                let n = unsafe { libc::poll(polls.as_mut_ptr(), polls.len() as libc::nfds_t, ms) };
                if n > 0 {
                    for ((h, fd), p) in fds.iter().zip(&polls) {
                        if p.revents != 0 {
                            // SAFETY: a live handler the plugin registered.
                            unsafe { h.onFDIsSet(*fd) };
                        }
                    }
                }
            }
            let now = Instant::now();
            for (h, _, next) in &timers {
                if now >= *next {
                    // SAFETY: a live handler the plugin registered.
                    unsafe { h.onTimer() };
                }
            }
            if let Ok(mut t) = self.timers.lock() {
                for (_, every, next) in t.iter_mut() {
                    if now >= *next {
                        *next = now + *every;
                    }
                }
            }
        }
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        std::thread::sleep(wait);
    }

    /// Lets go of every handler (the plugin is going).
    pub(super) fn clear(&self) {
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if let Ok(mut f) = self.fds.lock() {
                f.clear();
            }
            if let Ok(mut t) = self.timers.lock() {
                t.clear();
            }
        }
    }
}

/// `IPlugFrame` (and `IRunLoop` on Linux): resizes the view asks for.
pub(super) struct Frame {
    news: Arc<Mutex<Vec<WindowNews>>>,
    #[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
    run_loop: Arc<RunLoop>,
    view: ComPtr<IPlugView>,
}

impl Frame {
    pub(super) fn new(
        news: Arc<Mutex<Vec<WindowNews>>>,
        run_loop: Arc<RunLoop>,
        view: ComPtr<IPlugView>,
    ) -> Frame {
        Frame {
            news,
            run_loop,
            view,
        }
    }
}

impl Class for Frame {
    #[cfg(all(unix, not(target_os = "macos")))]
    type Interfaces = (IPlugFrame, Linux::IRunLoop);
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    type Interfaces = (IPlugFrame,);
}

#[allow(unsafe_code)]
impl IPlugFrameTrait for Frame {
    unsafe fn resizeView(&self, _view: *mut IPlugView, rect: *mut ViewRect) -> tresult {
        if rect.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: checked non-null; the plugin's for the call.
        let r = unsafe { &mut *rect };
        let (w, h) = (
            u32::try_from(r.right - r.left).unwrap_or(0),
            u32::try_from(r.bottom - r.top).unwrap_or(0),
        );
        if let Ok(mut n) = self.news.lock() {
            n.push(WindowNews::Resize(w, h));
        }
        // SAFETY: the frame's own live view.
        unsafe { self.view.onSize(r) };
        kResultOk
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
#[allow(unsafe_code)]
impl Linux::IRunLoopTrait for Frame {
    unsafe fn registerEventHandler(
        &self,
        handler: *mut Linux::IEventHandler,
        fd: Linux::FileDescriptor,
    ) -> tresult {
        // SAFETY: a handler the plugin passes, kept with a reference.
        let Some(h) = (unsafe { vst3::ComRef::from_raw(handler) }) else {
            return kInvalidArgument;
        };
        if let Ok(mut f) = self.run_loop.fds.lock() {
            f.push((h.to_com_ptr(), fd));
        }
        kResultOk
    }

    unsafe fn unregisterEventHandler(&self, handler: *mut Linux::IEventHandler) -> tresult {
        if let Ok(mut f) = self.run_loop.fds.lock() {
            f.retain(|(h, _)| h.as_ptr() != handler);
        }
        kResultOk
    }

    unsafe fn registerTimer(
        &self,
        handler: *mut Linux::ITimerHandler,
        ms: Linux::TimerInterval,
    ) -> tresult {
        // SAFETY: as in `registerEventHandler`.
        let Some(h) = (unsafe { vst3::ComRef::from_raw(handler) }) else {
            return kInvalidArgument;
        };
        let every = Duration::from_millis(ms.max(1));
        if let Ok(mut t) = self.run_loop.timers.lock() {
            t.push((h.to_com_ptr(), every, Instant::now() + every));
        }
        kResultOk
    }

    unsafe fn unregisterTimer(&self, handler: *mut Linux::ITimerHandler) -> tresult {
        if let Ok(mut t) = self.run_loop.timers.lock() {
            t.retain(|(h, _, _)| h.as_ptr() != handler);
        }
        kResultOk
    }
}
