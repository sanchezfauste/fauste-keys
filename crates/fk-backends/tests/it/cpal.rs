use std::f32::consts::TAU;
use std::time::Duration;

use fk_backends::{AudioCallback, BackendError, CpalBackend};
use fk_model::config::AudioConfig;

#[test]
fn listing_never_panics() {
    let hosts = CpalBackend::hosts();
    for h in &hosts {
        let _ = CpalBackend::output_devices(Some(h));
    }
    let _ = CpalBackend::output_devices(None);
}

#[test]
fn unknown_host_or_device_is_an_error() {
    assert!(matches!(
        CpalBackend::output_devices(Some("no such host")),
        Err(BackendError::NoHost(_))
    ));
    let cfg = AudioConfig {
        host: Some("no such host".into()),
        ..AudioConfig::default()
    };
    assert!(matches!(
        CpalBackend::plan(&cfg),
        Err(BackendError::NoHost(_))
    ));
}

#[test]
fn open_on_a_missing_device_fails_cleanly() {
    let cfg = AudioConfig {
        device: Some("no such device \u{1F3B9}".into()),
        ..AudioConfig::default()
    };
    assert!(matches!(
        CpalBackend::plan(&cfg),
        Err(BackendError::NoDevice(_))
    ));
}

struct Sine {
    phase: f32,
    step: f32,
}

impl AudioCallback for Sine {
    fn process(&mut self, out: &mut [f32], frames: usize, channels: usize) {
        for frame in out.chunks_mut(channels.max(1)).take(frames) {
            let x = 0.2 * self.phase.sin();
            self.phase = (self.phase + self.step) % TAU;
            frame.fill(x);
        }
    }
}

#[test]
#[ignore = "needs an audio device; plays a quiet tone for two seconds"]
fn plays_a_sine_on_the_default_device() {
    let plan = CpalBackend::plan(&AudioConfig::default()).unwrap_or_else(|e| panic!("{e}"));
    let step = TAU * 440.0 / plan.sample_rate as f32;
    let stream = CpalBackend::start(&plan, Box::new(Sine { phase: 0.0, step }))
        .unwrap_or_else(|e| panic!("{e}"));
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(stream.errors(), 0);
    stream.stop();
}

#[test]
fn classify_maps_device_and_realtime_errors() {
    use cpal::ErrorKind as K;
    use fk_backends::{ErrorClass, classify};
    assert_eq!(classify(K::DeviceNotAvailable), ErrorClass::Lost);
    assert_eq!(classify(K::StreamInvalidated), ErrorClass::Lost);
    assert_eq!(classify(K::HostUnavailable), ErrorClass::Lost);
    assert_eq!(classify(K::RealtimeDenied), ErrorClass::RealtimeDenied);
    assert_eq!(classify(K::Xrun), ErrorClass::Xrun);
    // The system followed the default device: still playing.
    assert_eq!(classify(K::DeviceChanged), ErrorClass::Other);
    assert_eq!(classify(K::Other), ErrorClass::Other);
}

#[test]
fn the_microphone_takes_a_format_it_can_read() {
    use cpal::SampleFormat::{F32, I16, I32};
    use fk_backends::input_preference;
    // A device with only an unreadable format in mono still records in
    // stereo 16-bit.
    let i16_stereo = input_preference(I16, 2, false);
    assert!(i16_stereo.is_some());
    assert_eq!(input_preference(I32, 1, false), None);
    assert!(input_preference(F32, 2, false) < i16_stereo);
    // Mono first, unless both channels are mixed.
    assert!(input_preference(I16, 1, false) < i16_stereo);
    assert!(input_preference(I16, 2, true) < input_preference(I16, 1, true));
}
