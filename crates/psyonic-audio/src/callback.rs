//! Real-time safe audio callback renderer.
//!
//! # Real-Time Safety Contract
//!
//! Every method in this module MUST remain strictly real-time safe:
//! - Zero heap allocations
//! - Zero blocking locks or mutex waits
//! - Zero filesystem or network I/O
//! - Zero panics (`.unwrap()` / `.expect()` forbidden)

use std::sync::Arc;

use cpal::{FromSample, Sample};
use rtrb::Consumer;

use crate::eq::FiveBandEq;
use crate::shared::SharedAudioState;

/// Consumes interleaved `f32` samples from a lock-free SPSC ring buffer inside an audio callback.
pub struct AudioRenderer {
    consumer: Consumer<f32>,
    shared: Arc<SharedAudioState>,
    last_flush_gen: u64,
    output_channels: usize,
    eq: FiveBandEq,
    last_eq_gen: u64,
    eq_enabled: bool,
}

impl AudioRenderer {
    /// Creates a new renderer reading from `consumer` and coordinating via `shared`.
    #[must_use]
    pub fn new(
        consumer: Consumer<f32>,
        shared: Arc<SharedAudioState>,
        output_channels: u16,
    ) -> Self {
        let last_flush_gen = shared.flush_generation();
        let last_eq_gen = shared.eq_generation();
        let eq_cfg = shared.eq_settings();
        #[allow(clippy::cast_precision_loss)]
        let sr = shared.output_sample_rate_hz().max(1) as f32;
        let mut eq = FiveBandEq::new(sr);
        eq.configure(sr, eq_cfg.bands_db);
        Self {
            consumer,
            shared,
            last_flush_gen,
            output_channels: usize::from(output_channels),
            eq,
            last_eq_gen,
            eq_enabled: eq_cfg.enabled,
        }
    }

    fn sync_eq(&mut self) {
        let current_gen = self.shared.eq_generation();
        if current_gen != self.last_eq_gen {
            let eq_cfg = self.shared.eq_settings();
            #[allow(clippy::cast_precision_loss)]
            let sr = self.shared.output_sample_rate_hz().max(1) as f32;
            self.eq.configure(sr, eq_cfg.bands_db);
            self.eq_enabled = eq_cfg.enabled;
            self.last_eq_gen = current_gen;
        }
    }

    /// Wait-free drain of stale samples whenever the decoder bumps `flush_generation`.
    fn drain_if_flushed(&mut self) {
        let current_gen = self.shared.flush_generation();
        if current_gen != self.last_flush_gen {
            let avail = self.consumer.slots();
            if avail > 0
                && let Ok(chunk) = self.consumer.read_chunk(avail)
            {
                chunk.commit_all();
            }
            self.eq.reset();
            self.last_flush_gen = current_gen;
        }
    }

    /// Renders interleaved `f32` audio samples directly into `output` (RT-safe).
    pub fn render_f32(&mut self, output: &mut [f32]) {
        self.drain_if_flushed();
        self.sync_eq();

        if !self.shared.is_playing() {
            output.fill(0.0);
            return;
        }

        let gain = self.shared.volume_gain();
        let ch_count = self.output_channels.max(1);
        let to_read = self.consumer.slots().min(output.len());
        let mut written = 0_usize;

        if to_read > 0
            && let Ok(chunk) = self.consumer.read_chunk(to_read)
        {
            let (first, second) = chunk.as_slices();
            for &sample in first {
                let processed = if self.eq_enabled {
                    self.eq
                        .process_sample(written % ch_count, sample)
                        .clamp(-1.0, 1.0)
                } else {
                    sample
                };
                output[written] = processed * gain;
                written += 1;
            }
            for &sample in second {
                let processed = if self.eq_enabled {
                    self.eq
                        .process_sample(written % ch_count, sample)
                        .clamp(-1.0, 1.0)
                } else {
                    sample
                };
                output[written] = processed * gain;
                written += 1;
            }
            chunk.commit_all();
        }

        if written < output.len() {
            output[written..].fill(0.0);
            if self.shared.is_end_of_stream() {
                self.shared.mark_finished();
                self.shared.set_playing(false);
            } else {
                self.shared.record_underrun();
            }
        }

        if self.output_channels > 0 && written > 0 {
            let frames = written / self.output_channels;
            if let Ok(frames_u64) = u64::try_from(frames) {
                self.shared.add_played_frames(frames_u64);
            }
        }
    }

    /// Renders interleaved audio samples directly into any `cpal` sample format (RT-safe).
    pub fn render_sample<T: Sample + FromSample<f32>>(&mut self, output: &mut [T]) {
        self.drain_if_flushed();
        self.sync_eq();

        if !self.shared.is_playing() {
            output.fill(T::from_sample(0.0_f32));
            return;
        }

        let gain = self.shared.volume_gain();
        let ch_count = self.output_channels.max(1);
        let to_read = self.consumer.slots().min(output.len());
        let mut written = 0_usize;

        if to_read > 0
            && let Ok(chunk) = self.consumer.read_chunk(to_read)
        {
            let (first, second) = chunk.as_slices();
            for &sample in first {
                let processed = if self.eq_enabled {
                    self.eq
                        .process_sample(written % ch_count, sample)
                        .clamp(-1.0, 1.0)
                } else {
                    sample
                };
                output[written] = T::from_sample(processed * gain);
                written += 1;
            }
            for &sample in second {
                let processed = if self.eq_enabled {
                    self.eq
                        .process_sample(written % ch_count, sample)
                        .clamp(-1.0, 1.0)
                } else {
                    sample
                };
                output[written] = T::from_sample(processed * gain);
                written += 1;
            }
            chunk.commit_all();
        }

        if written < output.len() {
            output[written..].fill(T::from_sample(0.0_f32));
            if self.shared.is_end_of_stream() {
                self.shared.mark_finished();
                self.shared.set_playing(false);
            } else {
                self.shared.record_underrun();
            }
        }

        if self.output_channels > 0 && written > 0 {
            let frames = written / self.output_channels;
            if let Ok(frames_u64) = u64::try_from(frames) {
                self.shared.add_played_frames(frames_u64);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use rtrb::RingBuffer;

    use super::*;

    #[allow(clippy::float_cmp)]
    fn assert_samples_eq(actual: &[f32], expected: &[f32]) {
        assert_eq!(actual, expected);
    }

    #[test]
    fn renderer_silences_when_paused_and_scales_volume() {
        let (mut prod, cons) = RingBuffer::<f32>::new(8);
        let shared = Arc::new(SharedAudioState::new(48_000));
        let mut renderer = AudioRenderer::new(cons, Arc::clone(&shared), 2);

        for s in [1.0_f32, -1.0, 0.5, -0.5] {
            assert!(prod.push(s).is_ok());
        }

        // Paused: outputs silence without consuming buffered samples.
        let mut out = [9.0_f32; 4];
        renderer.render_f32(&mut out);
        assert_samples_eq(&out, &[0.0; 4]);
        assert_eq!(prod.slots(), 4);

        // Playing at 50% volume scales samples cleanly.
        shared.set_volume_percent(50);
        shared.set_playing(true);
        renderer.render_f32(&mut out);
        assert_samples_eq(&out, &[0.5, -0.5, 0.25, -0.25]);
    }

    #[test]
    fn renderer_flushes_stale_samples_and_tracks_underrun_and_eos() {
        let (mut prod, cons) = RingBuffer::<f32>::new(8);
        let shared = Arc::new(SharedAudioState::new(48_000));
        let mut renderer = AudioRenderer::new(cons, Arc::clone(&shared), 2);

        assert!(prod.push(0.8).is_ok());
        assert!(prod.push(0.8).is_ok());
        shared.request_flush();
        shared.set_playing(true);

        // Flush discards stale samples -> underrun recorded while EOS is false.
        let mut out = [0.0_f32; 4];
        renderer.render_f32(&mut out);
        assert_samples_eq(&out, &[0.0; 4]);
        assert_eq!(shared.underrun_count(), 1);
        assert!(!shared.is_finished());

        // When EOS is set and buffer drains, finished flips true and playing stops.
        assert!(prod.push(0.25).is_ok());
        assert!(prod.push(-0.25).is_ok());
        shared.set_end_of_stream(true);
        renderer.render_f32(&mut out);
        assert_samples_eq(&out, &[0.25, -0.25, 0.0, 0.0]);
        assert!(shared.is_finished());
        assert!(!shared.is_playing());
    }
}
