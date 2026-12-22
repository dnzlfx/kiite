# Contract: Workspace Crate Boundaries

All 7 crates follow a strict unidirectional dependency graph centered on `psyonic-core`.

## Dependency Matrix

| Crate | Allowed Workspace Dependencies | External Role |
| --- | --- | --- |
| `psyonic-core` | *(none)* | Domain IDs, errors, server/library/playback types & queue logic |
| `psyonic-subsonic` | `psyonic-core` | OpenSubsonic/Navidrome REST client & `HTTP` Range stream reader |
| `psyonic-storage` | `psyonic-core` | `SQLite` + `FTS5` local library index, cover art & offline cache |
| `psyonic-audio` | `psyonic-core` | RT-safe 3-stage pipeline (`symphonia` + ring buffer + `cpal`) |
| `psyonic-desktop` | `psyonic-core` | Linux MPRIS (D-Bus), OS keyring, future Discord RPC |
| `psyonic-ui` | `psyonic-core` | Native `iced` (Elm/MVU) UI shell (ADR-001) |
| `psyonic-app` | All 6 crates above | Runtime wiring, command/event routing, background task spawning |

## Forbidden Dependencies

- Sibling domain crates (`subsonic`, `storage`, `audio`, `desktop`, `ui`) MUST NEVER depend on
  each other directly.
- `psyonic-core` MUST NEVER add external dependencies.
- `psyonic-audio` callbacks MUST NEVER allocate, lock, or perform I/O.
- Only `psyonic-desktop` interacts with OS credential storage; credentials are passed to
  `psyonic-subsonic` in memory via `psyonic-app` orchestration.

## Core Integration Contracts

- **`psyonic-subsonic`**: `SubsonicClient` trait + `SubsonicHttpClient` async API +
  `HttpRangeReader<ReqwestRangeFetcher>` (`Read + Seek` on blocking decoder thread).
- **`psyonic-storage`**: `LibraryStore` trait (extended with upsert, FTS5 search, artist/album/
  playlist reads, and cover art cache lookups).
- **`psyonic-audio`**: `AudioEngine` trait consuming `PlayerCommand` and emitting `PlayerEvent`
  without blocking the caller.
- **`psyonic-desktop`**: `DesktopBridge` trait consuming `&PlayerEvent` and publishing commands via
  an injected channel; `CredentialStore` trait backed by OS keyring.
- **`psyonic-ui`**: `UiShell` / `iced` MVU state receiving `PlayerEvent`s and library snapshots,
  emitting `PlayerCommand`s and UI intents.
