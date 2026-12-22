//! Error types for the real-time safe audio playback and decoding engine.

use thiserror::Error;

/// Errors produced by `psyonic-audio` during probing, decoding, seeking, or output setup.
#[derive(Debug, Error)]
pub enum AudioError {
    /// The media container or codec is unsupported.
    #[error("unsupported audio format: {0}")]
    UnsupportedFormat(String),

    /// The media source does not contain a supported audio track.
    #[error("media stream contains no supported audio track")]
    NoAudioTrack,

    /// Decoding a packet or initializing the decoder failed.
    #[error("audio decode error: {0}")]
    Decode(String),

    /// Seeking to the requested timestamp failed.
    #[error("audio seek failed: {0}")]
    SeekFailed(String),

    /// Opening or configuring the audio output device failed.
    #[error("audio output device error: {0}")]
    OutputDevice(String),

    /// The bounded non-blocking command queue is currently full.
    #[error("audio command queue is full")]
    CommandQueueFull,

    /// The background decoder worker thread has already terminated.
    #[error("audio engine worker is stopped")]
    EngineStopped,

    /// An underlying filesystem or stream I/O operation failed.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
