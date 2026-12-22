# Implementation Plan: Psyonic Phase 1 MVP

**Branch**: `001-phase1-mvp` | **Date**: 2026-12-22 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `/specs/001-phase1-mvp/spec.md`

## Summary

Psyonic Phase 1 MVP delivers a 100% pure-Rust native desktop music client for Navidrome and
OpenSubsonic-compatible servers with zero Tauri, React, Electron, or WebView dependencies. The
architecture uses a strict 7-crate unidirectional Cargo workspace centered on dependency-free
`psyonic-core`, combining:

- `psyonic-subsonic`: async OpenSubsonic/Navidrome REST client with token+salt auth (`MD5` +
  `zeroize` secret hygiene) and bounded `HTTP` Range `Read + Seek` streaming for instant lossless
  seeking.
- `psyonic-storage`: local `SQLite` + `FTS5` library index, incremental sync, and disk-backed
  cover art cache.
- `psyonic-audio`: 3-stage real-time safe playback pipeline (`symphonia` decoder thread ->
  lock-free SPSC ring buffer -> `cpal` output callback).
- `psyonic-desktop`: Linux MPRIS media controls (D-Bus via `zbus`) and OS keyring credential
  storage (`keyring`).
- `psyonic-ui`: native `iced` (Elm/MVU) UI shell per ADR-001 targeting Linux Wayland-first (+ X11),
  portable to macOS and Windows.
- `psyonic-app`: binary entrypoint wiring all sibling crates together.

## Technical Context

**Language/Version**: Rust stable, `edition = "2024"` (`rustc 1.97+`)

**Primary Dependencies**:
- `psyonic-core`: zero external dependencies (`std` only)
- `psyonic-subsonic`: `tokio`, `reqwest` (`rustls`), `serde`, `serde_json`, `thiserror`, `url`,
  `md-5`, `hex`, `getrandom`, `zeroize`
- `psyonic-storage`: `rusqlite` (bundled + `FTS5`), `thiserror`, `serde`
- `psyonic-audio`: `symphonia`, `cpal`, lock-free SPSC ring buffer (`ringbuf` / `rtrb`), `thiserror`
- `psyonic-desktop`: `zbus` (MPRIS D-Bus on Linux), `keyring`, `thiserror`
- `psyonic-ui`: `iced` (per ADR-001; added when UI view implementation starts)

**Storage**: Local `SQLite` database (WAL mode) with `FTS5` full-text index, disk-backed cover art
cache, and OS keyring for server secrets.

**Testing**: `cargo test --workspace` (unit tests, deterministic local HTTP mock tests for
`psyonic-subsonic`, in-memory `SQLite` + `FTS5` tests, ring-buffer/RT-safety tests) plus
`cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all -- --check`.

**Target Platform**: Linux (Wayland-first + X11), keeping architecture portable for macOS and
Windows.

**Project Type**: Native desktop application (7-crate Cargo workspace).

**Performance Goals**:
- Server setup and authentication completed in under 60 seconds (`SC-001`).
- Local `FTS5` search results returned in under 100 ms on 50,000+ track libraries (`SC-002`).
- `HTTP` Range seek on 50+ MB FLAC resumes playback in under 1 second on LAN without downloading
  from byte 0 (`SC-003`).
- Zero audible dropouts in `cpal` output callbacks during library browsing/searching (`SC-004`).
- Idle memory footprint under 150 MB RSS while browsing a cached library (`SC-005`).
- MPRIS state/track/position updates reflected within 500 ms (`SC-006`).

**Constraints**:
- Zero Tauri, React, Electron, or WebView dependencies.
- Strict real-time audio safety in `cpal` callbacks (zero heap allocations, locks, or I/O).
- Zero `.unwrap()` or `.expect()` in library and test targets.
- Credentials stored exclusively in the OS keyring; never logged or persisted in plaintext.
- Strict unidirectional crate dependencies centered on `psyonic-core`.

**Scale/Scope**: Phase 1 MVP covers 1 active server profile, libraries of 50,000+ tracks, and 5
prioritized user stories (`US1`–`US5`). Advanced DSP, full offline album downloads, and Discord
Rich Presence are deferred to Phase 2.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Gate Requirement | Pre-Research | Post-Design |
| --- | --- | --- | --- |
| I. Pure-Rust Native Desktop & Zero WebView | `iced` (ADR-001), Linux Wayland-first (+ X11), no Tauri/React/WebView | PASS | PASS |
| II. Unidirectional 7-Crate Workspace Boundaries | `psyonic-core` has 0 deps; sibling crates never cross-import; wire in `psyonic-app` | PASS | PASS |
| III. Real-Time Audio Safety (NON-NEGOTIABLE) | 3-stage pipeline; zero allocs/locks/I/O inside `cpal` callback | PASS | PASS |
| IV. Explicit Error Handling & Zero Panics | Typed errors (`thiserror`/`CoreError`); zero `.unwrap()`/`.expect()` | PASS | PASS |
| V. Secrets & Credential Isolation | OS keyring only; `ServerProfile` excludes secrets; redacted `Debug`/URLs | PASS | PASS |
| VI. Test-First Verification & Quality Gates | Unit/integration tests + `fmt`, `clippy -D warnings`, `test --workspace` | PASS | PASS |

## Project Structure

### Documentation (this feature)

```text
specs/001-phase1-mvp/
├── spec.md                         # Feature specification
├── plan.md                         # This file (/speckit-plan output)
├── research.md                     # Phase 0 architectural & crate research
├── data-model.md                   # Phase 1 entities, validation & SQLite schema
├── quickstart.md                   # Phase 1 validation & verification guide
├── checklists/
│   └── requirements.md             # Spec quality checklist (16/16 pass)
└── contracts/
    ├── crate-boundaries.md         # Workspace dependency & trait contracts
    └── subsonic-api.md             # OpenSubsonic/Navidrome REST & Range contracts
```

### Source Code (repository root)

```text
crates/
├── psyonic-core/       # Zero-dep domain IDs, errors, server, library, playback contracts
├── psyonic-subsonic/   # OpenSubsonic/Navidrome REST client & HTTP Range stream reader
├── psyonic-storage/    # SQLite + FTS5 local library index & cover art cache
├── psyonic-audio/      # RT-safe symphonia + cpal + lock-free ring buffer pipeline
├── psyonic-desktop/    # MPRIS D-Bus media controls & OS keyring credential storage
├── psyonic-ui/         # Native iced (Elm/MVU) UI shell (ADR-001)
└── psyonic-app/        # Binary entrypoint orchestrating all crates
```

**Structure Decision**: Retain the existing 7-crate Cargo workspace without introducing extra
helper crates. Phase 1 design artifacts map cleanly onto existing crate boundaries documented in
`contracts/crate-boundaries.md`.

## Complexity Tracking

No constitution violations require justification.
