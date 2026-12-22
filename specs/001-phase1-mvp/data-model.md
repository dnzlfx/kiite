# Data Model: Psyonic Phase 1 MVP

This model connects the domain contracts in `crates/psyonic-core` with the planned local
persistence layer in `crates/psyonic-storage`.

## Core Domain Entities (`psyonic-core`)

| Entity | Module | Key Fields | Validation / Invariants |
| --- | --- | --- | --- |
| `ServerProfile` | `server.rs` | `id: ServerId`, `name`, `base_url`, `username` | Non-empty trimmed `id`/`name`/`username`; `base_url` must use `http://` or `https://` with non-empty host; trailing `/` stripped. **No secret fields.** |
| `ServerCapabilities` | `server.rs` | `api_version`, `server_type`, `server_version`, `open_subsonic`, `supports_form_post`, `supports_transcode_offset` | Populated from `ping.view` and `getOpenSubsonicExtensions.view`. |
| `ByteRange` | `server.rs` | `start: u64`, `end_exclusive: u64` | Half-open `[start, end_exclusive)` with `start < end_exclusive`. Formats `bytes=start-(end_exclusive-1)`. |
| `Artist` | `library.rs` | `id: ArtistId`, `name`, `album_count`, `cover_art_id`, `starred` | `starred` derived from presence of Subsonic timestamp. |
| `Album` | `library.rs` | `id: AlbumId`, `title`, `artist_id`, `artist_name`, `year`, `genre`, `track_count`, `duration_ms`, `cover_art_id`, `starred` | Subsonic duration in seconds converted via `saturating_mul(1_000)`. |
| `Track` | `library.rs` | `id: TrackId`, `title`, `album_id`, `album_title`, `artist_id`, `artist_name`, `track_number`, `disc_number`, `duration_ms`, `bit_rate_kbps`, `sample_rate_hz`, `bit_depth`, `channels`, `content_type`, `suffix`, `size_bytes`, `cover_art_id`, `starred`, `replay_gain_track_db`, `replay_gain_album_db` | `replay_gain_*` populated from OpenSubsonic `replayGain` when present. |
| `Playlist` | `library.rs` | `id: PlaylistId`, `name`, `comment`, `owner`, `public`, `track_count`, `duration_ms`, `cover_art_id` | Owned/shared playlist metadata. |
| `QueueItem` / `PlayQueue` | `playback.rs` | `items: Vec<QueueItem>`, `current_index: Option<usize>`, `repeat: RepeatMode`, `shuffle: bool` | `current_index` stays in bounds or `None`; `remove` adjusts cursor; volume clamped to `0..=100`. |
| `Lyrics` | `psyonic-subsonic::dto` | `artist`, `title`, `lang`, `synced`, `lines: Vec<SyncedLyricLine>`, `plain_text` | Supports OpenSubsonic structured/synced and unsynced lyrics. |

## State Transitions

- **`ConnectionStatus`**: `Disconnected` -> `Connecting` -> `Connected` | `AuthFailed` |
  `Unreachable(String)`.
- **`PlaybackState`**: `Stopped` -> `Loading` -> `Playing` <-> `Paused` -> `Stopped`.
- **`SyncPhase`**: `Idle` -> `FetchingArtists` -> `FetchingAlbums` -> `FetchingTracks` ->
  `Indexing` -> `Completed` | `Failed(String)`.
- **`RepeatMode` transitions on `PlayQueue::next()`**:
  - `Off`: advances index until end, then clears `current_index` to `None` and returns `None`.
  - `All`: wraps from last index back to `0`.
  - `One`: stays on current index.
- **`RepeatMode` transitions on `PlayQueue::previous()`**:
  - `Off`: decrements index down to `0`; at `0`, retains `Some(0)` and returns `None`.
  - `All`: wraps from `0` to `len - 1`.
  - `One`: stays on current index.

## Planned SQLite + FTS5 Schema (`psyonic-storage`)

```sql
-- Non-secret server metadata (passwords/tokens live exclusively in OS keyring)
CREATE TABLE servers (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    base_url    TEXT NOT NULL,
    username    TEXT NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE artists (
    server_id     TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    id            TEXT NOT NULL,
    name          TEXT NOT NULL,
    album_count   INTEGER,
    cover_art_id  TEXT,
    starred       INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (server_id, id)
);

CREATE TABLE albums (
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

CREATE TABLE tracks (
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

CREATE TABLE playlists (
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

CREATE TABLE playlist_tracks (
    server_id    TEXT NOT NULL,
    playlist_id  TEXT NOT NULL,
    position     INTEGER NOT NULL,
    track_id     TEXT NOT NULL,
    PRIMARY KEY (server_id, playlist_id, position),
    FOREIGN KEY (server_id, playlist_id) REFERENCES playlists(server_id, id) ON DELETE CASCADE
);

-- Unified full-text search index (prefix queries supported)
CREATE VIRTUAL TABLE library_fts USING fts5(
    server_id UNINDEXED,
    entity_kind UNINDEXED,   -- 'artist' | 'album' | 'track'
    entity_id UNINDEXED,
    title,
    subtitle,
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TABLE cover_cache (
    server_id     TEXT NOT NULL,
    cover_art_id  TEXT NOT NULL,
    size_px       INTEGER NOT NULL DEFAULT 0,
    file_path     TEXT NOT NULL,
    byte_size     INTEGER NOT NULL,
    last_used_at  INTEGER NOT NULL,
    PRIMARY KEY (server_id, cover_art_id, size_px)
);

CREATE TABLE sync_state (
    server_id       TEXT PRIMARY KEY REFERENCES servers(id) ON DELETE CASCADE,
    last_synced_at  INTEGER,
    artist_count    INTEGER NOT NULL DEFAULT 0,
    album_count     INTEGER NOT NULL DEFAULT 0,
    track_count     INTEGER NOT NULL DEFAULT 0
);
```
