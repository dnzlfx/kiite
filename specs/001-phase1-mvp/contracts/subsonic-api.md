# Contract: OpenSubsonic / Navidrome REST & Range API

Implemented by `crates/psyonic-subsonic`.

## Common Query Parameters

Every authenticated request attaches:

| Param | Value | Notes |
| --- | --- | --- |
| `u` | Username | From `Credentials` |
| `t` | `hex(MD5(password + salt))` | Lowercase hex, per Subsonic 1.13+ |
| `s` | Random salt | 16 OS-random bytes, lowercase hex (32 chars) |
| `v` | `1.16.1` | Subsonic API version |
| `c` | `Psyonic` | Client identifier |
| `f` | `json` | JSON envelope (`subsonic-response`) |

Raw URLs containing `t`, `s`, or `u` MUST be redacted before appearing in logs or errors.

## Endpoints

| Endpoint | Purpose | Key Query Params | Mapped Output |
| --- | --- | --- | --- |
| `GET /rest/ping.view` | Verify connectivity & auth | *(common)* | `ServerCapabilities` |
| `GET /rest/getOpenSubsonicExtensions.view` | Negotiate OpenSubsonic extensions | *(common)* | Updates `supports_form_post`, `supports_transcode_offset` |
| `GET /rest/getArtists.view` | Fetch indexed artists | *(common)* | `Vec<Artist>` |
| `GET /rest/getArtist.view` | Fetch artist + albums | `id` | `(Artist, Vec<Album>)` |
| `GET /rest/getAlbumList2.view` | Paginated album lists | `type`, `size`, `offset` | `Vec<Album>` |
| `GET /rest/getAlbum.view` | Fetch album + tracks | `id` | `(Album, Vec<Track>)` |
| `GET /rest/getPlaylists.view` | Fetch all playlists | *(common)* | `Vec<Playlist>` |
| `GET /rest/getPlaylist.view` | Fetch playlist + tracks | `id` | `(Playlist, Vec<Track>)` |
| `GET /rest/search3.view` | Server-side search | `query`, `artistCount`, `albumCount`, `songCount` | `SearchResults` |
| `GET /rest/getCoverArt.view` | Fetch cover artwork bytes | `id`, optional `size` | `Vec<u8>` |
| `GET /rest/getLyricsBySongId.view` | Fetch structured/synced lyrics | `id` | `Option<Lyrics>` |
| `GET /rest/scrobble.view` | Now-playing / play submission | `id`, `submission`, optional `time` (ms) | `()` |
| `GET /rest/stream.view` | Range-capable audio stream | `id` + `Range: bytes=start-end` header | `RangeChunk` |

## HTTP Range Streaming Contract

- Request sends header `Range: bytes=<start>-<end_inclusive>`.
- **`206 Partial Content`**: Parse `Content-Range: bytes <start>-<end>/<total|*>`, verify returned
  start matches request start, and return `RangeChunk` with `total_size` and `content_type`.
- **`200 OK`** (server ignored `Range`): Slice `start..end_exclusive` safely from the response body
  (returning `InvalidRangeResponse` if out of bounds) and record `total_size = Some(body.len())`.
- **`416 Range Not Satisfiable`**: Return `SubsonicError::InvalidRangeResponse`.
- Other non-2xx statuses: Return `SubsonicError::Http { status, message }` with URL redacted.

## Subsonic Error Codes

| Code | Meaning | Handling |
| --- | --- | --- |
| `40` | Wrong username or password | `SubsonicError::Api`, `is_auth_error() == true` |
| `41` | Token authentication not supported | `SubsonicError::Api`, `is_auth_error() == true` |
| `50` | User not authorized | `SubsonicError::Api`, `is_auth_error() == true` |
| `70` | Requested data not found | Mapped to `Ok(None)` for optional lyrics; `Api` otherwise |
