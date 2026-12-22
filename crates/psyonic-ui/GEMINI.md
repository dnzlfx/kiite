# `psyonic-ui` Rules

- **ADR-001 accepted (`iced`):** Use `iced` (Elm/MVU, Linux Wayland-first + X11, portable to
  macOS/Windows) per `docs/adr/0001-gui-toolkit-and-target-platforms.md`. Keep `Cargo.toml` free
  of `iced` until concrete UI view implementation starts.
- Never block the UI thread on network calls, SQLite queries, image decoding, or audio I/O.
- Design for virtualized track/album lists and asynchronous cover art decoding/caching.
- Never use `.unwrap()` or `.expect()` in production code.
