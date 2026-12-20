//! Fixture-driven tests of the anonymous `/player` stream resolver.
//!
//! No test calls a live network endpoint: the injected transport serves trimmed
//! response shapes derived from upstream ytm-rs fixtures/behavior (GPL-3.0-only).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use ytm_core::{
    Api, BoxFuture, CoreError, HLS_MIME_TYPE, HttpResponse, HttpTransport, IOS_PRODUCER_UA,
    MemoryStore, StateStore, VISIONOS_UA, resolve_audio_stream,
};

const PAGE_HTML: &str = include_str!("fixtures/music_page.html");

#[derive(Clone, Debug)]
struct Recorded {
    url: String,
    headers: Vec<(String, String)>,
    body: Option<Value>,
}

#[derive(Clone, Debug)]
struct Probe {
    url: String,
    headers: Vec<(String, String)>,
    start: u64,
    end: u64,
}

#[derive(Clone)]
enum Reply {
    Ok(Value),
    Status(u16, String),
}

#[derive(Default)]
struct FakeState {
    requests: Mutex<Vec<Recorded>>,
    player_replies: Mutex<VecDeque<Reply>>,
    text_replies: Mutex<VecDeque<Reply>>,
    probe_replies: Mutex<VecDeque<u16>>,
    probes: Mutex<Vec<Probe>>,
}

#[derive(Clone, Default)]
struct FakeTransport {
    state: Arc<FakeState>,
}

impl FakeTransport {
    fn push_player(&self, reply: Reply) {
        self.state.player_replies.lock().unwrap().push_back(reply);
    }

    fn push_text(&self, body: &str) {
        self.state
            .text_replies
            .lock()
            .unwrap()
            .push_back(Reply::Status(200, body.to_owned()));
    }

    fn push_probe(&self, status: u16) {
        self.state.probe_replies.lock().unwrap().push_back(status);
    }

    fn requests(&self) -> Vec<Recorded> {
        self.state.requests.lock().unwrap().clone()
    }

    fn player_requests(&self) -> Vec<Recorded> {
        self.requests()
            .into_iter()
            .filter(|request| request.body.is_some())
            .collect()
    }

    fn manifest_requests(&self) -> Vec<Recorded> {
        self.requests()
            .into_iter()
            .filter(|request| request.url.starts_with("https://manifest.example/"))
            .collect()
    }

    fn probes(&self) -> Vec<Probe> {
        self.state.probes.lock().unwrap().clone()
    }
}

impl HttpTransport for FakeTransport {
    fn post_json(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        body: Value,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
        self.state.requests.lock().unwrap().push(Recorded {
            url,
            headers,
            body: Some(body),
        });
        let reply = self
            .state
            .player_replies
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected player request");
        let result = match reply {
            Reply::Ok(value) => Ok(HttpResponse {
                status: 200,
                body: value.to_string(),
                set_cookie: vec![],
                final_url: None,
            }),
            Reply::Status(status, body) => Ok(HttpResponse {
                status,
                body,
                set_cookie: vec![],
                final_url: None,
            }),
        };
        Box::pin(async move { result })
    }

    fn get_text(
        &self,
        url: String,
        headers: Vec<(String, String)>,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
        self.state.requests.lock().unwrap().push(Recorded {
            url: url.clone(),
            headers,
            body: None,
        });
        let result = if url.starts_with("https://manifest.example/") {
            match self
                .state
                .text_replies
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected manifest request")
            {
                Reply::Ok(value) => Ok(HttpResponse {
                    status: 200,
                    body: value.to_string(),
                    set_cookie: vec![],
                    final_url: None,
                }),
                Reply::Status(status, body) => Ok(HttpResponse {
                    status,
                    body,
                    set_cookie: vec![],
                    final_url: None,
                }),
            }
        } else {
            Ok(HttpResponse {
                status: 200,
                body: PAGE_HTML.to_owned(),
                set_cookie: vec![],
                final_url: None,
            })
        };
        Box::pin(async move { result })
    }

    fn probe_range(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        start: u64,
        end: u64,
    ) -> BoxFuture<'_, Result<u16, CoreError>> {
        self.state.probes.lock().unwrap().push(Probe {
            url,
            headers,
            start,
            end,
        });
        let status = self
            .state
            .probe_replies
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(206);
        Box::pin(async move { Ok(status) })
    }
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn api(fake: &FakeTransport) -> Api {
    let store: Arc<dyn StateStore> = Arc::new(MemoryStore::new());
    Api::with_transport(Arc::new(fake.clone()), store)
}

#[tokio::test]
async fn visionos_player_returns_unciphered_original_audio_stream() {
    let fake = FakeTransport::default();
    fake.push_player(Reply::Ok(json!({
        "playabilityStatus": {"status": "OK"},
        "streamingData": {
            "adaptiveFormats": [
                {
                    "itag": 251,
                    "url": "https://stream.example/dub",
                    "mimeType": "audio/webm; codecs=\"opus\"",
                    "xtags": "Cg8KBWFjb250EgZkdWJiZWQKCgoEbGFuZxICYXI",
                    "audioTrack": {"id": "ar.3", "audioIsDefault": true}
                },
                {
                    "itag": 251,
                    "url": "https://stream.example/original",
                    "mimeType": "audio/webm; codecs=\"opus\"",
                    "xtags": "ChEKBWFjb250EghvcmlnaW5hbAoNCgRsYW5nEgVlbi1VUw",
                    "approxDurationMs": "182000",
                    "averageBitrate": 150000,
                    "contentLength": "3412500"
                }
            ]
        }
    })));

    let stream = resolve_audio_stream(&api(&fake), "_l3v7ZyJZUI")
        .await
        .expect("resolve stream");
    assert_eq!(stream.url, "https://stream.example/original");
    assert_eq!(stream.itag, 251);
    assert_eq!(stream.mime_type, "audio/webm");
    assert_eq!(stream.duration_ms, Some(182_000));
    assert_eq!(stream.bitrate, Some(150_000));
    assert_eq!(stream.content_length, Some(3_412_500));
    assert_eq!(stream.user_agent, VISIONOS_UA);
    assert!(!format!("{stream:?}").contains("stream.example"));
    let probes = fake.probes();
    assert_eq!(probes.len(), 1);
    assert_eq!(probes[0].url, "https://stream.example/original");
    assert_eq!((probes[0].start, probes[0].end), (3_412_499, 3_412_499));
    assert_eq!(header(&probes[0].headers, "User-Agent"), Some(VISIONOS_UA));

    let player = &fake.player_requests()[0];
    assert_eq!(
        player.url,
        "https://www.youtube.com/youtubei/v1/player?prettyPrint=false"
    );
    assert_eq!(header(&player.headers, "User-Agent"), Some(VISIONOS_UA));
    assert_eq!(
        header(&player.headers, "X-YouTube-Client-Name"),
        Some("101")
    );
    assert_eq!(
        header(&player.headers, "X-YouTube-Client-Version"),
        Some("1.02")
    );
    assert_eq!(
        header(&player.headers, "Origin"),
        Some("https://www.youtube.com")
    );
    let visitor = header(&player.headers, "X-Goog-Visitor-Id").expect("visitor header");
    assert!(!visitor.is_empty());
    let body = player.body.as_ref().unwrap();
    assert_eq!(body["videoId"], "_l3v7ZyJZUI");
    assert_eq!(body["context"]["client"]["clientName"], "VISIONOS");
    assert_eq!(body["context"]["client"]["visitorData"], visitor);
    assert_eq!(body["contentCheckOk"], true);
    assert_eq!(body["racyCheckOk"], true);
}

#[tokio::test]
async fn cut_off_visionos_stream_uses_hls_aac_audio_playlist() {
    let fake = FakeTransport::default();
    fake.push_player(Reply::Ok(json!({
        "playabilityStatus": {"status": "OK"},
        "streamingData": {
            "hlsManifestUrl": "https://manifest.example/master.m3u8",
            "adaptiveFormats": [
                {
                    "itag": 251,
                    "url": "https://stream.example/original",
                    "mimeType": "audio/webm; codecs=\"opus\"",
                    "approxDurationMs": "182000",
                    "contentLength": "3412500"
                },
                {
                    "itag": 140,
                    "url": "https://stream.example/aac",
                    "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                    "approxDurationMs": "182000",
                    "averageBitrate": 128000,
                    "audioTrack": {"id": "en-US.4", "audioIsDefault": true}
                }
            ]
        }
    })));
    fake.push_probe(403);
    fake.push_text(concat!(
        "#EXTM3U\n",
        "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"234\",YT-EXT-AUDIO-CONTENT-ID=\"ar.3\",URI=\"https://manifest.example/dub.m3u8\"\n",
        "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"234\",YT-EXT-AUDIO-CONTENT-ID=\"en-US.4\",URI=\"https://manifest.example/media-234.m3u8\"\n",
    ));

    let stream = resolve_audio_stream(&api(&fake), "_l3v7ZyJZUI")
        .await
        .expect("HLS stream");
    assert_eq!(stream.url, "https://manifest.example/media-234.m3u8");
    assert_eq!(stream.itag, 234);
    assert_eq!(stream.mime_type, HLS_MIME_TYPE);
    assert_eq!(stream.duration_ms, Some(182_000));
    assert_eq!(stream.bitrate, Some(128_000));
    assert_eq!(stream.content_length, None);
    assert_eq!(stream.user_agent, VISIONOS_UA);
    assert!(!format!("{stream:?}").contains("manifest.example"));

    assert_eq!(fake.player_requests().len(), 1);
    let probes = fake.probes();
    assert_eq!(probes.len(), 1);
    assert_eq!(probes[0].url, "https://stream.example/original");
    assert_eq!((probes[0].start, probes[0].end), (3_412_499, 3_412_499));
    assert_eq!(header(&probes[0].headers, "User-Agent"), Some(VISIONOS_UA));
    let masters = fake.manifest_requests();
    assert_eq!(masters.len(), 1);
    assert_eq!(masters[0].url, "https://manifest.example/master.m3u8");
    assert_eq!(header(&masters[0].headers, "User-Agent"), Some(VISIONOS_UA));
}

#[tokio::test]
async fn visionos_refusal_falls_back_to_ios_producer_aac() {
    let fake = FakeTransport::default();
    fake.push_player(Reply::Ok(json!({
        "playabilityStatus": {
            "status": "UNPLAYABLE",
            "reason": "This video is not available"
        }
    })));
    fake.push_player(Reply::Ok(json!({
        "playabilityStatus": {"status": "OK"},
        "streamingData": {
            "adaptiveFormats": [
                {
                    "itag": 251,
                    "url": "https://stream.example/opus",
                    "mimeType": "audio/webm; codecs=\"opus\""
                },
                {
                    "itag": 140,
                    "url": "https://stream.example/aac",
                    "mimeType": "audio/mp4; codecs=\"mp4a.40.2\""
                }
            ]
        }
    })));

    let stream = resolve_audio_stream(&api(&fake), "kids-song")
        .await
        .expect("fallback stream");
    assert_eq!(stream.url, "https://stream.example/aac");
    assert_eq!(stream.itag, 140);
    assert_eq!(stream.mime_type, "audio/mp4");
    assert_eq!(stream.user_agent, IOS_PRODUCER_UA);

    let players = fake.player_requests();
    assert_eq!(players.len(), 2);
    assert_eq!(
        players[0].body.as_ref().unwrap()["context"]["client"]["clientName"],
        "VISIONOS"
    );
    let second = &players[1];
    assert_eq!(header(&second.headers, "X-YouTube-Client-Name"), Some("92"));
    assert_eq!(header(&second.headers, "User-Agent"), Some(IOS_PRODUCER_UA));
    assert_eq!(
        second.body.as_ref().unwrap()["context"]["client"]["clientName"],
        "IOS_PRODUCER"
    );
}

#[tokio::test]
async fn refused_track_reports_safe_error_without_stream_url_or_reason_leak() {
    let fake = FakeTransport::default();
    fake.push_player(Reply::Ok(json!({
        "playabilityStatus": {
            "status": "LOGIN_REQUIRED",
            "reason": "Sign in to confirm your age. https://stream.example/secret"
        }
    })));
    fake.push_player(Reply::Ok(json!({
        "playabilityStatus": {
            "status": "LOGIN_REQUIRED",
            "reason": "Sign in to confirm your age. https://stream.example/secret"
        }
    })));

    let err = resolve_audio_stream(&api(&fake), "age-restricted")
        .await
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "This track requires signing in and can't be played anonymously"
    );
    assert!(!err.to_string().contains("stream.example"));
    assert_eq!(fake.player_requests().len(), 2);
}

#[tokio::test]
async fn http_failure_is_a_transport_error_and_does_not_retry_other_client() {
    let fake = FakeTransport::default();
    fake.push_player(Reply::Status(429, "rate limited".into()));

    let err = resolve_audio_stream(&api(&fake), "video")
        .await
        .unwrap_err();
    assert_eq!(err, CoreError::RateLimited);
    assert_eq!(fake.player_requests().len(), 1);
}
