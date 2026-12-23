//! Real-time safe audio playback and DSP engine.
//!
//! # Real-Time Safety Contract
//!
//! `cpal` output callbacks in this crate are strictly real-time safe:
//! - Zero heap allocations
//! - Zero blocking locks or mutex waits
//! - Zero filesystem or network I/O
//!
//! Audio flows through a 3-stage pipeline:
//! `network/cache -> decoder thread -> lock-free ring buffer -> audio callback`.
//!
//! Must never depend on `psyonic-ui` or `psyonic-desktop`.

pub mod callback;
pub mod decoder;
pub mod engine;
pub mod eq;
pub mod error;
pub mod opus_codec;
pub mod output;
pub mod shared;
pub mod source;

use psyonic_core::{PlaybackState, PlayerCommand};

pub use callback::AudioRenderer;
pub use decoder::{SymphoniaDecoder, TrackFormatInfo};
pub use engine::{DEFAULT_RING_BUFFER_MS, PlaybackEngine};
pub use eq::{Biquad, EQ_BAND_FREQS_HZ, FiveBandEq};
pub use error::AudioError;
pub use output::CpalOutput;
pub use shared::SharedAudioState;
pub use source::{MediaInput, StreamMediaSource};

/// Abstraction for the audio engine controlled by player commands.
pub trait AudioEngine: Send {
    /// Dispatches a playback command to the engine without blocking the caller.
    ///
    /// # Errors
    ///
    /// Returns an error message if the command queue cannot accept the command.
    fn handle_command(&mut self, command: PlayerCommand) -> Result<(), String>;

    /// Returns the engine's current playback state.
    fn state(&self) -> PlaybackState;
}
