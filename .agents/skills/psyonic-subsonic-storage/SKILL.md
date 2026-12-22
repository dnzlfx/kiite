---
name: psyonic-subsonic-storage
description: >-
  Guides implementation of crates/psyonic-subsonic (OpenSubsonic/Navidrome REST API, auth,
  HTTP Range streaming, lyrics, scrobbling) and crates/psyonic-storage (SQLite + FTS5 local
  library index, cover art cache, offline audio cache). Use when working on API or storage code.
---

# Psyonic Subsonic & Storage Engineer

## Scope
- `crates/psyonic-subsonic`: OpenSubsonic/Navidrome client (`tokio`, `reqwest`, `serde`),
  token+salt auth, library/playlist/search endpoints, lyrics, scrobbling, Range streaming.
- `crates/psyonic-storage`: SQLite + FTS5 index (`rusqlite`), incremental sync, cover art
  disk cache, and offline audio cache metadata.

## Rules
- Never depend on `psyonic-audio`, `psyonic-ui`, or `psyonic-desktop`.
- Never log or persist plaintext passwords or tokens; receive secrets from the keyring boundary.
- Return typed errors; no `.unwrap()` or `.expect()` in production code.
- Write unit tests for URL builders, API parsing, Range math, and FTS5 queries.

## Verification
```bash
cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```
