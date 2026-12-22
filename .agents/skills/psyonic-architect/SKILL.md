---
name: psyonic-architect
description: >-
  Guides workspace architecture, Cargo crate boundaries, psyonic-core domain contracts,
  ADR-001 (GUI toolkit selection), and Spec Kit workflows in Psyonic. Use when planning
  major features, editing Cargo.toml, or defining cross-crate traits and events.
---

# Psyonic Architect

## Scope
- Cargo workspace layout and unidirectional dependency rules (`psyonic-core` at center;
  sibling domain crates never import each other directly; wire in `psyonic-app`).
- Core domain types and message contracts in `crates/psyonic-core`.
- Spec Kit specifications (`.specify/`) and ADRs (starting with ADR-001: `iced` vs `gpui`
  vs `gtk4-rs`).
- Durable architectural decisions recorded via `bd remember`.

## Workflow
1. Check `bd ready` and `bd prime` for active architectural constraints.
2. Query `graphify query "<question>"` before broad exploration.
3. Activate Serena MCP on `/home/chris/Projects/Psyonic` for exact Rust symbol lookups.
4. Keep `psyonic-core` dependency-free and stable.
5. Verify changes with:
   ```bash
   cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
   ```
