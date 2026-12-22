//! `HTTP` `Range` streaming reader with bounded LRU chunk caching for instant seeking.

use std::collections::VecDeque;
use std::io::{self, Read, Seek, SeekFrom};

use psyonic_core::{ByteRange, TrackId};

use crate::client::SubsonicHttpClient;
use crate::error::SubsonicError;

/// Default chunk size fetched per `HTTP` `Range` request (`256 KiB`).
pub const DEFAULT_CHUNK_SIZE: usize = 256 * 1024;

/// Default maximum number of chunks kept in the per-stream LRU cache (`16 * 256 KiB = 4 MiB`).
pub const DEFAULT_MAX_CACHED_CHUNKS: usize = 16;

/// Parsed `HTTP` `Content-Range` response header (e.g. `bytes 0-1023/4096`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentRange {
    pub start: u64,
    pub end_inclusive: u64,
    pub total_size: Option<u64>,
}

/// Parses an `HTTP` `Content-Range: bytes <start>-<end>/<total|*>` header.
///
/// # Errors
///
/// Returns [`SubsonicError::InvalidRangeResponse`] if the header syntax or bounds are invalid.
pub fn parse_content_range(header: &str) -> Result<ContentRange, SubsonicError> {
    let trimmed = header.trim();
    let Some(rest) = trimmed.strip_prefix("bytes ") else {
        return Err(SubsonicError::InvalidRangeResponse(format!(
            "unsupported Content-Range unit: `{trimmed}`"
        )));
    };

    let Some((range_part, total_part)) = rest.split_once('/') else {
        return Err(SubsonicError::InvalidRangeResponse(format!(
            "missing total size separator in Content-Range: `{trimmed}`"
        )));
    };

    let Some((start_str, end_str)) = range_part.split_once('-') else {
        return Err(SubsonicError::InvalidRangeResponse(format!(
            "missing byte span separator in Content-Range: `{trimmed}`"
        )));
    };

    let start = start_str.trim().parse::<u64>().map_err(|_| {
        SubsonicError::InvalidRangeResponse(format!("invalid range start in `{trimmed}`"))
    })?;
    let end_inclusive = end_str.trim().parse::<u64>().map_err(|_| {
        SubsonicError::InvalidRangeResponse(format!("invalid range end in `{trimmed}`"))
    })?;

    if start > end_inclusive {
        return Err(SubsonicError::InvalidRangeResponse(format!(
            "range start ({start}) exceeds end ({end_inclusive})"
        )));
    }

    let total_size = if total_part.trim() == "*" {
        None
    } else {
        let total = total_part.trim().parse::<u64>().map_err(|_| {
            SubsonicError::InvalidRangeResponse(format!("invalid total size in `{trimmed}`"))
        })?;
        if end_inclusive >= total {
            return Err(SubsonicError::InvalidRangeResponse(format!(
                "range end ({end_inclusive}) is not less than total size ({total})"
            )));
        }
        Some(total)
    };

    Ok(ContentRange {
        start,
        end_inclusive,
        total_size,
    })
}

/// A single fetched byte chunk returned by a [`RangeFetcher`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeChunk {
    pub range: ByteRange,
    pub total_size: Option<u64>,
    pub data: Vec<u8>,
    pub content_type: Option<String>,
}

/// Configuration for [`HttpRangeReader`]'s chunking and bounded cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RangeStreamConfig {
    pub chunk_size: usize,
    pub max_cached_chunks: usize,
}

impl Default for RangeStreamConfig {
    fn default() -> Self {
        Self {
            chunk_size: DEFAULT_CHUNK_SIZE,
            max_cached_chunks: DEFAULT_MAX_CACHED_CHUNKS,
        }
    }
}

impl RangeStreamConfig {
    #[must_use]
    pub fn normalized(self) -> Self {
        Self {
            chunk_size: self.chunk_size.max(1024),
            max_cached_chunks: self.max_cached_chunks.max(1),
        }
    }
}

/// Abstraction for fetching arbitrary byte ranges from a remote or mocked stream.
pub trait RangeFetcher: Send + Sync {
    /// Fetches the bytes covered by `range`.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError`] if the underlying transport or server fails.
    fn fetch_range(&self, range: ByteRange) -> Result<RangeChunk, SubsonicError>;
}

/// Blocking `Read + Seek` stream adapter backed by `HTTP` `Range` requests and an LRU cache.
///
/// Seeking updates the cursor without issuing a request or downloading from byte `0`. Only the
/// chunk covering the next read position is fetched on demand.
pub struct HttpRangeReader<F> {
    fetcher: F,
    config: RangeStreamConfig,
    position: u64,
    total_size: Option<u64>,
    /// Bounded LRU cache storing `(chunk_index, bytes)`. Most recently used chunk is at the back.
    cache: VecDeque<(u64, Vec<u8>)>,
}

impl<F: RangeFetcher> HttpRangeReader<F> {
    /// Creates a new `HttpRangeReader` starting at byte offset `0`.
    #[must_use]
    pub fn new(fetcher: F, total_size: Option<u64>, config: RangeStreamConfig) -> Self {
        let normalized = config.normalized();
        Self {
            fetcher,
            config: normalized,
            position: 0,
            total_size,
            cache: VecDeque::with_capacity(normalized.max_cached_chunks),
        }
    }

    /// Current byte offset of the reader.
    #[must_use]
    pub const fn position(&self) -> u64 {
        self.position
    }

    /// Total length of the underlying stream in bytes, if known.
    #[must_use]
    pub const fn byte_len(&self) -> Option<u64> {
        self.total_size
    }

    fn chunk_size_u64(&self) -> u64 {
        u64::try_from(self.config.chunk_size).unwrap_or(u64::MAX)
    }

    fn get_or_fetch_chunk(&mut self, chunk_idx: u64) -> io::Result<&[u8]> {
        if let Some(pos) = self.cache.iter().position(|(idx, _)| *idx == chunk_idx)
            && let Some(entry) = self.cache.remove(pos)
        {
            self.cache.push_back(entry);
            return self
                .cache
                .back()
                .map(|(_, data)| data.as_slice())
                .ok_or_else(|| io::Error::other("chunk cache inconsistency"));
        }

        let chunk_size = self.chunk_size_u64();
        let chunk_start = chunk_idx
            .checked_mul(chunk_size)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "chunk offset overflow"))?;

        let raw_end = chunk_start.saturating_add(chunk_size);
        let chunk_end = self.total_size.map_or(raw_end, |total| raw_end.min(total));

        let range = ByteRange::new(chunk_start, chunk_end)
            .map_err(|err| io::Error::new(io::ErrorKind::UnexpectedEof, err.to_string()))?;

        let fetched = self
            .fetcher
            .fetch_range(range)
            .map_err(|err| io::Error::other(err.to_string()))?;

        if let Some(total) = fetched.total_size {
            self.total_size = Some(total);
        } else if self.total_size.is_none()
            && u64::try_from(fetched.data.len()).unwrap_or(0) < range.len()
        {
            let fetched_len = u64::try_from(fetched.data.len()).unwrap_or(0);
            self.total_size = Some(chunk_start.saturating_add(fetched_len));
        }

        if self.cache.len() >= self.config.max_cached_chunks {
            self.cache.pop_front();
        }
        self.cache.push_back((chunk_idx, fetched.data));

        self.cache
            .back()
            .map(|(_, data)| data.as_slice())
            .ok_or_else(|| io::Error::other("chunk cache inconsistency"))
    }

    fn probe_total_size(&mut self) -> io::Result<u64> {
        if let Some(total) = self.total_size {
            return Ok(total);
        }
        let range = ByteRange::new(0, 1).map_err(|err| io::Error::other(err.to_string()))?;
        let chunk = self
            .fetcher
            .fetch_range(range)
            .map_err(|err| io::Error::other(err.to_string()))?;
        if let Some(total) = chunk.total_size {
            self.total_size = Some(total);
            Ok(total)
        } else {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "server did not report total stream size in Content-Range",
            ))
        }
    }
}

impl<F: RangeFetcher> Read for HttpRangeReader<F> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if let Some(total) = self.total_size
            && self.position >= total
        {
            return Ok(0);
        }

        let chunk_size = self.chunk_size_u64();
        let chunk_idx = self.position / chunk_size;
        let chunk_start = chunk_idx * chunk_size;
        let offset_u64 = self.position - chunk_start;
        let offset = usize::try_from(offset_u64)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "offset exceeds usize"))?;

        let data = self.get_or_fetch_chunk(chunk_idx)?;
        if offset >= data.len() {
            return Ok(0);
        }

        let available = &data[offset..];
        let to_copy = available.len().min(buf.len());
        buf[..to_copy].copy_from_slice(&available[..to_copy]);
        self.position = self
            .position
            .saturating_add(u64::try_from(to_copy).unwrap_or(0));
        Ok(to_copy)
    }
}

impl<F: RangeFetcher> Seek for HttpRangeReader<F> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let new_pos = match pos {
            SeekFrom::Start(offset) => offset,
            SeekFrom::Current(delta) => apply_signed_offset(self.position, delta)?,
            SeekFrom::End(delta) => {
                let total = self.probe_total_size()?;
                apply_signed_offset(total, delta)?
            }
        };
        self.position = new_pos;
        Ok(self.position)
    }
}

fn apply_signed_offset(base: u64, delta: i64) -> io::Result<u64> {
    let base_i128 = i128::from(base);
    let target = base_i128
        .checked_add(i128::from(delta))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek offset overflow"))?;
    u64::try_from(target).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid seek to negative or overflowing position",
        )
    })
}

/// [`RangeFetcher`] implementation backed by [`SubsonicHttpClient`] and a `Tokio` runtime handle.
///
/// **Important**: Reading from `HttpRangeReader<ReqwestRangeFetcher>` blocks the calling thread
/// on `Handle::block_on`. Use it strictly from a dedicated blocking or decoder thread, never
/// inside an async `Tokio` worker task or a real-time audio callback.
pub struct ReqwestRangeFetcher {
    client: SubsonicHttpClient,
    track_id: TrackId,
    runtime: tokio::runtime::Handle,
}

impl ReqwestRangeFetcher {
    /// Creates a new `ReqwestRangeFetcher` for the given track and runtime handle.
    #[must_use]
    pub const fn new(
        client: SubsonicHttpClient,
        track_id: TrackId,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        Self {
            client,
            track_id,
            runtime,
        }
    }
}

impl RangeFetcher for ReqwestRangeFetcher {
    fn fetch_range(&self, range: ByteRange) -> Result<RangeChunk, SubsonicError> {
        self.runtime
            .block_on(self.client.fetch_stream_range(&self.track_id, range))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    struct MockFetcher {
        data: Vec<u8>,
        report_total: bool,
        requests: Arc<Mutex<Vec<ByteRange>>>,
    }

    impl RangeFetcher for MockFetcher {
        fn fetch_range(&self, range: ByteRange) -> Result<RangeChunk, SubsonicError> {
            if let Ok(mut guard) = self.requests.lock() {
                guard.push(range);
            }
            let total_u64 = u64::try_from(self.data.len()).unwrap_or(0);
            if range.start() >= total_u64 {
                return Err(SubsonicError::InvalidRangeResponse(String::from(
                    "beyond EOF",
                )));
            }
            let start = usize::try_from(range.start()).unwrap_or(usize::MAX);
            let end = usize::try_from(range.end_exclusive().min(total_u64)).unwrap_or(0);
            Ok(RangeChunk {
                range,
                total_size: self.report_total.then_some(total_u64),
                data: self.data[start..end].to_vec(),
                content_type: Some(String::from("audio/flac")),
            })
        }
    }

    #[test]
    fn parse_content_range_valid_and_invalid() -> Result<(), SubsonicError> {
        let with_total = parse_content_range("bytes 0-1023/4096")?;
        assert_eq!(with_total.start, 0);
        assert_eq!(with_total.end_inclusive, 1023);
        assert_eq!(with_total.total_size, Some(4096));

        let unknown = parse_content_range("bytes 512-1023/*")?;
        assert_eq!(unknown.total_size, None);

        assert!(parse_content_range("items 0-10/20").is_err());
        assert!(parse_content_range("bytes 100-50/200").is_err());
        assert!(parse_content_range("bytes 0-200/200").is_err());
        Ok(())
    }

    #[test]
    fn range_reader_seeks_without_fetching_offset_zero_and_caches() -> io::Result<()> {
        let len = 8 * 1024;
        let data: Vec<u8> = (0..len)
            .map(|i| u8::try_from(i % 251).unwrap_or(0))
            .collect();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let fetcher = MockFetcher {
            data: data.clone(),
            report_total: true,
            requests: Arc::clone(&requests),
        };
        let config = RangeStreamConfig {
            chunk_size: 1024,
            max_cached_chunks: 4,
        };
        let mut reader = HttpRangeReader::new(fetcher, None, config);

        // Seek straight to 5000 and read 256 bytes: must NOT request offset 0.
        assert_eq!(reader.seek(SeekFrom::Start(5000))?, 5000);
        let mut buf = [0_u8; 256];
        let mut read = 0;
        while read < buf.len() {
            let n = reader.read(&mut buf[read..])?;
            assert!(n > 0);
            read += n;
        }
        assert_eq!(&buf[..], &data[5000..5256]);

        let recorded = requests.lock().map(|g| g.clone()).unwrap_or_default();
        assert!(!recorded.is_empty());
        assert!(recorded.iter().all(|r| r.start() >= 4096));

        // Re-reading inside already cached chunk triggers zero new fetches.
        let before = recorded.len();
        reader.seek(SeekFrom::Start(4100))?;
        let mut small = [0_u8; 32];
        assert_eq!(reader.read(&mut small)?, 32);
        assert_eq!(&small[..], &data[4100..4132]);
        let after = requests.lock().map_or(0, |g| g.len());
        assert_eq!(after, before);

        // SeekFrom::End probes cleanly and negative seek errors.
        assert_eq!(
            reader.seek(SeekFrom::End(-16))?,
            u64::try_from(len - 16).unwrap_or(0)
        );
        let mut tail = [0_u8; 16];
        reader.read_exact(&mut tail)?;
        assert_eq!(&tail[..], &data[len - 16..]);
        assert_eq!(reader.read(&mut tail)?, 0);

        let neg = reader
            .seek(SeekFrom::Start(5))
            .and_then(|_| reader.seek(SeekFrom::Current(-10)));
        assert_eq!(
            neg.err().map(|e| e.kind()),
            Some(io::ErrorKind::InvalidInput)
        );
        Ok(())
    }
}
