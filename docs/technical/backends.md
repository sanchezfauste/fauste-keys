# Audio backends

`fk_backends::AudioCallback::process(out, frames, channels)` fills an
interleaved buffer. `Offline` calls it block by block into memory, with
time advanced by the caller (every engine test runs on it); `Null` calls
it from a thread at the device's pace and discards the sound (the
virtual clock of spec §4.7 is `fk_engine::audio`'s own thread instead). `CpalBackend` plays on a device in two
steps: `plan` settles the rate (the configured one when the device has
it, else its default), the buffer (`audio.buffer_frames` when the device
allows it, else its default), the channels and the sample format, so the
render is built for them; `start` plays the callback. Devices that refuse
`f32` get a scratch buffer, allocated when the stream is built, converted
to `i16`, `i32` or `u16`. Stream errors are counted (`CpalStream::errors`).
The cpal backend asks for real-time priority for its callback thread
(cpal's `realtime` feature); a refusal arrives as a stream error and is
reported by `CpalStream::realtime_denied`. Stream errors are classified:
a vanished device, an invalidated stream or a lost host is a loss, an
xrun is counted, a rerouted default device is neither.
