# `psyonic-subsonic` Rules

- Never log, hardcode, or persist plaintext passwords or session tokens; consume credentials
  from the OS keyring boundary (`psyonic-desktop` / `psyonic-app`).
- Support HTTP Range requests for streaming large lossless files (FLAC/ALAC/WAV) so seeking
  never downloads from byte 0.
- Use typed errors and never use `.unwrap()` or `.expect()` in production code.
- Never depend on `psyonic-audio`, `psyonic-ui`, or `psyonic-desktop`.
