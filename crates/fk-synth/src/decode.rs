//! Sample files into memory (spec §4.4): WAV, FLAC and Ogg Vorbis through
//! symphonia, at load time, off the audio thread. Total: any bytes give
//! samples or an error.

use std::io::Cursor;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as MediaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::sf2::riff::{chunks, u32_at};

/// A decoded sample file.
#[derive(Clone, Debug, PartialEq)]
pub struct Decoded {
    pub rate: u32,
    /// 1 or 2; files with more channels keep their first two.
    pub channels: u8,
    /// Interleaved values.
    pub samples: Vec<f32>,
    /// A WAV `smpl` chunk's first loop: (start, end exclusive) in frames.
    pub loop_points: Option<(u32, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    #[error("not a supported audio file")]
    Unsupported,
    #[error("damaged audio data")]
    Corrupt,
    #[error("no audio in the file")]
    Empty,
    #[error("decoded audio larger than the memory left")]
    TooLarge,
}

/// Decodes `bytes` (`ext` is the file extension, a hint). Stops with
/// `TooLarge` once the decoded `f32` values pass `max_bytes`.
pub fn decode_audio(bytes: &[u8], ext: &str, max_bytes: u64) -> Result<Decoded, DecodeError> {
    let loop_points = wav_loop(bytes);
    let source = Box::new(Cursor::new(bytes.to_vec()));
    let mss = MediaSourceStream::new(source, Default::default());
    let mut hint = Hint::new();
    hint.with_extension(&ext.to_ascii_lowercase());
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|_| DecodeError::Unsupported)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or(DecodeError::Unsupported)?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or(DecodeError::Unsupported)?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|_| DecodeError::Unsupported)?;

    let mut samples = Vec::new();
    let mut buf: Vec<f32> = Vec::new();
    let (mut rate, mut channels) = (0u32, 0usize);
    let mut damaged = false;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(_) => {
                damaged = true;
                break;
            }
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(audio) => {
                rate = audio.spec().rate();
                let ch = audio.spec().channels().count().max(1);
                channels = ch.min(2);
                buf.resize(audio.samples_interleaved(), 0.0);
                audio.copy_to_slice_interleaved(&mut buf);
                for frame in buf.chunks(ch) {
                    for x in frame.iter().take(channels) {
                        samples.push(if x.is_finite() { *x } else { 0.0 });
                    }
                }
                if samples.len() as u64 * 4 > max_bytes {
                    return Err(DecodeError::TooLarge);
                }
            }
            Err(MediaError::DecodeError(_)) => damaged = true,
            Err(_) => {
                damaged = true;
                break;
            }
        }
    }
    if samples.is_empty() || rate == 0 {
        return Err(if damaged {
            DecodeError::Corrupt
        } else {
            DecodeError::Empty
        });
    }
    Ok(Decoded {
        rate,
        channels: channels as u8,
        samples,
        loop_points,
    })
}

/// The first loop of a WAV file's `smpl` chunk (its end is inclusive).
fn wav_loop(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(..4) != Some(b"RIFF".as_slice()) || bytes.get(8..12) != Some(b"WAVE".as_slice()) {
        return None;
    }
    let smpl = chunks(bytes.get(12..)?)
        .map_while(Result::ok)
        .find(|c| &c.tag == b"smpl")?;
    if u32_at(smpl.body, 28) == 0 {
        return None;
    }
    let (start, end) = (u32_at(smpl.body, 36 + 8), u32_at(smpl.body, 36 + 12));
    (end >= start).then(|| (start, end.saturating_add(1)))
}
