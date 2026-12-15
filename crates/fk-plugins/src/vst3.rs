//! A VST3 plugin seen from the host process (Phase 7 design §7.1): the
//! module of a `.vst3` bundle, its factory, and one instrument run on two
//! threads with the same surface as [`crate::clap`]: the main thread owns
//! the [`Instance`] (state, view, run loop) and the audio thread a
//! [`Processor`] borrowed from it.
//!
//! A plugin whose component is also its controller and one with a
//! separate controller class are both taken; the two are connected
//! through their connection points. Notes go to the first event bus;
//! controllers, pitch bend and channel pressure become parameter changes
//! through the controller's MIDI mapping. The first output bus's first
//! two channels are heard.

// The binding enums are `u32` on Unix and `i32` on Windows: the casts are
// needed on one of them.
#![allow(clippy::unnecessary_cast)]

mod com;
mod module;

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;
use vst3::{ComPtr, ComWrapper, Interface};

use crate::clap::{PluginError, PluginInfo, WindowKind, WindowNews, WindowParent};
use crate::link::RawEvent;
use com::{EventList, Frame, Handler, Host, MemStream, ParamChanges, RunLoop};
use module::Module;

fn err(s: impl Into<String>) -> PluginError {
    PluginError(s.into())
}

/// Whether `path` is a VST3 plugin: it, or a folder it lies in, ends in
/// `.vst3`.
pub fn is_vst3(path: &Path) -> bool {
    path.ancestors().any(|p| {
        p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("vst3"))
    })
}

/// A class id in its written order: on Windows the bytes are laid out as
/// a COM GUID (its first three fields little-endian), elsewhere as
/// written. The same swap turns either way, so an id saved on one system
/// names the same class on another.
fn canonical(id: &TUID) -> TUID {
    let mut out = *id;
    if cfg!(windows) {
        for (lo, hi) in [(0usize, 4usize), (4, 6), (6, 8)] {
            if let Some(field) = out.get_mut(lo..hi) {
                field.reverse();
            }
        }
    }
    out
}

/// A class id as 32 upper-case hex digits, in its written order.
fn hex(id: &TUID) -> String {
    canonical(id)
        .iter()
        .map(|b| format!("{:02X}", *b as u8))
        .collect()
}

fn parse_id(id: &str) -> Option<TUID> {
    if id.len() != 32 || !id.is_ascii() {
        return None;
    }
    let mut out: TUID = [0; 16];
    for (i, slot) in out.iter_mut().enumerate() {
        let pair = id.get(2 * i..2 * i + 2)?;
        *slot = u8::from_str_radix(pair, 16).ok()? as std::ffi::c_char;
    }
    Some(canonical(&out))
}

/// A C string in a fixed array, up to its first zero.
fn text(chars: &[std::ffi::c_char]) -> String {
    let bytes: Vec<u8> = chars
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| *c as u8)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

const AUDIO_MODULE: &str = "Audio Module Class";

/// One class of a module, as its factory describes it.
struct ClassInfo {
    cid: TUID,
    name: String,
    vendor: String,
    instrument: bool,
}

#[allow(unsafe_code)]
fn classes(factory: &ComPtr<IPluginFactory>) -> Vec<ClassInfo> {
    // SAFETY: plain calls on a live factory with structs of ours.
    unsafe {
        let mut f: PFactoryInfo = std::mem::zeroed();
        let vendor = if factory.getFactoryInfo(&mut f) == kResultOk {
            text(&f.vendor)
        } else {
            String::new()
        };
        let f2 = factory.cast::<IPluginFactory2>();
        let mut out = Vec::new();
        for i in 0..factory.countClasses() {
            if let Some(f2) = &f2 {
                let mut c: PClassInfo2 = std::mem::zeroed();
                if f2.getClassInfo2(i, &mut c) != kResultOk || text(&c.category) != AUDIO_MODULE {
                    continue;
                }
                let own = text(&c.vendor);
                out.push(ClassInfo {
                    cid: c.cid,
                    name: text(&c.name),
                    vendor: if own.is_empty() { vendor.clone() } else { own },
                    instrument: text(&c.subCategories)
                        .split('|')
                        .any(|s| s.eq_ignore_ascii_case("Instrument")),
                });
            } else {
                let mut c: PClassInfo = std::mem::zeroed();
                if factory.getClassInfo(i, &mut c) != kResultOk || text(&c.category) != AUDIO_MODULE
                {
                    continue;
                }
                // Without sub-categories it cannot say it is an instrument.
                out.push(ClassInfo {
                    cid: c.cid,
                    name: text(&c.name),
                    vendor: vendor.clone(),
                    instrument: false,
                });
            }
        }
        out
    }
}

/// The audio classes of the plugin at `path` (a `.vst3` bundle, or a
/// single-file module).
pub fn scan_file(path: &Path) -> Result<Vec<PluginInfo>, PluginError> {
    let module = Module::open(path)?;
    Ok(classes(module.factory())
        .into_iter()
        .map(|c| PluginInfo {
            id: hex(&c.cid),
            name: c.name,
            vendor: c.vendor,
            instrument: c.instrument,
        })
        .collect())
}

/// The window type this system embeds plugin views with.
fn platform_type() -> FIDString {
    if cfg!(windows) {
        kPlatformTypeHWND
    } else if cfg!(target_os = "macos") {
        kPlatformTypeNSView
    } else {
        kPlatformTypeX11EmbedWindowID
    }
}

/// An open view and the frame it was given.
struct View {
    view: ComPtr<IPlugView>,
    frame: ComWrapper<Frame>,
    attached: bool,
}

/// One loaded and active instrument. Its `&self` methods are main-thread
/// calls: call them only on the thread that loaded it.
pub struct Instance {
    name: String,
    max_block: u32,
    rate: f64,
    /// Channels per output and per input audio bus.
    outs: Vec<i32>,
    ins: Vec<i32>,
    /// Notes have somewhere to go.
    events: bool,
    /// Per channel, the parameter each MIDI controller (0–127, 128
    /// channel pressure, 129 pitch bend) is mapped to.
    mapping: Vec<[Option<ParamID>; 130]>,
    /// Parameter edits from the plugin's editor, for the processor.
    edits: Arc<Mutex<Vec<(ParamID, f64)>>>,
    news: Arc<Mutex<Vec<WindowNews>>>,
    run_loop: Arc<RunLoop>,
    view: Mutex<Option<View>>,
    processing: AtomicBool,
    active: bool,
    connected: Option<(ComPtr<IConnectionPoint>, ComPtr<IConnectionPoint>)>,
    /// A controller of its own class, initialised and terminated apart.
    separate: bool,
    controller: Option<ComPtr<IEditController>>,
    processor: ComPtr<IAudioProcessor>,
    component: ComPtr<IComponent>,
    handler: ComWrapper<Handler>,
    // Kept alive for the plugin, which holds it as its context.
    _host: ComWrapper<Host>,
    // Released last: every object above comes from the module.
    module: Option<Module>,
}

// SAFETY: as for the CLAP `Instance`: `&self` methods that call the
// plugin are main-thread calls, made on the loading thread only;
// `Processor` makes the audio-thread calls, one at a time. The shared
// host data is behind mutexes and atomics.
#[allow(unsafe_code)]
unsafe impl Sync for Instance {}
// SAFETY: see above; the helper hands the instance to no other thread.
#[allow(unsafe_code)]
unsafe impl Send for Instance {}

impl Instance {
    /// Loads class `id` (32 hex digits) of the plugin at `path`, set up
    /// for `rate` and blocks of at most `max_block` frames, and makes it
    /// active. Processing starts with a [`Processor`].
    #[allow(unsafe_code)]
    pub fn load(path: &Path, id: &str, rate: f64, max_block: u32) -> Result<Instance, PluginError> {
        let cid = parse_id(id).ok_or_else(|| err(format!("not a class id: {id}")))?;
        let module = Module::open(path)?;
        let factory = module.factory();
        let name = classes(factory)
            .into_iter()
            .find(|c| c.cid == cid)
            .map(|c| c.name)
            .ok_or_else(|| err("no such class in the plugin"))?;
        let host = ComWrapper::new(Host);
        let edits = Arc::new(Mutex::new(Vec::with_capacity(1024)));
        let handler = ComWrapper::new(Handler::new(Arc::clone(&edits)));
        let host_unknown = host
            .as_com_ref::<FUnknown>()
            .map_or(std::ptr::null_mut(), |r| r.as_ptr());

        // SAFETY: the factory is live; the ids are 16-byte arrays.
        let component = unsafe {
            let mut obj = std::ptr::null_mut();
            factory.createInstance(cid.as_ptr(), IComponent::IID.as_ptr().cast(), &mut obj);
            ComPtr::<IComponent>::from_raw(obj.cast())
        }
        .ok_or_else(|| err("the plugin made no component"))?;
        // SAFETY: a live component and our live host.
        if unsafe { component.initialize(host_unknown) } != kResultOk {
            return Err(err("the component did not initialise"));
        }
        let Some(processor) = component.cast::<IAudioProcessor>() else {
            // SAFETY: undoing the `initialize` above.
            unsafe { component.terminate() };
            return Err(err("the component cannot process audio"));
        };
        let mut inst = Instance {
            name,
            max_block: max_block.max(1),
            rate,
            outs: Vec::new(),
            ins: Vec::new(),
            events: false,
            mapping: Vec::new(),
            edits,
            news: Arc::new(Mutex::new(Vec::new())),
            run_loop: Arc::new(RunLoop::default()),
            view: Mutex::new(None),
            processing: AtomicBool::new(false),
            active: false,
            connected: None,
            separate: false,
            controller: None,
            processor,
            component,
            handler,
            _host: host,
            module: None,
        };
        inst.module = Some(module);
        inst.open_controller(host_unknown);
        inst.set_up()?;
        Ok(inst)
    }

    /// The controller: the component itself, or its own class, connected
    /// to the component and told its state.
    #[allow(unsafe_code)]
    fn open_controller(&mut self, host: *mut FUnknown) {
        if let Some(c) = self.component.cast::<IEditController>() {
            self.controller = Some(c);
        } else if let Some(factory) = self.module.as_ref().map(Module::factory) {
            let mut cid: TUID = [0; 16];
            // SAFETY: live objects; `cid` is ours.
            let controller = unsafe {
                if self.component.getControllerClassId(&mut cid) != kResultOk {
                    None
                } else {
                    let mut obj = std::ptr::null_mut();
                    factory.createInstance(
                        cid.as_ptr(),
                        IEditController::IID.as_ptr().cast(),
                        &mut obj,
                    );
                    ComPtr::<IEditController>::from_raw(obj.cast())
                }
            };
            // SAFETY: a live controller and our live host.
            if let Some(c) = controller
                && unsafe { c.initialize(host) } == kResultOk
            {
                self.separate = true;
                if let (Some(a), Some(b)) = (
                    self.component.cast::<IConnectionPoint>(),
                    c.cast::<IConnectionPoint>(),
                ) {
                    // SAFETY: both live; each keeps the other until
                    // `disconnect`.
                    unsafe {
                        a.connect(b.as_ptr());
                        b.connect(a.as_ptr());
                    }
                    self.connected = Some((a, b));
                }
                self.controller = Some(c);
            }
        }
        let Some(c) = &self.controller else {
            return;
        };
        let handler = self
            .handler
            .as_com_ref::<IComponentHandler>()
            .map_or(std::ptr::null_mut(), |r| r.as_ptr());
        // SAFETY: live objects; the handler outlives the controller.
        unsafe {
            c.setComponentHandler(handler);
        }
        if self.separate {
            let s = ComWrapper::new(MemStream::default());
            if let Some(stream) = s.as_com_ref::<IBStream>() {
                // SAFETY: live objects and our live stream.
                unsafe {
                    if self.component.getState(stream.as_ptr()) == kResultOk {
                        s.rewind();
                        c.setComponentState(stream.as_ptr());
                    }
                }
            }
        }
        if let Some(m) = c.cast::<IMidiMapping>() {
            for ch in 0..16i16 {
                let mut row = [None; 130];
                for (n, slot) in row.iter_mut().enumerate() {
                    let mut id: ParamID = 0;
                    // SAFETY: a live mapping; `id` is ours.
                    if unsafe { m.getMidiControllerAssignment(0, ch, n as CtrlNumber, &mut id) }
                        == kResultOk
                    {
                        *slot = Some(id);
                    }
                }
                self.mapping.push(row);
            }
        }
    }

    /// Buses, sample size and processing set-up, then active.
    #[allow(unsafe_code)]
    fn set_up(&mut self) -> Result<(), PluginError> {
        let c = &self.component;
        let p = &self.processor;
        // SAFETY: plain calls on live objects with values of ours.
        unsafe {
            let audio = MediaTypes_::kAudio as MediaType;
            let event = MediaTypes_::kEvent as MediaType;
            let (input, output) = (
                BusDirections_::kInput as BusDirection,
                BusDirections_::kOutput as BusDirection,
            );
            let n_out = c.getBusCount(audio, output).max(0);
            let n_in = c.getBusCount(audio, input).max(0);
            let mut outs: Vec<SpeakerArrangement> = (0..n_out)
                .map(|i| {
                    let mut a = SpeakerArr::kStereo;
                    if i > 0 {
                        p.getBusArrangement(output, i, &mut a);
                    }
                    a
                })
                .collect();
            let mut ins: Vec<SpeakerArrangement> = (0..n_in)
                .map(|i| {
                    let mut a = 0;
                    p.getBusArrangement(input, i, &mut a);
                    a
                })
                .collect();
            // A plugin that refuses stereo keeps its own arrangement.
            p.setBusArrangements(ins.as_mut_ptr(), n_in, outs.as_mut_ptr(), n_out);
            let channels = |dir, n: i32| -> Vec<i32> {
                (0..n)
                    .map(|i| {
                        let mut info: BusInfo = std::mem::zeroed();
                        if c.getBusInfo(audio, dir, i, &mut info) == kResultOk {
                            info.channelCount.max(0)
                        } else {
                            0
                        }
                    })
                    .collect()
            };
            self.outs = channels(output, n_out);
            self.ins = channels(input, n_in);
            for i in 0..n_out {
                c.activateBus(audio, output, i, u8::from(i == 0));
            }
            for i in 0..n_in {
                c.activateBus(audio, input, i, 0);
            }
            let n_events = c.getBusCount(event, input);
            self.events = n_events > 0;
            for i in 0..n_events {
                c.activateBus(event, input, i, u8::from(i == 0));
            }
            if p.canProcessSampleSize(SymbolicSampleSizes_::kSample32 as i32) != kResultOk {
                return Err(err("the plugin does not process 32-bit samples"));
            }
            let mut setup = ProcessSetup {
                processMode: ProcessModes_::kRealtime as i32,
                symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
                maxSamplesPerBlock: self.max_block as i32,
                sampleRate: self.rate,
            };
            if p.setupProcessing(&mut setup) != kResultOk {
                return Err(err("the plugin refused the sample rate or block size"));
            }
            if c.setActive(1) != kResultOk {
                return Err(err("the plugin did not activate"));
            }
        }
        self.active = true;
        Ok(())
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The audio side, one at a time: `None` while another exists.
    pub fn processor(&self) -> Option<Processor<'_>> {
        if self.processing.swap(true, Ordering::AcqRel) {
            return None;
        }
        Some(Processor::new(self))
    }

    /// Runs the plugin's main-thread work (its run loop's descriptors and
    /// timers on Linux) for up to `wait`.
    pub fn tick(&self, wait: Duration) {
        self.run_loop.run(wait);
    }

    /// The plugin has an editor that fits in a window of this system's
    /// type.
    pub fn can_embed(&self) -> bool {
        self.make_view().is_some()
    }

    #[allow(unsafe_code)]
    fn make_view(&self) -> Option<ComPtr<IPlugView>> {
        let c = self.controller.as_ref()?;
        // SAFETY: a live controller; the name is a C string.
        let view = unsafe { ComPtr::from_raw(c.createView(c"editor".as_ptr())) }?;
        // SAFETY: a live view; the type is a C string.
        (unsafe { view.isPlatformTypeSupported(platform_type()) } == kResultTrue).then_some(view)
    }

    /// Makes the plugin's view, to be put in a window of the size it
    /// gives (`scale` is the screen's; views size themselves in pixels).
    #[allow(unsafe_code)]
    pub fn create_window(&self, _scale: f64) -> Result<WindowKind, PluginError> {
        let mut slot = self.view.lock().map_err(|_| err("window lock"))?;
        if slot.is_some() {
            return Err(err("the window is open"));
        }
        let view = self
            .make_view()
            .ok_or_else(|| err("the plugin has no editor"))?;
        let frame = ComWrapper::new(Frame::new(
            Arc::clone(&self.news),
            Arc::clone(&self.run_loop),
            view.clone(),
        ));
        let mut rect = ViewRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: live objects; the frame outlives the view (`close`).
        let resizable = unsafe {
            if let Some(f) = frame.as_com_ref::<IPlugFrame>() {
                view.setFrame(f.as_ptr());
            }
            view.getSize(&mut rect);
            view.canResize() == kResultTrue
        };
        let width = u32::try_from(rect.right - rect.left).unwrap_or(0).max(1);
        let height = u32::try_from(rect.bottom - rect.top).unwrap_or(0).max(1);
        *slot = Some(View {
            view,
            frame,
            attached: false,
        });
        Ok(WindowKind::Embedded {
            width,
            height,
            resizable,
        })
    }

    /// Puts the view made by [`Instance::create_window`] into `parent`.
    #[allow(unsafe_code)]
    pub fn attach_window(&self, parent: WindowParent) -> Result<(), PluginError> {
        let mut slot = self.view.lock().map_err(|_| err("window lock"))?;
        let v = slot.as_mut().ok_or_else(|| err("no view"))?;
        let handle: *mut c_void = match parent {
            WindowParent::X11(id) => id as usize as *mut c_void,
            WindowParent::Win32(hwnd) => hwnd as *mut c_void,
            WindowParent::Cocoa(view) => view,
        };
        // SAFETY: a live view and the native handle of a live window.
        if unsafe { v.view.attached(handle, platform_type()) } != kResultOk {
            return Err(err("the plugin's view did not attach"));
        }
        v.attached = true;
        Ok(())
    }

    /// The window was resized to `width` × `height`: the size the view
    /// takes, which may differ.
    #[allow(unsafe_code)]
    pub fn window_resized(&self, width: u32, height: u32) -> Option<(u32, u32)> {
        let slot = self.view.lock().ok()?;
        let v = slot.as_ref()?;
        let mut rect = ViewRect {
            left: 0,
            top: 0,
            right: i32::try_from(width).ok()?,
            bottom: i32::try_from(height).ok()?,
        };
        v.frame.size_view(&mut rect);
        Some((
            u32::try_from(rect.right - rect.left).ok()?,
            u32::try_from(rect.bottom - rect.top).ok()?,
        ))
    }

    /// Removes and releases the view.
    #[allow(unsafe_code)]
    pub fn close_window(&self) {
        let Ok(mut slot) = self.view.lock() else {
            return;
        };
        if let Some(v) = slot.take() {
            // SAFETY: a live view, removed before its frame goes.
            unsafe {
                if v.attached {
                    v.view.removed();
                }
                v.view.setFrame(std::ptr::null_mut());
            }
            drop(v.frame);
        }
    }

    pub fn window_open(&self) -> bool {
        self.view.lock().is_ok_and(|v| v.is_some())
    }

    pub fn take_window_news(&self) -> Vec<WindowNews> {
        self.news
            .lock()
            .map(|mut n| std::mem::take(&mut *n))
            .unwrap_or_default()
    }

    /// The component's and the controller's state in one container:
    /// `FKV3`, then each part as a little-endian length and its bytes.
    #[allow(unsafe_code)]
    pub fn save_state(&self) -> Option<Vec<u8>> {
        let comp = ComWrapper::new(MemStream::default());
        let ctrl = ComWrapper::new(MemStream::default());
        let (cs, ks) = (
            comp.as_com_ref::<IBStream>()?,
            ctrl.as_com_ref::<IBStream>()?,
        );
        // SAFETY: live objects and our live streams.
        unsafe {
            if self.component.getState(cs.as_ptr()) != kResultOk {
                return None;
            }
            if let Some(c) = &self.controller
                && c.getState(ks.as_ptr()) != kResultOk
            {
                // A part written halfway is no state.
                ctrl.clear();
            }
        }
        let (a, b) = (comp.bytes(), ctrl.bytes());
        let mut out = Vec::with_capacity(12 + a.len() + b.len());
        out.extend_from_slice(b"FKV3");
        for part in [&a, &b] {
            out.extend_from_slice(&u32::try_from(part.len()).ok()?.to_le_bytes());
            out.extend_from_slice(part);
        }
        Some(out)
    }

    /// Restores what [`Instance::save_state`] gave; `false` for bytes it
    /// did not make or a component that refuses them.
    #[allow(unsafe_code)]
    pub fn load_state(&self, bytes: &[u8]) -> bool {
        let Some(rest) = bytes.strip_prefix(b"FKV3") else {
            return false;
        };
        let take = |b: &[u8]| -> Option<(Vec<u8>, usize)> {
            let len = u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize;
            Some((b.get(4..4 + len)?.to_vec(), 4 + len))
        };
        let Some((a, used)) = take(rest) else {
            return false;
        };
        let Some((b, _)) = rest.get(used..).and_then(take) else {
            return false;
        };
        let comp = ComWrapper::new(MemStream::with(a));
        let ctrl = ComWrapper::new(MemStream::with(b));
        let (Some(cs), Some(ks)) = (comp.as_com_ref::<IBStream>(), ctrl.as_com_ref::<IBStream>())
        else {
            return false;
        };
        // SAFETY: live objects and our live streams.
        unsafe {
            if self.component.setState(cs.as_ptr()) != kResultOk {
                return false;
            }
            if let Some(c) = &self.controller {
                comp.rewind();
                c.setComponentState(cs.as_ptr());
                if !ctrl.is_empty() {
                    c.setState(ks.as_ptr());
                }
            }
        }
        true
    }
}

impl Drop for Instance {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        self.close_window();
        // SAFETY: the plugin's life cycle undone in order on live objects.
        unsafe {
            if self.active {
                self.component.setActive(0);
            }
            if let Some((a, b)) = self.connected.take() {
                a.disconnect(b.as_ptr());
                b.disconnect(a.as_ptr());
            }
            if let Some(c) = self.controller.take() {
                c.setComponentHandler(std::ptr::null_mut());
                if self.separate {
                    c.terminate();
                }
            }
            self.component.terminate();
        }
        self.run_loop.clear();
    }
}

/// The audio side of an [`Instance`]: its buffers, events and parameter
/// changes are allocated here, once.
pub struct Processor<'a> {
    inst: &'a Instance,
    events: ComWrapper<EventList>,
    params: ComWrapper<ParamChanges>,
    /// One buffer per channel of each output bus, then of each input bus.
    outs: Vec<Vec<Vec<f32>>>,
    ins: Vec<Vec<Vec<f32>>>,
    out_ptrs: Vec<Vec<*mut f32>>,
    in_ptrs: Vec<Vec<*mut f32>>,
    out_buses: Vec<AudioBusBuffers>,
    in_buses: Vec<AudioBusBuffers>,
    context: Box<ProcessContext>,
    edits: Vec<(ParamID, f64)>,
}

/// Events and parameter changes a block may carry.
const MAX_EVENTS: usize = 1024;
const MAX_PARAMS: usize = 64;
const MAX_POINTS: usize = 64;

impl<'a> Processor<'a> {
    #[allow(unsafe_code)]
    fn new(inst: &'a Instance) -> Processor<'a> {
        let block = inst.max_block as usize;
        let buffers = |chans: &[i32]| -> Vec<Vec<Vec<f32>>> {
            chans
                .iter()
                .map(|n| vec![vec![0.0; block]; usize::try_from(*n).unwrap_or(0)])
                .collect()
        };
        let mut p = Processor {
            inst,
            events: ComWrapper::new(EventList::with_capacity(MAX_EVENTS)),
            params: ComWrapper::new(ParamChanges::new(MAX_PARAMS, MAX_POINTS)),
            outs: buffers(&inst.outs),
            ins: buffers(&inst.ins),
            out_ptrs: Vec::new(),
            in_ptrs: Vec::new(),
            out_buses: Vec::new(),
            in_buses: Vec::new(),
            // SAFETY: plain data; zero is a valid value of every field.
            context: Box::new(unsafe { std::mem::zeroed() }),
            edits: Vec::with_capacity(1024),
        };
        p.out_ptrs = p
            .outs
            .iter_mut()
            .map(|bus| bus.iter_mut().map(|c| c.as_mut_ptr()).collect())
            .collect();
        p.in_ptrs = p
            .ins
            .iter_mut()
            .map(|bus| bus.iter_mut().map(|c| c.as_mut_ptr()).collect())
            .collect();
        let bus = |ptrs: &mut Vec<*mut f32>| AudioBusBuffers {
            numChannels: i32::try_from(ptrs.len()).unwrap_or(0),
            silenceFlags: 0,
            __field0: AudioBusBuffers__type0 {
                channelBuffers32: ptrs.as_mut_ptr(),
            },
        };
        p.out_buses = p.out_ptrs.iter_mut().map(bus).collect();
        p.in_buses = p.in_ptrs.iter_mut().map(bus).collect();
        p.context.sampleRate = inst.rate;
        p.context.state = ProcessContext_::StatesAndFlags_::kTempoValid as u32
            | ProcessContext_::StatesAndFlags_::kTimeSigValid as u32;
        p.context.tempo = 120.0;
        p.context.timeSigNumerator = 4;
        p.context.timeSigDenominator = 4;
        // SAFETY: a live processor, on the audio thread.
        unsafe {
            inst.processor.setProcessing(1);
        }
        p
    }

    /// The parameter a controller is mapped to on `ch`.
    fn mapped(&self, ch: u8, ctrl: usize) -> Option<ParamID> {
        self.inst
            .mapping
            .get(usize::from(ch))
            .and_then(|row| row.get(ctrl))
            .copied()
            .flatten()
    }

    /// Runs one block of `frames` with `events`, into `l` and `r`.
    #[allow(unsafe_code)]
    pub fn process(&mut self, frames: usize, events: &[RawEvent], l: &mut [f32], r: &mut [f32]) {
        let frames = frames
            .min(self.inst.max_block as usize)
            .min(l.len())
            .min(r.len());
        self.events.clear();
        self.params.clear();
        if let Ok(mut e) = self.inst.edits.try_lock() {
            self.edits.extend(e.drain(..));
        }
        for (id, v) in self.edits.drain(..) {
            self.params.add(id, 0, v);
        }
        for e in events {
            let [status, d1, d2] = e.bytes;
            let ch = status & 0x0F;
            let offset = i32::try_from(e.frame).unwrap_or(0);
            match status & 0xF0 {
                0x90 if d2 > 0 && self.inst.events => {
                    self.events
                        .note(offset, ch, d1, Some(f32::from(d2) / 127.0));
                }
                0x80 | 0x90 if self.inst.events => self.events.note(offset, ch, d1, None),
                0xB0 => {
                    if let Some(id) = self.mapped(ch, usize::from(d1)) {
                        self.params.add(id, offset, f64::from(d2) / 127.0);
                    }
                }
                0xD0 => {
                    if let Some(id) = self.mapped(ch, 128) {
                        self.params.add(id, offset, f64::from(d1) / 127.0);
                    }
                }
                0xE0 => {
                    if let Some(id) = self.mapped(ch, 129) {
                        let v = u16::from(d1) | (u16::from(d2) << 7);
                        self.params.add(id, offset, f64::from(v) / 16383.0);
                    }
                }
                _ => {}
            }
        }
        for bus in &mut self.outs {
            for c in bus {
                if let Some(s) = c.get_mut(..frames) {
                    s.fill(0.0);
                }
            }
        }
        let mut data = ProcessData {
            processMode: ProcessModes_::kRealtime as i32,
            symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
            numSamples: i32::try_from(frames).unwrap_or(0),
            numInputs: i32::try_from(self.in_buses.len()).unwrap_or(0),
            numOutputs: i32::try_from(self.out_buses.len()).unwrap_or(0),
            inputs: self.in_buses.as_mut_ptr(),
            outputs: self.out_buses.as_mut_ptr(),
            inputParameterChanges: self
                .params
                .as_com_ref::<IParameterChanges>()
                .map_or(std::ptr::null_mut(), |r| r.as_ptr()),
            outputParameterChanges: std::ptr::null_mut(),
            inputEvents: self
                .events
                .as_com_ref::<IEventList>()
                .map_or(std::ptr::null_mut(), |r| r.as_ptr()),
            outputEvents: std::ptr::null_mut(),
            processContext: &mut *self.context,
        };
        // SAFETY: every pointer in `data` points at buffers and objects
        // of this processor, alive for the call, sized for `frames`.
        unsafe {
            self.inst.processor.process(&mut data);
        }
        self.context.projectTimeSamples += i64::try_from(frames).unwrap_or(0);
        self.context.continousTimeSamples = self.context.projectTimeSamples;
        let main = self.outs.first();
        let left = main.and_then(|b| b.first());
        let right = main.and_then(|b| b.get(1)).or(left);
        for (dst, src) in [(l, left), (r, right)] {
            if let Some(d) = dst.get_mut(..frames) {
                match src.and_then(|s| s.get(..frames)) {
                    Some(s) => d.copy_from_slice(s),
                    None => d.fill(0.0),
                }
            }
        }
    }
}

impl Drop for Processor<'_> {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: a live processor, on the audio thread that processed.
        unsafe {
            self.inst.processor.setProcessing(0);
        }
        self.inst.processing.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_ids_are_written_in_the_same_order_on_every_system() {
        let id = vst3::uid(0x46414B45, 0x54455354, 0x53494E45, 0x56535433);
        assert_eq!(hex(&id), "46414B455445535453494E4556535433");
        assert_eq!(parse_id("46414B455445535453494E4556535433"), Some(id));
    }
}
