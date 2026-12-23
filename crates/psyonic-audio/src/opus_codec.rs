//! Pure-Rust Opus decoder adapter for `symphonia` (`CODEC_TYPE_OPUS`) backed by `mousiki`.
//!
//! Runs strictly on the dedicated decoder worker thread — never inside `cpal` RT callbacks.

use std::sync::Mutex;

use mousiki::{Channels as OpusChannels, Decoder as MousikiDecoder};
use symphonia::core::audio::{
    AsAudioBufferRef, AudioBuffer, AudioBufferRef, Channels, Signal, SignalSpec,
};
use symphonia::core::codecs::{
    CODEC_TYPE_OPUS, CodecDescriptor, CodecParameters, Decoder, DecoderOptions, FinalizeResult,
};
use symphonia::core::errors::{Error as SymphoniaError, Result as SymphoniaResult};
use symphonia::core::formats::Packet;
use symphonia::core::support_codec;

/// Opus always decodes internally at `48_000 Hz`.
const OPUS_SAMPLE_RATE_HZ: u32 = 48_000;
/// Maximum Opus packet duration: `120 ms` at `48 kHz`.
const MAX_OPUS_FRAME_SAMPLES: usize = 5_760;

/// Safe pure-Rust Opus decoder implementing Symphonia's [`Decoder`] trait.
pub struct OpusSymphoniaDecoder {
    params: CodecParameters,
    inner: Mutex<MousikiDecoder>,
    channels: usize,
    pre_skip: usize,
    remaining_skip: usize,
    output_gain: f32,
    pcm_scratch: Vec<f32>,
    buf: AudioBuffer<f32>,
}

impl OpusSymphoniaDecoder {
    fn parse_opus_head(extra: &[u8]) -> (usize, usize, f32) {
        if extra.len() >= 19 && &extra[..8] == b"OpusHead" {
            let ch = usize::from(extra[9]).clamp(1, 2);
            let pre_skip = usize::from(u16::from_le_bytes([extra[10], extra[11]]));
            let gain_q78 = i16::from_le_bytes([extra[16], extra[17]]);
            let gain_db = f32::from(gain_q78) / 256.0;
            let gain_lin = 10.0_f32.powf(gain_db / 20.0);
            (ch, pre_skip, gain_lin)
        } else {
            (2, 0, 1.0)
        }
    }
}

impl Decoder for OpusSymphoniaDecoder {
    fn try_new(params: &CodecParameters, _options: &DecoderOptions) -> SymphoniaResult<Self> {
        let (head_ch, pre_skip, output_gain) = params
            .extra_data
            .as_deref()
            .map_or((2, 0, 1.0), Self::parse_opus_head);

        let channel_count = params
            .channels
            .map_or(head_ch, symphonia::core::audio::Channels::count)
            .clamp(1, 2);

        let opus_channels = if channel_count == 1 {
            OpusChannels::Mono
        } else {
            OpusChannels::Stereo
        };

        let inner = MousikiDecoder::new(OPUS_SAMPLE_RATE_HZ, opus_channels)
            .map_err(|err| SymphoniaError::DecodeError(leak_static_msg("opus init failed", err)))?;

        let mut updated_params = params.clone();
        updated_params.with_sample_rate(OPUS_SAMPLE_RATE_HZ);
        let symph_channels = if channel_count == 1 {
            Channels::FRONT_LEFT
        } else {
            Channels::FRONT_LEFT | Channels::FRONT_RIGHT
        };
        updated_params.with_channels(symph_channels);

        let spec = SignalSpec::new(OPUS_SAMPLE_RATE_HZ, symph_channels);
        let max_dur = u64::try_from(MAX_OPUS_FRAME_SAMPLES).unwrap_or(5_760);

        Ok(Self {
            params: updated_params,
            inner: Mutex::new(inner),
            channels: channel_count,
            pre_skip,
            remaining_skip: pre_skip,
            output_gain,
            pcm_scratch: vec![0.0_f32; MAX_OPUS_FRAME_SAMPLES * channel_count],
            buf: AudioBuffer::new(max_dur, spec),
        })
    }

    fn supported_codecs() -> &'static [CodecDescriptor] {
        &[support_codec!(
            CODEC_TYPE_OPUS,
            "opus",
            "Opus (Pure Rust mousiki)"
        )]
    }

    fn reset(&mut self) {
        if let Ok(mut decoder) = self.inner.lock() {
            let _ = decoder.reset_state();
        }
        self.remaining_skip = self.pre_skip;
        self.buf.clear();
    }

    fn codec_params(&self) -> &CodecParameters {
        &self.params
    }

    fn decode(&mut self, packet: &Packet) -> SymphoniaResult<AudioBufferRef<'_>> {
        self.buf.clear();

        let data = &packet.data;
        if data.is_empty() {
            return Ok(self.buf.as_audio_buffer_ref());
        }

        let decoded_frames = {
            let mut decoder = self
                .inner
                .lock()
                .map_err(|_| SymphoniaError::DecodeError("opus decoder lock poisoned"))?;
            decoder
                .decode_float(data, &mut self.pcm_scratch, false)
                .map_err(|_| SymphoniaError::DecodeError("opus packet decode error"))?
        };

        let skip = self.remaining_skip.min(decoded_frames);
        self.remaining_skip = self.remaining_skip.saturating_sub(skip);
        let emit_frames = decoded_frames.saturating_sub(skip);
        if emit_frames == 0 {
            return Ok(self.buf.as_audio_buffer_ref());
        }

        self.buf.render_reserved(Some(emit_frames));
        let gain = self.output_gain;
        let ch_count = self.channels;

        for ch in 0..ch_count {
            let plane = self.buf.chan_mut(ch);
            for (frame, dst) in plane.iter_mut().enumerate().take(emit_frames) {
                let sample = self.pcm_scratch[(skip + frame) * ch_count + ch] * gain;
                *dst = sample.clamp(-1.0, 1.0);
            }
        }

        Ok(self.buf.as_audio_buffer_ref())
    }

    fn finalize(&mut self) -> FinalizeResult {
        FinalizeResult::default()
    }

    fn last_decoded(&self) -> AudioBufferRef<'_> {
        self.buf.as_audio_buffer_ref()
    }
}

fn leak_static_msg<E>(fallback: &'static str, _err: E) -> &'static str {
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;
    use symphonia::core::codecs::CodecRegistry;

    #[test]
    fn opus_decoder_registers_initializes_and_resets() -> Result<(), Box<dyn std::error::Error>> {
        let mut registry = CodecRegistry::new();
        registry.register_all::<OpusSymphoniaDecoder>();

        let mut params = CodecParameters::new();
        params
            .for_codec(CODEC_TYPE_OPUS)
            .with_sample_rate(48_000)
            .with_channels(Channels::FRONT_LEFT | Channels::FRONT_RIGHT);

        let mut decoder = registry.make(&params, &DecoderOptions::default())?;
        assert_eq!(decoder.codec_params().sample_rate, Some(48_000));
        decoder.reset();
        Ok(())
    }
}
