# Psyonic — Agent Instructions

100% pure-Rust rewrite of **Psysonic**: a native desktop music client for Navidrome and
OpenSubsonic-compatible servers (zero Tauri, React, or WebView).

## Workspace Architecture & Crate Boundaries

7-crate Cargo workspace (`edition = "2024"`, zero external dependencies in the initial scaffold):

- `crates/psyonic-core`: Center of the graph. Domain types (`TrackId`, `PlaybackState`,
  `PlayerCommand`, `PlayerEvent`). Zero external deps.
- `crates/psyonic-subsonic`: OpenSubsonic/Navidrome API client, token+salt auth, HTTP Range
  streaming, lyrics, scrobbling. Depends only on `psyonic-core`.
- `crates/psyonic-storage`: Local SQLite + FTS5 library index, cover art cache, offline cache.
  Depends only on `psyonic-core`.
- `crates/psyonic-audio`: Real-time safe playback & DSP (`symphonia`, `cpal`, lock-free ring
  buffers, `rubato`, biquad EQ, `ebur128` LUFS). Depends only on `psyonic-core`.
- `crates/psyonic-desktop`: MPRIS media controls, Discord Rich Presence, OS keyring credentials.
  Depends only on `psyonic-core`.
- `crates/psyonic-ui`: Native pure-Rust UI shell (GUI toolkit `iced` vs `gpui` vs `gtk4-rs`
  deferred to ADR-001). Depends only on `psyonic-core`.
- `crates/psyonic-app`: Binary entrypoint (`psyonic`) wiring all crates together.

Dependency rule: domain crates depend on `psyonic-core`, never cross-import each other
directly (wire them in `psyonic-app`).

## Non-Negotiable Engineering Rules

1. **Real-time audio safety (`psyonic-audio`):** inside `cpal` output callbacks — zero heap
   allocations, zero blocking locks/mutexes, zero filesystem or network I/O. Use the 3-stage
   pipeline: `network/cache -> decoder thread -> lock-free ring buffer -> audio callback`.
2. **No panics in library code:** `clippy::unwrap_used` and `clippy::expect_used` are warned
   and treated as errors in CI/verification. Propagate errors explicitly.
3. **Secrets safety:** credentials/tokens only via the OS keyring (`keyring` crate). Never store
   passwords in plaintext config files or commit secrets.
4. **Mandatory verification before finishing any code change:**
   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```
5. **`git-guard` commit rules:** subject 10–72 chars, every line ≤ 100 chars, no binary blobs
   without LFS, no `target/` or ignored files, no secrets/high-entropy tokens.

## AI Toolchain & Subagents

**Primary harness: Antigravity** (uses `GEMINI.md` + crate-scoped `crates/*/GEMINI.md`,
`.agents/skills/`, `.agents/hooks.json`, Spec Kit `agy`, and Serena MCP).
`.opencode/` and `.claude/` remain configured for automated Roborev commit reviews.

- **Spec Kit (`.specify/`, `agy` integration):** Specs, plans, and ADRs for the rewrite and
  major phases (`speckit-specify`, `speckit-plan`, `speckit-tasks`, `speckit-implement`).
- **Beads (`.beads/`):** Durable task tracking (`bd ready`, `bd prime`, `bd remember`).
- **Serena (`.serena/`):** Rust symbol navigation and refactors via `rust-analyzer`.
- **Graphify (`graphify-out/`):** Architecture & dependency queries (`graphify query`,
  `graphify update .`).
- **Context7:** Up-to-date docs for external crates (`symphonia`, `cpal`, `iced`, `rusqlite`, etc.).
- **Roborev (`.roborev.toml`):** Automated code review (`roborev status`, `roborev review --branch`,
  `roborev refine`). Failed reviews hook into Beads.

### Specialized Project Playbooks & Subagents

Antigravity skills live in `.agents/skills/` (loaded on demand or passed into `define_subagent`):
- `psyonic-architect` — Workspace boundaries, `psyonic-core` contracts, Spec Kit specs & ADRs.
- `psyonic-audio-dsp` — `psyonic-audio`, RT-safety, decoding, gapless/crossfade, resampling, EQ.
- `psyonic-subsonic-storage` — `psyonic-subsonic` & `psyonic-storage` (API, Range, SQLite/FTS5).
- `psyonic-ui-desktop` — `psyonic-ui`, `psyonic-desktop`, and `psyonic-app` wiring.
- `psyonic-rust-review` — Read-only audit for RT-safety, `unsafe`, crate boundaries, and Roborev.

Matching agent files are also kept in `.claude/agents/` and `.opencode/agents/` (`rust-architect`,
`audio-dsp-engineer`, `subsonic-storage-engineer`, `rust-ui-engineer`, `rust-reviewer`).

---

# Agent Instructions

This project uses **bd** (beads) for issue tracking. Run `bd prime` for full workflow context.

> **Architecture in one line:** Issues live in a local Dolt database
> (`.beads/dolt/`); cross-machine sync uses `bd dolt push/pull` (a
> git-compatible protocol), stored under `refs/dolt/data` on your git
> remote — separate from `refs/heads/*` where your code lives.
> `.beads/issues.jsonl` is a passive export, not the wire protocol.
>
> See [SYNC_CONCEPTS.md](https://github.com/gastownhall/beads/blob/main/docs/SYNC_CONCEPTS.md)
> for the one-screen overview and anti-patterns (don't treat JSONL as the
> source of truth; don't `bd import` during normal operation; don't
> reach for third-party Dolt hosting before trying the default).

## Quick Reference

```bash
bd ready              # Find available work
bd show <id>          # View issue details
bd update <id> --claim  # Claim work atomically
bd close <id>         # Complete work
bd dolt push          # Push beads data to remote
```

## Non-Interactive Shell Commands

**ALWAYS use non-interactive flags** with file operations to avoid hanging on confirmation prompts.

Shell commands like `cp`, `mv`, and `rm` may be aliased to include `-i` (interactive) mode on some systems, causing the agent to hang indefinitely waiting for y/n input.

**Use these forms instead:**
```bash
# Force overwrite without prompting
cp -f source dest           # NOT: cp source dest
mv -f source dest           # NOT: mv source dest
rm -f file                  # NOT: rm file

# For recursive operations
rm -rf directory            # NOT: rm -r directory
cp -rf source dest          # NOT: cp -r source dest
```

**Other commands that may prompt:**
- `scp` - use `-o BatchMode=yes` for non-interactive
- `ssh` - use `-o BatchMode=yes` to fail instead of prompting
- `apt-get` - use `-y` flag
- `brew` - use `HOMEBREW_NO_AUTO_UPDATE=1` env var

<!-- BEGIN BEADS INTEGRATION v:1 profile:minimal hash:6cd5cc61 -->
## Beads Issue Tracker

This project uses **bd (beads)** for issue tracking. Run `bd prime` to see full workflow context and commands.

### Quick Reference

```bash
bd ready              # Find available work
bd show <id>          # View issue details
bd update <id> --claim  # Claim work
bd close <id>         # Complete work
```

### Rules

- Use `bd` for ALL task tracking — do NOT use TodoWrite, TaskCreate, or markdown TODO lists
- Run `bd prime` for detailed command reference and session close protocol
- Use `bd remember` for persistent knowledge — do NOT use MEMORY.md files

**Architecture in one line:** issues live in a local Dolt DB; sync uses `refs/dolt/data` on your git remote; `.beads/issues.jsonl` is a passive export. See https://github.com/gastownhall/beads/blob/main/docs/SYNC_CONCEPTS.md for details and anti-patterns.

## Agent Context Profiles

The managed Beads block is task-tracking guidance, not permission to override repository, user, or orchestrator instructions.

- **Conservative (default)**: Use `bd` for task tracking. Do not run git commits, git pushes, or Dolt remote sync unless explicitly asked. At handoff, report changed files, validation, and suggested next commands.
- **Minimal**: Keep tool instruction files as pointers to `bd prime`; use the same conservative git policy unless active instructions say otherwise.
- **Team-maintainer**: Only when the repository explicitly opts in, agents may close beads, run quality gates, commit, and push as part of session close. A current "do not commit" or "do not push" instruction still wins.

## Session Completion

This protocol applies when ending a Beads implementation workflow. It is subordinate to explicit user, repository, and orchestrator instructions.

1. **File issues for remaining work** - Create beads for anything that needs follow-up
2. **Run quality gates** (if code changed) - Tests, linters, builds
3. **Update issue status** - Close finished work, update in-progress items
4. **Handle git/sync by active profile**:
   ```bash
   # Conservative/minimal/default: report status and proposed commands; wait for approval.
   git status

   # Team-maintainer opt-in only, unless current instructions forbid it:
   git pull --rebase
   git push
   git status
   ```
5. **Hand off** - Summarize changes, validation, issue status, and any blocked sync/commit/push step

**Critical rules:**
- Explicit user or orchestrator instructions override this Beads block.
- Do not commit or push without clear authority from the active profile or the current user request.
- If a required sync or push is blocked, stop and report the exact command and error.
<!-- END BEADS INTEGRATION -->

<!-- BEGIN BEADS CODEX SETUP: generated by bd setup codex -->
## Beads Issue Tracker

Use Beads (`bd`) for durable task tracking in repositories that include it. Use the `beads` skill at `.agents/skills/beads/SKILL.md` (project install) or `~/.agents/skills/beads/SKILL.md` (global install) for Beads workflow guidance, then use the `bd` CLI for issue operations.

### Quick Reference

```bash
bd ready                # Find available work
bd show <id>            # View issue details
bd update <id> --claim  # Claim work
bd close <id>           # Complete work
bd prime                # Refresh Beads context
```

### Rules

- Use `bd` for all task tracking; do not create markdown TODO lists.
- Run `bd prime` when Beads context is missing or stale. Codex 0.129.0+ can load Beads context automatically through native hooks; use `/hooks` to inspect or toggle them.
- Keep persistent project memory in Beads via `bd remember`; do not create ad hoc memory files.

**Architecture in one line:** issues live in a local Dolt DB; sync uses `refs/dolt/data` on your git remote; `.beads/issues.jsonl` is a passive export. See https://github.com/gastownhall/beads/blob/main/docs/SYNC_CONCEPTS.md for details and anti-patterns.
<!-- END BEADS CODEX SETUP -->

## graphify

This project has a knowledge graph at graphify-out/ with god nodes, community structure, and cross-file relationships.

When the user types `/graphify`, use the installed graphify skill or instructions before doing anything else.

Rules:
- For codebase questions, first run `graphify query "<question>"` when graphify-out/graph.json exists. Use `graphify path "<A>" "<B>"` for relationships and `graphify explain "<concept>"` for focused concepts. These return a scoped subgraph, usually much smaller than GRAPH_REPORT.md or raw grep output.
- Dirty graphify-out/ files are expected after hooks or incremental updates; dirty graph files are not a reason to skip graphify. Only skip graphify if the task is about stale or incorrect graph output, or the user explicitly says not to use it.
- If graphify-out/wiki/index.md exists, use it for broad navigation instead of raw source browsing.
- Read graphify-out/GRAPH_REPORT.md only for broad architecture review or when query/path/explain do not surface enough context.
- After modifying code, run `graphify update .` to keep the graph current (AST-only, no API cost).
