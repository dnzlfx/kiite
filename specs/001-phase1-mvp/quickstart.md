# Quickstart: Validating Psyonic Phase 1 MVP

## Prerequisites

- Rust stable (`edition = "2024"`, `rustc 1.97+`) with `rustfmt` and `clippy`.
- Linux desktop environment (Wayland or X11) for desktop/UI integration stages.
- Optional: A reachable Navidrome/OpenSubsonic server for live smoke testing (automated tests use
  local mocks and require no external server).

## Mandatory Workspace Quality Gates

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

All three commands must exit `0` with zero warnings and zero test failures.

## Targeted Crate Checks

- **Domain contracts (`psyonic-core`)**: `cargo test -p psyonic-core`
  - Verifies IDs, `ServerProfile` validation, `ByteRange` math, volume clamping, and `PlayQueue`
    transitions across all repeat modes.
- **OpenSubsonic client & Range reader (`psyonic-subsonic`)**: `cargo test -p psyonic-subsonic`
  - Verifies Subsonic MD5 token+salt vector, secret redaction in `Debug`/URLs, JSON DTO decoding,
    `HttpRangeReader` chunk caching and seeking without fetching offset 0, and end-to-end local
    HTTP mock tests. See [subsonic-api.md](./contracts/subsonic-api.md).
- **Local storage (`psyonic-storage`, upcoming `Psyonic-eso`)**: `cargo test -p psyonic-storage`
  - Validates schema from [data-model.md](./data-model.md) and `FTS5` query latency.
- **Audio engine (`psyonic-audio`, upcoming `Psyonic-7s3`)**: `cargo test -p psyonic-audio`
  - Validates lock-free ring buffer and decode/output separation.
- **Desktop integrations (`psyonic-desktop`, upcoming `Psyonic-fu7`)**:
  `cargo test -p psyonic-desktop`
  - Validates MPRIS event mapping and keyring abstraction.

## End-to-End Validation Flow (Once `psyonic-app` Is Wired)

1. Launch `cargo run -p psyonic-app`.
2. Configure server URL, username, and password; confirm OS keyring stores secret and `ping`
   succeeds (`SC-001`).
3. Run initial library sync and confirm artists/albums/tracks populate with instant search
   (`SC-002`).
4. Play a 50+ MB FLAC track, seek to ~70%, and verify playback resumes quickly via targeted Range
   requests without downloading from byte 0 (`SC-003`).
5. Scroll large lists and search during playback; confirm zero audible dropouts (`SC-004`).
6. Exercise play/pause/next/previous/seek via OS media controls (MPRIS) and verify timely updates
   (`SC-006`).
