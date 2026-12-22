# ADR-001: GUI Toolkit Selection and Target Platforms

- **Status**: Accepted
- **Date**: 2026-12-22
- **Beads Issue**: `Psyonic-1kc`

## Context

Psyonic is a 100% pure-Rust rewrite of Psysonic: a native desktop music client for Navidrome and
OpenSubsonic-compatible servers with zero Tauri, React, Electron, or embedded WebView dependencies.

The UI layer (`crates/psyonic-ui`) must satisfy the following requirements:

- **Low resource footprint** and responsive native rendering on Linux desktops, Wayland-first.
- **Large library scalability** (tens of thousands of tracks/albums) without UI stalls.
- **Asynchronous media workflows** (cover art decoding/caching, streaming state, search results)
  with zero blocking I/O on the UI thread.
- **Consistent custom theming** suited for a modern music player.
- **Pure-Rust toolchain** without heavy C/GTK runtime dependencies that complicate packaging
  and cross-platform portability.

## Decision

1. **GUI Toolkit**: Select **`iced`** as the GUI toolkit for `crates/psyonic-ui`.
   - Implements the Elm / Model-View-Update (MVU) architecture, which aligns naturally with
     `psyonic-core`'s message contracts (`PlayerCommand` and `PlayerEvent`).
   - 100% pure-Rust renderer stack (`wgpu` / `tiny-skia` fallback) with mature crates.io releases.
   - Zero C/GTK toolkit dependencies.

2. **Target Platforms**:
   - **Phase 1 primary target**: **Linux (Wayland-first + X11)**.
   - **Portability invariant**: Keep `crates/psyonic-ui` portable for **macOS and Windows**. Do not
     introduce Linux-only GUI dependencies into `psyonic-ui`; isolate OS-specific integrations
     (MPRIS, keyring, notifications, media keys) behind traits in `crates/psyonic-desktop`.

## Evaluation Matrix

| Criterion | `iced` (Selected) | `gpui` | `gtk4-rs` (+ libadwaita) |
| --- | --- | --- | --- |
| **Pure-Rust Alignment** | 100% pure Rust; no C toolkit required. | 100% pure Rust; GPU-first stack. | Rust bindings over C GTK4/GLib/Adwaita libs. |
| **Wayland / Linux Support** | First-class Wayland + X11 via `winit`/`smithay`. | Strong GPU rendering on Linux, heavier GPU expectations. | Native GNOME Wayland integration and IME/HiDPI. |
| **List Virtualization** | Achievable via explicit viewport/windowing widgets and custom scrollable virtualization. | Built-in virtual list primitives optimized for Zed. | Mature `GtkListView` / `GListModel` virtualization. |
| **Theming & Styling** | Flexible programmatic theming and custom shaders/widgets. | Modern styling API, closely tied to Zed design patterns. | Strong GNOME look; harder to diverge for cross-platform aesthetics. |
| **Cross-Platform Portability** | Linux, macOS, Windows with a single codebase. | macOS and Linux strongest; Windows evolving. | Best on Linux; packaging C deps on macOS/Windows is heavier. |
| **crates.io Stability** | Mature, well-documented crates.io releases and community ecosystem. | Fast-moving API historically coupled to Zed releases. | Very stable bindings, slow major-version churn. |
| **Architecture Fit** | MVU maps directly to `PlayerCommand`/`PlayerEvent` streams. | Entity/context model requires tighter framework coupling. | GObject subclassing adds boilerplate and lifetime friction. |

## Consequences & Guardrails for `psyonic-ui`

- **Strict MVU separation**: Maintain clean `State` / `Message` / `View` modules consuming
  `psyonic-core` domain types and emitting `PlayerCommand` values.
- **Zero blocking I/O on the UI thread**: Network requests, SQLite queries, image decoding, and
  audio control MUST execute off the UI thread and deliver results asynchronously via `iced`
  `Task`s and subscriptions wired in `crates/psyonic-app`.
- **Large-library rendering**: Design track and album views for virtualized rendering so memory
  and frame time remain bounded for 50,000+ track libraries.
- **Bounded cover art cache**: Keep decoded cover art textures in a bounded in-memory cache;
  load and decode artwork asynchronously on background workers.
- **Crate boundary preservation**: `crates/psyonic-ui` MUST depend only on `psyonic-core` (and
  `iced` when UI implementation begins). It MUST never cross-import `psyonic-subsonic`,
  `psyonic-storage`, `psyonic-audio`, or `psyonic-desktop`.
- **Deferred dependency addition**: Do not add `iced` to `crates/psyonic-ui/Cargo.toml` until
  concrete UI views are implemented, keeping scaffold builds fast.

## Re-evaluation Triggers

This decision should be revisited only if implementation testing exposes a blocking limitation:

1. Severe Wayland IME, fractional scaling, or clipboard regressions in `iced` that cannot be
   worked around on target Linux compositors.
2. Unacceptable frame drops or memory growth when rendering virtualized lists of 50,000+ tracks
   under `iced`'s software or GPU renderers.
3. Upstream maintenance stagnation or breaking changes incompatible with Psyonic's release cadence.
