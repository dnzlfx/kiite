<!--
Sync Impact Report
- Version change: Template -> 1.0.0
- Modified principles:
  - [PRINCIPLE_1_NAME] -> I. Pure-Rust Native Desktop & Zero WebView
  - [PRINCIPLE_2_NAME] -> II. Unidirectional 7-Crate Workspace Boundaries
  - [PRINCIPLE_3_NAME] -> III. Real-Time Audio Safety (NON-NEGOTIABLE)
  - [PRINCIPLE_4_NAME] -> IV. Explicit Error Handling & Zero Panics in Library Code
  - [PRINCIPLE_5_NAME] -> V. Secrets & Credential Isolation
  - (Added) -> VI. Test-First Verification & Mandatory Quality Gates
- Added sections:
  - Architecture & Technology Standards
  - Development Workflow & Quality Gates
  - Governance
- Removed sections: None
- Follow-up TODOs: None
-->

# Psyonic Constitution

## Core Principles

### I. Pure-Rust Native Desktop & Zero WebView

Psyonic MUST remain a 100% pure-Rust native desktop application. It MUST NOT embed Tauri, React,
Electron, Node.js, or any WebView runtime. The UI layer MUST use the native GUI toolkit approved
in ADR-001 (`iced`, Elm/MVU architecture) targeting Linux Wayland-first (with X11 support) while
preserving portability to macOS and Windows.

**Rationale**: Native rendering keeps memory usage low, eliminates web-engine startup latency,
and guarantees predictable responsiveness on Linux desktops.

### II. Unidirectional 7-Crate Workspace Boundaries

The Cargo workspace MUST maintain a strict unidirectional dependency graph centered on
`psyonic-core`:

- `psyonic-core` MUST have zero external dependencies and own all shared domain types, IDs,
  errors, and message contracts.
- `psyonic-subsonic`, `psyonic-storage`, `psyonic-audio`, `psyonic-desktop`, and `psyonic-ui`
  MUST depend only on `psyonic-core` plus domain-appropriate external crates.
- Sibling domain crates MUST NEVER cross-import each other directly.
- All cross-crate orchestration and runtime wiring MUST live in `psyonic-app`.

**Rationale**: Enforcing strict crate boundaries preserves independent testability, prevents
accidental coupling between audio, UI, networking, and storage, and keeps incremental rebuilds fast.

### III. Real-Time Audio Safety (NON-NEGOTIABLE)

Inside every `cpal` audio output callback in `psyonic-audio`, code MUST be strictly real-time safe:

- Zero heap allocations (`Vec`, `String`, `Box`, formatting, or dynamic resizing).
- Zero blocking locks, mutexes, condition waits, or blocking channel operations.
- Zero filesystem or network I/O.

Audio playback MUST flow through the 3-stage pipeline:
`network/cache -> decoder thread -> lock-free ring buffer -> audio callback`.

**Rationale**: Even brief allocations, locks, or I/O waits inside the audio callback cause audible
glitches, dropouts, and buffer underruns regardless of CPU speed.

### IV. Explicit Error Handling & Zero Panics in Library Code

Production library code and test targets MUST NOT rely on `.unwrap()` or `.expect()`. Workspace
Clippy lints (`clippy::all`, `clippy::pedantic`, `clippy::unwrap_used`, `clippy::expect_used`,
`unsafe_code = "warn"`) MUST pass cleanly under `-D warnings`. Recoverable failures MUST be
modeled and propagated with explicit, typed errors.

**Rationale**: Explicit error propagation prevents silent crashes on malformed server responses,
network interruptions, corrupted media files, or unavailable desktop services.

### V. Secrets & Credential Isolation

Server passwords, authentication tokens, salts, and session secrets MUST be stored exclusively in
the operating system keyring via `psyonic-desktop`. Credentials MUST NEVER be persisted in
plaintext configuration files, local SQLite databases, logs, error messages, or version control.
Domain structs such as `ServerProfile` MUST exclude secret fields.

**Rationale**: Isolating secrets inside OS-backed credential storage minimizes exposure risk and
prevents accidental leaks through backups, logs, or bug reports.

### VI. Test-First Verification & Mandatory Quality Gates

Domain contracts, state transitions, and protocol parsers MUST be covered by deterministic unit
or integration tests. Before completing any code change, all three workspace gates MUST pass:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

**Rationale**: Automated gates verify formatting, static safety, strict lints, and behavioral
correctness consistently across every crate before integration.

## Architecture & Technology Standards

- **Language & Toolchain**: Rust stable, `edition = "2024"`, managed with `rustfmt`, `clippy`,
  and `rust-analyzer`.
- **GUI Toolkit (ADR-001)**: `iced` (Elm/MVU) in `psyonic-ui`. UI threads MUST never block on
  network calls, SQLite queries, image decoding, or audio I/O. Lists MUST be designed for
  virtualization and cover art textures MUST use a bounded async cache.
- **Target Platforms**: Linux Wayland-first (+ X11) for Phase 1; OS-specific integrations stay
  isolated in `psyonic-desktop` so macOS and Windows portability remains intact.
- **Streaming & API**: OpenSubsonic / Navidrome REST client in `psyonic-subsonic` with token+salt
  authentication and HTTP Range streaming for seeking large lossless files without downloading from
  byte 0.
- **Local Storage**: SQLite + FTS5 metadata index, disk-backed cover art cache, and offline track
  cache tracking in `psyonic-storage`.
- **Audio Engine**: `symphonia` decoding, `cpal` output, and lock-free ring buffers in
  `psyonic-audio`, extensible with resampling (`rubato`), biquad EQ, and LUFS analysis (`ebur128`).
- **Desktop Integrations**: Linux MPRIS media controls (D-Bus), OS keyring credential storage, and
  future Discord Rich Presence in `psyonic-desktop`.

## Development Workflow & Quality Gates

- **Task Tracking**: Beads (`bd`) is the single source of truth for tasks, dependencies, and
  durable architectural decisions (`bd remember`). Ad-hoc TODO or MEMORY files MUST NOT be created.
- **Specification Workflow**: Major phases and architecture-heavy features MUST use Spec Kit
  (`.specify/` and `specs/`) before implementation begins.
- **Knowledge Graph**: Run `graphify update .` after modifying code files so architecture queries
  remain accurate.
- **Code Review**: Address valid high- and medium-impact findings from Roborev before completing
  a feature.
- **Git Commit Discipline**: Commit subjects MUST be 10–72 characters, every line MUST be at most
  100 characters, and commits MUST NOT include binary blobs, `target/` artifacts, or secrets.

## Governance

This constitution supersedes ad-hoc conventions and governs all design documents, specifications,
plans, and code changes in Psyonic.

- **Amendments**: Changes to principles or invariants require updating this document, recording
  the rationale in the Sync Impact Report comment at the top of the file, and noting durable
  architectural decisions in Beads (`bd remember`).
- **Versioning Policy**: Semantic versioning applies to this constitution:
  - **MAJOR**: Backward-incompatible removal or redefinition of a core principle.
  - **MINOR**: New principle or materially expanded governance guidance.
  - **PATCH**: Clarifications, wording fixes, and non-semantic refinements.
- **Compliance**: Every pull request, review, and Spec Kit plan MUST verify alignment with all
  six core principles, especially crate boundaries, real-time audio safety, zero-panic linting,
  and secret isolation.

**Version**: 1.0.0 | **Ratified**: 2026-12-22 | **Last Amended**: 2026-12-22
