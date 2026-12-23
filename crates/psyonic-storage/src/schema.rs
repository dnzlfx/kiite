//! `SQLite` schema pragmas and migrations for `psyonic-storage`.

use rusqlite::Connection;

use crate::error::StorageError;

/// Current `SQLite` user schema version managed by this crate.
pub const SCHEMA_VERSION: i32 = 3;

const SCHEMA_V1_SQL: &str = r"
CREATE TABLE IF NOT EXISTS servers (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    base_url    TEXT NOT NULL,
    username    TEXT NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS artists (
    server_id     TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    id            TEXT NOT NULL,
    name          TEXT NOT NULL,
    album_count   INTEGER,
    cover_art_id  TEXT,
    starred       INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (server_id, id)
);

CREATE TABLE IF NOT EXISTS albums (
    server_id     TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    id            TEXT NOT NULL,
    title         TEXT NOT NULL,
    artist_id     TEXT,
    artist_name   TEXT NOT NULL,
    year          INTEGER,
    genre         TEXT,
    track_count   INTEGER,
    duration_ms   INTEGER,
    cover_art_id  TEXT,
    starred       INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (server_id, id)
);

CREATE TABLE IF NOT EXISTS tracks (
    server_id             TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    id                    TEXT NOT NULL,
    title                 TEXT NOT NULL,
    album_id              TEXT,
    album_title           TEXT,
    artist_id             TEXT,
    artist_name           TEXT NOT NULL,
    track_number          INTEGER,
    disc_number           INTEGER,
    duration_ms           INTEGER NOT NULL,
    bit_rate_kbps         INTEGER,
    sample_rate_hz        INTEGER,
    bit_depth             INTEGER,
    channels              INTEGER,
    content_type          TEXT,
    suffix                TEXT,
    size_bytes            INTEGER,
    cover_art_id          TEXT,
    starred               INTEGER NOT NULL DEFAULT 0,
    replay_gain_track_db  REAL,
    replay_gain_album_db  REAL,
    PRIMARY KEY (server_id, id)
);

CREATE TABLE IF NOT EXISTS playlists (
    server_id     TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    id            TEXT NOT NULL,
    name          TEXT NOT NULL,
    comment       TEXT,
    owner         TEXT,
    is_public     INTEGER NOT NULL DEFAULT 0,
    track_count   INTEGER NOT NULL DEFAULT 0,
    duration_ms   INTEGER NOT NULL DEFAULT 0,
    cover_art_id  TEXT,
    PRIMARY KEY (server_id, id)
);

CREATE TABLE IF NOT EXISTS playlist_tracks (
    server_id    TEXT NOT NULL,
    playlist_id  TEXT NOT NULL,
    position     INTEGER NOT NULL,
    track_id     TEXT NOT NULL,
    PRIMARY KEY (server_id, playlist_id, position),
    FOREIGN KEY (server_id, playlist_id) REFERENCES playlists(server_id, id) ON DELETE CASCADE
);

CREATE VIRTUAL TABLE IF NOT EXISTS library_fts USING fts5(
    server_id UNINDEXED,
    entity_kind UNINDEXED,
    entity_id UNINDEXED,
    title,
    subtitle,
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TABLE IF NOT EXISTS cover_cache (
    server_id     TEXT NOT NULL,
    cover_art_id  TEXT NOT NULL,
    size_px       INTEGER NOT NULL DEFAULT 0,
    file_path     TEXT NOT NULL,
    byte_size     INTEGER NOT NULL,
    last_used_at  INTEGER NOT NULL,
    PRIMARY KEY (server_id, cover_art_id, size_px)
);

CREATE TABLE IF NOT EXISTS offline_tracks (
    server_id       TEXT NOT NULL,
    track_id        TEXT NOT NULL,
    file_path       TEXT NOT NULL,
    byte_size       INTEGER NOT NULL,
    content_type    TEXT,
    cached_at       INTEGER NOT NULL,
    last_played_at  INTEGER NOT NULL,
    PRIMARY KEY (server_id, track_id)
);

CREATE TABLE IF NOT EXISTS sync_state (
    server_id       TEXT PRIMARY KEY REFERENCES servers(id) ON DELETE CASCADE,
    last_synced_at  INTEGER,
    artist_count    INTEGER NOT NULL DEFAULT 0,
    album_count     INTEGER NOT NULL DEFAULT 0,
    track_count     INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_albums_artist ON albums(server_id, artist_id);
CREATE INDEX IF NOT EXISTS idx_tracks_album ON tracks(server_id, album_id);
CREATE INDEX IF NOT EXISTS idx_tracks_artist ON tracks(server_id, artist_id);
CREATE INDEX IF NOT EXISTS idx_cover_cache_lru ON cover_cache(last_used_at);
CREATE INDEX IF NOT EXISTS idx_offline_tracks_track_id ON offline_tracks(track_id);
";

/// Applies connection pragmas (`foreign_keys`, `WAL`, `busy_timeout`) and runs migrations.
///
/// # Errors
///
/// Returns [`StorageError::Sqlite`] if any pragma or migration statement fails.
pub fn configure_and_migrate(conn: &Connection) -> Result<(), StorageError> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA busy_timeout = 5000;",
    )?;

    let current_version: i32 = conn.query_row("PRAGMA user_version;", [], |row| row.get(0))?;
    if current_version < 1 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(SCHEMA_V1_SQL)?;
        tx.execute_batch("PRAGMA user_version = 1;")?;
        tx.commit()?;
    }
    if current_version < 2 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_prefs (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            PRAGMA user_version = 2;",
        )?;
        tx.commit()?;
    }
    if current_version < 3 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(
            "ALTER TABLE playlists ADD COLUMN created TEXT;
             ALTER TABLE playlists ADD COLUMN changed TEXT;
             PRAGMA user_version = 3;",
        )?;
        tx.commit()?;
    }

    Ok(())
}
