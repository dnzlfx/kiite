---
name: psyonic-rust-review
description: >-
  Read-only review and verification runbook for Psyonic. Use before completing a feature,
  before creating a PR, or when triaging Roborev findings to audit RT-safety, unsafe code,
  crate boundaries, error handling, security, and test status.
---

# Psyonic Rust Review (Read-Only)

Do not modify code during the audit pass; report concrete, prioritized findings with file
paths and line numbers.

## Audit Checklist
1. **RT-safety (`psyonic-audio`):** flag any allocation, blocking lock, panic, or I/O
   reachable from audio output callbacks as critical.
2. **Crate boundaries:** sibling domain crates must only depend on `psyonic-core`.
3. **`unsafe` hygiene:** require explicit `// SAFETY:` comments for every `unsafe` block.
4. **Error handling:** flag `.unwrap()`, `.expect()`, swallowed errors, or missing context.
5. **Security:** flag plaintext credentials, logged tokens, or unvalidated URLs/paths.
6. **Verification commands:**
   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   roborev status
   graphify update .
   ```
7. Validate any Roborev findings against the current code before changing behavior.
