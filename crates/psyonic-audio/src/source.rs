//! `symphonia` `MediaSource` adapters decoupled from networking and storage crates.

use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use psyonic_core::TrackId;
use symphonia::core::io::MediaSource;

use crate::error::AudioError;

/// Generic `MediaSource` wrapper over any `Read + Seek + Send + Sync + 'static` stream.
///
/// Allows `psyonic-app` to feed `psyonic_subsonic::HttpRangeReader` or local files into
/// `psyonic-audio` without creating cross-crate dependencies.
pub struct StreamMediaSource<R> {
    inner: R,
    byte_len: Option<u64>,
    seekable: bool,
}

impl<R> StreamMediaSource<R> {
    /// Wraps `inner` as a `symphonia` `MediaSource`.
    #[must_use]
    pub const fn new(inner: R, byte_len: Option<u64>, seekable: bool) -> Self {
        Self {
            inner,
            byte_len,
            seekable,
        }
    }
}

impl<R: Read> Read for StreamMediaSource<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf)
    }
}

impl<R: Seek> Seek for StreamMediaSource<R> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}

impl<R: Read + Seek + Send + Sync + 'static> MediaSource for StreamMediaSource<R> {
    fn is_seekable(&self) -> bool {
        self.seekable
    }

    fn byte_len(&self) -> Option<u64> {
        self.byte_len
    }
}

/// Complete media source descriptor submitted to the decoder thread.
pub struct MediaInput {
    pub track_id: TrackId,
    pub source: Box<dyn MediaSource>,
    pub hint_extension: Option<String>,
    pub hint_mime: Option<String>,
}

impl MediaInput {
    /// Builds a [`MediaInput`] from any `Read + Seek + Send + Sync + 'static` stream.
    #[must_use]
    pub fn from_reader<R: Read + Seek + Send + Sync + 'static>(
        track_id: TrackId,
        reader: R,
        byte_len: Option<u64>,
        seekable: bool,
        hint_extension: Option<String>,
        hint_mime: Option<String>,
    ) -> Self {
        Self {
            track_id,
            source: Box::new(StreamMediaSource::new(reader, byte_len, seekable)),
            hint_extension,
            hint_mime,
        }
    }

    /// Builds a seekable [`MediaInput`] from an in-memory byte buffer.
    #[must_use]
    pub fn from_bytes(
        track_id: TrackId,
        bytes: Vec<u8>,
        hint_extension: Option<String>,
        hint_mime: Option<String>,
    ) -> Self {
        let len = u64::try_from(bytes.len()).ok();
        Self::from_reader(
            track_id,
            Cursor::new(bytes),
            len,
            true,
            hint_extension,
            hint_mime,
        )
    }

    /// Opens a local audio file as a seekable [`MediaInput`].
    ///
    /// # Errors
    ///
    /// Returns [`AudioError::Io`] if the file cannot be opened or queried for length.
    pub fn from_file(track_id: TrackId, path: impl AsRef<Path>) -> Result<Self, AudioError> {
        let path = path.as_ref();
        let file = File::open(path)?;
        let hint_extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(ToOwned::to_owned);
        Ok(Self {
            track_id,
            source: Box::new(file),
            hint_extension,
            hint_mime: None,
        })
    }
}
