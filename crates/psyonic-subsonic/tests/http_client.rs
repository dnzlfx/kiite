//! End-to-end integration tests for `SubsonicHttpClient` and `HttpRangeReader` against a
//! lightweight local `HTTP` mock server.

use std::io::{Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};

use psyonic_core::{AlbumId, ByteRange, ServerId, ServerProfile, TrackId};
use psyonic_subsonic::{
    Credentials, RangeStreamConfig, SubsonicError, SubsonicHttpClient, parse_content_range,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Debug, Clone)]
struct RecordedRequest {
    path: String,
    query: String,
    range_header: Option<String>,
}

struct MockServer {
    base_url: String,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    _task: tokio::task::JoinHandle<()>,
}

impl MockServer {
    async fn start(audio_bytes: Vec<u8>) -> Result<Self, std::io::Error> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let base_url = format!("http://{addr}");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let req_log = Arc::clone(&requests);
        let audio = Arc::new(audio_bytes);

        let task = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let req_log = Arc::clone(&req_log);
                let audio = Arc::clone(&audio);
                tokio::spawn(async move {
                    let mut buf = vec![0_u8; 8192];
                    let Ok(n) = stream.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    let raw = String::from_utf8_lossy(&buf[..n]);
                    let mut lines = raw.lines();
                    let Some(request_line) = lines.next() else {
                        return;
                    };
                    let mut parts = request_line.split_whitespace();
                    let _method = parts.next();
                    let target = parts.next().unwrap_or("/");
                    let (path, query) = target.split_once('?').unwrap_or((target, ""));

                    let range_header = lines.find_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        if k.eq_ignore_ascii_case("range") {
                            Some(v.trim().to_owned())
                        } else {
                            None
                        }
                    });

                    if let Ok(mut guard) = req_log.lock() {
                        guard.push(RecordedRequest {
                            path: path.to_owned(),
                            query: query.to_owned(),
                            range_header: range_header.clone(),
                        });
                    }

                    let response = build_response(path, query, range_header.as_deref(), &audio);
                    let _ = stream.write_all(&response).await;
                    let _ = stream.shutdown().await;
                });
            }
        });

        Ok(Self {
            base_url,
            requests,
            _task: task,
        })
    }

    fn recorded(&self) -> Vec<RecordedRequest> {
        self.requests.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

fn json_response(status_line: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

fn build_response(path: &str, query: &str, range_header: Option<&str>, audio: &[u8]) -> Vec<u8> {
    match path {
        "/rest/ping.view" => {
            if query.contains("u=baduser") {
                return json_response(
                    "200 OK",
                    r#"{"subsonic-response":{"status":"failed","version":"1.16.1","error":{"code":40,"message":"Wrong username or password"}}}"#,
                );
            }
            json_response(
                "200 OK",
                r#"{"subsonic-response":{"status":"ok","version":"1.16.1","type":"navidrome","serverVersion":"0.53.3","openSubsonic":true}}"#,
            )
        }
        "/rest/getOpenSubsonicExtensions.view" => json_response(
            "200 OK",
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","openSubsonicExtensions":[{"name":"formPost","versions":[1]},{"name":"transcodeOffset","versions":[1]}]}}"#,
        ),
        "/rest/getArtists.view" => {
            if query.contains("u=emptyuser") {
                return json_response(
                    "200 OK",
                    r#"{"subsonic-response":{"status":"failed","version":"1.16.1","error":{"code":70,"message":"Library not found or empty"}}}"#,
                );
            }
            json_response(
                "200 OK",
                r#"{"subsonic-response":{"status":"ok","version":"1.16.1","artists":{"index":[{"name":"B","artist":[{"id":"art-1","name":"Boards of Canada","albumCount":4}]}]}}}"#,
            )
        }
        "/rest/getMusicFolders.view" => json_response(
            "200 OK",
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","musicFolders":{"musicFolder":[{"id":1,"name":"Music"}]}}}"#,
        ),
        "/rest/getAlbum.view" => json_response(
            "200 OK",
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","album":{"id":"alb-1","name":"Geogaddi","artist":"Boards of Canada","songCount":1,"duration":321,"song":[{"id":"trk-1","title":"Music Is Math","artist":"Boards of Canada","duration":321,"suffix":"flac","size":8192}]}}}"#,
        ),
        "/rest/search3.view" => json_response(
            "200 OK",
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","searchResult3":{"artist":[],"album":[],"song":[{"id":"trk-1","title":"Music Is Math","artist":"Boards of Canada","duration":321}]}}}"#,
        ),
        "/rest/getLyricsBySongId.view" => json_response(
            "200 OK",
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","lyricsList":{"structuredLyrics":[{"displayArtist":"Boards of Canada","displayTitle":"Music Is Math","synced":true,"line":[{"start":1200,"value":"The past inside the present"}]}]}}}"#,
        ),
        "/rest/createPlaylist.view" => json_response(
            "200 OK",
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playlist":{"id":"pl-new","name":"My Mix","songCount":1,"duration":321,"entry":[{"id":"trk-1","title":"Music Is Math","artist":"Boards of Canada","duration":321}]}}}"#,
        ),
        "/rest/scrobble.view"
        | "/rest/updatePlaylist.view"
        | "/rest/deletePlaylist.view"
        | "/rest/star.view"
        | "/rest/unstar.view" => json_response(
            "200 OK",
            r#"{"subsonic-response":{"status":"ok","version":"1.16.1"}}"#,
        ),
        "/rest/stream.view" => build_stream_response(range_header, audio),
        _ => json_response("404 Not Found", r#"{"error":"not found"}"#),
    }
}

fn build_stream_response(range_header: Option<&str>, audio: &[u8]) -> Vec<u8> {
    let total = audio.len();
    let Some(hdr) = range_header else {
        let mut resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: audio/flac\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
        )
        .into_bytes();
        resp.extend_from_slice(audio);
        return resp;
    };

    let Some(span) = hdr.strip_prefix("bytes=") else {
        return json_response("400 Bad Request", r#"{"error":"bad range"}"#);
    };
    let Some((start_s, end_s)) = span.split_once('-') else {
        return json_response("400 Bad Request", r#"{"error":"bad range"}"#);
    };
    let Ok(start) = start_s.parse::<usize>() else {
        return json_response("400 Bad Request", r#"{"error":"bad range"}"#);
    };
    let end = end_s
        .parse::<usize>()
        .unwrap_or(total.saturating_sub(1))
        .min(total.saturating_sub(1));

    if start >= total || start > end {
        return b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec();
    }

    let slice = &audio[start..=end];
    let mut resp = format!(
        "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/flac\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        slice.len()
    )
    .into_bytes();
    resp.extend_from_slice(slice);
    resp
}

fn make_client(
    base_url: &str,
    username: &str,
) -> Result<SubsonicHttpClient, Box<dyn std::error::Error>> {
    let profile = ServerProfile::new(ServerId::new("srv-1"), "Mock Navidrome", base_url, username)?;
    let creds = Credentials::new(username, "secret-pass")?;
    Ok(SubsonicHttpClient::new(profile, creds)?)
}

#[tokio::test]
async fn client_ping_library_search_lyrics_and_scrobble() -> Result<(), Box<dyn std::error::Error>>
{
    let server = MockServer::start(vec![0_u8; 4096]).await?;
    let client = make_client(&server.base_url, "alice")?;

    let caps = client.ping().await?;
    assert!(caps.open_subsonic);
    assert!(caps.supports_form_post);
    assert!(caps.supports_transcode_offset);
    assert_eq!(caps.server_type.as_deref(), Some("navidrome"));

    let artists = client.get_artists().await?;
    assert_eq!(artists.len(), 1);
    assert_eq!(artists[0].name, "Boards of Canada");

    let (album, tracks) = client.get_album(&AlbumId::new("alb-1")).await?;
    assert_eq!(album.title, "Geogaddi");
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].suffix.as_deref(), Some("flac"));

    let search = client.search3("Math", 5, 5, 10).await?;
    assert_eq!(search.tracks.len(), 1);

    let lyrics = client.get_lyrics(&TrackId::new("trk-1")).await?;
    let Some(lyrics) = lyrics else {
        panic!("expected lyrics");
    };
    assert!(lyrics.synced);
    assert_eq!(lyrics.lines[0].start_ms, 1200);

    client.scrobble(&TrackId::new("trk-1"), false, None).await?;
    client
        .scrobble(&TrackId::new("trk-1"), true, Some(1_700_000_000_000))
        .await?;

    let recorded = server.recorded();
    assert!(
        recorded
            .iter()
            .all(|r| r.query.contains("t=") && r.query.contains("s="))
    );
    assert!(
        recorded
            .iter()
            .any(|r| r.path == "/rest/scrobble.view" && r.query.contains("submission=true"))
    );
    Ok(())
}

#[tokio::test]
async fn client_maps_auth_error_code_40() -> Result<(), Box<dyn std::error::Error>> {
    let server = MockServer::start(Vec::new()).await?;
    let client = make_client(&server.base_url, "baduser")?;
    let err = client.ping().await;
    assert!(matches!(err, Err(SubsonicError::Api { code: 40, .. })));
    if let Err(e) = err {
        assert!(e.is_auth_error());
    }
    Ok(())
}

#[tokio::test]
async fn range_streaming_and_seek_reader_work_over_http() -> Result<(), Box<dyn std::error::Error>>
{
    let audio: Vec<u8> = (0..8192)
        .map(|i| u8::try_from(i % 253).unwrap_or(0))
        .collect();
    let server = MockServer::start(audio.clone()).await?;
    let client = make_client(&server.base_url, "alice")?;

    let range = ByteRange::new(100, 164)?;
    let chunk = client
        .fetch_stream_range(&TrackId::new("trk-1"), range)
        .await?;
    assert_eq!(chunk.total_size, Some(8192));
    assert_eq!(chunk.data, audio[100..164]);
    assert_eq!(
        parse_content_range("bytes 100-163/8192")?.total_size,
        Some(8192)
    );

    let handle = tokio::runtime::Handle::current();
    let mut reader = client.open_range_reader(
        TrackId::new("trk-1"),
        Some(8192),
        handle,
        RangeStreamConfig {
            chunk_size: 1024,
            max_cached_chunks: 4,
        },
    );

    let read_slice = tokio::task::spawn_blocking(move || -> std::io::Result<Vec<u8>> {
        reader.seek(SeekFrom::Start(6000))?;
        let mut out = vec![0_u8; 128];
        reader.read_exact(&mut out)?;
        Ok(out)
    })
    .await??;

    assert_eq!(read_slice, audio[6000..6128]);
    let stream_reqs: Vec<RecordedRequest> = server
        .recorded()
        .into_iter()
        .filter(|r| r.path == "/rest/stream.view")
        .collect();
    assert!(
        stream_reqs
            .iter()
            .skip(1)
            .all(|r| r.range_header.as_deref() != Some("bytes=0-1023"))
    );
    Ok(())
}

#[tokio::test]
async fn client_treats_navidrome_error_70_as_empty_library()
-> Result<(), Box<dyn std::error::Error>> {
    let server = MockServer::start(Vec::new()).await?;
    let client = make_client(&server.base_url, "emptyuser")?;

    let folders = client.get_music_folders().await?;
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0].id, "1");

    let artists = client.get_artists().await?;
    assert!(artists.is_empty());
    Ok(())
}

#[tokio::test]
async fn client_playlist_crud_and_starring_work() -> Result<(), Box<dyn std::error::Error>> {
    let server = MockServer::start(Vec::new()).await?;
    let client = make_client(&server.base_url, "alice")?;

    let (pl, tracks) = client
        .create_playlist("My Mix", &[TrackId::new("trk-1")])
        .await?;
    assert_eq!(pl.name, "My Mix");
    assert_eq!(tracks.len(), 1);

    client
        .update_playlist(
            &pl.id,
            Some("Renamed"),
            None,
            Some(true),
            &[TrackId::new("trk-2")],
            &[0],
        )
        .await?;
    client.delete_playlist(&pl.id).await?;
    client
        .star(Some(&TrackId::new("trk-1")), None, None)
        .await?;
    client
        .unstar(Some(&TrackId::new("trk-1")), None, None)
        .await?;

    let recorded = server.recorded();
    assert!(
        recorded
            .iter()
            .any(|r| r.path == "/rest/createPlaylist.view")
    );
    assert!(
        recorded
            .iter()
            .any(|r| r.path == "/rest/updatePlaylist.view")
    );
    assert!(
        recorded
            .iter()
            .any(|r| r.path == "/rest/deletePlaylist.view")
    );
    assert!(recorded.iter().any(|r| r.path == "/rest/star.view"));
    assert!(recorded.iter().any(|r| r.path == "/rest/unstar.view"));
    Ok(())
}
