//! The microphone (Phase 6 design §6.3, R48–R50): the queue its input
//! stream fills, which the render reads one pass behind.

/// What the render reads the microphone from: mono samples at the
/// output's rate.
#[derive(Debug)]
pub struct MicInput {
    pub samples: rtrb::Consumer<f32>,
}

/// An open microphone; dropping it closes the device.
pub trait MicStream: Send {
    /// The device went away.
    fn lost(&self) -> bool;
}

/// The system's audio inputs (cpal in the app, a fake in tests).
pub trait MicDevice: Send {
    /// Opens `device` of `host` at `rate`, pushing its mono signal (the
    /// mean of the first two channels when `mix`) into `queue`; why not,
    /// when it cannot (a rate it cannot record at is refused).
    fn open(
        &mut self,
        host: Option<&str>,
        device: &str,
        rate: u32,
        mix: bool,
        queue: rtrb::Producer<f32>,
    ) -> Result<Box<dyn MicStream>, String>;
}

/// The microphone through cpal.
pub struct CpalMic;

struct CpalMicStream(fk_backends::CpalInput);

impl MicStream for CpalMicStream {
    fn lost(&self) -> bool {
        self.0.lost()
    }
}

impl MicDevice for CpalMic {
    fn open(
        &mut self,
        host: Option<&str>,
        device: &str,
        rate: u32,
        mix: bool,
        queue: rtrb::Producer<f32>,
    ) -> Result<Box<dyn MicStream>, String> {
        fk_backends::CpalBackend::start_input(host, device, rate, mix, queue)
            .map(|s| Box::new(CpalMicStream(s)) as Box<dyn MicStream>)
            .map_err(|e| e.to_string())
    }
}
