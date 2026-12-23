//! `symphonia` decoder stage running exclusively on the dedicated decoder worker thread.

use std::io::ErrorKind;
use std::time::Duration;

use symphonia::core::audio::{AudioBufferRef, SampleBuffer, SignalSpec};
use symphonia::core::codecs::{CODEC_TYPE_NULL, Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};

use crate::error::AudioError;
use crate::opus_codec::OpusSymphoniaDecoder;
use crate::source::MediaInput;

/// Stream format metadata reported after probing a track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackFormatInfo {
    pub sample_rate_hz: u32,
    pub channels: u16,
    pub duration_ms: Option<u64>,
}

/// Demuxes, decodes, adapts channel layout, and optionally resamples audio on a worker thread.
pub struct SymphoniaDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    info: TrackFormatInfo,
    sample_buf: Option<SampleBuffer<f32>>,
    adapted_scratch: Vec<f32>,
    resample_pos: f64,
    prev_frame: Vec<f32>,
    has_prev_frame: bool,
}

impl SymphoniaDecoder {
    /// Probes `input`, selects the primary audio track, and initializes its decoder.
    ///
    /// # Errors
    ///
    /// Returns [`AudioError::NoAudioTrack`] or [`AudioError::UnsupportedFormat`] if probing or
    /// codec setup fails.
    pub fn open(input: MediaInput) -> Result<Self, AudioError> {
        let mut hint = Hint::new();
        if let Some(ext) = input.hint_extension.as_deref() {
            hint.with_extension(ext);
        }
        if let Some(mime) = input.hint_mime.as_deref() {
            hint.mime_type(mime);
        }

        let mss = MediaSourceStream::new(
            input.source,
            symphonia::core::io::MediaSourceStreamOptions::default(),
        );
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .map_err(|err| AudioError::UnsupportedFormat(err.to_string()))?;

        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or(AudioError::NoAudioTrack)?;

        let track_id = track.id;
        let params = &track.codec_params;
        let time_base = params.time_base;
        let sample_rate_hz = params.sample_rate.unwrap_or(44_100);
        let channels = params
            .channels
            .and_then(|c| u16::try_from(c.count()).ok())
            .unwrap_or(2);
        let duration_ms = match (params.n_frames, time_base) {
            (Some(frames), Some(tb)) => Some(time_to_ms(tb.calc_time(frames))),
            _ => None,
        };

        let mut codec_registry = symphonia::core::codecs::CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut codec_registry);
        codec_registry.register_all::<OpusSymphoniaDecoder>();

        let decoder = codec_registry
            .make(params, &DecoderOptions::default())
            .map_err(|err| AudioError::UnsupportedFormat(err.to_string()))?;

        Ok(Self {
            format,
            decoder,
            track_id,
            time_base,
            info: TrackFormatInfo {
                sample_rate_hz,
                channels,
                duration_ms,
            },
            sample_buf: None,
            adapted_scratch: Vec::new(),
            resample_pos: 0.0,
            prev_frame: Vec::new(),
            has_prev_frame: false,
        })
    }

    /// Returns probed stream format metadata.
    #[must_use]
    pub const fn info(&self) -> TrackFormatInfo {
        self.info
    }

    /// Seeks accurately to `target_ms`, resets decoder/resampler state, and returns the landed
    /// timestamp in milliseconds.
    ///
    /// # Errors
    ///
    /// Returns [`AudioError::SeekFailed`] if the container cannot seek to the requested position.
    pub fn seek_ms(&mut self, target_ms: u64) -> Result<u64, AudioError> {
        let seeked = self
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Time::from(Duration::from_millis(target_ms)),
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|err| AudioError::SeekFailed(err.to_string()))?;

        self.decoder.reset();
        self.resample_pos = 0.0;
        self.has_prev_frame = false;

        let landed_ms = self
            .time_base
            .map_or(target_ms, |tb| time_to_ms(tb.calc_time(seeked.actual_ts)));
        Ok(landed_ms)
    }

    /// Decodes the next audio packet into interleaved `f32` samples adapted to
    /// `(target_sample_rate_hz, target_channels)`.
    ///
    /// Returns `Ok(false)` on clean EOF.
    ///
    /// # Errors
    ///
    /// Returns [`AudioError::Decode`] on unrecoverable demux or decode errors.
    pub fn decode_next_interleaved(
        &mut self,
        target_sample_rate_hz: u32,
        target_channels: u16,
        out: &mut Vec<f32>,
    ) -> Result<bool, AudioError> {
        out.clear();
        let target_ch = usize::from(target_channels.max(1));

        loop {
            let packet = match self.format.next_packet() {
                Ok(pkt) => pkt,
                Err(SymphoniaError::IoError(err)) if err.kind() == ErrorKind::UnexpectedEof => {
                    return Ok(false);
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(err) => return Err(AudioError::Decode(err.to_string())),
            };

            if packet.track_id() != self.track_id {
                continue;
            }

            let decoded = match self.decoder.decode(&packet) {
                Ok(buf) => buf,
                // Skip isolated corrupt packets so transient stream glitches do not kill playback.
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::IoError(err)) if err.kind() == ErrorKind::UnexpectedEof => {
                    return Ok(false);
                }
                Err(err) => return Err(AudioError::Decode(err.to_string())),
            };

            let spec = *decoded.spec();
            let src_rate = spec.rate;
            let src_ch = spec.channels.count().max(1);
            let frames = decoded.frames();
            if frames == 0 {
                continue;
            }

            copy_into_sample_buf(&mut self.sample_buf, &decoded, spec);
            let Some(sample_buf) = self.sample_buf.as_ref() else {
                continue;
            };
            let interleaved = sample_buf.samples();

            if src_ch == target_ch && src_rate == target_sample_rate_hz {
                out.extend_from_slice(interleaved);
                return Ok(true);
            }

            adapt_channels(interleaved, src_ch, target_ch, &mut self.adapted_scratch);
            if src_rate == target_sample_rate_hz || src_rate == 0 || target_sample_rate_hz == 0 {
                out.extend_from_slice(&self.adapted_scratch);
            } else {
                self.resample_linear(src_rate, target_sample_rate_hz, target_ch, out);
            }
            return Ok(true);
        }
    }

    fn resample_linear(
        &mut self,
        src_rate: u32,
        dst_rate: u32,
        channels: usize,
        out: &mut Vec<f32>,
    ) {
        let src = &self.adapted_scratch;
        let src_frames = src.len() / channels;
        if src_frames == 0 {
            return;
        }

        if self.prev_frame.len() != channels {
            self.prev_frame.resize(channels, 0.0);
            self.has_prev_frame = false;
        }

        let step = f64::from(src_rate) / f64::from(dst_rate);
        let max_pos = f64_from_usize(src_frames);
        let mut pos = self.resample_pos;

        while pos < max_pos {
            let frac = f64_to_f32(pos.fract());
            let base_idx = f64_to_usize(pos.floor());
            let next_idx = (base_idx + 1).min(src_frames - 1);

            for ch in 0..channels {
                let s0 = if base_idx == 0 && self.has_prev_frame && pos < 0.0 {
                    self.prev_frame[ch]
                } else {
                    src[base_idx * channels + ch]
                };
                let s1 = src[next_idx * channels + ch];
                out.push(s0 + (s1 - s0) * frac);
            }
            pos += step;
        }

        self.resample_pos = pos - max_pos;
        let last_start = (src_frames - 1) * channels;
        self.prev_frame
            .copy_from_slice(&src[last_start..last_start + channels]);
        self.has_prev_frame = true;
    }
}

fn copy_into_sample_buf(
    sample_buf: &mut Option<SampleBuffer<f32>>,
    decoded: &AudioBufferRef<'_>,
    spec: SignalSpec,
) {
    let required_frames = u64::try_from(decoded.capacity()).unwrap_or(0);
    let needs_alloc = sample_buf
        .as_ref()
        .is_none_or(|b| b.capacity() < decoded.capacity() * spec.channels.count());

    if needs_alloc {
        *sample_buf = Some(SampleBuffer::<f32>::new(required_frames, spec));
    }
    if let Some(buf) = sample_buf.as_mut() {
        buf.copy_interleaved_ref(decoded.clone());
    }
}

fn adapt_channels(src: &[f32], src_ch: usize, dst_ch: usize, dst: &mut Vec<f32>) {
    dst.clear();
    if src_ch == 0 || dst_ch == 0 {
        return;
    }
    let frames = src.len() / src_ch;
    dst.reserve(frames * dst_ch);

    if src_ch == dst_ch {
        dst.extend_from_slice(src);
        return;
    }

    if src_ch == 1 && dst_ch == 2 {
        for &mono in src {
            dst.push(mono);
            dst.push(mono);
        }
        return;
    }

    if src_ch >= 2 && dst_ch == 1 {
        for frame in src.chunks_exact(src_ch) {
            dst.push(0.5 * (frame[0] + frame[1]));
        }
        return;
    }

    for frame in src.chunks_exact(src_ch) {
        let copy_ch = src_ch.min(dst_ch);
        dst.extend_from_slice(&frame[..copy_ch]);
        for _ in copy_ch..dst_ch {
            dst.push(0.0);
        }
    }
}

fn time_to_ms(time: Time) -> u64 {
    time.seconds
        .saturating_mul(1_000)
        .saturating_add(f64_to_u64((time.frac * 1_000.0).round()))
}

#[allow(clippy::cast_precision_loss)]
const fn f64_from_usize(v: usize) -> f64 {
    v as f64
}

#[allow(clippy::cast_possible_truncation)]
const fn f64_to_f32(v: f64) -> f32 {
    v as f32
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
const fn f64_to_usize(v: f64) -> usize {
    if v <= 0.0 { 0 } else { v as usize }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
const fn f64_to_u64(v: f64) -> u64 {
    if v <= 0.0 { 0 } else { v as u64 }
}

#[cfg(test)]
pub(crate) mod test_utils {
    /// Generates a valid 16-bit PCM stereo WAV sine wave for deterministic tests.
    pub fn make_sine_wav(sample_rate_hz: u32, duration_ms: u32, freq_hz: f32) -> Vec<u8> {
        let channels: u16 = 2;
        let bits_per_sample: u16 = 16;
        let frames = (u64::from(sample_rate_hz) * u64::from(duration_ms)) / 1_000;
        let frames_usize = usize::try_from(frames).unwrap_or(0);
        let data_bytes = u32::try_from(frames_usize * usize::from(channels) * 2).unwrap_or(0);
        let byte_rate = sample_rate_hz * u32::from(channels) * u32::from(bits_per_sample / 8);
        let block_align = channels * (bits_per_sample / 8);

        let mut wav = Vec::with_capacity(44 + usize::try_from(data_bytes).unwrap_or(0));
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&channels.to_le_bytes());
        wav.extend_from_slice(&sample_rate_hz.to_le_bytes());
        wav.extend_from_slice(&byte_rate.to_le_bytes());
        wav.extend_from_slice(&block_align.to_le_bytes());
        wav.extend_from_slice(&bits_per_sample.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());

        let sr_f = f64::from(sample_rate_hz);
        for frame in 0..frames_usize {
            let t = super::f64_from_usize(frame) / sr_f;
            let sample_f = (2.0 * std::f64::consts::PI * f64::from(freq_hz) * t).sin() * 0.5;
            #[allow(clippy::cast_possible_truncation)]
            let sample_i16 = (sample_f * f64::from(i16::MAX)) as i16;
            let bytes = sample_i16.to_le_bytes();
            wav.extend_from_slice(&bytes);
            wav.extend_from_slice(&bytes);
        }
        wav
    }
}

#[cfg(test)]
mod tests {
    use psyonic_core::TrackId;

    use super::test_utils::make_sine_wav;
    use super::*;

    #[test]
    fn decodes_seeks_and_resamples_synthetic_wav() -> Result<(), AudioError> {
        let wav = make_sine_wav(44_100, 1_000, 440.0);
        let input = MediaInput::from_bytes(
            TrackId::new("trk-wav"),
            wav.clone(),
            Some(String::from("wav")),
            Some(String::from("audio/wav")),
        );
        let mut decoder = SymphoniaDecoder::open(input)?;
        let info = decoder.info();
        assert_eq!(info.sample_rate_hz, 44_100);
        assert_eq!(info.channels, 2);
        assert_eq!(info.duration_ms, Some(1_000));

        let mut buf = Vec::new();
        assert!(decoder.decode_next_interleaved(44_100, 2, &mut buf)?);
        assert!(!buf.is_empty());
        assert!(buf.iter().any(|s| s.abs() > 0.1));
        assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));

        // Seek to 500 ms and decode remaining frames (~22_050 frames = ~44_100 samples).
        let landed = decoder.seek_ms(500)?;
        assert!(landed <= 550);
        let mut remaining_samples = 0_usize;
        while decoder.decode_next_interleaved(44_100, 2, &mut buf)? {
            remaining_samples += buf.len();
        }
        assert!(remaining_samples > 30_000 && remaining_samples < 58_000);

        // Resample 44.1 kHz -> 48 kHz across full track.
        let mut resamp = SymphoniaDecoder::open(MediaInput::from_bytes(
            TrackId::new("trk-rs"),
            wav,
            Some(String::from("wav")),
            None,
        ))?;
        let mut total_rs_samples = 0_usize;
        while resamp.decode_next_interleaved(48_000, 2, &mut buf)? {
            assert!(buf.iter().all(|s| s.is_finite()));
            total_rs_samples += buf.len();
        }
        // ~48_000 stereo frames = ~96_000 samples (±5%).
        assert!(total_rs_samples > 91_000 && total_rs_samples < 101_000);
        Ok(())
    }
}
