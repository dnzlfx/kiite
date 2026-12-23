//! `SQLite` + `FTS5` implementation of local library persistence and cache metadata tracking.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use psyonic_core::{
    Album, AlbumId, Artist, ArtistId, CoverArtId, Playlist, PlaylistId, SearchResults, ServerId,
    ServerProfile, Track, TrackId,
};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::LibraryStore;
use crate::error::StorageError;
use crate::fts::build_fts5_prefix_query;
use crate::schema::configure_and_migrate;

/// Summary of the most recent synchronization for a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncSnapshot {
    pub server_id: ServerId,
    pub last_synced_at: Option<i64>,
    pub artist_count: u64,
    pub album_count: u64,
    pub track_count: u64,
}

/// Metadata row describing a cached cover artwork file on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverCacheEntry {
    pub server_id: ServerId,
    pub cover_art_id: CoverArtId,
    pub size_px: u32,
    pub file_path: PathBuf,
    pub byte_size: u64,
    pub last_used_at: i64,
}

/// Metadata row describing an offline cached audio file on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineTrackEntry {
    pub server_id: ServerId,
    pub track_id: TrackId,
    pub file_path: PathBuf,
    pub byte_size: u64,
    pub content_type: Option<String>,
    pub cached_at: i64,
    pub last_played_at: i64,
}

/// Thread-safe `SQLite` + `FTS5` library index and cache metadata store.
pub struct SqliteLibraryStore {
    conn: Mutex<Connection>,
}

impl SqliteLibraryStore {
    /// Opens or creates a `SQLite` database at `path`, creating parent directories as needed.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if directory creation, opening, or migration fails.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        configure_and_migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Opens an isolated in-memory `SQLite` database (ideal for tests).
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] if opening or migration fails.
    pub fn open_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        configure_and_migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn with_conn<T>(
        &self,
        op: impl FnOnce(&mut Connection) -> Result<T, StorageError>,
    ) -> Result<T, StorageError> {
        let mut guard = self.conn.lock().map_err(|_| StorageError::LockPoisoned)?;
        op(&mut guard)
    }

    /// Inserts or updates a non-secret server profile.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn upsert_server(&self, profile: &ServerProfile) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO servers (id, name, base_url, username, updated_at)
                 VALUES (?1, ?2, ?3, ?4, unixepoch())
                 ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name,
                   base_url = excluded.base_url,
                   username = excluded.username,
                   updated_at = excluded.updated_at",
                params![
                    profile.id.as_str(),
                    profile.name,
                    profile.base_url,
                    profile.username
                ],
            )?;
            Ok(())
        })
    }

    /// Fetches a server profile by ID.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning, `SQLite` failure, or invalid stored fields.
    pub fn get_server(&self, server_id: &ServerId) -> Result<Option<ServerProfile>, StorageError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, name, base_url, username FROM servers WHERE id = ?1",
                params![server_id.as_str()],
                row_to_server_profile,
            )
            .optional()
            .map_err(StorageError::from)?
            .transpose()
        })
    }

    /// Lists all configured server profiles ordered by display name.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning, `SQLite` failure, or invalid stored fields.
    pub fn list_servers(&self) -> Result<Vec<ServerProfile>, StorageError> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, base_url, username FROM servers ORDER BY name COLLATE NOCASE",
            )?;
            let rows = stmt.query_map([], row_to_server_profile)?;
            let mut servers = Vec::new();
            for row in rows {
                servers.push(row??);
            }
            Ok(servers)
        })
    }

    /// Deletes a server profile and all associated metadata and `FTS5` entries.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn delete_server(&self, server_id: &ServerId) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "DELETE FROM library_fts WHERE server_id = ?1",
                params![server_id.as_str()],
            )?;
            tx.execute(
                "DELETE FROM servers WHERE id = ?1",
                params![server_id.as_str()],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    /// Incrementally upserts artists and refreshes their `FTS5` index entries.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning, integer conversion, or `SQLite` failure.
    pub fn upsert_artists(
        &self,
        server_id: &ServerId,
        artists: &[Artist],
    ) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            upsert_artists_tx(&tx, server_id, artists)?;
            tx.commit()?;
            Ok(())
        })
    }

    /// Incrementally upserts albums and refreshes their `FTS5` index entries.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning, integer conversion, or `SQLite` failure.
    pub fn upsert_albums(
        &self,
        server_id: &ServerId,
        albums: &[Album],
    ) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            upsert_albums_tx(&tx, server_id, albums)?;
            tx.commit()?;
            Ok(())
        })
    }

    /// Incrementally upserts tracks and refreshes their `FTS5` index entries.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning, integer conversion, or `SQLite` failure.
    pub fn upsert_tracks(
        &self,
        server_id: &ServerId,
        tracks: &[Track],
    ) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            upsert_tracks_tx(&tx, server_id, tracks)?;
            tx.commit()?;
            Ok(())
        })
    }

    /// Upserts a playlist and replaces its ordered track references.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning, integer conversion, or `SQLite` failure.
    pub fn upsert_playlist(
        &self,
        server_id: &ServerId,
        playlist: &Playlist,
        track_ids: &[TrackId],
    ) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT INTO playlists (
                    server_id, id, name, comment, owner, is_public,
                    track_count, duration_ms, cover_art_id, created, changed
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(server_id, id) DO UPDATE SET
                    name = excluded.name,
                    comment = excluded.comment,
                    owner = excluded.owner,
                    is_public = excluded.is_public,
                    track_count = excluded.track_count,
                    duration_ms = excluded.duration_ms,
                    cover_art_id = excluded.cover_art_id,
                    created = excluded.created,
                    changed = excluded.changed",
                params![
                    server_id.as_str(),
                    playlist.id.as_str(),
                    playlist.name,
                    playlist.comment,
                    playlist.owner,
                    i64::from(playlist.public),
                    i64::from(playlist.track_count),
                    u64_to_i64(playlist.duration_ms, "playlist.duration_ms")?,
                    playlist.cover_art_id.as_ref().map(CoverArtId::as_str),
                    playlist.created,
                    playlist.changed,
                ],
            )?;
            tx.execute(
                "DELETE FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2",
                params![server_id.as_str(), playlist.id.as_str()],
            )?;
            let mut insert_item = tx.prepare(
                "INSERT INTO playlist_tracks (server_id, playlist_id, position, track_id)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (pos, track_id) in track_ids.iter().enumerate() {
                let pos_i64 = usize_to_i64(pos, "playlist.position")?;
                insert_item.execute(params![
                    server_id.as_str(),
                    playlist.id.as_str(),
                    pos_i64,
                    track_id.as_str()
                ])?;
            }
            drop(insert_item);
            tx.commit()?;
            Ok(())
        })
    }

    /// Deletes a playlist and its track membership rows from the local store.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn delete_playlist(
        &self,
        server_id: &ServerId,
        playlist_id: &PlaylistId,
    ) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM playlists WHERE server_id = ?1 AND id = ?2",
                params![server_id.as_str(), playlist_id.as_str()],
            )?;
            Ok(())
        })
    }

    /// Updates the starred/favorite flag for a cached track.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn set_track_starred(
        &self,
        server_id: &ServerId,
        track_id: &TrackId,
        starred: bool,
    ) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE tracks SET starred = ?3 WHERE server_id = ?1 AND id = ?2",
                params![server_id.as_str(), track_id.as_str(), i64::from(starred)],
            )?;
            Ok(())
        })
    }

    /// Updates the starred/favorite flag for a cached album.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn set_album_starred(
        &self,
        server_id: &ServerId,
        album_id: &AlbumId,
        starred: bool,
    ) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE albums SET starred = ?3 WHERE server_id = ?1 AND id = ?2",
                params![server_id.as_str(), album_id.as_str(), i64::from(starred)],
            )?;
            Ok(())
        })
    }

    /// Reads a non-secret UI preference value by key.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn get_pref(&self, key: &str) -> Result<Option<String>, StorageError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT value FROM app_prefs WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(StorageError::from)
        })
    }

    /// Stores a non-secret UI preference key/value pair.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn set_pref(&self, key: &str, value: &str) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO app_prefs (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
            Ok(())
        })
    }

    /// Lists all persisted non-secret UI preference key/value pairs.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn list_prefs(&self) -> Result<Vec<(String, String)>, StorageError> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare("SELECT key, value FROM app_prefs")?;
            let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    /// Atomically replaces all artists, albums, tracks, and `FTS5` entries for `server_id`.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning, integer conversion, or `SQLite` failure.
    pub fn replace_server_library(
        &self,
        server_id: &ServerId,
        artists: &[Artist],
        albums: &[Album],
        tracks: &[Track],
        synced_at_unix: i64,
    ) -> Result<SyncSnapshot, StorageError> {
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            let sid = server_id.as_str();
            tx.execute("DELETE FROM library_fts WHERE server_id = ?1", params![sid])?;
            tx.execute("DELETE FROM tracks WHERE server_id = ?1", params![sid])?;
            tx.execute("DELETE FROM albums WHERE server_id = ?1", params![sid])?;
            tx.execute("DELETE FROM artists WHERE server_id = ?1", params![sid])?;

            upsert_artists_tx(&tx, server_id, artists)?;
            upsert_albums_tx(&tx, server_id, albums)?;
            upsert_tracks_tx(&tx, server_id, tracks)?;

            let snapshot = write_sync_state_tx(&tx, server_id, synced_at_unix)?;
            tx.commit()?;
            Ok(snapshot)
        })
    }

    /// Recomputes library counts and records `synced_at_unix` in `sync_state`.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn record_sync_completed(
        &self,
        server_id: &ServerId,
        synced_at_unix: i64,
    ) -> Result<SyncSnapshot, StorageError> {
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            let snapshot = write_sync_state_tx(&tx, server_id, synced_at_unix)?;
            tx.commit()?;
            Ok(snapshot)
        })
    }

    /// Reads the last recorded synchronization snapshot for `server_id`.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning, `SQLite` failure, or corrupt counters.
    pub fn get_sync_state(
        &self,
        server_id: &ServerId,
    ) -> Result<Option<SyncSnapshot>, StorageError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT server_id, last_synced_at, artist_count, album_count, track_count
                 FROM sync_state WHERE server_id = ?1",
                params![server_id.as_str()],
                |row| {
                    let sid: String = row.get(0)?;
                    let last_synced_at: Option<i64> = row.get(1)?;
                    let artists: i64 = row.get(2)?;
                    let albums: i64 = row.get(3)?;
                    let tracks: i64 = row.get(4)?;
                    Ok((sid, last_synced_at, artists, albums, tracks))
                },
            )
            .optional()?
            .map(|(sid, last_synced_at, artists, albums, tracks)| {
                Ok(SyncSnapshot {
                    server_id: ServerId::new(sid),
                    last_synced_at,
                    artist_count: i64_to_u64(artists, "sync_state.artist_count")?,
                    album_count: i64_to_u64(albums, "sync_state.album_count")?,
                    track_count: i64_to_u64(tracks, "sync_state.track_count")?,
                })
            })
            .transpose()
        })
    }

    /// Lists all artists for `server_id` sorted alphabetically.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn list_artists(&self, server_id: &ServerId) -> Result<Vec<Artist>, StorageError> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, album_count, cover_art_id, starred
                 FROM artists WHERE server_id = ?1 ORDER BY name COLLATE NOCASE",
            )?;
            let rows = stmt.query_map(params![server_id.as_str()], row_to_artist)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row??);
            }
            Ok(out)
        })
    }

    /// Lists albums for `server_id`, optionally filtered by `artist_id`.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn list_albums(
        &self,
        server_id: &ServerId,
        artist_id: Option<&ArtistId>,
    ) -> Result<Vec<Album>, StorageError> {
        self.with_conn(|conn| {
            let mut out = Vec::new();
            if let Some(aid) = artist_id {
                let mut stmt = conn.prepare(
                    "SELECT id, title, artist_id, artist_name, year, genre,
                            track_count, duration_ms, cover_art_id, starred
                     FROM albums WHERE server_id = ?1 AND artist_id = ?2
                     ORDER BY COALESCE(year, 9999), title COLLATE NOCASE",
                )?;
                let rows = stmt.query_map(params![server_id.as_str(), aid.as_str()], row_to_album)?;
                for row in rows {
                    out.push(row??);
                }
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id, title, artist_id, artist_name, year, genre,
                            track_count, duration_ms, cover_art_id, starred
                     FROM albums WHERE server_id = ?1
                     ORDER BY artist_name COLLATE NOCASE, COALESCE(year, 9999), title COLLATE NOCASE",
                )?;
                let rows = stmt.query_map(params![server_id.as_str()], row_to_album)?;
                for row in rows {
                    out.push(row??);
                }
            }
            Ok(out)
        })
    }

    /// Lists up to `limit` tracks across `server_id` sorted by artist, album, disc, and track.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn list_tracks(
        &self,
        server_id: &ServerId,
        limit: usize,
    ) -> Result<Vec<Track>, StorageError> {
        let limit_i64 = usize_to_i64(limit.max(1), "list_tracks.limit")?;
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, title, album_id, album_title, artist_id, artist_name,
                        track_number, disc_number, duration_ms, bit_rate_kbps, sample_rate_hz,
                        bit_depth, channels, content_type, suffix, size_bytes, cover_art_id,
                        starred, replay_gain_track_db, replay_gain_album_db
                 FROM tracks
                 WHERE server_id = ?1
                 ORDER BY artist_name COLLATE NOCASE, COALESCE(album_title, '') COLLATE NOCASE,
                          COALESCE(disc_number, 1), COALESCE(track_number, 0), title COLLATE NOCASE
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![server_id.as_str(), limit_i64], row_to_track)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row??);
            }
            Ok(out)
        })
    }

    /// Lists tracks belonging to an album ordered by disc number and track number.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn list_album_tracks(
        &self,
        server_id: &ServerId,
        album_id: &AlbumId,
    ) -> Result<Vec<Track>, StorageError> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, title, album_id, album_title, artist_id, artist_name,
                        track_number, disc_number, duration_ms, bit_rate_kbps, sample_rate_hz,
                        bit_depth, channels, content_type, suffix, size_bytes, cover_art_id,
                        starred, replay_gain_track_db, replay_gain_album_db
                 FROM tracks
                 WHERE server_id = ?1 AND album_id = ?2
                 ORDER BY COALESCE(disc_number, 1), COALESCE(track_number, 0), title COLLATE NOCASE",
            )?;
            let rows =
                stmt.query_map(params![server_id.as_str(), album_id.as_str()], row_to_track)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row??);
            }
            Ok(out)
        })
    }

    /// Fetches a single track by ID.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn get_track(
        &self,
        server_id: &ServerId,
        track_id: &TrackId,
    ) -> Result<Option<Track>, StorageError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, title, album_id, album_title, artist_id, artist_name,
                        track_number, disc_number, duration_ms, bit_rate_kbps, sample_rate_hz,
                        bit_depth, channels, content_type, suffix, size_bytes, cover_art_id,
                        starred, replay_gain_track_db, replay_gain_album_db
                 FROM tracks WHERE server_id = ?1 AND id = ?2",
                params![server_id.as_str(), track_id.as_str()],
                row_to_track,
            )
            .optional()?
            .transpose()
        })
    }

    /// Lists all playlists for `server_id` ordered by name.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn list_playlists(&self, server_id: &ServerId) -> Result<Vec<Playlist>, StorageError> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, comment, owner, is_public, track_count, duration_ms,
                        cover_art_id, created, changed
                 FROM playlists WHERE server_id = ?1 ORDER BY name COLLATE NOCASE",
            )?;
            let rows = stmt.query_map(params![server_id.as_str()], row_to_playlist)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row??);
            }
            Ok(out)
        })
    }

    /// Returns total tracked byte size of the cover art disk cache.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn cover_cache_total_bytes(&self) -> Result<u64, StorageError> {
        self.with_conn(|conn| {
            let total_i64: i64 = conn.query_row(
                "SELECT COALESCE(SUM(byte_size), 0) FROM cover_cache",
                [],
                |row| row.get(0),
            )?;
            i64_to_u64(total_i64, "cover_cache.total_bytes")
        })
    }

    /// Removes all cover cache metadata rows and returns their file paths for disk cleanup.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn clear_cover_cache_entries(&self) -> Result<Vec<PathBuf>, StorageError> {
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut paths = Vec::new();
            {
                let mut stmt = tx.prepare("SELECT file_path FROM cover_cache")?;
                let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
                for row in rows {
                    paths.push(PathBuf::from(row?));
                }
            }
            tx.execute("DELETE FROM cover_cache", [])?;
            tx.commit()?;
            Ok(paths)
        })
    }

    /// Lists all offline-cached track IDs for `server_id`.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn list_offline_track_ids(
        &self,
        server_id: &ServerId,
    ) -> Result<Vec<TrackId>, StorageError> {
        self.with_conn(|conn| {
            let mut stmt =
                conn.prepare("SELECT track_id FROM offline_tracks WHERE server_id = ?1")?;
            let rows =
                stmt.query_map(params![server_id.as_str()], |row| row.get::<_, String>(0))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(TrackId::new(row?));
            }
            Ok(out)
        })
    }

    /// Lists tracks in a playlist preserving playlist order.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn list_playlist_tracks(
        &self,
        server_id: &ServerId,
        playlist_id: &PlaylistId,
    ) -> Result<Vec<Track>, StorageError> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT t.id, t.title, t.album_id, t.album_title, t.artist_id, t.artist_name,
                        t.track_number, t.disc_number, t.duration_ms, t.bit_rate_kbps,
                        t.sample_rate_hz, t.bit_depth, t.channels, t.content_type, t.suffix,
                        t.size_bytes, t.cover_art_id, t.starred,
                        t.replay_gain_track_db, t.replay_gain_album_db
                 FROM playlist_tracks pt
                 JOIN tracks t ON t.server_id = pt.server_id AND t.id = pt.track_id
                 WHERE pt.server_id = ?1 AND pt.playlist_id = ?2
                 ORDER BY pt.position ASC",
            )?;
            let rows = stmt.query_map(
                params![server_id.as_str(), playlist_id.as_str()],
                row_to_track,
            )?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row??);
            }
            Ok(out)
        })
    }

    /// Executes an instant local `FTS5` prefix search across artists, albums, and tracks.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn search(
        &self,
        server_id: &ServerId,
        query: &str,
        limit_per_kind: usize,
    ) -> Result<SearchResults, StorageError> {
        let Some(fts_query) = build_fts5_prefix_query(query) else {
            return Ok(SearchResults::default());
        };
        let limit = usize_to_i64(limit_per_kind.max(1), "search.limit_per_kind")?;
        let sid = server_id.as_str();

        self.with_conn(|conn| {
            let mut artist_stmt = conn.prepare(
                "SELECT a.id, a.name, a.album_count, a.cover_art_id, a.starred
                 FROM library_fts f
                 JOIN artists a ON a.server_id = f.server_id AND a.id = f.entity_id
                 WHERE f.server_id = ?1 AND f.entity_kind = 'artist' AND library_fts MATCH ?2
                 ORDER BY bm25(library_fts)
                 LIMIT ?3",
            )?;
            let mut artists = Vec::new();
            for row in artist_stmt.query_map(params![sid, fts_query, limit], row_to_artist)? {
                artists.push(row??);
            }

            let mut album_stmt = conn.prepare(
                "SELECT a.id, a.title, a.artist_id, a.artist_name, a.year, a.genre,
                        a.track_count, a.duration_ms, a.cover_art_id, a.starred
                 FROM library_fts f
                 JOIN albums a ON a.server_id = f.server_id AND a.id = f.entity_id
                 WHERE f.server_id = ?1 AND f.entity_kind = 'album' AND library_fts MATCH ?2
                 ORDER BY bm25(library_fts)
                 LIMIT ?3",
            )?;
            let mut albums = Vec::new();
            for row in album_stmt.query_map(params![sid, fts_query, limit], row_to_album)? {
                albums.push(row??);
            }

            let mut track_stmt = conn.prepare(
                "SELECT t.id, t.title, t.album_id, t.album_title, t.artist_id, t.artist_name,
                        t.track_number, t.disc_number, t.duration_ms, t.bit_rate_kbps,
                        t.sample_rate_hz, t.bit_depth, t.channels, t.content_type, t.suffix,
                        t.size_bytes, t.cover_art_id, t.starred,
                        t.replay_gain_track_db, t.replay_gain_album_db
                 FROM library_fts f
                 JOIN tracks t ON t.server_id = f.server_id AND t.id = f.entity_id
                 WHERE f.server_id = ?1 AND f.entity_kind = 'track' AND library_fts MATCH ?2
                 ORDER BY bm25(library_fts)
                 LIMIT ?3",
            )?;
            let mut tracks = Vec::new();
            for row in track_stmt.query_map(params![sid, fts_query, limit], row_to_track)? {
                tracks.push(row??);
            }

            Ok(SearchResults {
                artists,
                albums,
                tracks,
            })
        })
    }

    /// Inserts or updates metadata for a cached cover artwork file.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn record_cover_art(&self, entry: &CoverCacheEntry) -> Result<(), StorageError> {
        let path_str = entry
            .file_path
            .to_str()
            .ok_or_else(|| StorageError::InvalidData(String::from("non-UTF-8 cover cache path")))?;
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO cover_cache (
                    server_id, cover_art_id, size_px, file_path, byte_size, last_used_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(server_id, cover_art_id, size_px) DO UPDATE SET
                    file_path = excluded.file_path,
                    byte_size = excluded.byte_size,
                    last_used_at = excluded.last_used_at",
                params![
                    entry.server_id.as_str(),
                    entry.cover_art_id.as_str(),
                    i64::from(entry.size_px),
                    path_str,
                    u64_to_i64(entry.byte_size, "cover_cache.byte_size")?,
                    entry.last_used_at,
                ],
            )?;
            Ok(())
        })
    }

    /// Looks up a cover cache entry and updates its `last_used_at` timestamp for LRU tracking.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn get_cover_art_entry(
        &self,
        server_id: &ServerId,
        cover_art_id: &CoverArtId,
        size_px: u32,
        now_unix: i64,
    ) -> Result<Option<CoverCacheEntry>, StorageError> {
        self.with_conn(|conn| {
            let entry = conn
                .query_row(
                    "SELECT server_id, cover_art_id, size_px, file_path, byte_size, last_used_at
                     FROM cover_cache
                     WHERE server_id = ?1 AND cover_art_id = ?2 AND size_px = ?3",
                    params![
                        server_id.as_str(),
                        cover_art_id.as_str(),
                        i64::from(size_px)
                    ],
                    row_to_cover_cache_entry,
                )
                .optional()?
                .transpose()?;

            if entry.is_some() {
                conn.execute(
                    "UPDATE cover_cache SET last_used_at = ?4
                     WHERE server_id = ?1 AND cover_art_id = ?2 AND size_px = ?3",
                    params![
                        server_id.as_str(),
                        cover_art_id.as_str(),
                        i64::from(size_px),
                        now_unix
                    ],
                )?;
            }
            Ok(entry)
        })
    }

    /// Evicts oldest cover cache rows until total tracked bytes are at most `max_bytes`.
    ///
    /// Returns the evicted file paths so the caller can remove them from disk.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn prune_cover_cache_entries(&self, max_bytes: u64) -> Result<Vec<PathBuf>, StorageError> {
        self.with_conn(|conn| {
            let tx = conn.transaction()?;
            let total_i64: i64 = tx.query_row(
                "SELECT COALESCE(SUM(byte_size), 0) FROM cover_cache",
                [],
                |row| row.get(0),
            )?;
            let mut total = i64_to_u64(total_i64, "cover_cache.total_bytes")?;
            if total <= max_bytes {
                return Ok(Vec::new());
            }

            let candidates: Vec<(String, String, i64, String, u64)> = {
                let mut stmt = tx.prepare(
                    "SELECT server_id, cover_art_id, size_px, file_path, byte_size
                     FROM cover_cache
                     ORDER BY last_used_at ASC",
                )?;
                let rows = stmt.query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                })?;
                let mut collected = Vec::new();
                for row in rows {
                    let (sid, cid, sz, path, bytes_i64) = row?;
                    let bytes = i64_to_u64(bytes_i64, "cover_cache.byte_size")?;
                    collected.push((sid, cid, sz, path, bytes));
                }
                collected
            };

            let mut evicted = Vec::new();
            for (sid, cid, sz, path, bytes) in candidates {
                if total <= max_bytes {
                    break;
                }
                tx.execute(
                    "DELETE FROM cover_cache
                     WHERE server_id = ?1 AND cover_art_id = ?2 AND size_px = ?3",
                    params![sid, cid, sz],
                )?;
                total = total.saturating_sub(bytes);
                evicted.push(PathBuf::from(path));
            }

            tx.commit()?;
            Ok(evicted)
        })
    }

    /// Inserts or updates metadata for an offline cached audio track.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn record_offline_track(&self, entry: &OfflineTrackEntry) -> Result<(), StorageError> {
        let path_str = entry.file_path.to_str().ok_or_else(|| {
            StorageError::InvalidData(String::from("non-UTF-8 offline cache path"))
        })?;
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO offline_tracks (
                    server_id, track_id, file_path, byte_size, content_type,
                    cached_at, last_played_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(server_id, track_id) DO UPDATE SET
                    file_path = excluded.file_path,
                    byte_size = excluded.byte_size,
                    content_type = excluded.content_type,
                    cached_at = excluded.cached_at,
                    last_played_at = excluded.last_played_at",
                params![
                    entry.server_id.as_str(),
                    entry.track_id.as_str(),
                    path_str,
                    u64_to_i64(entry.byte_size, "offline_tracks.byte_size")?,
                    entry.content_type,
                    entry.cached_at,
                    entry.last_played_at,
                ],
            )?;
            Ok(())
        })
    }

    /// Fetches offline cache metadata for a specific track.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn get_offline_track(
        &self,
        server_id: &ServerId,
        track_id: &TrackId,
    ) -> Result<Option<OfflineTrackEntry>, StorageError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT server_id, track_id, file_path, byte_size, content_type,
                        cached_at, last_played_at
                 FROM offline_tracks WHERE server_id = ?1 AND track_id = ?2",
                params![server_id.as_str(), track_id.as_str()],
                row_to_offline_track_entry,
            )
            .optional()?
            .transpose()
        })
    }

    /// Deletes an offline cache metadata entry and returns its stored file path if present.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn remove_offline_track(
        &self,
        server_id: &ServerId,
        track_id: &TrackId,
    ) -> Result<Option<PathBuf>, StorageError> {
        self.with_conn(|conn| {
            let path: Option<String> = conn
                .query_row(
                    "SELECT file_path FROM offline_tracks WHERE server_id = ?1 AND track_id = ?2",
                    params![server_id.as_str(), track_id.as_str()],
                    |row| row.get(0),
                )
                .optional()?;
            if path.is_some() {
                conn.execute(
                    "DELETE FROM offline_tracks WHERE server_id = ?1 AND track_id = ?2",
                    params![server_id.as_str(), track_id.as_str()],
                )?;
            }
            Ok(path.map(PathBuf::from))
        })
    }

    /// Lists all offline cached track entries for `server_id`.
    ///
    /// # Errors
    ///
    /// Returns [`StorageError`] on lock poisoning or `SQLite` failure.
    pub fn list_offline_tracks(
        &self,
        server_id: &ServerId,
    ) -> Result<Vec<OfflineTrackEntry>, StorageError> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT server_id, track_id, file_path, byte_size, content_type,
                        cached_at, last_played_at
                 FROM offline_tracks WHERE server_id = ?1 ORDER BY cached_at DESC",
            )?;
            let rows = stmt.query_map(params![server_id.as_str()], row_to_offline_track_entry)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row??);
            }
            Ok(out)
        })
    }
}

impl LibraryStore for SqliteLibraryStore {
    fn is_track_cached(&self, track_id: &TrackId) -> bool {
        let Ok(guard) = self.conn.lock() else {
            return false;
        };
        let path: Option<String> = guard
            .query_row(
                "SELECT file_path FROM offline_tracks WHERE track_id = ?1 LIMIT 1",
                params![track_id.as_str()],
                |row| row.get(0),
            )
            .ok();
        drop(guard);
        path.is_some_and(|p| Path::new(&p).is_file())
    }
}

fn upsert_artists_tx(
    conn: &Connection,
    server_id: &ServerId,
    artists: &[Artist],
) -> Result<(), StorageError> {
    let mut upsert = conn.prepare(
        "INSERT INTO artists (server_id, id, name, album_count, cover_art_id, starred)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(server_id, id) DO UPDATE SET
            name = excluded.name,
            album_count = excluded.album_count,
            cover_art_id = excluded.cover_art_id,
            starred = excluded.starred",
    )?;
    let mut del_fts = conn.prepare(
        "DELETE FROM library_fts WHERE server_id = ?1 AND entity_kind = 'artist' AND entity_id = ?2",
    )?;
    let mut ins_fts = conn.prepare(
        "INSERT INTO library_fts (server_id, entity_kind, entity_id, title, subtitle)
         VALUES (?1, 'artist', ?2, ?3, '')",
    )?;

    let sid = server_id.as_str();
    for artist in artists {
        upsert.execute(params![
            sid,
            artist.id.as_str(),
            artist.name,
            artist.album_count.map(i64::from),
            artist.cover_art_id.as_ref().map(CoverArtId::as_str),
            i64::from(artist.starred),
        ])?;
        del_fts.execute(params![sid, artist.id.as_str()])?;
        ins_fts.execute(params![sid, artist.id.as_str(), artist.name])?;
    }
    Ok(())
}

fn upsert_albums_tx(
    conn: &Connection,
    server_id: &ServerId,
    albums: &[Album],
) -> Result<(), StorageError> {
    let mut upsert = conn.prepare(
        "INSERT INTO albums (
            server_id, id, title, artist_id, artist_name, year, genre,
            track_count, duration_ms, cover_art_id, starred
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(server_id, id) DO UPDATE SET
            title = excluded.title,
            artist_id = excluded.artist_id,
            artist_name = excluded.artist_name,
            year = excluded.year,
            genre = excluded.genre,
            track_count = excluded.track_count,
            duration_ms = excluded.duration_ms,
            cover_art_id = excluded.cover_art_id,
            starred = excluded.starred",
    )?;
    let mut del_fts = conn.prepare(
        "DELETE FROM library_fts WHERE server_id = ?1 AND entity_kind = 'album' AND entity_id = ?2",
    )?;
    let mut ins_fts = conn.prepare(
        "INSERT INTO library_fts (server_id, entity_kind, entity_id, title, subtitle)
         VALUES (?1, 'album', ?2, ?3, ?4)",
    )?;

    let sid = server_id.as_str();
    for album in albums {
        let duration_i64 = album
            .duration_ms
            .map(|d| u64_to_i64(d, "album.duration_ms"))
            .transpose()?;
        upsert.execute(params![
            sid,
            album.id.as_str(),
            album.title,
            album.artist_id.as_ref().map(ArtistId::as_str),
            album.artist_name,
            album.year.map(i64::from),
            album.genre,
            album.track_count.map(i64::from),
            duration_i64,
            album.cover_art_id.as_ref().map(CoverArtId::as_str),
            i64::from(album.starred),
        ])?;
        del_fts.execute(params![sid, album.id.as_str()])?;
        ins_fts.execute(params![
            sid,
            album.id.as_str(),
            album.title,
            album.artist_name
        ])?;
    }
    Ok(())
}

fn upsert_tracks_tx(
    conn: &Connection,
    server_id: &ServerId,
    tracks: &[Track],
) -> Result<(), StorageError> {
    let mut upsert = conn.prepare(
        "INSERT INTO tracks (
            server_id, id, title, album_id, album_title, artist_id, artist_name,
            track_number, disc_number, duration_ms, bit_rate_kbps, sample_rate_hz,
            bit_depth, channels, content_type, suffix, size_bytes, cover_art_id,
            starred, replay_gain_track_db, replay_gain_album_db
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
            ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21
         ) ON CONFLICT(server_id, id) DO UPDATE SET
            title = excluded.title,
            album_id = excluded.album_id,
            album_title = excluded.album_title,
            artist_id = excluded.artist_id,
            artist_name = excluded.artist_name,
            track_number = excluded.track_number,
            disc_number = excluded.disc_number,
            duration_ms = excluded.duration_ms,
            bit_rate_kbps = excluded.bit_rate_kbps,
            sample_rate_hz = excluded.sample_rate_hz,
            bit_depth = excluded.bit_depth,
            channels = excluded.channels,
            content_type = excluded.content_type,
            suffix = excluded.suffix,
            size_bytes = excluded.size_bytes,
            cover_art_id = excluded.cover_art_id,
            starred = excluded.starred,
            replay_gain_track_db = excluded.replay_gain_track_db,
            replay_gain_album_db = excluded.replay_gain_album_db",
    )?;
    let mut del_fts = conn.prepare(
        "DELETE FROM library_fts WHERE server_id = ?1 AND entity_kind = 'track' AND entity_id = ?2",
    )?;
    let mut ins_fts = conn.prepare(
        "INSERT INTO library_fts (server_id, entity_kind, entity_id, title, subtitle)
         VALUES (?1, 'track', ?2, ?3, ?4)",
    )?;

    let sid = server_id.as_str();
    for track in tracks {
        let duration_i64 = u64_to_i64(track.duration_ms, "track.duration_ms")?;
        let size_i64 = track
            .size_bytes
            .map(|s| u64_to_i64(s, "track.size_bytes"))
            .transpose()?;
        let subtitle = track.album_title.as_deref().map_or_else(
            || track.artist_name.clone(),
            |alb| format!("{} {alb}", track.artist_name),
        );
        upsert.execute(params![
            sid,
            track.id.as_str(),
            track.title,
            track.album_id.as_ref().map(AlbumId::as_str),
            track.album_title,
            track.artist_id.as_ref().map(ArtistId::as_str),
            track.artist_name,
            track.track_number.map(i64::from),
            track.disc_number.map(i64::from),
            duration_i64,
            track.bit_rate_kbps.map(i64::from),
            track.sample_rate_hz.map(i64::from),
            track.bit_depth.map(i64::from),
            track.channels.map(i64::from),
            track.content_type,
            track.suffix,
            size_i64,
            track.cover_art_id.as_ref().map(CoverArtId::as_str),
            i64::from(track.starred),
            track.replay_gain_track_db.map(f64::from),
            track.replay_gain_album_db.map(f64::from),
        ])?;
        del_fts.execute(params![sid, track.id.as_str()])?;
        ins_fts.execute(params![sid, track.id.as_str(), track.title, subtitle])?;
    }
    Ok(())
}

fn write_sync_state_tx(
    conn: &Connection,
    server_id: &ServerId,
    synced_at_unix: i64,
) -> Result<SyncSnapshot, StorageError> {
    let sid = server_id.as_str();
    let artist_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM artists WHERE server_id = ?1",
        params![sid],
        |row| row.get(0),
    )?;
    let album_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM albums WHERE server_id = ?1",
        params![sid],
        |row| row.get(0),
    )?;
    let track_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM tracks WHERE server_id = ?1",
        params![sid],
        |row| row.get(0),
    )?;

    conn.execute(
        "INSERT INTO sync_state (server_id, last_synced_at, artist_count, album_count, track_count)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(server_id) DO UPDATE SET
            last_synced_at = excluded.last_synced_at,
            artist_count = excluded.artist_count,
            album_count = excluded.album_count,
            track_count = excluded.track_count",
        params![sid, synced_at_unix, artist_count, album_count, track_count],
    )?;

    Ok(SyncSnapshot {
        server_id: server_id.clone(),
        last_synced_at: Some(synced_at_unix),
        artist_count: i64_to_u64(artist_count, "sync_state.artist_count")?,
        album_count: i64_to_u64(album_count, "sync_state.album_count")?,
        track_count: i64_to_u64(track_count, "sync_state.track_count")?,
    })
}

fn row_to_server_profile(row: &Row<'_>) -> rusqlite::Result<Result<ServerProfile, StorageError>> {
    let id: String = row.get(0)?;
    let name: String = row.get(1)?;
    let base_url: String = row.get(2)?;
    let username: String = row.get(3)?;
    Ok(ServerProfile::new(ServerId::new(id), name, base_url, username).map_err(StorageError::from))
}

fn row_to_artist(row: &Row<'_>) -> rusqlite::Result<Result<Artist, StorageError>> {
    let id: String = row.get(0)?;
    let name: String = row.get(1)?;
    let album_count: Option<i64> = row.get(2)?;
    let cover_art_id: Option<String> = row.get(3)?;
    let starred: i64 = row.get(4)?;
    Ok((|| {
        Ok(Artist {
            id: ArtistId::new(id),
            name,
            album_count: album_count
                .map(|v| i64_to_u32(v, "artist.album_count"))
                .transpose()?,
            cover_art_id: cover_art_id.map(CoverArtId::new),
            starred: starred != 0,
        })
    })())
}

fn row_to_album(row: &Row<'_>) -> rusqlite::Result<Result<Album, StorageError>> {
    let id: String = row.get(0)?;
    let title: String = row.get(1)?;
    let artist_id: Option<String> = row.get(2)?;
    let artist_name: String = row.get(3)?;
    let year: Option<i64> = row.get(4)?;
    let genre: Option<String> = row.get(5)?;
    let track_count: Option<i64> = row.get(6)?;
    let duration_ms: Option<i64> = row.get(7)?;
    let cover_art_id: Option<String> = row.get(8)?;
    let starred: i64 = row.get(9)?;
    Ok((|| {
        Ok(Album {
            id: AlbumId::new(id),
            title,
            artist_id: artist_id.map(ArtistId::new),
            artist_name,
            year: year.map(|v| i64_to_u16(v, "album.year")).transpose()?,
            genre,
            track_count: track_count
                .map(|v| i64_to_u32(v, "album.track_count"))
                .transpose()?,
            duration_ms: duration_ms
                .map(|v| i64_to_u64(v, "album.duration_ms"))
                .transpose()?,
            cover_art_id: cover_art_id.map(CoverArtId::new),
            starred: starred != 0,
        })
    })())
}

fn row_to_track(row: &Row<'_>) -> rusqlite::Result<Result<Track, StorageError>> {
    let id: String = row.get(0)?;
    let title: String = row.get(1)?;
    let album_id: Option<String> = row.get(2)?;
    let album_title: Option<String> = row.get(3)?;
    let artist_id: Option<String> = row.get(4)?;
    let artist_name: String = row.get(5)?;
    let track_number: Option<i64> = row.get(6)?;
    let disc_number: Option<i64> = row.get(7)?;
    let duration_ms: i64 = row.get(8)?;
    let bit_rate_kbps: Option<i64> = row.get(9)?;
    let sample_rate_hz: Option<i64> = row.get(10)?;
    let bit_depth: Option<i64> = row.get(11)?;
    let channels: Option<i64> = row.get(12)?;
    let content_type: Option<String> = row.get(13)?;
    let suffix: Option<String> = row.get(14)?;
    let size_bytes: Option<i64> = row.get(15)?;
    let cover_art_id: Option<String> = row.get(16)?;
    let starred: i64 = row.get(17)?;
    let rg_track: Option<f64> = row.get(18)?;
    let rg_album: Option<f64> = row.get(19)?;

    Ok((|| {
        Ok(Track {
            id: TrackId::new(id),
            title,
            album_id: album_id.map(AlbumId::new),
            album_title,
            artist_id: artist_id.map(ArtistId::new),
            artist_name,
            track_number: track_number
                .map(|v| i64_to_u32(v, "track.track_number"))
                .transpose()?,
            disc_number: disc_number
                .map(|v| i64_to_u32(v, "track.disc_number"))
                .transpose()?,
            duration_ms: i64_to_u64(duration_ms, "track.duration_ms")?,
            bit_rate_kbps: bit_rate_kbps
                .map(|v| i64_to_u32(v, "track.bit_rate_kbps"))
                .transpose()?,
            sample_rate_hz: sample_rate_hz
                .map(|v| i64_to_u32(v, "track.sample_rate_hz"))
                .transpose()?,
            bit_depth: bit_depth
                .map(|v| i64_to_u8(v, "track.bit_depth"))
                .transpose()?,
            channels: channels
                .map(|v| i64_to_u8(v, "track.channels"))
                .transpose()?,
            content_type,
            suffix,
            size_bytes: size_bytes
                .map(|v| i64_to_u64(v, "track.size_bytes"))
                .transpose()?,
            cover_art_id: cover_art_id.map(CoverArtId::new),
            starred: starred != 0,
            replay_gain_track_db: rg_track.map(f64_to_f32),
            replay_gain_album_db: rg_album.map(f64_to_f32),
        })
    })())
}

fn row_to_playlist(row: &Row<'_>) -> rusqlite::Result<Result<Playlist, StorageError>> {
    let id: String = row.get(0)?;
    let name: String = row.get(1)?;
    let comment: Option<String> = row.get(2)?;
    let owner: Option<String> = row.get(3)?;
    let is_public: i64 = row.get(4)?;
    let track_count: i64 = row.get(5)?;
    let duration_ms: i64 = row.get(6)?;
    let cover_art_id: Option<String> = row.get(7)?;
    let created: Option<String> = row.get(8)?;
    let changed: Option<String> = row.get(9)?;
    Ok((|| {
        Ok(Playlist {
            id: PlaylistId::new(id),
            name,
            comment,
            owner,
            public: is_public != 0,
            track_count: i64_to_u32(track_count, "playlist.track_count")?,
            duration_ms: i64_to_u64(duration_ms, "playlist.duration_ms")?,
            cover_art_id: cover_art_id.map(CoverArtId::new),
            created,
            changed,
        })
    })())
}

fn row_to_cover_cache_entry(
    row: &Row<'_>,
) -> rusqlite::Result<Result<CoverCacheEntry, StorageError>> {
    let server_id: String = row.get(0)?;
    let cover_art_id: String = row.get(1)?;
    let size_px: i64 = row.get(2)?;
    let file_path: String = row.get(3)?;
    let byte_size: i64 = row.get(4)?;
    let last_used_at: i64 = row.get(5)?;
    Ok((|| {
        Ok(CoverCacheEntry {
            server_id: ServerId::new(server_id),
            cover_art_id: CoverArtId::new(cover_art_id),
            size_px: i64_to_u32(size_px, "cover_cache.size_px")?,
            file_path: PathBuf::from(file_path),
            byte_size: i64_to_u64(byte_size, "cover_cache.byte_size")?,
            last_used_at,
        })
    })())
}

fn row_to_offline_track_entry(
    row: &Row<'_>,
) -> rusqlite::Result<Result<OfflineTrackEntry, StorageError>> {
    let server_id: String = row.get(0)?;
    let track_id: String = row.get(1)?;
    let file_path: String = row.get(2)?;
    let byte_size: i64 = row.get(3)?;
    let content_type: Option<String> = row.get(4)?;
    let cached_at: i64 = row.get(5)?;
    let last_played_at: i64 = row.get(6)?;
    Ok((|| {
        Ok(OfflineTrackEntry {
            server_id: ServerId::new(server_id),
            track_id: TrackId::new(track_id),
            file_path: PathBuf::from(file_path),
            byte_size: i64_to_u64(byte_size, "offline_tracks.byte_size")?,
            content_type,
            cached_at,
            last_played_at,
        })
    })())
}

fn u64_to_i64(value: u64, field: &str) -> Result<i64, StorageError> {
    i64::try_from(value).map_err(|_| StorageError::InvalidData(format!("{field} overflows i64")))
}

fn usize_to_i64(value: usize, field: &str) -> Result<i64, StorageError> {
    i64::try_from(value).map_err(|_| StorageError::InvalidData(format!("{field} overflows i64")))
}

fn i64_to_u64(value: i64, field: &str) -> Result<u64, StorageError> {
    u64::try_from(value).map_err(|_| StorageError::InvalidData(format!("{field} is negative")))
}

fn i64_to_u32(value: i64, field: &str) -> Result<u32, StorageError> {
    u32::try_from(value).map_err(|_| StorageError::InvalidData(format!("{field} out of u32 range")))
}

fn i64_to_u16(value: i64, field: &str) -> Result<u16, StorageError> {
    u16::try_from(value).map_err(|_| StorageError::InvalidData(format!("{field} out of u16 range")))
}

fn i64_to_u8(value: i64, field: &str) -> Result<u8, StorageError> {
    u8::try_from(value).map_err(|_| StorageError::InvalidData(format!("{field} out of u8 range")))
}

#[allow(clippy::cast_possible_truncation)]
const fn f64_to_f32(value: f64) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_server(id: &str) -> Result<ServerProfile, StorageError> {
        Ok(ServerProfile::new(
            ServerId::new(id),
            format!("Server {id}"),
            "https://music.example.com",
            "alice",
        )?)
    }

    fn sample_track(id: &str, title: &str, artist: &str, album: &str, num: u32) -> Track {
        Track {
            id: TrackId::new(id),
            title: title.to_owned(),
            album_id: Some(AlbumId::new("alb-1")),
            album_title: Some(album.to_owned()),
            artist_id: Some(ArtistId::new("art-1")),
            artist_name: artist.to_owned(),
            track_number: Some(num),
            disc_number: Some(1),
            duration_ms: 210_000,
            bit_rate_kbps: Some(900),
            sample_rate_hz: Some(44_100),
            bit_depth: Some(16),
            channels: Some(2),
            content_type: Some(String::from("audio/flac")),
            suffix: Some(String::from("flac")),
            size_bytes: Some(25_000_000),
            cover_art_id: Some(CoverArtId::new("cov-1")),
            starred: false,
            replay_gain_track_db: Some(-6.5),
            replay_gain_album_db: Some(-5.2),
        }
    }

    #[test]
    fn schema_reopens_idempotently_on_disk() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let db_path = dir.path().join("nested").join("library.db");
        let srv = sample_server("srv-1")?;

        {
            let store = SqliteLibraryStore::open(&db_path)?;
            store.upsert_server(&srv)?;
        }
        let reopened = SqliteLibraryStore::open(&db_path)?;
        assert_eq!(reopened.get_server(&srv.id)?, Some(srv));
        Ok(())
    }

    #[test]
    fn replace_browse_fts5_diacritics_and_server_isolation() -> Result<(), StorageError> {
        let store = SqliteLibraryStore::open_in_memory()?;
        let s1 = sample_server("srv-1")?;
        let s2 = sample_server("srv-2")?;
        store.upsert_server(&s1)?;
        store.upsert_server(&s2)?;

        let artist = Artist {
            id: ArtistId::new("art-1"),
            name: String::from("Café del Mar"),
            album_count: Some(1),
            cover_art_id: None,
            starred: true,
        };
        let album = Album {
            id: AlbumId::new("alb-1"),
            title: String::from("Sunset Sessions"),
            artist_id: Some(ArtistId::new("art-1")),
            artist_name: String::from("Café del Mar"),
            year: Some(2001),
            genre: Some(String::from("Ambient")),
            track_count: Some(2),
            duration_ms: Some(420_000),
            cover_art_id: Some(CoverArtId::new("cov-1")),
            starred: false,
        };
        let t1 = sample_track("t1", "Breeze", "Café del Mar", "Sunset Sessions", 2);
        let t2 = sample_track("t2", "Horizon", "Café del Mar", "Sunset Sessions", 1);

        let snap = store.replace_server_library(&s1.id, &[artist], &[album], &[t1, t2], 1000)?;
        assert_eq!(snap.artist_count, 1);
        assert_eq!(snap.album_count, 1);
        assert_eq!(snap.track_count, 2);

        // Album track ordering by track_number.
        let ordered = store.list_album_tracks(&s1.id, &AlbumId::new("alb-1"))?;
        assert_eq!(ordered[0].id, TrackId::new("t2"));
        assert_eq!(ordered[1].id, TrackId::new("t1"));

        // Diacritic-insensitive prefix FTS5 search.
        let res = store.search(&s1.id, "cafe sun", 10)?;
        assert_eq!(res.tracks.len(), 2);

        // Server isolation.
        let other = store.search(&s2.id, "cafe", 10)?;
        assert!(other.is_empty());

        // Malicious FTS5 syntax must not error.
        let weird = store.search(&s1.id, "\"OR * (:", 10)?;
        assert!(weird.is_empty());

        // Playlist ordering & timestamps.
        let playlist = Playlist {
            id: PlaylistId::new("pl-1"),
            name: String::from("Evening"),
            comment: None,
            owner: Some(String::from("alice")),
            public: false,
            track_count: 2,
            duration_ms: 420_000,
            cover_art_id: None,
            created: Some(String::from("2026-01-15T10:00:00Z")),
            changed: Some(String::from("2026-02-01T12:00:00Z")),
        };
        store.upsert_playlist(&s1.id, &playlist, &[TrackId::new("t1"), TrackId::new("t2")])?;
        let saved_pls = store.list_playlists(&s1.id)?;
        assert_eq!(
            saved_pls[0].created.as_deref(),
            Some("2026-01-15T10:00:00Z")
        );
        let pl_tracks = store.list_playlist_tracks(&s1.id, &PlaylistId::new("pl-1"))?;
        assert_eq!(pl_tracks[0].id, TrackId::new("t1"));
        assert_eq!(pl_tracks[1].id, TrackId::new("t2"));

        // Track/album starring and playlist deletion.
        store.set_track_starred(&s1.id, &TrackId::new("t1"), true)?;
        assert!(
            store
                .get_track(&s1.id, &TrackId::new("t1"))?
                .is_some_and(|t| t.starred)
        );
        store.set_album_starred(&s1.id, &AlbumId::new("alb-1"), true)?;
        store.delete_playlist(&s1.id, &PlaylistId::new("pl-1"))?;
        assert!(store.list_playlists(&s1.id)?.is_empty());

        // App preferences round-trip.
        store.set_pref("brand.app_title", "My Player")?;
        assert_eq!(
            store.get_pref("brand.app_title")?.as_deref(),
            Some("My Player")
        );
        assert_eq!(store.list_prefs()?.len(), 1);

        // Cascade delete cleans up FTS5 too.
        store.delete_server(&s1.id)?;
        assert!(store.list_artists(&s1.id)?.is_empty());
        assert!(store.search(&s1.id, "cafe", 10)?.is_empty());
        Ok(())
    }

    #[test]
    fn bulk_insert_1000_tracks_and_search() -> Result<(), StorageError> {
        let store = SqliteLibraryStore::open_in_memory()?;
        let s1 = sample_server("srv-1")?;
        store.upsert_server(&s1)?;

        let tracks: Vec<Track> = (0..1000)
            .map(|i| {
                let title = if i == 777 {
                    String::from("Dayvan Cowboy")
                } else {
                    format!("Synthetic Song {i}")
                };
                sample_track(&format!("trk-{i}"), &title, "Boards of Canada", "LP", i)
            })
            .collect();

        store.upsert_tracks(&s1.id, &tracks)?;
        let res = store.search(&s1.id, "dayvan cow", 10)?;
        assert_eq!(res.tracks.len(), 1);
        assert_eq!(res.tracks[0].id, TrackId::new("trk-777"));
        Ok(())
    }
}
