//! `cpal` audio output stream wiring the RT-safe [`AudioRenderer`] callback.

use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use rtrb::Consumer;

use crate::callback::AudioRenderer;
use crate::error::AudioError;
use crate::shared::SharedAudioState;

/// Owns the active `cpal` output stream for the lifetime of the playback engine.
pub struct CpalOutput {
    _stream: Stream,
    sample_rate_hz: u32,
    channels: u16,
}

impl CpalOutput {
    /// Opens the system default output device and starts the RT-safe output callback.
    ///
    /// # Errors
    ///
    /// Returns [`AudioError::OutputDevice`] if no output device is available, the sample format
    /// is unsupported, or stream startup fails.
    pub fn open_default(
        consumer: Consumer<f32>,
        shared: &Arc<SharedAudioState>,
    ) -> Result<Self, AudioError> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| AudioError::OutputDevice(String::from("no default output device")))?;
        let supported = device
            .default_output_config()
            .map_err(|err| AudioError::OutputDevice(err.to_string()))?;

        let sample_format = supported.sample_format();
        let config: StreamConfig = supported.into();
        let sample_rate_hz = config.sample_rate.0;
        let channels = config.channels;
        shared.set_output_sample_rate_hz(sample_rate_hz);

        let mut renderer = AudioRenderer::new(consumer, Arc::clone(shared), channels);
        let err_shared = Arc::clone(shared);
        let err_fn = move |_err| {
            // Strictly RT-safe: increment atomic counter only, zero allocs/logs/I/O.
            err_shared.record_output_error();
        };

        let stream = match sample_format {
            SampleFormat::F32 => device.build_output_stream(
                &config,
                move |data: &mut [f32], _| renderer.render_f32(data),
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_output_stream(
                &config,
                move |data: &mut [i16], _| renderer.render_sample(data),
                err_fn,
                None,
            ),
            SampleFormat::U16 => device.build_output_stream(
                &config,
                move |data: &mut [u16], _| renderer.render_sample(data),
                err_fn,
                None,
            ),
            other => {
                return Err(AudioError::OutputDevice(format!(
                    "unsupported output sample format: {other:?}"
                )));
            }
        }
        .map_err(|err| AudioError::OutputDevice(err.to_string()))?;

        stream
            .play()
            .map_err(|err| AudioError::OutputDevice(err.to_string()))?;

        Ok(Self {
            _stream: stream,
            sample_rate_hz,
            channels,
        })
    }

    /// Returns the active output device sample rate in Hz.
    #[must_use]
    pub const fn sample_rate_hz(&self) -> u32 {
        self.sample_rate_hz
    }

    /// Returns the active output device channel count.
    #[must_use]
    pub const fn channels(&self) -> u16 {
        self.channels
    }
}
