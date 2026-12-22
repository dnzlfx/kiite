# Phase 0 Research: Psyonic Phase 1 MVP

This document captures technical decisions, rationale, and rejected alternatives for Phase 1.

## 1. OpenSubsonic / Navidrome Authentication & Secret Hygiene

- **Decision**: Use Subsonic 1.13+ token+salt authentication (`t = hex(MD5(password + salt))`,
  `s = hex(16 random OS bytes)`, `v = 1.16.1`, `c = Psyonic`, `f = json`) with `zeroize` wrappers
  on in-memory secret strings and redacted `Debug` / URL error formatting. Probe server capabilities
  via `ping.view` and optional `getOpenSubsonicExtensions.view`.
- **Rationale**: Token+salt avoids transmitting plaintext passwords on every request while remaining
  universally supported by Navidrome and OpenSubsonic servers. `reqwest` errors embed full URLs by
  default, so stripping query parameters (`without_url()` / `redact_url_for_log`) prevents leaking
  `t` or `s` into logs or UI errors.
- **Alternatives considered**:
  - Hex-encoded plaintext password (`p=enc:...`): weaker on the wire; only useful for legacy pre-1.13
    servers not targeted in Phase 1.
  - Storing passwords in config/SQLite: rejected outright by Constitution Principle V.

## 2. HTTP Range Streaming & Seeking for Large Lossless Files

- **Decision**: Implement `HttpRangeReader<F>` backed by a `RangeFetcher` trait implementing
  `std::io::Read + std::io::Seek`, using a bounded LRU chunk cache (default `256 KiB` chunks,
  `16` cached chunks = `4 MiB` max in flight per active stream). Handle both `206 Partial Content`
  (parsing `Content-Range`) and servers that reply `200 OK` (slicing safely to requested bounds).
- **Rationale**: Seeking in a 50+ MB FLAC file only fetches the chunk covering the target byte
  offset, avoiding downloading from byte 0. Abstracting `RangeFetcher` makes `HttpRangeReader`
  deterministically unit-testable without network access.
- **Alternatives considered**:
  - Full-file download before playback: violates `FR-009` and `SC-003`.
  - Unbounded in-memory stream buffer: causes excessive RAM growth on long hi-res albums.

## 3. Local Library Index & Cover Art Cache

- **Decision**: Use `SQLite` in WAL mode (`rusqlite`, bundled) with an `FTS5` virtual table using
  the `unicode61` tokenizer (prefix queries enabled) indexing artists, albums, and tracks. Store
  downloaded cover art bytes on disk keyed by server+cover ID and track metadata in `cover_cache`.
- **Rationale**: `SQLite` + `FTS5` delivers sub-100ms local searches across 50,000+ tracks with
  zero external daemon and atomic transactional sync updates. Disk-backed artwork avoids re-fetching
  and keeps memory bounded.
- **Alternatives considered**:
  - Pure in-memory JSON index: higher startup latency and RSS growth on large libraries.
  - Tantivy full-text engine: adds significant crate/compile footprint unnecessary for 50k–200k
    track libraries where `FTS5` is already more than fast enough.

## 4. Real-Time Safe Audio Playback Pipeline

- **Decision**: Implement a strict 3-stage pipeline in `psyonic-audio`:
  `HttpRangeReader/cache -> dedicated decoder thread (symphonia) -> lock-free SPSC ring buffer ->
  cpal output callback`. Control signals (pause/play/volume/seek generation) use lock-free atomics
  or non-blocking SPSC command channels.
- **Rationale**: Guarantees zero heap allocations, zero blocking locks, and zero filesystem or
  network I/O inside the `cpal` callback (Constitution Principle III).
- **Alternatives considered**:
  - Decoding directly inside the `cpal` callback: causes audible dropouts and violates RT-safety.
  - `rodio` high-level sink: hides buffering/seeking semantics and introduces mutex contention that
    conflicts with strict RT-safety and custom HTTP Range seeking.

## 5. Native Pure-Rust GUI Toolkit (ADR-001)

- **Decision**: Use `iced` (Elm/MVU architecture) targeting Linux Wayland-first (+ X11), portable
  to macOS and Windows. Keep `iced` out of `crates/psyonic-ui/Cargo.toml` until UI view work begins.
- **Rationale**: Recorded in [ADR-001](../../docs/adr/0001-gui-toolkit-and-target-platforms.md).
  Pure Rust, zero C/GTK runtime dependencies, and MVU maps directly to `PlayerCommand`/`PlayerEvent`.
- **Alternatives considered**: `gpui` (fast-moving API coupled to Zed) and `gtk4-rs` (C runtime
  dependencies, heavier cross-platform packaging).

## 6. Desktop Integrations (MPRIS & OS Keyring)

- **Decision**: Use `zbus` on Linux for MPRIS (`org.mpris.MediaPlayer2` and `.Player`) behind the
  `DesktopBridge` trait in `psyonic-desktop`, and `keyring` for OS credential storage across Linux
  (Secret Service), macOS (Keychain), and Windows (Credential Manager).
- **Rationale**: Isolates all platform-specific APIs in `psyonic-desktop` while preserving a
  portable core and UI layer.
- **Alternatives considered**: Plaintext fallback credential file (rejected by Constitution
  Principle V and `FR-002`).
