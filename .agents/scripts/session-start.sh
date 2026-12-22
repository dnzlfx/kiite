#!/usr/bin/env bash
set -euo pipefail

# Drain stdin so Antigravity hook runner never sees a broken pipe.
cat >/dev/null || true

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
READY_OUTPUT=""

if command -v bd >/dev/null 2>&1; then
  READY_OUTPUT="$(cd "$REPO_ROOT" && timeout 4 bd ready 2>/dev/null | head -n 15 || true)"
fi

if [[ -z "$READY_OUTPUT" ]]; then
  READY_OUTPUT="(run 'bd ready' to inspect tasks)"
fi

READY_OUTPUT="$READY_OUTPUT" REPO_ROOT="$REPO_ROOT" python3 - <<'PY' || printf '{}'
import json
import os

repo = os.environ.get("REPO_ROOT", "")
ready = os.environ.get("READY_OUTPUT", "").strip()
msg = (
    f"Psyonic Antigravity session ready. "
    f"Activate Serena MCP for {repo} before Rust symbol work. "
    f"Ready Beads tasks:\n{ready}"
)
print(json.dumps({"injectSteps": [{"systemMessage": {"systemMessage": msg}}]}))
PY
