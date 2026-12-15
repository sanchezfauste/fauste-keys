//! Test Sine's VST3 entry: one instrument class whose component is also
//! its controller. It plays as the CLAP plugin does (a sine per key at
//! `velocity · 0.5`, the same misbehaving keys 1–4, a one-byte state) and
//! has no view.

#![allow(unsafe_code)]
#![allow(non_snake_case)]
// The binding enums are `u32` on Unix and `i32` on Windows: the casts are
// needed on one of them.
#![allow(clippy::unnecessary_cast)]

use std::f64::consts::TAU;
use std::ffi::{c_char, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;
use vst3::{Class, ComRef, ComWrapper};

/// "FAKETESTSINEVST3" as a class id.
const CID: TUID = vst3::uid(0x46414B45, 0x54455354, 0x53494E45, 0x56535433);

fn copy_c(src: &str, dst: &mut [c_char]) {
    let n = src.len().min(dst.len().saturating_sub(1));
    for (d, s) in dst.iter_mut().zip(src.bytes().take(n)) {
        *d = s as c_char;
    }
    if let Some(end) = dst.get_mut(n) {
        *end = 0;
    }
}

fn copy_w(src: &str, dst: &mut [TChar]) {
    let mut n = 0;
    for (d, s) in dst.iter_mut().zip(src.encode_utf16()) {
        *d = s as TChar;
        n += 1;
    }
    let n = n.min(dst.len().saturating_sub(1));
    if let Some(end) = dst.get_mut(n) {
        *end = 0;
    }
}

struct Audio {
    voices: [Option<(f64, f64)>; 128],
    sleep: bool,
}

struct Sine {
    rate: AtomicU64,
    gain_step: AtomicU8,
    slow_save: AtomicBool,
    audio: Mutex<Audio>,
}

impl Sine {
    fn new() -> Sine {
        Sine {
            rate: AtomicU64::new(48_000f64.to_bits()),
            gain_step: AtomicU8::new(0),
            slow_save: AtomicBool::new(false),
            audio: Mutex::new(Audio {
                voices: [None; 128],
                sleep: false,
            }),
        }
    }

    fn note(&self, a: &mut Audio, key: i16, velocity: Option<f64>) {
        let Ok(k) = usize::try_from(key) else {
            return;
        };
        match velocity {
            Some(_) if k == 2 => std::process::abort(),
            Some(_) if k == 1 => a.sleep = true,
            Some(_) if k == 4 => self.slow_save.store(true, Ordering::Relaxed),
            Some(_) if k == 3 => loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
            },
            Some(v) => {
                if let Some(slot) = a.voices.get_mut(k) {
                    *slot = Some((0.0, v));
                }
            }
            None => {
                if let Some(slot) = a.voices.get_mut(k) {
                    *slot = None;
                }
            }
        }
    }
}

impl Class for Sine {
    type Interfaces = (IComponent, IAudioProcessor, IEditController);
}

impl IPluginBaseTrait for Sine {
    unsafe fn initialize(&self, _context: *mut FUnknown) -> tresult {
        kResultOk
    }

    unsafe fn terminate(&self) -> tresult {
        kResultOk
    }
}

fn bus(info: &mut BusInfo, media: MediaTypes, dir: BusDirections, channels: i32, name: &str) {
    info.mediaType = media as MediaType;
    info.direction = dir as BusDirection;
    info.channelCount = channels;
    copy_w(name, &mut info.name);
    info.busType = BusTypes_::kMain as BusType;
    info.flags = BusInfo_::BusFlags_::kDefaultActive as u32;
}

impl IComponentTrait for Sine {
    unsafe fn getControllerClassId(&self, _class_id: *mut TUID) -> tresult {
        // The component is its own controller.
        kResultFalse
    }

    unsafe fn setIoMode(&self, _mode: IoMode) -> tresult {
        kResultOk
    }

    unsafe fn getBusCount(&self, media: MediaType, dir: BusDirection) -> i32 {
        match (media as MediaTypes, dir as BusDirections) {
            (MediaTypes_::kAudio, BusDirections_::kOutput) => 1,
            (MediaTypes_::kEvent, BusDirections_::kInput) => 1,
            _ => 0,
        }
    }

    unsafe fn getBusInfo(
        &self,
        media: MediaType,
        dir: BusDirection,
        index: i32,
        info: *mut BusInfo,
    ) -> tresult {
        if index != 0 || info.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: checked non-null; the host owns it for the call.
        let info = unsafe { &mut *info };
        match (media as MediaTypes, dir as BusDirections) {
            (MediaTypes_::kAudio, BusDirections_::kOutput) => {
                bus(
                    info,
                    MediaTypes_::kAudio,
                    BusDirections_::kOutput,
                    2,
                    "Output",
                );
                kResultOk
            }
            (MediaTypes_::kEvent, BusDirections_::kInput) => {
                bus(
                    info,
                    MediaTypes_::kEvent,
                    BusDirections_::kInput,
                    16,
                    "Notes",
                );
                kResultOk
            }
            _ => kInvalidArgument,
        }
    }

    unsafe fn getRoutingInfo(&self, _i: *mut RoutingInfo, _o: *mut RoutingInfo) -> tresult {
        kNotImplemented
    }

    unsafe fn activateBus(&self, _m: MediaType, _d: BusDirection, _i: i32, _s: TBool) -> tresult {
        kResultOk
    }

    unsafe fn setActive(&self, _state: TBool) -> tresult {
        kResultOk
    }

    unsafe fn setState(&self, state: *mut IBStream) -> tresult {
        // SAFETY: the stream is valid for the call, or null.
        let Some(stream) = (unsafe { ComRef::from_raw(state) }) else {
            return kInvalidArgument;
        };
        let mut byte = 0u8;
        let mut read = 0;
        // SAFETY: one byte into `byte`.
        let r = unsafe { stream.read((&raw mut byte).cast::<c_void>(), 1, &mut read) };
        if r != kResultOk || read != 1 {
            return kResultFalse;
        }
        self.gain_step.store(byte, Ordering::Relaxed);
        kResultOk
    }

    unsafe fn getState(&self, state: *mut IBStream) -> tresult {
        if self.slow_save.swap(false, Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        // SAFETY: as in `setState`.
        let Some(stream) = (unsafe { ComRef::from_raw(state) }) else {
            return kInvalidArgument;
        };
        let mut byte = self.gain_step.load(Ordering::Relaxed);
        let mut written = 0;
        // SAFETY: one byte from `byte`.
        let r = unsafe { stream.write((&raw mut byte).cast::<c_void>(), 1, &mut written) };
        if r == kResultOk && written == 1 {
            kResultOk
        } else {
            kResultFalse
        }
    }
}

impl IAudioProcessorTrait for Sine {
    unsafe fn setBusArrangements(
        &self,
        _inputs: *mut SpeakerArrangement,
        num_ins: i32,
        outputs: *mut SpeakerArrangement,
        num_outs: i32,
    ) -> tresult {
        // SAFETY: `outputs` holds `num_outs` arrangements.
        if num_ins == 0 && num_outs == 1 && unsafe { *outputs } == SpeakerArr::kStereo {
            kResultTrue
        } else {
            kResultFalse
        }
    }

    unsafe fn getBusArrangement(
        &self,
        dir: BusDirection,
        index: i32,
        arr: *mut SpeakerArrangement,
    ) -> tresult {
        if dir as BusDirections == BusDirections_::kOutput && index == 0 && !arr.is_null() {
            // SAFETY: checked non-null.
            unsafe { *arr = SpeakerArr::kStereo };
            kResultOk
        } else {
            kInvalidArgument
        }
    }

    unsafe fn canProcessSampleSize(&self, size: i32) -> tresult {
        if size == SymbolicSampleSizes_::kSample32 as i32 {
            kResultOk
        } else {
            kNotImplemented
        }
    }

    unsafe fn getLatencySamples(&self) -> u32 {
        0
    }

    unsafe fn setupProcessing(&self, setup: *mut ProcessSetup) -> tresult {
        if !setup.is_null() {
            // SAFETY: checked non-null.
            let rate = unsafe { (*setup).sampleRate };
            self.rate.store(rate.to_bits(), Ordering::Relaxed);
        }
        kResultOk
    }

    unsafe fn setProcessing(&self, _state: TBool) -> tresult {
        kResultOk
    }

    unsafe fn process(&self, data: *mut ProcessData) -> tresult {
        if data.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: valid for the call (VST3).
        let data = unsafe { &*data };
        let Ok(mut a) = self.audio.lock() else {
            return kResultFalse;
        };
        // SAFETY: the event list is valid for the call, or null.
        if let Some(events) = unsafe { ComRef::from_raw(data.inputEvents) } {
            // SAFETY: plain calls on a valid list.
            let n = unsafe { events.getEventCount() };
            for i in 0..n {
                // SAFETY: a zeroed event is a valid value to overwrite.
                let mut e: Event = unsafe { std::mem::zeroed() };
                // SAFETY: `i < n`; `e` is ours.
                if unsafe { events.getEvent(i, &mut e) } != kResultOk {
                    continue;
                }
                match u32::from(e.r#type) {
                    t if t == Event_::EventTypes_::kNoteOnEvent as u32 => {
                        // SAFETY: the type says which field is set.
                        let on = unsafe { e.__field0.noteOn };
                        let v = f64::from(on.velocity);
                        self.note(&mut a, on.pitch, Some(v));
                    }
                    t if t == Event_::EventTypes_::kNoteOffEvent as u32 => {
                        // SAFETY: as above.
                        let off = unsafe { e.__field0.noteOff };
                        self.note(&mut a, off.pitch, None);
                    }
                    _ => {}
                }
            }
        }
        if std::mem::take(&mut a.sleep) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let frames = usize::try_from(data.numSamples).unwrap_or(0);
        if data.numOutputs < 1 || data.outputs.is_null() {
            return kResultOk;
        }
        // SAFETY: at least one output bus.
        let out = unsafe { &*data.outputs };
        let channels = usize::try_from(out.numChannels).unwrap_or(0);
        // SAFETY: the union's 32-bit member, as set up for `kSample32`.
        let buffers = unsafe { out.__field0.channelBuffers32 };
        if buffers.is_null() {
            return kResultOk;
        }
        let gain = 0.5 * 0.9f64.powi(i32::from(self.gain_step.load(Ordering::Relaxed)));
        let rate = f64::from_bits(self.rate.load(Ordering::Relaxed)).max(1.0);
        for f in 0..frames {
            let mut x = 0.0;
            for (key, v) in a.voices.iter_mut().enumerate() {
                if let Some((phase, vel)) = v {
                    x += phase.sin() * *vel * gain;
                    let hz = 440.0 * 2f64.powf((key as f64 - 69.0) / 12.0);
                    *phase = (*phase + TAU * hz / rate) % TAU;
                }
            }
            for c in 0..channels {
                // SAFETY: `c < numChannels`, `f < numSamples`.
                unsafe { *(*buffers.add(c)).add(f) = x as f32 };
            }
        }
        kResultOk
    }

    unsafe fn getTailSamples(&self) -> u32 {
        0
    }
}

impl IEditControllerTrait for Sine {
    unsafe fn setComponentState(&self, _state: *mut IBStream) -> tresult {
        kResultOk
    }

    unsafe fn setState(&self, _state: *mut IBStream) -> tresult {
        kResultOk
    }

    unsafe fn getState(&self, _state: *mut IBStream) -> tresult {
        kResultOk
    }

    unsafe fn getParameterCount(&self) -> i32 {
        0
    }

    unsafe fn getParameterInfo(&self, _index: i32, _info: *mut ParameterInfo) -> tresult {
        kInvalidArgument
    }

    unsafe fn getParamStringByValue(
        &self,
        _id: u32,
        _value: f64,
        _string: *mut String128,
    ) -> tresult {
        kInvalidArgument
    }

    unsafe fn getParamValueByString(
        &self,
        _id: u32,
        _string: *mut TChar,
        _value: *mut f64,
    ) -> tresult {
        kInvalidArgument
    }

    unsafe fn normalizedParamToPlain(&self, _id: u32, value: f64) -> f64 {
        value
    }

    unsafe fn plainParamToNormalized(&self, _id: u32, value: f64) -> f64 {
        value
    }

    unsafe fn getParamNormalized(&self, _id: u32) -> f64 {
        0.0
    }

    unsafe fn setParamNormalized(&self, _id: u32, _value: f64) -> tresult {
        kInvalidArgument
    }

    unsafe fn setComponentHandler(&self, _handler: *mut IComponentHandler) -> tresult {
        kResultOk
    }

    unsafe fn createView(&self, _name: *const c_char) -> *mut IPlugView {
        std::ptr::null_mut()
    }
}

struct Factory;

impl Class for Factory {
    type Interfaces = (IPluginFactory, IPluginFactory2);
}

impl IPluginFactoryTrait for Factory {
    unsafe fn getFactoryInfo(&self, info: *mut PFactoryInfo) -> tresult {
        if info.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: checked non-null.
        let info = unsafe { &mut *info };
        copy_c("Fauste Keys tests", &mut info.vendor);
        copy_c("", &mut info.url);
        copy_c("", &mut info.email);
        info.flags = PFactoryInfo_::FactoryFlags_::kUnicode as int32;
        kResultOk
    }

    unsafe fn countClasses(&self) -> i32 {
        1
    }

    unsafe fn getClassInfo(&self, index: i32, info: *mut PClassInfo) -> tresult {
        if index != 0 || info.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: checked non-null.
        let info = unsafe { &mut *info };
        info.cid = CID;
        info.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as int32;
        copy_c("Audio Module Class", &mut info.category);
        copy_c("Test Sine", &mut info.name);
        kResultOk
    }

    unsafe fn createInstance(
        &self,
        cid: FIDString,
        iid: FIDString,
        obj: *mut *mut c_void,
    ) -> tresult {
        if cid.is_null() || obj.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: a class id is 16 bytes.
        if unsafe { *cid.cast::<TUID>() } != CID {
            return kInvalidArgument;
        }
        let Some(instance) = ComWrapper::new(Sine::new()).to_com_ptr::<FUnknown>() else {
            return kResultFalse;
        };
        let ptr = instance.as_ptr();
        // SAFETY: a live object's own `queryInterface`.
        unsafe { ((*(*ptr).vtbl).queryInterface)(ptr, iid.cast::<TUID>().cast_mut(), obj) }
    }
}

impl IPluginFactory2Trait for Factory {
    unsafe fn getClassInfo2(&self, index: i32, info: *mut PClassInfo2) -> tresult {
        if index != 0 || info.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: checked non-null.
        let info = unsafe { &mut *info };
        info.cid = CID;
        info.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as int32;
        copy_c("Audio Module Class", &mut info.category);
        copy_c("Test Sine", &mut info.name);
        info.classFlags = 0;
        copy_c("Instrument|Synth", &mut info.subCategories);
        copy_c("Fauste Keys tests", &mut info.vendor);
        copy_c("1.0.0", &mut info.version);
        copy_c("VST 3.7", &mut info.sdkVersion);
        kResultOk
    }
}

#[cfg(target_os = "windows")]
#[unsafe(no_mangle)]
extern "system" fn InitDll() -> bool {
    true
}

#[cfg(target_os = "windows")]
#[unsafe(no_mangle)]
extern "system" fn ExitDll() -> bool {
    true
}

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
extern "system" fn bundleEntry(_bundle: *mut c_void) -> bool {
    true
}

#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
extern "system" fn bundleExit() -> bool {
    true
}

#[cfg(all(unix, not(target_os = "macos")))]
#[unsafe(no_mangle)]
extern "system" fn ModuleEntry(_handle: *mut c_void) -> bool {
    true
}

#[cfg(all(unix, not(target_os = "macos")))]
#[unsafe(no_mangle)]
extern "system" fn ModuleExit() -> bool {
    true
}

/// The module's factory (a new reference for the host).
#[unsafe(no_mangle)]
extern "system" fn GetPluginFactory() -> *mut IPluginFactory {
    ComWrapper::new(Factory)
        .to_com_ptr::<IPluginFactory>()
        .map_or(std::ptr::null_mut(), |p| p.into_raw())
}
