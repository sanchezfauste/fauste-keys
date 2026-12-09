//! Audio output through cpal (ALSA, PulseAudio and PipeWire on Linux,
//! WASAPI on Windows, Core Audio on macOS).
//!
//! Opening is two steps: [`CpalBackend::plan`] settles the rate, buffer,
//! channels and sample format the device accepts, so the caller can build
//! its render for them; [`CpalBackend::start`] then plays the callback.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, Device, FromSample, Host, SampleFormat, SizedSample, StreamConfig,
    SupportedBufferSize,
};
use fk_model::config::AudioConfig;

use crate::AudioCallback;

/// Frames converted per pass when the device does not take `f32`.
const CONVERT_FRAMES: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackendError {
    /// No audio host by this name.
    NoHost(String),
    /// No output device by this name (or none at all).
    NoDevice(String),
    /// The device cannot play what was asked.
    Unsupported(String),
    /// The system refused the stream.
    Stream(String),
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoHost(h) => write!(f, "no audio host named {h:?}"),
            Self::NoDevice(d) => write!(f, "no output device named {d:?}"),
            Self::Unsupported(m) => write!(f, "unsupported output: {m}"),
            Self::Stream(m) => write!(f, "audio stream error: {m}"),
        }
    }
}

impl std::error::Error for BackendError {}

/// What a device will play: decided before the render is built.
#[derive(Debug)]
pub struct StreamPlan {
    pub sample_rate: u32,
    /// The fixed buffer asked for; `None` when the device's default is
    /// used instead.
    pub buffer_frames: Option<u32>,
    pub channels: usize,
    pub sample_format: SampleFormat,
    device: Device,
}

/// What a stream error means for the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorClass {
    /// The device is gone: reopen it.
    Lost,
    /// The callback thread runs at normal priority.
    RealtimeDenied,
    /// A buffer the device played before it was ready.
    Xrun,
    Other,
}

pub fn classify(kind: cpal::ErrorKind) -> ErrorClass {
    use cpal::ErrorKind as K;
    match kind {
        K::DeviceNotAvailable | K::StreamInvalidated | K::HostUnavailable => ErrorClass::Lost,
        K::RealtimeDenied => ErrorClass::RealtimeDenied,
        K::Xrun => ErrorClass::Xrun,
        _ => ErrorClass::Other,
    }
}

/// What the error callback has seen; atomics, so the error callback
/// never locks or logs.
#[derive(Debug, Default)]
struct Health {
    errors: AtomicU64,
    xruns: AtomicU64,
    lost: AtomicBool,
    realtime_denied: AtomicBool,
}

/// A playing stream; dropping it stops the sound.
pub struct CpalStream {
    stream: cpal::Stream,
    health: Arc<Health>,
}

impl CpalStream {
    /// Errors the system reported while playing (counted, never logged
    /// from the audio thread).
    pub fn errors(&self) -> u64 {
        self.health.errors.load(Ordering::Relaxed)
    }

    pub fn xruns(&self) -> u64 {
        self.health.xruns.load(Ordering::Relaxed)
    }

    /// The device went away.
    pub fn lost(&self) -> bool {
        self.health.lost.load(Ordering::Relaxed)
    }

    /// The system refused real-time priority for the callback thread.
    pub fn realtime_denied(&self) -> bool {
        self.health.realtime_denied.load(Ordering::Relaxed)
    }

    pub fn stop(self) {
        let _ = self.stream.pause();
    }
}

pub struct CpalBackend;

impl CpalBackend {
    /// The audio hosts this build can use.
    pub fn hosts() -> Vec<String> {
        cpal::available_hosts()
            .into_iter()
            .map(|h| h.name().to_owned())
            .collect()
    }

    /// The output devices of `host` (the default host when `None`).
    pub fn output_devices(host: Option<&str>) -> Result<Vec<String>, BackendError> {
        let host = find_host(host)?;
        let devices = host
            .output_devices()
            .map_err(|e| BackendError::NoDevice(e.to_string()))?;
        Ok(devices.map(|d| d.to_string()).collect())
    }

    /// Settles what the configured device will play.
    pub fn plan(cfg: &AudioConfig) -> Result<StreamPlan, BackendError> {
        let host = find_host(cfg.host.as_deref())?;
        let device = match &cfg.device {
            Some(name) => host
                .output_devices()
                .map_err(|e| BackendError::NoDevice(e.to_string()))?
                .find(|d| d.to_string() == *name)
                .ok_or_else(|| BackendError::NoDevice(name.clone()))?,
            None => host
                .default_output_device()
                .ok_or_else(|| BackendError::NoDevice(String::new()))?,
        };
        let default = device
            .default_output_config()
            .map_err(|e| BackendError::Unsupported(e.to_string()))?;
        let channels = default.channels();
        // The configured rate when some output configuration has it, else
        // the device's default rate.
        let ranges: Vec<_> = device
            .supported_output_configs()
            .map(Iterator::collect)
            .unwrap_or_default();
        let fits = |r: &cpal::SupportedStreamConfigRange| {
            r.channels() == channels && r.contains_rate(cfg.sample_rate)
        };
        let chosen = ranges
            .iter()
            .filter(|r| fits(r))
            .find(|r| r.sample_format() == SampleFormat::F32)
            .or_else(|| ranges.iter().find(|r| fits(r)));
        let (sample_rate, sample_format, buffer) = match chosen {
            Some(r) => (cfg.sample_rate, r.sample_format(), *r.buffer_size()),
            None => (
                default.sample_rate(),
                default.sample_format(),
                *default.buffer_size(),
            ),
        };
        let buffer_frames = match buffer {
            SupportedBufferSize::Range { min, max } if (min..=max).contains(&cfg.buffer_frames) => {
                Some(cfg.buffer_frames)
            }
            _ => None,
        };
        Ok(StreamPlan {
            sample_rate,
            buffer_frames,
            channels: usize::from(channels),
            sample_format,
            device,
        })
    }

    /// Plays `cb` on the planned device.
    pub fn start(
        plan: &StreamPlan,
        cb: Box<dyn AudioCallback>,
    ) -> Result<CpalStream, BackendError> {
        let config = StreamConfig {
            channels: plan.channels as u16,
            sample_rate: plan.sample_rate,
            buffer_size: plan
                .buffer_frames
                .map_or(BufferSize::Default, BufferSize::Fixed),
        };
        let health = Arc::new(Health::default());
        let stream = match plan.sample_format {
            SampleFormat::F32 => build_f32(&plan.device, &config, cb, &health),
            SampleFormat::I16 => build::<i16>(&plan.device, &config, cb, &health),
            SampleFormat::I32 => build::<i32>(&plan.device, &config, cb, &health),
            SampleFormat::U16 => build::<u16>(&plan.device, &config, cb, &health),
            other => return Err(BackendError::Unsupported(format!("{other:?}"))),
        }?;
        stream
            .play()
            .map_err(|e| BackendError::Stream(e.to_string()))?;
        Ok(CpalStream { stream, health })
    }
}

fn find_host(name: Option<&str>) -> Result<Host, BackendError> {
    let Some(name) = name else {
        return Ok(cpal::default_host());
    };
    let id = cpal::available_hosts()
        .into_iter()
        .find(|h| h.name().eq_ignore_ascii_case(name))
        .ok_or_else(|| BackendError::NoHost(name.to_owned()))?;
    cpal::host_from_id(id).map_err(|e| BackendError::NoHost(format!("{name}: {e}")))
}

fn counter(health: &Arc<Health>) -> impl FnMut(cpal::Error) + Send + 'static {
    let health = Arc::clone(health);
    move |e| {
        health.errors.fetch_add(1, Ordering::Relaxed);
        match classify(e.kind()) {
            ErrorClass::Lost => health.lost.store(true, Ordering::Relaxed),
            ErrorClass::RealtimeDenied => health.realtime_denied.store(true, Ordering::Relaxed),
            ErrorClass::Xrun => {
                health.xruns.fetch_add(1, Ordering::Relaxed);
            }
            ErrorClass::Other => {}
        }
    }
}

fn build_f32(
    device: &Device,
    config: &StreamConfig,
    mut cb: Box<dyn AudioCallback>,
    health: &Arc<Health>,
) -> Result<cpal::Stream, BackendError> {
    let channels = usize::from(config.channels).max(1);
    device
        .build_output_stream::<f32, _, _>(
            *config,
            move |data, _| cb.process(data, data.len() / channels, channels),
            counter(health),
            None,
        )
        .map_err(|e| BackendError::Stream(e.to_string()))
}

/// A device that refuses `f32`: the callback renders into a scratch
/// buffer allocated here, converted pass by pass.
fn build<T>(
    device: &Device,
    config: &StreamConfig,
    mut cb: Box<dyn AudioCallback>,
    health: &Arc<Health>,
) -> Result<cpal::Stream, BackendError>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let channels = usize::from(config.channels).max(1);
    let mut scratch = vec![0.0f32; CONVERT_FRAMES * channels];
    device
        .build_output_stream::<T, _, _>(
            *config,
            move |data: &mut [T], _| {
                for out in data.chunks_mut(scratch.len()) {
                    let n = out.len();
                    let Some(buf) = scratch.get_mut(..n) else {
                        return;
                    };
                    cb.process(buf, n / channels, channels);
                    for (o, x) in out.iter_mut().zip(buf.iter()) {
                        *o = T::from_sample(*x);
                    }
                }
            },
            counter(health),
            None,
        )
        .map_err(|e| BackendError::Stream(e.to_string()))
}
