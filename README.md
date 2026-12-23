# Kiite

A native desktop music client for Navidrome and OpenSubsonic-compatible servers, inspired by
[Psysonic](https://github.com/Psysonic/psysonic) and written from scratch in 100% pure Rust
(zero Tauri, React, or WebView dependencies).

## Goals

- Native performance and low RAM footprint on Linux (Wayland-first) and beyond.
- Real-time safe audio pipeline (`symphonia` + `cpal` + lock-free ring buffers).
- Local-first library indexing (SQLite + FTS5) and instant HTTP Range streaming.
- Modular Cargo workspace with strict unidirectional crate boundaries.

## Workspace Crates

| Crate | Responsibility |
| --- | --- |
| `psyonic-core` | Shared domain types (`TrackId`, `PlaybackState`, `PlayerCommand`, `PlayerEvent`). Zero external deps. |
| `psyonic-subsonic` | OpenSubsonic / Navidrome API client, HTTP Range streaming, lyrics, scrobbling. |
| `psyonic-storage` | Local SQLite + FTS5 library index, cover art cache, offline track cache. |
| `psyonic-audio` | Real-time safe audio engine, decoding, gapless/crossfade, resampling, EQ, LUFS. |
| `psyonic-desktop` | Desktop integrations: MPRIS media controls, Discord Rich Presence, OS keyring. |
| `psyonic-ui` | Native Rust UI shell (toolkit selection deferred to ADR-001). |
| `psyonic-app` | Binary entrypoint wiring all crates together. |

## Development Commands

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p psyonic-app
```

## AI Workflow

This repository is configured **Antigravity-first** (`GEMINI.md`, `.agents/skills/`,
`.agents/hooks.json`, Spec Kit `agy`), alongside Beads, Graphify, Serena (`rust-analyzer`),
and Roborev (`.opencode/` + `.claude/` fallback for automated commit reviews).

```bash
bd ready                 # Next actionable tasks
bd prime                 # Durable project context
graphify update .        # Refresh knowledge graph
roborev status           # Review daemon status
roborev review --branch  # Branch-level code review
```

See `GEMINI.md` and `AGENTS.md` for architecture invariants and agent rules.
