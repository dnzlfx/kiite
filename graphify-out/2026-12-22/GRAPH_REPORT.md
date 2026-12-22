# Graph Report - Psyonic  (2026-12-22)

## Corpus Check
- 144 files · ~106,011 words
- Verdict: corpus is large enough that graph structure adds value.

## Summary
- 1429 nodes · 2565 edges · 122 communities (91 shown, 31 thin omitted)
- Extraction: 99% EXTRACTED · 1% INFERRED · 0% AMBIGUOUS · INFERRED: 20 edges (avg confidence: 0.74)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `df9c6e5e`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- common.sh
- Tasks: [FEATURE NAME]
- speckit-analyze/SKILL.md
- What You Must Do When Invoked
- What You Must Do When Invoked
- What You Must Do When Invoked
- Agent Instructions
- CoreError
- Execution Steps
- speckit-plan/SKILL.md
- Feature Specification: [FEATURE NAME]
- Project Instructions for AI Agents
- speckit-specify/SKILL.md
- speckit-tasks/SKILL.md
- graphify reference: extra exports and benchmark
- speckit-checklist/SKILL.md
- speckit-clarify/SKILL.md
- speckit-implement/SKILL.md
- Core Principles
- Core Principles
- Beads - AI-Native Issue Tracking
- graphify reference: extra exports and benchmark
- graphify reference: extra exports and benchmark
- Implementation Plan: [FEATURE]
- graphify reference: query, path, explain
- speckit-constitution/SKILL.md
- Beads
- Psyonic Audio & DSP Engineer
- Psyonic Subsonic & Storage Engineer
- Psyonic UI & Desktop Engineer
- speckit-taskstoissues/SKILL.md
- post-commit
- graphify reference: query, path, explain
- graphify reference: add a URL and watch a folder
- graphify reference: commit hook and native CLAUDE.md integration
- graphify reference: query, path, explain
- Psyonic
- graphify reference: incremental update and cluster-only
- main
- Psyonic Architect
- [CHECKLIST TYPE] Checklist: [FEATURE NAME]
- post-checkout
- .claude/agents/audio-dsp-engineer.md
- .claude/agents/rust-ui-engineer.md
- .claude/agents/subsonic-storage-engineer.md
- graphify reference: add a URL and watch a folder
- graphify reference: commit hook and native CLAUDE.md integration
- graphify reference: incremental update and cluster-only
- .put
- AudioError
- .opencode/agents/audio-dsp-engineer.md
- .opencode/agents/rust-ui-engineer.md
- .opencode/agents/subsonic-storage-engineer.md
- graphify reference: add a URL and watch a folder
- graphify reference: commit hook and native CLAUDE.md integration
- graphify reference: incremental update and cluster-only
- .claude/agents/rust-architect.md
- graphify reference: GitHub clone and cross-repo merge
- graphify reference: transcribe video and audio
- PlaybackEngine
- DesktopError
- .opencode/agents/rust-architect.md
- graphify.js
- graphify reference: GitHub clone and cross-repo merge
- graphify reference: transcribe video and audio
- commit-msg
- post-merge
- post-rewrite
- pre-commit
- pre-push
- prepare-commit-msg
- .claude/agents/rust-reviewer.md
- .claude/CLAUDE.md
- .claude/skills/graphify/references/extraction-spec.md
- AppState
- .opencode/agents/rust-reviewer.md
- .opencode/skills/graphify/references/extraction-spec.md
- opencode.json
- graphify reference: GitHub clone and cross-repo merge
- graphify reference: transcribe video and audio
- Psyonic Rust Review (Read-Only)
- rules/graphify.md
- session-start.sh
- .agents/skills/graphify/references/extraction-spec.md
- workflows/graphify.md
- psyonic-audio/GEMINI.md
- psyonic-subsonic/GEMINI.md
- psyonic-ui/GEMINI.md
- PlayQueue
- dto.rs
- User Scenarios & Testing *(mandatory)*
- Phase 0 Research: Psyonic Phase 1 MVP
- SubsonicHttpClient
- MediaPlayer2Player
- http_client.rs
- Contract: OpenSubsonic / Navidrome REST & Range API
- Contract: Workspace Crate Boundaries
- StorageError
- SharedAudioState
- fts.rs
- MprisSnapshot
- MediaPlayer2Root
- MprisStateBridge
- HttpRangeReader<F>
- PlaybackState
- AudioRenderer
- .open_default
- AppRuntime
- mpris_linux.rs
- auth.rs
- SymphoniaDecoder
- SubsonicError
- MediaInput
- Message
- psyonic-audio/src/lib.rs
- .open_range_reader
- ByteRange
- AppPaths
- StreamMediaSource<R>
- .fmt
- .new
- MprisServerHandle

## God Nodes (most connected - your core abstractions)
1. `StorageError` - 62 edges
2. `SubsonicError` - 42 edges
3. `Message` - 42 edges
4. `SqliteLibraryStore` - 39 edges
5. `AppState` - 39 edges
6. `SharedAudioState` - 37 edges
7. `AppRuntime` - 33 edges
8. `SubsonicHttpClient` - 33 edges
9. `Track` - 30 edges
10. `MediaPlayer2Player` - 28 edges

## Surprising Connections (you probably didn't know these)
- `main()` --calls--> `resolve_app_paths()`  [INFERRED]
  crates/psyonic-app/src/main.rs → crates/psyonic-app/src/paths.rs
- `headless_engine_plays_pauses_seeks_and_stops_at_eos()` --calls--> `make_sine_wav()`  [INFERRED]
  crates/psyonic-audio/src/engine.rs → crates/psyonic-audio/src/decoder.rs
- `mpris_volume_to_percent()` --calls--> `clamp_volume_percent()`  [INFERRED]
  crates/psyonic-desktop/src/mpris_state.rs → crates/psyonic-core/src/playback.rs
- `PsyonicApp` --references--> `AppRuntime`  [EXTRACTED]
  crates/psyonic-app/src/main.rs → crates/psyonic-app/src/runtime.rs
- `PsyonicApp` --references--> `AppState`  [EXTRACTED]
  crates/psyonic-app/src/main.rs → crates/psyonic-ui/src/state.rs

## Import Cycles
- 2-file cycle: `crates/psyonic-ui/src/lib.rs -> crates/psyonic-ui/src/state.rs -> crates/psyonic-ui/src/lib.rs`
- 2-file cycle: `crates/psyonic-subsonic/src/client.rs -> crates/psyonic-subsonic/src/range.rs -> crates/psyonic-subsonic/src/client.rs`
- 2-file cycle: `crates/psyonic-storage/src/cache.rs -> crates/psyonic-storage/src/lib.rs -> crates/psyonic-storage/src/cache.rs`
- 2-file cycle: `crates/psyonic-storage/src/lib.rs -> crates/psyonic-storage/src/store.rs -> crates/psyonic-storage/src/lib.rs`
- 2-file cycle: `crates/psyonic-desktop/src/lib.rs -> crates/psyonic-desktop/src/mpris_state.rs -> crates/psyonic-desktop/src/lib.rs`
- 2-file cycle: `crates/psyonic-audio/src/engine.rs -> crates/psyonic-audio/src/lib.rs -> crates/psyonic-audio/src/engine.rs`
- 3-file cycle: `crates/psyonic-ui/src/lib.rs -> crates/psyonic-ui/src/view.rs -> crates/psyonic-ui/src/state.rs -> crates/psyonic-ui/src/lib.rs`
- 3-file cycle: `crates/psyonic-subsonic/src/client.rs -> crates/psyonic-subsonic/src/lib.rs -> crates/psyonic-subsonic/src/range.rs -> crates/psyonic-subsonic/src/client.rs`
- 3-file cycle: `crates/psyonic-storage/src/cache.rs -> crates/psyonic-storage/src/store.rs -> crates/psyonic-storage/src/lib.rs -> crates/psyonic-storage/src/cache.rs`
- 3-file cycle: `crates/psyonic-desktop/src/lib.rs -> crates/psyonic-desktop/src/mpris_linux.rs -> crates/psyonic-desktop/src/mpris_state.rs -> crates/psyonic-desktop/src/lib.rs`

## Communities (122 total, 31 thin omitted)

### Community 0 - "common.sh"
Cohesion: 0.09
Nodes (15): check-prerequisites.sh script, check_dir(), check_file(), get_feature_paths(), get_repo_root(), has_jq(), _persist_feature_json(), resolve_specify_init_dir() (+7 more)

### Community 1 - "Tasks: [FEATURE NAME]"
Cohesion: 0.07
Nodes (26): Dependencies & Execution Order, Format: `[ID] [P?] [Story] Description`, Implementation for User Story 1, Implementation for User Story 2, Implementation for User Story 3, Implementation Strategy, Incremental Delivery, MVP First (User Story 1 Only) (+18 more)

### Community 2 - "speckit-analyze/SKILL.md"
Cohesion: 0.08
Nodes (25): 1. Initialize Analysis Context, 2. Load Artifacts (Progressive Disclosure), 3. Build Semantic Models, 4. Detection Passes (Token-Efficient Analysis), 5. Severity Assignment, 6. Produce Compact Analysis Report, 7. Provide Next Actions, 8. Offer Remediation (+17 more)

### Community 3 - "What You Must Do When Invoked"
Cohesion: 0.08
Nodes (24): For /graphify add and --watch, For /graphify query, For the commit hook and native CLAUDE.md integration, For --update and --cluster-only, /graphify, Honesty Rules, Interpreter guard for subcommands, Part A - Structural extraction for code files (+16 more)

### Community 4 - "What You Must Do When Invoked"
Cohesion: 0.08
Nodes (24): For /graphify add and --watch, For /graphify query, For the commit hook and native CLAUDE.md integration, For --update and --cluster-only, /graphify, Honesty Rules, Interpreter guard for subcommands, Part A - Structural extraction for code files (+16 more)

### Community 5 - "What You Must Do When Invoked"
Cohesion: 0.08
Nodes (24): For /graphify add and --watch, For /graphify query, For the commit hook and native CLAUDE.md integration, For --update and --cluster-only, /graphify, Honesty Rules, Interpreter guard for subcommands, Part A - Structural extraction for code files (+16 more)

### Community 6 - "Agent Instructions"
Cohesion: 0.09
Nodes (21): Agent Context Profiles, Agent Instructions, AI Toolchain & Subagents, Beads Issue Tracker, Beads Issue Tracker, graphify, Non-Interactive Shell Commands, Non-Negotiable Engineering Rules (+13 more)

### Community 7 - "CoreError"
Cohesion: 0.13
Nodes (13): CoreError, Error, Formatter, Result, String, byte_range_formats_http_header_and_validates_bounds(), Into, Result (+5 more)

### Community 8 - "Execution Steps"
Cohesion: 0.12
Nodes (15): 1. Initialize Convergence Context, 2. Load Artifacts (Progressive Disclosure), 3. Build the Intent Inventory, 4. Assess the Codebase and Classify Findings, 5. Assign Severity, 6. Present the In-Session Findings Summary, 7. Append Convergence Tasks (or report converged), 8. Provide Next Actions (Handoff) (+7 more)

### Community 9 - "speckit-plan/SKILL.md"
Cohesion: 0.18
Nodes (10): Completion Report, Done When, Key rules, Mandatory Post-Execution Hooks, Outline, Phase 0: Outline & Research, Phase 1: Design & Contracts, Phases (+2 more)

### Community 10 - "Feature Specification: [FEATURE NAME]"
Cohesion: 0.15
Nodes (12): Assumptions, Edge Cases, Feature Specification: [FEATURE NAME], Functional Requirements, Key Entities *(include if feature involves data)*, Measurable Outcomes, Requirements *(mandatory)*, Success Criteria *(mandatory)* (+4 more)

### Community 11 - "Project Instructions for AI Agents"
Cohesion: 0.18
Nodes (10): Agent Context Profiles, Architecture Overview, Beads Issue Tracker, Build & Test, Conventions & Patterns, graphify, Project Instructions for AI Agents, Quick Reference (+2 more)

### Community 12 - "speckit-specify/SKILL.md"
Cohesion: 0.18
Nodes (10): Completion Report, Done When, For AI Generation, Mandatory Post-Execution Hooks, Outline, Pre-Execution Checks, Quick Guidelines, Section Requirements (+2 more)

### Community 13 - "speckit-tasks/SKILL.md"
Cohesion: 0.18
Nodes (10): Checklist Format (REQUIRED), Completion Report, Done When, Mandatory Post-Execution Hooks, Outline, Phase Structure, Pre-Execution Checks, Task Generation Rules (+2 more)

### Community 14 - "graphify reference: extra exports and benchmark"
Cohesion: 0.22
Nodes (8): graphify reference: extra exports and benchmark, Step 6b - Wiki (only if --wiki flag), Step 7 - Neo4j export (only if --neo4j or --neo4j-push flag), Step 7a - FalkorDB export (only if --falkordb or --falkordb-push flag), Step 7b - SVG export (only if --svg flag), Step 7c - GraphML export (only if --graphml flag), Step 7d - MCP server (only if --mcp flag), Step 8 - Token reduction benchmark (only if total_words > 5000)

### Community 15 - "speckit-checklist/SKILL.md"
Cohesion: 0.25
Nodes (7): Anti-Examples: What NOT To Do, Checklist Purpose: "Unit Tests for English", Example Checklist Types & Sample Items, Execution Steps, Post-Execution Checks, Pre-Execution Checks, User Input

### Community 16 - "speckit-clarify/SKILL.md"
Cohesion: 0.29
Nodes (6): Completion Report, Done When, Mandatory Post-Execution Hooks, Outline, Pre-Execution Checks, User Input

### Community 17 - "speckit-implement/SKILL.md"
Cohesion: 0.29
Nodes (6): Completion Report, Done When, Mandatory Post-Execution Hooks, Outline, Pre-Execution Checks, User Input

### Community 18 - "Core Principles"
Cohesion: 0.17
Nodes (11): Architecture & Technology Standards, Core Principles, Development Workflow & Quality Gates, Governance, I. Pure-Rust Native Desktop & Zero WebView, II. Unidirectional 7-Crate Workspace Boundaries, III. Real-Time Audio Safety (NON-NEGOTIABLE), IV. Explicit Error Handling & Zero Panics in Library Code (+3 more)

### Community 19 - "Core Principles"
Cohesion: 0.18
Nodes (10): Core Principles, Governance, [PRINCIPLE_1_NAME], [PRINCIPLE_2_NAME], [PRINCIPLE_3_NAME], [PRINCIPLE_4_NAME], [PRINCIPLE_5_NAME], [PROJECT_NAME] Constitution (+2 more)

### Community 20 - "Beads - AI-Native Issue Tracking"
Cohesion: 0.22
Nodes (8): Beads - AI-Native Issue Tracking, Essential Commands, Get Started with Beads, Learn More, Quick Start, What is Beads?, Why Beads?, Working with Issues

### Community 21 - "graphify reference: extra exports and benchmark"
Cohesion: 0.22
Nodes (8): graphify reference: extra exports and benchmark, Step 6b - Wiki (only if --wiki flag), Step 7 - Neo4j export (only if --neo4j or --neo4j-push flag), Step 7a - FalkorDB export (only if --falkordb or --falkordb-push flag), Step 7b - SVG export (only if --svg flag), Step 7c - GraphML export (only if --graphml flag), Step 7d - MCP server (only if --mcp flag), Step 8 - Token reduction benchmark (only if total_words > 5000)

### Community 22 - "graphify reference: extra exports and benchmark"
Cohesion: 0.22
Nodes (8): graphify reference: extra exports and benchmark, Step 6b - Wiki (only if --wiki flag), Step 7 - Neo4j export (only if --neo4j or --neo4j-push flag), Step 7a - FalkorDB export (only if --falkordb or --falkordb-push flag), Step 7b - SVG export (only if --svg flag), Step 7c - GraphML export (only if --graphml flag), Step 7d - MCP server (only if --mcp flag), Step 8 - Token reduction benchmark (only if total_words > 5000)

### Community 23 - "Implementation Plan: [FEATURE]"
Cohesion: 0.22
Nodes (8): Complexity Tracking, Constitution Check, Documentation (this feature), Implementation Plan: [FEATURE], Project Structure, Source Code (repository root), Summary, Technical Context

### Community 24 - "graphify reference: query, path, explain"
Cohesion: 0.33
Nodes (5): For /graphify explain, For /graphify path, graphify reference: query, path, explain, Step 0 — Constrained query expansion (REQUIRED before traversal), Step 1 — Traversal

### Community 25 - "speckit-constitution/SKILL.md"
Cohesion: 0.33
Nodes (5): Outline, Post-Execution Checks, Pre-Execution Checks, Scope Guard, User Input

### Community 26 - "Beads"
Cohesion: 0.29
Nodes (6): Beads, Core CLI Workflow, First Step, Preferred Route, Rules, What Belongs In Beads

### Community 27 - "Psyonic Audio & DSP Engineer"
Cohesion: 0.40
Nodes (4): Psyonic Audio & DSP Engineer, RT-Safety Checklist (Audio Callback), Scope, Verification

### Community 28 - "Psyonic Subsonic & Storage Engineer"
Cohesion: 0.40
Nodes (4): Psyonic Subsonic & Storage Engineer, Rules, Scope, Verification

### Community 29 - "Psyonic UI & Desktop Engineer"
Cohesion: 0.40
Nodes (4): Psyonic UI & Desktop Engineer, Rules, Scope, Verification

### Community 30 - "speckit-taskstoissues/SKILL.md"
Cohesion: 0.40
Nodes (4): Outline, Post-Execution Checks, Pre-Execution Checks, User Input

### Community 31 - "post-commit"
Cohesion: 0.40
Nodes (5): post-commit script, GRAPHIFY_CHANGED, GRAPHIFY_REBUILD_LOG, PYTHONHASHSEED, _roborev_hook()

### Community 32 - "graphify reference: query, path, explain"
Cohesion: 0.33
Nodes (5): For /graphify explain, For /graphify path, graphify reference: query, path, explain, Step 0 — Constrained query expansion (REQUIRED before traversal), Step 1 — Traversal

### Community 33 - "graphify reference: add a URL and watch a folder"
Cohesion: 0.50
Nodes (3): For /graphify add, For --watch, graphify reference: add a URL and watch a folder

### Community 34 - "graphify reference: commit hook and native CLAUDE.md integration"
Cohesion: 0.50
Nodes (3): For git commit hook, For native CLAUDE.md integration, graphify reference: commit hook and native CLAUDE.md integration

### Community 35 - "graphify reference: query, path, explain"
Cohesion: 0.33
Nodes (5): For /graphify explain, For /graphify path, graphify reference: query, path, explain, Step 0 — Constrained query expansion (REQUIRED before traversal), Step 1 — Traversal

### Community 36 - "Psyonic"
Cohesion: 0.33
Nodes (5): AI Workflow, Development Commands, Goals, Psyonic, Workspace Crates

### Community 37 - "graphify reference: incremental update and cluster-only"
Cohesion: 0.50
Nodes (3): For --cluster-only, For --update (incremental re-extraction), graphify reference: incremental update and cluster-only

### Community 38 - "main"
Cohesion: 0.15
Nodes (12): main(), PsyonicApp, Box, Element, Error, Result, Self, String (+4 more)

### Community 39 - "Psyonic Architect"
Cohesion: 0.50
Nodes (3): Psyonic Architect, Scope, Workflow

### Community 40 - "[CHECKLIST TYPE] Checklist: [FEATURE NAME]"
Cohesion: 0.40
Nodes (4): [Category 1], [Category 2], [CHECKLIST TYPE] Checklist: [FEATURE NAME], Notes

### Community 41 - "post-checkout"
Cohesion: 0.50
Nodes (3): post-checkout script, GRAPHIFY_REBUILD_LOG, PYTHONHASHSEED

### Community 42 - ".claude/agents/audio-dsp-engineer.md"
Cohesion: 0.50
Nodes (3): Non-Negotiable RT-Safety Rules, Scope, Verification

### Community 43 - ".claude/agents/rust-ui-engineer.md"
Cohesion: 0.50
Nodes (3): Rules, Scope, Verification

### Community 44 - ".claude/agents/subsonic-storage-engineer.md"
Cohesion: 0.50
Nodes (3): Rules, Scope, Verification

### Community 45 - "graphify reference: add a URL and watch a folder"
Cohesion: 0.50
Nodes (3): For /graphify add, For --watch, graphify reference: add a URL and watch a folder

### Community 46 - "graphify reference: commit hook and native CLAUDE.md integration"
Cohesion: 0.50
Nodes (3): For git commit hook, For native CLAUDE.md integration, graphify reference: commit hook and native CLAUDE.md integration

### Community 47 - "graphify reference: incremental update and cluster-only"
Cohesion: 0.50
Nodes (3): For --cluster-only, For --update (incremental re-extraction), graphify reference: incremental update and cluster-only

### Community 48 - ".put"
Cohesion: 0.13
Nodes (23): cover_cache_prevents_traversal_and_evicts_lru(), CoverArtDiskCache, encode_hex_segment(), offline_audio_cache_tracks_presence_and_removes(), OfflineAudioCache, Box, CoverArtId, Error (+15 more)

### Community 49 - "AudioError"
Cohesion: 0.19
Nodes (15): adapt_channels(), decodes_seeks_and_resamples_synthetic_wav(), f64_from_usize(), f64_to_f32(), f64_to_u64(), f64_to_usize(), make_sine_wav(), Result (+7 more)

### Community 50 - ".opencode/agents/audio-dsp-engineer.md"
Cohesion: 0.50
Nodes (3): Non-Negotiable RT-Safety Rules, Scope, Verification

### Community 51 - ".opencode/agents/rust-ui-engineer.md"
Cohesion: 0.50
Nodes (3): Rules, Scope, Verification

### Community 52 - ".opencode/agents/subsonic-storage-engineer.md"
Cohesion: 0.50
Nodes (3): Rules, Scope, Verification

### Community 53 - "graphify reference: add a URL and watch a folder"
Cohesion: 0.50
Nodes (3): For /graphify add, For --watch, graphify reference: add a URL and watch a folder

### Community 54 - "graphify reference: commit hook and native CLAUDE.md integration"
Cohesion: 0.50
Nodes (3): For git commit hook, For native CLAUDE.md integration, graphify reference: commit hook and native CLAUDE.md integration

### Community 55 - "graphify reference: incremental update and cluster-only"
Cohesion: 0.50
Nodes (3): For --cluster-only, For --update (incremental re-extraction), graphify reference: incremental update and cluster-only

### Community 59 - "PlaybackEngine"
Cohesion: 0.12
Nodes (20): decoder_loop(), EngineCommand, handle_worker_command(), headless_engine_plays_pauses_seeks_and_stops_at_eos(), PlaybackEngine, push_samples(), Arc, Box (+12 more)

### Community 60 - "DesktopError"
Cohesion: 0.13
Nodes (27): DesktopError, String, account_key_validates_and_trims(), CredentialStore, in_memory_store_round_trips_and_deletes_idempotently(), InMemoryCredentialStore, keyring_account_key(), map_keyring_error() (+19 more)

### Community 74 - "AppState"
Cohesion: 0.12
Nodes (24): clamp_volume_percent(), ConnectionStatus, UiShell, AppState, cover_art_cache_is_bounded_to_max_textures(), NavSection, AlbumId, ArtistId (+16 more)

### Community 77 - "opencode.json"
Cohesion: 0.50
Nodes (3): plugin, $schema, .opencode/plugins/graphify.js

### Community 88 - "PlayQueue"
Cohesion: 0.10
Nodes (16): PlayerCommand, PlayerEvent, PlayQueue, queue_item_from_track_copies_display_fields(), queue_next_and_previous_respect_repeat_modes(), queue_remove_adjusts_current_index(), queue_replace_enqueue_insert_next_and_clear(), QueueItem (+8 more)

### Community 89 - "dto.rs"
Cohesion: 0.07
Nodes (57): Album, Artist, Playlist, AlbumId, ArtistId, CoverArtId, Option, PlaylistId (+49 more)

### Community 90 - "User Scenarios & Testing *(mandatory)*"
Cohesion: 0.07
Nodes (27): Content Quality, Feature Readiness, Notes, Requirement Completeness, Specification Quality Checklist: Psyonic Phase 1 MVP, Complexity Tracking, Constitution Check, Documentation (this feature) (+19 more)

### Community 91 - "Phase 0 Research: Psyonic Phase 1 MVP"
Cohesion: 0.13
Nodes (13): ADR-001: GUI Toolkit Selection and Target Platforms, Consequences & Guardrails for `psyonic-ui`, Context, Decision, Evaluation Matrix, Re-evaluation Triggers, 1. OpenSubsonic / Navidrome Authentication & Secret Hygiene, 2. HTTP Range Streaming & Seeking for Large Lossless Files (+5 more)

### Community 92 - "SubsonicHttpClient"
Cohesion: 0.12
Nodes (14): Client, AlbumId, ArtistId, CoverArtId, Option, PlaylistId, Result, Self (+6 more)

### Community 93 - "MediaPlayer2Player"
Cohesion: 0.11
Nodes (4): MediaPlayer2Player, Result, apply_seek_offset_ms(), mpris_volume_to_percent()

### Community 94 - "http_client.rs"
Cohesion: 0.23
Nodes (19): build_response(), build_stream_response(), client_maps_auth_error_code_40(), client_ping_library_search_lyrics_and_scrobble(), json_response(), make_client(), MockServer, range_streaming_and_seek_reader_work_over_http() (+11 more)

### Community 95 - "Contract: OpenSubsonic / Navidrome REST & Range API"
Cohesion: 0.12
Nodes (14): Common Query Parameters, Contract: OpenSubsonic / Navidrome REST & Range API, Endpoints, HTTP Range Streaming Contract, Subsonic Error Codes, Core Domain Entities (`psyonic-core`), Data Model: Psyonic Phase 1 MVP, Planned SQLite + FTS5 Schema (`psyonic-storage`) (+6 more)

### Community 96 - "Contract: Workspace Crate Boundaries"
Cohesion: 0.40
Nodes (4): Contract: Workspace Crate Boundaries, Core Integration Contracts, Dependency Matrix, Forbidden Dependencies

### Community 97 - "StorageError"
Cohesion: 0.09
Nodes (54): ServerProfile, Error, String, StorageError, configure_and_migrate(), Connection, Result, bulk_insert_1000_tracks_and_search() (+46 more)

### Community 98 - "SharedAudioState"
Cohesion: 0.08
Nodes (5): AtomicBool, AtomicU32, AtomicU64, AtomicU8, SharedAudioState

### Community 99 - "fts.rs"
Cohesion: 0.25
Nodes (3): build_fts5_prefix_query(), Option, String

### Community 100 - "MprisSnapshot"
Cohesion: 0.13
Nodes (10): MprisSnapshot, NowPlayingMetadata, parse_loop_status(), Default, Option, Self, String, TrackId (+2 more)

### Community 101 - "MediaPlayer2Root"
Cohesion: 0.19
Nodes (3): MediaPlayer2Root, String, Vec

### Community 102 - "MprisStateBridge"
Cohesion: 0.17
Nodes (9): DesktopBridge, Send, bridge_applies_events_and_dispatches_commands(), MprisStateBridge, playback_and_loop_status_mappings_round_trip(), Arc, Result, RwLock (+1 more)

### Community 103 - "HttpRangeReader<F>"
Cohesion: 0.24
Nodes (10): apply_signed_offset(), HttpRangeReader<F>, range_reader_seeks_without_fetching_offset_zero_and_caches(), ReqwestRangeFetcher, Handle, Read, Result, Seek (+2 more)

### Community 105 - "AudioRenderer"
Cohesion: 0.31
Nodes (8): assert_samples_eq(), AudioRenderer, renderer_flushes_stale_samples_and_tracks_underrun_and_eos(), renderer_silences_when_paused_and_scales_volume(), Arc, Consumer, Self, T

### Community 106 - ".open_default"
Cohesion: 0.24
Nodes (6): CpalOutput, Arc, Consumer, Result, Self, Stream

### Community 107 - "AppRuntime"
Cohesion: 0.14
Nodes (17): AppRuntime, now_unix_secs(), AlbumId, Arc, ArtistId, CoverArtId, Mutex, Option (+9 more)

### Community 108 - "mpris_linux.rs"
Cohesion: 0.33
Nodes (3): HashMap, ObjectPath, OwnedValue

### Community 109 - "auth.rs"
Cohesion: 0.16
Nodes (17): AuthParams, compute_token(), Credentials, debug_and_url_redaction_hide_secrets(), generate_salt(), generate_salt_is_32_lowercase_hex_and_distinct(), redact_url_for_log(), Box (+9 more)

### Community 110 - "SymphoniaDecoder"
Cohesion: 0.19
Nodes (12): AudioBufferRef, copy_into_sample_buf(), Box, Option, SymphoniaDecoder, TrackFormatInfo, ActiveTrack, TrackId (+4 more)

### Community 111 - "SubsonicError"
Cohesion: 0.14
Nodes (14): Error, Option, Self, String, SubsonicError, Send, Sync, SubsonicClient (+6 more)

### Community 112 - "MediaInput"
Cohesion: 0.26
Nodes (12): MediaInput, AsRef, Box, Option, Path, Self, String, TrackId (+4 more)

### Community 113 - "Message"
Cohesion: 0.35
Nodes (13): Message, format_duration_ms(), header_bar(), library_view(), main_content(), player_bar(), queue_view(), Element (+5 more)

### Community 114 - "psyonic-audio/src/lib.rs"
Cohesion: 0.50
Nodes (3): AudioEngine, Send, Decoder

### Community 115 - ".open_range_reader"
Cohesion: 0.23
Nodes (8): Handle, HttpRangeReader, RangeStreamConfig, Default, Option, Self, VecDeque, F

### Community 116 - "ByteRange"
Cohesion: 0.20
Nodes (7): ByteRange, MockFetcher, RangeChunk, Arc, Mutex, String, Vec

### Community 117 - "AppPaths"
Cohesion: 0.29
Nodes (8): AppPaths, derives_expected_subpaths(), resolve_app_paths(), Path, PathBuf, Result, Self, String

### Community 118 - "StreamMediaSource<R>"
Cohesion: 0.25
Nodes (5): Read, Result, Seek, SeekFrom, StreamMediaSource<R>

### Community 122 - "MprisServerHandle"
Cohesion: 0.29
Nodes (3): MprisServerHandle, Connection, Self

## Knowledge Gaps
- **396 isolated node(s):** `session-start.sh script`, `$schema`, `.opencode/plugins/graphify.js`, `common.sh script`, `EmptyPayload` (+391 more)
  These have ≤1 connection - possible missing edges or undocumented components.
- **31 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `AppRuntime` connect `AppRuntime` to `StorageError`, `main`, `MprisStateBridge`, `SubsonicHttpClient`, `.put`, `PlayQueue`, `MprisServerHandle`, `PlaybackEngine`, `DesktopError`?**
  _High betweenness centrality (0.158) - this node is a cross-community bridge._
- **Why does `SubsonicHttpClient` connect `SubsonicHttpClient` to `StorageError`, `HttpRangeReader<F>`, `AppRuntime`, `auth.rs`, `SubsonicError`, `.open_range_reader`, `http_client.rs`?**
  _High betweenness centrality (0.092) - this node is a cross-community bridge._
- **Why does `PlaybackEngine` connect `PlaybackEngine` to `StorageError`, `SharedAudioState`, `AppRuntime`, `psyonic-audio/src/lib.rs`, `PlayQueue`?**
  _High betweenness centrality (0.079) - this node is a cross-community bridge._
- **What connects `session-start.sh script`, `$schema`, `.opencode/plugins/graphify.js` to the rest of the system?**
  _396 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `common.sh` be split into smaller, more focused modules?**
  _Cohesion score 0.08870967741935484 - nodes in this community are weakly interconnected._
- **Should `Tasks: [FEATURE NAME]` be split into smaller, more focused modules?**
  _Cohesion score 0.07407407407407407 - nodes in this community are weakly interconnected._
- **Should `speckit-analyze/SKILL.md` be split into smaller, more focused modules?**
  _Cohesion score 0.07692307692307693 - nodes in this community are weakly interconnected._