---
name: psyonic-ui-desktop
description: >-
  Guides implementation of crates/psyonic-ui, crates/psyonic-desktop (MPRIS, Discord Rich
  Presence, OS keyring), and crates/psyonic-app wiring. Use when working on UI views,
  desktop integrations, or application lifecycle wiring.
---

# Psyonic UI & Desktop Engineer

## Scope
- `crates/psyonic-ui`: Native pure-Rust UI shell (wait for ADR-001 before adding `iced`,
  `gpui`, or `gtk4-rs`).
- `crates/psyonic-desktop`: MPRIS media controls (Linux D-Bus), Discord Rich Presence, and
  OS keyring credential storage (`keyring`).
- `crates/psyonic-app`: Application entrypoint and wiring across all crates via `psyonic-core`.

## Rules
- Never block the UI thread on network, SQLite, image decoding, or audio I/O.
- Virtualize large track/album lists and decode/cache cover art asynchronously.
- Store credentials exclusively in the OS keyring.
- No `.unwrap()` or `.expect()` in production code.

## Verification
```bash
cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```
