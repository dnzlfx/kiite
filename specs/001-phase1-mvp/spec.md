# Feature Specification: Psyonic Phase 1 MVP

**Feature Branch**: `001-phase1-mvp`

**Created**: 2026-12-22

**Status**: Draft

**Input**: User description: "Phase 1 MVP specification for Psyonic: connect and authenticate to a Navidrome/OpenSubsonic music server, sync and search the music library locally, stream and seek lossless and compressed audio smoothly, manage the playback queue, and support desktop media controls and playback reporting."

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Connect and Authenticate to a Music Server (Priority: P1)

As a listener with a personal music server, I want to configure my server address and account
credentials so that I can securely sign in, verify connectivity, and reconnect automatically on
subsequent launches without re-entering my password or exposing secrets in plain text.

**Why this priority**: Every library and playback feature depends on an authenticated connection
to a music server and safe handling of user credentials.

**Independent Test**: Can be fully tested by launching the application with no saved profile,
entering valid and invalid server credentials, verifying connection feedback, restarting the app,
and confirming credentials are retrieved securely from the operating system credential store.

**Acceptance Scenarios**:

1. **Given** no server profile is configured, **When** the user enters a valid server URL, username,
   and password and tests or saves the connection, **Then** the application confirms the connection
   succeeded, stores the credentials in the operating system credential store, and opens the main
   library view.
2. **Given** a server profile is saved, **When** the user relaunches the application while the
   server is reachable, **Then** the application reconnects automatically without prompting for the
   password again.
3. **Given** the user submits an invalid password or unreachable server address, **When** they
   attempt to connect, **Then** the application displays a clear, actionable error message and
   does not persist invalid secrets or crash.

---

### User Story 2 - Sync, Browse, and Instantly Search the Music Library (Priority: P1)

As a listener with a large music collection, I want my library metadata synchronized locally so that
I can browse artists, albums, tracks, and playlists smoothly, view album artwork without freezing
the interface, and search my entire collection instantaneously.

**Why this priority**: Fast, responsive browsing and search over large music libraries is a core
value proposition of a native desktop music client.

**Independent Test**: Can be tested independently after connecting to a server by running an
initial sync, performing an incremental refresh, scrolling through artists/albums/tracks with
cover art, and executing full-text queries across artist, album, and track names.

**Acceptance Scenarios**:

1. **Given** a newly connected server with thousands of tracks, **When** the initial library sync
   runs, **Then** the user sees sync progress updates and can browse synchronized items as soon as
   they become available without the interface freezing.
2. **Given** the library is already synchronized, **When** the user types a partial query in the
   search box, **Then** matching artists, albums, and tracks appear immediately from the local
   index.
3. **Given** albums are displayed in lists or grids, **When** cover artwork loads for the first
   time or on subsequent visits, **Then** artwork appears asynchronously without blocking scrolling
   and is reused from a local cache afterward.
4. **Given** the server is temporarily unreachable at launch, **When** the user opens the library,
   **Then** previously synchronized metadata and cached artwork remain browsable with a clear
   offline indicator.

---

### User Story 3 - Stream, Play, and Seek Audio Smoothly (Priority: P1)

As a listener, I want to play both compressed and lossless tracks, control playback (pause, resume,
stop, volume), and seek immediately to any point in large audio files without waiting for the
entire file to download from the beginning or hearing audio dropouts while using the app.

**Why this priority**: Glitch-free audio playback and fast seeking are the primary functional
requirements of any music player.

**Independent Test**: Can be tested independently by selecting a compressed track and a large
lossless track (50+ MB), starting playback, adjusting volume, pausing/resuming, jumping directly
to the middle and end of the track while scrolling the library, and confirming continuous playback.

**Acceptance Scenarios**:

1. **Given** a valid track in the library, **When** the user starts playback, **Then** audio begins
   playing smoothly and the player displays current track metadata, elapsed position, and duration.
2. **Given** a large lossless track is playing, **When** the user seeks forward to an unbuffered
   timestamp (for example, 70% into the track), **Then** playback resumes from the requested
   position by requesting only the needed byte range rather than re-downloading from the beginning.
3. **Given** a track is actively playing, **When** the user scrolls large library lists, switches
   views, or searches simultaneously, **Then** audio playback continues without audible stuttering
   or dropouts.
4. **Given** playback is active, **When** the user pauses, resumes, stops, or changes the volume,
   **Then** the audio output responds promptly and reflects the updated state in the interface.

---

### User Story 4 - Manage the Playback Queue (Priority: P2)

As a listener, I want to build and control a playback queue—replacing it with an album or
playlist, queuing a track to play next or at the end, removing items, stepping forward/backward,
and toggling repeat and shuffle modes—so I can curate listening sessions effortlessly.

**Why this priority**: Queue management completes the everyday listening workflow once core
streaming and playback are working.

**Independent Test**: Can be tested independently by adding several tracks, invoking "Play Next"
and "Add to Queue", removing an item before and after the current track, stepping next/previous,
and verifying repeat (off, all, one) and shuffle transitions.

**Acceptance Scenarios**:

1. **Given** the user selects an album or playlist, **When** they choose to play it, **Then** the
   queue is replaced with those tracks and playback starts at the selected entry.
2. **Given** a track is currently playing, **When** the user queues another track as "Play Next"
   or appends it to the end of the queue, **Then** the current track continues uninterrupted and
   the queue order updates immediately.
3. **Given** repeat is set to "All" on the last track of the queue, **When** the track finishes or
   the user skips forward, **Then** playback wraps to the first track in the queue.
4. **Given** repeat is set to "One", **When** the track finishes or next/previous is triggered,
   **Then** the current track remains selected for replay.
5. **Given** repeat is set to "Off" on the last track, **When** the user advances past the end,
   **Then** playback stops cleanly without errors.

---

### User Story 5 - Desktop Media Controls and Playback Reporting (Priority: P2)

As a desktop listener, I want playback controls and now-playing metadata exposed to native
operating system media controls, and I want my plays reported back to my music server so my
listening history stays up to date.

**Why this priority**: Native desktop integration and scrobbling distinguish a complete daily
driver client from a bare prototype.

**Independent Test**: Can be tested independently by playing a track while inspecting native
desktop media controls (play/pause/next/previous/seek/metadata) and confirming the server receives
now-playing and completion reports.

**Acceptance Scenarios**:

1. **Given** a track is playing, **When** the user triggers play/pause, next, previous, or seek
   from the desktop environment's media controls, **Then** the player responds identically to
   in-app controls and updates the displayed metadata and position.
2. **Given** a track starts playing and reaches the completion threshold while connected to the
   server, **When** playback continues, **Then** the application reports "now playing" and submits
   a completed play report (scrobble) to the server.
3. **Given** the server is temporarily unreachable during a play, **When** reporting fails,
   **Then** local playback continues uninterrupted and no error dialog disrupts listening.

---

### Edge Cases

- **Network interruption mid-stream**: Playback reports a clear connection error or retries safely
  without crashing or freezing the interface.
- **Expired or revoked credentials**: Server authentication failures prompt the user to update
  credentials while keeping previously synced library metadata readable.
- **Unreachable server on startup**: The application starts normally into offline browsing mode
  using the locally cached library index and artwork.
- **Seeking past track duration or into unbuffered bytes**: Position clamps safely within track
  bounds and resumes via targeted range requests without downloading from byte 0.
- **Empty music library**: Browsing and search views display helpful empty states with an option to
  refresh the library.
- **Very large library (50,000+ tracks)**: Scrolling, filtering, and search remain smooth and
  responsive with bounded memory usage.
- **Unavailable OS credential store**: The application informs the user clearly and refuses to
  silently fall back to plaintext password storage.
- **Corrupt or unsupported audio stream**: Playback fails gracefully with a readable error status
  and allows skipping to the next track in the queue.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: System MUST allow users to configure a music server profile with display name, server
  URL, and username, and validate connectivity before saving.
- **FR-002**: System MUST store passwords and authentication secrets exclusively in the operating
  system credential store and MUST NEVER persist secrets in plaintext configuration files, local
  indexes, or logs.
- **FR-003**: System MUST authenticate against OpenSubsonic- and Navidrome-compatible servers
  using secure token-and-salt authentication where supported.
- **FR-004**: System MUST synchronize artists, albums, tracks, and playlists into a local index,
  supporting both initial full sync and incremental refreshes with visible progress reporting.
- **FR-005**: System MUST support instant full-text search across locally indexed artists, albums,
  and tracks, returning results without waiting on network round trips.
- **FR-006**: System MUST fetch, cache locally, and display album/track artwork asynchronously
  without blocking user interaction or scrolling.
- **FR-007**: System MUST keep large artist, album, and track lists smooth and responsive even on
  libraries containing 50,000+ tracks.
- **FR-008**: System MUST stream compressed and lossless audio formats (including FLAC, MP3, Opus,
  Ogg Vorbis, and AAC) progressively over the network.
- **FR-009**: System MUST support range-based seeking so jumping to any timestamp in a large audio
  file requests data near the target offset instead of downloading from the beginning of the file.
- **FR-010**: System MUST provide play, pause, resume, toggle play/pause, stop, seek, and volume
  controls (clamped to 0–100%), maintaining glitch-free audio output while the user interacts with
  the interface.
- **FR-011**: System MUST support a playback queue with replace, append, play-next, remove,
  select, next, previous, clear, repeat modes (off, all, one), and shuffle toggle operations.
- **FR-012**: System MUST expose playback state, current track metadata, and control actions to
  native desktop media controls (MPRIS on Linux), reflecting state updates promptly.
- **FR-013**: System MUST report now-playing status and completed plays (scrobbling) to the music
  server without interrupting playback if a report fails.
- **FR-014**: System MUST remain browsable offline using the locally cached library index and
  cached artwork when the server is unreachable.
- **FR-015**: System MUST report recoverable errors (network loss, auth failure, unsupported media,
  unavailable credential store) with clear, user-readable feedback and without crashing.

### Key Entities

- **Server Profile**: Non-secret connection metadata for a music server (identifier, display name,
  base URL, username). Secrets are held separately in the operating system credential store.
- **Artist**: A musical artist with identifier, name, optional album count, optional cover artwork
  reference, and favorite status.
- **Album**: A release belonging to an artist, with identifier, title, artist reference/name,
  optional year, genre, track count, total duration, cover artwork reference, and favorite status.
- **Track**: A playable audio item with identifier, title, artist/album references, disc/track
  numbers, duration, audio format metadata (bit rate, sample rate, bit depth, channels, file size,
  container/suffix), optional cover artwork reference, favorite status, and optional loudness gain
  values.
- **Playlist**: A named collection of tracks with identifier, name, optional description/owner,
  visibility flag, track count, total duration, and optional cover artwork reference.
- **Playback Queue & Queue Item**: The ordered list of upcoming tracks, active position cursor,
  repeat mode (off, all, one), and shuffle flag.
- **Cover Artwork**: Cached visual image associated with an artist, album, track, or playlist via
  a cover artwork identifier.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A new user can configure, test, and authenticate a reachable music server in under
  60 seconds from first launch.
- **SC-002**: Local library searches across a 50,000-track collection display results in under
  100 milliseconds from keystroke.
- **SC-003**: Seeking to an unbuffered position in a 50+ MB lossless track resumes audible playback
  in under 1 second on a local or LAN server without re-downloading from byte 0.
- **SC-004**: Continuous playback produces zero audible dropouts or stutters while users scroll
  large library lists, switch views, or run searches concurrently.
- **SC-005**: Idle memory footprint remains significantly lower than comparable web-wrapped
  desktop music clients (target: under 150 MB RSS while browsing a cached library).
- **SC-006**: Native desktop media controls reflect play/pause, track change, and seek updates
  within 500 milliseconds of the event occurring.

## Assumptions

- Phase 1 targets Linux desktop environments (Wayland-first, with X11 support) while keeping
  non-desktop-specific behavior portable for future macOS and Windows releases.
- Phase 1 manages a single active server profile; multi-server profile switching is deferred to a
  later phase.
- Users already operate or have access to an OpenSubsonic- or Navidrome-compatible server.
- Advanced audio DSP (parametric equalizer, loudness normalization analysis, gapless/crossfade
  tuning), full offline album downloading, synchronized lyrics display, and Discord Rich Presence
  are intentionally deferred to Phase 2 so Phase 1 stays focused on a solid, shippable MVP.
