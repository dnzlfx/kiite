# Antigravity Workspace Rules — Psyonic

Read [AGENTS.md](./AGENTS.md) for the workspace architecture, crate boundaries, and
engineering invariants. This file adds only Antigravity-specific workflow rules.

## Tooling & MCP
- **Serena (`rust-analyzer`):** Always activate the workspace (`/home/chris/Projects/Psyonic`)
  via Serena MCP `activate_project` before symbolic Rust lookup, reference searches, or refactors.
- **Graphify:** Prefer `graphify query`, `graphify path`, and `graphify explain` for architecture
  and dependency questions (see `.agents/rules/graphify.md`).
- **Beads:** Use `bd ready` and `bd remember` for task state and durable decisions. Do not create
  ad-hoc TODO or MEMORY files.
- **Spec Kit (`agy`):** Use the installed Spec Kit skills (`speckit-constitution`,
  `speckit-specify`, `speckit-plan`, `speckit-tasks`, `speckit-implement`) under `.agents/skills/`.

## Project Playbooks (`.agents/skills/`)
Load the matching skill before starting domain work:
- `psyonic-architect` — Workspace boundaries, `psyonic-core` contracts, ADR-001, Spec Kit.
- `psyonic-audio-dsp` — `psyonic-audio`, RT-safety, decoding, gapless/crossfade, DSP.
- `psyonic-subsonic-storage` — `psyonic-subsonic` (API/Range) and `psyonic-storage` (SQLite/FTS5).
- `psyonic-ui-desktop` — `psyonic-ui`, `psyonic-desktop`, and `psyonic-app` wiring.
- `psyonic-rust-review` — Read-only audit, verification suite, and Roborev check.

## Delegation in Antigravity
- For focused parallel or specialized tasks, use `define_subagent` + `invoke_subagent`, seeding
  each subagent's system prompt with the relevant `.agents/skills/psyonic-*/SKILL.md` playbook.
- Reserve `/swarm` for sessions explicitly started by the user with `/swarm`.
- Automated commit reviews still run through Roborev (`.roborev.toml`, `opencode` + `claude-code`
  fallback).
