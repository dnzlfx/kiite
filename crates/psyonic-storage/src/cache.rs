//! Disk-backed cover art LRU cache and offline audio file cache.

use std::fmt::Write as _;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use psyonic_core::{CoverArtId, ServerId, TrackId};

use crate::error::StorageError;
use crate::store::{CoverCacheEntry, OfflineTrackEntry, SqliteLibraryStore};

/// Encodes an arbitrary identifier into a lowercase hex path segment.
///
/// Prevents path traversal (e.g. `../evil`) regardless of characters returned by remote servers.
fn encode_hex_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.as_bytes() {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn sanitize_extension(suffix: Option<&str>) -> Option<String> {
    let cleaned: String = suffix?
        .trim()
        .trim_start_matches('.')
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(12)
        .collect();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_ascii_lowercase())
    }
}

fn write_bytes_atomically(dest: &Path, bytes: &[u8]) -> Result<(), StorageError> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_name = dest.file_name().map_or_else(
        || String::from("cache.tmp"),
        |n| format!("{}.tmp", n.to_string_lossy()),
    );
    let tmp_path = dest.with_file_name(tmp_name);
    fs::write(&tmp_path, bytes)?;
    fs::rename(&tmp_path, dest)?;
    Ok(())
}

/// Bounded LRU disk cache for cover artwork coordinated with [`SqliteLibraryStore`].
#[derive(Debug, Clone)]
pub struct CoverArtDiskCache {
    root_dir: PathBuf,
    max_bytes: u64,
}

impl CoverArtDiskCache {
    /// Creates a new cover art cache rooted at `root_dir` capped at `max_bytes`.
    #[must_use]
    pub fn new(root_dir: impl Into<PathBuf>, max_bytes: u64) -> Self {
        Self {
            root_dir: root_dir.into(),
            max_bytes,
        }
    }

    /// Returns the cache root directory.
    #[must_use]
    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    /// Writes artwork bytes atomically, records metadata, and evicts oldest files if over budget.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on filesystem or `SQLite` failures.
    pub fn put(
        &self,
        store: &SqliteLibraryStore,
        server_id: &ServerId,
        cover_art_id: &CoverArtId,
        size_px: u32,
        bytes: &[u8],
        now_unix: i64,
    ) -> Result<PathBuf, StorageError> {
        let server_seg = encode_hex_segment(server_id.as_str());
        let cover_seg = encode_hex_segment(cover_art_id.as_str());
        let dest = self
            .root_dir
            .join(server_seg)
            .join(format!("{cover_seg}_{size_px}.img"));

        write_bytes_atomically(&dest, bytes)?;

        let byte_size = u64::try_from(bytes.len()).unwrap_or(0);
        let entry = CoverCacheEntry {
            server_id: server_id.clone(),
            cover_art_id: cover_art_id.clone(),
            size_px,
            file_path: dest.clone(),
            byte_size,
            last_used_at: now_unix,
        };
        store.record_cover_art(&entry)?;

        for evicted in store.prune_cover_cache_entries(self.max_bytes)? {
            match fs::remove_file(evicted) {
                Ok(()) => {}
                Err(err) if err.kind() == ErrorKind::NotFound => {}
                Err(err) => return Err(err.into()),
            }
        }

        Ok(dest)
    }

    /// Reads cached artwork bytes if present on disk, touching its LRU timestamp.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on `SQLite` failure or non-`NotFound` I/O errors.
    pub fn get(
        &self,
        store: &SqliteLibraryStore,
        server_id: &ServerId,
        cover_art_id: &CoverArtId,
        size_px: u32,
        now_unix: i64,
    ) -> Result<Option<Vec<u8>>, StorageError> {
        let Some(entry) = store.get_cover_art_entry(server_id, cover_art_id, size_px, now_unix)?
        else {
            return Ok(None);
        };
        match fs::read(&entry.file_path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err.into()),
        }
    }
}

/// Disk cache for offline audio tracks coordinated with [`SqliteLibraryStore`].
#[derive(Debug, Clone)]
pub struct OfflineAudioCache {
    root_dir: PathBuf,
}

impl OfflineAudioCache {
    /// Creates a new offline audio cache rooted at `root_dir`.
    #[must_use]
    pub fn new(root_dir: impl Into<PathBuf>) -> Self {
        Self {
            root_dir: root_dir.into(),
        }
    }

    /// Returns the cache root directory.
    #[must_use]
    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    /// Writes audio bytes atomically and registers the track in `offline_tracks`.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on filesystem or `SQLite` failures.
    #[allow(clippy::too_many_arguments)]
    pub fn put(
        &self,
        store: &SqliteLibraryStore,
        server_id: &ServerId,
        track_id: &TrackId,
        suffix: Option<&str>,
        content_type: Option<&str>,
        bytes: &[u8],
        now_unix: i64,
    ) -> Result<PathBuf, StorageError> {
        let server_seg = encode_hex_segment(server_id.as_str());
        let track_seg = encode_hex_segment(track_id.as_str());
        let file_name = sanitize_extension(suffix).map_or_else(
            || format!("{track_seg}.audio"),
            |ext| format!("{track_seg}.{ext}"),
        );
        let dest = self.root_dir.join(server_seg).join(file_name);
        write_bytes_atomically(&dest, bytes)?;

        let entry = OfflineTrackEntry {
            server_id: server_id.clone(),
            track_id: track_id.clone(),
            file_path: dest.clone(),
            byte_size: u64::try_from(bytes.len()).unwrap_or(0),
            content_type: content_type.map(ToOwned::to_owned),
            cached_at: now_unix,
            last_played_at: now_unix,
        };
        store.record_offline_track(&entry)?;
        Ok(dest)
    }

    /// Returns the local path to a cached audio file if metadata exists and the file is present.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on `SQLite` failures.
    pub fn get_path(
        &self,
        store: &SqliteLibraryStore,
        server_id: &ServerId,
        track_id: &TrackId,
    ) -> Result<Option<PathBuf>, StorageError> {
        let Some(entry) = store.get_offline_track(server_id, track_id)? else {
            return Ok(None);
        };
        if entry.file_path.is_file() {
            Ok(Some(entry.file_path))
        } else {
            Ok(None)
        }
    }

    /// Removes an offline track's metadata entry and underlying file on disk.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on `SQLite` failure or non-`NotFound` I/O errors.
    pub fn remove(
        &self,
        store: &SqliteLibraryStore,
        server_id: &ServerId,
        track_id: &TrackId,
    ) -> Result<bool, StorageError> {
        let Some(path) = store.remove_offline_track(server_id, track_id)? else {
            return Ok(false);
        };
        match fs::remove_file(path) {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
            Err(err) => Err(err.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LibraryStore;

    #[test]
    fn cover_cache_prevents_traversal_and_evicts_lru() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SqliteLibraryStore::open_in_memory()?;
        let cache = CoverArtDiskCache::new(dir.path().join("covers"), 10);
        let sid = ServerId::new("../evil-server");

        let p1 = cache.put(
            &store,
            &sid,
            &CoverArtId::new("../../a"),
            300,
            b"123456",
            10,
        )?;
        assert!(p1.starts_with(cache.root_dir()));
        assert_eq!(
            cache.get(&store, &sid, &CoverArtId::new("../../a"), 300, 15)?,
            Some(b"123456".to_vec())
        );

        let p2 = cache.put(&store, &sid, &CoverArtId::new("b"), 300, b"abcdef", 20)?;
        // Total 12 > max_bytes 10 -> oldest (`p1`) must be evicted from DB and disk.
        assert!(!p1.exists());
        assert!(p2.exists());
        assert_eq!(
            cache.get(&store, &sid, &CoverArtId::new("../../a"), 300, 25)?,
            None
        );
        assert_eq!(
            cache.get(&store, &sid, &CoverArtId::new("b"), 300, 25)?,
            Some(b"abcdef".to_vec())
        );
        Ok(())
    }

    #[test]
    fn offline_audio_cache_tracks_presence_and_removes() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SqliteLibraryStore::open_in_memory()?;
        let cache = OfflineAudioCache::new(dir.path().join("audio"));
        let sid = ServerId::new("srv-1");
        let tid = TrackId::new("trk-1");

        assert!(!store.is_track_cached(&tid));
        let path = cache.put(
            &store,
            &sid,
            &tid,
            Some(".FLAC"),
            Some("audio/flac"),
            b"fake-flac-bytes",
            100,
        )?;
        assert!(path.starts_with(cache.root_dir()));
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("flac"));
        assert!(store.is_track_cached(&tid));
        assert_eq!(cache.get_path(&store, &sid, &tid)?, Some(path.clone()));

        assert!(cache.remove(&store, &sid, &tid)?);
        assert!(!path.exists());
        assert!(!store.is_track_cached(&tid));
        assert!(!cache.remove(&store, &sid, &tid)?);
        Ok(())
    }
}
