# `psyonic-audio` Rules

Strict real-time safety applies to every audio output callback in this crate:
- **Zero** heap allocations (`Vec`, `String`, `Box`, formatting, etc.).
- **Zero** blocking locks (`Mutex`, `RwLock`, condition waits, blocking channel ops).
- **Zero** filesystem or network I/O.
- Keep the 3-stage pipeline:
  `network/cache -> decoder thread -> lock-free ring buffer -> audio callback`.
- No `.unwrap()` or `.expect()` in production code; return typed errors.
- Never depend on `psyonic-ui` or `psyonic-desktop`.
