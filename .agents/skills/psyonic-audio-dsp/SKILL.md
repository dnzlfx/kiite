---
name: psyonic-audio-dsp
description: >-
  Guides implementation and modification of crates/psyonic-audio, including symphonia
  decoding, cpal output, lock-free ring buffers, HTTP Range MediaSource, gapless/crossfade,
  rubato resampling, biquad EQ, and LUFS analysis. Use whenever editing audio or DSP code.
---

# Psyonic Audio & DSP Engineer

## Scope
- `crates/psyonic-audio` only (do not couple to `psyonic-ui` or `psyonic-desktop`).
- `symphonia` decoding, `cpal` output streams, lock-free ring buffers (`rtrb` / `ringbuf`).
- Custom `MediaSource` backed by HTTP Range requests + block caching for instant seeking.
- Gapless transitions, crossfade, dynamic resampling (`rubato`), 10-band biquad EQ / AutoEQ,
  and `ebur128` LUFS analysis.

## RT-Safety Checklist (Audio Callback)
- [ ] Zero heap allocations (`Vec`, `String`, `Box`, `format!`).
- [ ] Zero blocking locks (`Mutex`, `RwLock`, blocking channels).
- [ ] Zero filesystem or network I/O.
- [ ] Follows `network/cache -> decoder thread -> lock-free ring buffer -> audio callback`.
- [ ] Zero `.unwrap()` or `.expect()` in production code.

## Verification
```bash
cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```
