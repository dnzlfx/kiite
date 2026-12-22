//! Lock-free atomic state shared between the control/decoder thread and the RT audio callback.
//!
//! Zero mutexes, zero allocations, zero blocking operations.

use std::sync::atomic::{AtomicBool, AtomicI8, AtomicU8, AtomicU32, AtomicU64, Ordering};

use psyonic_core::{EqSettings, PlaybackState, clamp_volume_percent};

const STATE_STOPPED: u8 = 0;
const STATE_LOADING: u8 = 1;
const STATE_PLAYING: u8 = 2;
const STATE_PAUSED: u8 = 3;

/// Atomic state shared across the audio output callback and decoder worker thread.
pub struct SharedAudioState {
    state_code: AtomicU8,
    playing: AtomicBool,
    volume_percent: AtomicU8,
    flush_generation: AtomicU64,
    base_position_ms: AtomicU64,
    played_frames: AtomicU64,
    output_sample_rate_hz: AtomicU32,
    end_of_stream: AtomicBool,
    finished: AtomicBool,
    underrun_count: AtomicU64,
    output_error_count: AtomicU64,
    eq_enabled: AtomicBool,
    eq_bands_db: [AtomicI8; 5],
    eq_generation: AtomicU64,
}

impl SharedAudioState {
    /// Creates a new stopped state initialized at `100%` volume.
    #[must_use]
    pub const fn new(output_sample_rate_hz: u32) -> Self {
        Self {
            state_code: AtomicU8::new(STATE_STOPPED),
            playing: AtomicBool::new(false),
            volume_percent: AtomicU8::new(100),
            flush_generation: AtomicU64::new(0),
            base_position_ms: AtomicU64::new(0),
            played_frames: AtomicU64::new(0),
            output_sample_rate_hz: AtomicU32::new(output_sample_rate_hz),
            end_of_stream: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            underrun_count: AtomicU64::new(0),
            output_error_count: AtomicU64::new(0),
            eq_enabled: AtomicBool::new(false),
            eq_bands_db: [
                AtomicI8::new(0),
                AtomicI8::new(0),
                AtomicI8::new(0),
                AtomicI8::new(0),
                AtomicI8::new(0),
            ],
            eq_generation: AtomicU64::new(0),
        }
    }

    /// Returns the high-level [`PlaybackState`].
    #[must_use]
    pub fn state(&self) -> PlaybackState {
        match self.state_code.load(Ordering::Acquire) {
            STATE_LOADING => PlaybackState::Loading,
            STATE_PLAYING => PlaybackState::Playing,
            STATE_PAUSED => PlaybackState::Paused,
            _ => PlaybackState::Stopped,
        }
    }

    /// Stores the high-level [`PlaybackState`].
    pub fn set_state(&self, state: PlaybackState) {
        let code = match state {
            PlaybackState::Stopped => STATE_STOPPED,
            PlaybackState::Loading => STATE_LOADING,
            PlaybackState::Playing => STATE_PLAYING,
            PlaybackState::Paused => STATE_PAUSED,
        };
        self.state_code.store(code, Ordering::Release);
    }

    /// Returns `true` when the RT callback should actively pull samples from the ring buffer.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Acquire)
    }

    /// Enables or pauses sample consumption inside the RT callback.
    pub fn set_playing(&self, playing: bool) {
        self.playing.store(playing, Ordering::Release);
    }

    /// Returns the current volume percentage (`0..=100`).
    #[must_use]
    pub fn volume_percent(&self) -> u8 {
        self.volume_percent.load(Ordering::Relaxed)
    }

    /// Returns the linear amplitude multiplier in `0.0..=1.0`.
    #[must_use]
    pub fn volume_gain(&self) -> f32 {
        f32::from(self.volume_percent()) / 100.0
    }

    /// Sets the volume percentage, clamped into `0..=100`.
    pub fn set_volume_percent(&self, percent: u8) -> u8 {
        let clamped = clamp_volume_percent(percent);
        self.volume_percent.store(clamped, Ordering::Relaxed);
        clamped
    }

    /// Returns the monotonic flush generation counter.
    #[must_use]
    pub fn flush_generation(&self) -> u64 {
        self.flush_generation.load(Ordering::Acquire)
    }

    /// Requests the RT callback to drain any stale buffered samples on its next invocation.
    pub fn request_flush(&self) -> u64 {
        self.flush_generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Resets the playback position anchor to `position_ms` and zeros `played_frames`.
    pub fn reset_position_ms(&self, position_ms: u64) {
        self.base_position_ms.store(position_ms, Ordering::Release);
        self.played_frames.store(0, Ordering::Release);
    }

    /// Advances the rendered frame counter from the RT audio callback.
    pub fn add_played_frames(&self, frames: u64) {
        self.played_frames.fetch_add(frames, Ordering::Relaxed);
    }

    /// Computes the approximate playback position in milliseconds.
    #[must_use]
    pub fn position_ms(&self) -> u64 {
        let base = self.base_position_ms.load(Ordering::Acquire);
        let frames = self.played_frames.load(Ordering::Relaxed);
        let rate = u64::from(self.output_sample_rate_hz.load(Ordering::Relaxed));
        if rate == 0 {
            return base;
        }
        let elapsed_ms = frames.saturating_mul(1_000) / rate;
        base.saturating_add(elapsed_ms)
    }

    /// Updates the output sample rate used for position calculation.
    pub fn set_output_sample_rate_hz(&self, sample_rate_hz: u32) {
        self.output_sample_rate_hz
            .store(sample_rate_hz, Ordering::Release);
    }

    /// Marks whether the decoder has pushed all decoded frames for the active track.
    pub fn set_end_of_stream(&self, eos: bool) {
        self.end_of_stream.store(eos, Ordering::Release);
    }

    /// Returns `true` when the decoder has finished pushing frames for the active track.
    #[must_use]
    pub fn is_end_of_stream(&self) -> bool {
        self.end_of_stream.load(Ordering::Acquire)
    }

    /// Marks the active track finished once the RT callback drains the final buffered sample.
    pub fn mark_finished(&self) {
        self.finished.store(true, Ordering::Release);
    }

    /// Clears the finished flag before starting a new track or seek.
    pub fn clear_finished(&self) {
        self.finished.store(false, Ordering::Release);
    }

    /// Returns `true` if the RT callback finished draining an ended stream.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }

    /// Increments the ring-buffer underrun counter (RT-safe).
    pub fn record_underrun(&self) {
        self.underrun_count.fetch_add(1, Ordering::Relaxed);
    }

    /// Returns the cumulative count of audio callback underruns.
    #[must_use]
    pub fn underrun_count(&self) -> u64 {
        self.underrun_count.load(Ordering::Relaxed)
    }

    /// Increments the output device error counter (RT-safe).
    pub fn record_output_error(&self) {
        self.output_error_count.fetch_add(1, Ordering::Relaxed);
    }

    /// Returns the cumulative count of output device stream errors.
    #[must_use]
    pub fn output_error_count(&self) -> u64 {
        self.output_error_count.load(Ordering::Relaxed)
    }

    /// Returns the current output device sample rate in Hz.
    #[must_use]
    pub fn output_sample_rate_hz(&self) -> u32 {
        self.output_sample_rate_hz.load(Ordering::Acquire)
    }

    /// Updates the 5-band equalizer settings lock-free and notifies the RT callback.
    pub fn set_eq(&self, eq: EqSettings) {
        let clamped = eq.clamped();
        self.eq_enabled.store(clamped.enabled, Ordering::Relaxed);
        for (slot, &db) in self.eq_bands_db.iter().zip(clamped.bands_db.iter()) {
            slot.store(db, Ordering::Relaxed);
        }
        self.eq_generation.fetch_add(1, Ordering::AcqRel);
    }

    /// Reads the current 5-band equalizer settings (RT-safe).
    #[must_use]
    pub fn eq_settings(&self) -> EqSettings {
        EqSettings {
            enabled: self.eq_enabled.load(Ordering::Relaxed),
            bands_db: [
                self.eq_bands_db[0].load(Ordering::Relaxed),
                self.eq_bands_db[1].load(Ordering::Relaxed),
                self.eq_bands_db[2].load(Ordering::Relaxed),
                self.eq_bands_db[3].load(Ordering::Relaxed),
                self.eq_bands_db[4].load(Ordering::Relaxed),
            ],
        }
    }

    /// Returns the monotonic equalizer generation counter (RT-safe).
    #[must_use]
    pub fn eq_generation(&self) -> u64 {
        self.eq_generation.load(Ordering::Acquire)
    }
}
