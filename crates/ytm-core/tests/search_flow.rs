//! Fixture-driven tests of the public anonymous search flow.
//!
//! No test calls a live network endpoint: the injected transport serves the
//! files under `tests/fixtures/`, which are trimmed response shapes derived from
//! upstream ytm-rs fixtures (hence the GPL-3.0-only repository license).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;
use ytm_core::{
    Api, BoxFuture, CoreError, Filter, HttpResponse, HttpTransport, Locale, MemoryStore,
    StateStore, search_lead, search_more, search_page, search_songs_page,
};

const PAGE_HTML: &str = include_str!("fixtures/music_page.html");
const SONGS_PAGE: &str = include_str!("fixtures/search_songs_page.json");
const MORE_PAGE: &str = include_str!("fixtures/search_more.json");
const LEAD_PAGE: &str = include_str!("fixtures/search_lead.json");

#[derive(Clone, Debug)]
struct Recorded {
    url: String,
    headers: Vec<(String, String)>,
    body: Option<Value>,
}

enum Scripted {
    Response(HttpResponse),
    TransportError(CoreError),
}

fn ok(body: impl Into<String>) -> Scripted {
    Scripted::Response(HttpResponse {
        status: 200,
        body: body.into(),
        set_cookie: vec![],
        final_url: None,
    })
}

fn status(code: u16, body: impl Into<String>) -> Scripted {
    Scripted::Response(HttpResponse {
        status: code,
        body: body.into(),
        set_cookie: vec![],
        final_url: None,
    })
}

#[derive(Default)]
struct FakeState {
    get_count: AtomicUsize,
    post_count: AtomicUsize,
    requests: Mutex<Vec<Recorded>>,
    get_replies: Mutex<VecDeque<Scripted>>,
    post_replies: Mutex<VecDeque<Scripted>>,
}

#[derive(Clone, Default)]
struct FakeTransport {
    state: Arc<FakeState>,
}

impl FakeTransport {
    fn new() -> Self {
        Self::default()
    }

    fn push_get(&self, reply: Scripted) {
        self.state.get_replies.lock().unwrap().push_back(reply);
    }

    fn push_post(&self, reply: Scripted) {
        self.state.post_replies.lock().unwrap().push_back(reply);
    }

    fn get_count(&self) -> usize {
        self.state.get_count.load(Ordering::SeqCst)
    }

    fn post_count(&self) -> usize {
        self.state.post_count.load(Ordering::SeqCst)
    }

    fn requests(&self) -> Vec<Recorded> {
        self.state.requests.lock().unwrap().clone()
    }

    fn posts(&self) -> Vec<Recorded> {
        self.requests()
            .into_iter()
            .filter(|r| r.body.is_some())
            .collect()
    }

    fn gets(&self) -> Vec<Recorded> {
        self.requests()
            .into_iter()
            .filter(|r| r.body.is_none())
            .collect()
    }
}

fn scripted_response(
    reply: Option<Scripted>,
    fallback: impl FnOnce() -> HttpResponse,
) -> Result<HttpResponse, CoreError> {
    match reply {
        Some(Scripted::Response(resp)) => Ok(resp),
        Some(Scripted::TransportError(err)) => Err(err),
        None => Ok(fallback()),
    }
}

impl HttpTransport for FakeTransport {
    fn post_json(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        body: Value,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
        self.state.post_count.fetch_add(1, Ordering::SeqCst);
        self.state.requests.lock().unwrap().push(Recorded {
            url,
            headers,
            body: Some(body.clone()),
        });
        let reply = self.state.post_replies.lock().unwrap().pop_front();
        let result = scripted_response(reply, || {
            let fixture = if body.get("continuation").is_some() {
                MORE_PAGE
            } else if body.get("params").and_then(Value::as_str) == Some(Filter::Songs.params()) {
                SONGS_PAGE
            } else {
                LEAD_PAGE
            };
            HttpResponse {
                status: 200,
                body: fixture.to_owned(),
                set_cookie: vec![],
                final_url: None,
            }
        });
        Box::pin(async move { result })
    }

    fn get_text(
        &self,
        url: String,
        headers: Vec<(String, String)>,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
        self.state.get_count.fetch_add(1, Ordering::SeqCst);
        self.state.requests.lock().unwrap().push(Recorded {
            url,
            headers,
            body: None,
        });
        let reply = self.state.get_replies.lock().unwrap().pop_front();
        let result = scripted_response(reply, || HttpResponse {
            status: 200,
            body: PAGE_HTML.to_owned(),
            set_cookie: vec![],
            final_url: None,
        });
        Box::pin(async move { result })
    }

    fn probe_range(
        &self,
        _url: String,
        _headers: Vec<(String, String)>,
        _start: u64,
        _end: u64,
    ) -> BoxFuture<'_, Result<u16, CoreError>> {
        Box::pin(async { Ok(206) })
    }
}

fn test_api(fake: &Arc<FakeTransport>, store: Arc<dyn StateStore>) -> Api {
    Api::with_transport(fake.clone(), store)
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

#[tokio::test]
async fn anonymous_search_reads_the_page_once_parses_fixtures_and_paginates() {
    let fake = Arc::new(FakeTransport::new());
    let store = Arc::new(MemoryStore::new());
    let api = test_api(&fake, store);

    let page = search_songs_page(&api, "blinding lights")
        .await
        .expect("fixture search page");
    assert_eq!(page.tracks.len(), 2);
    let first = &page.tracks[0];
    assert_eq!(first.id, "_l3v7ZyJZUI");
    assert_eq!(first.title, "Blinding Lights");
    assert_eq!(
        first
            .artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>(),
        ["Emily Dawn", "Vive", "Sandy Beach"]
    );
    assert_eq!(
        first.album.as_ref().map(|a| a.name.as_str()),
        Some("Blinding Lights")
    );
    assert_eq!(
        first.album.as_ref().and_then(|a| a.id.as_deref()),
        Some("MPREb_91LK9pVGLhy")
    );
    assert_eq!((first.duration, first.plays), (Some(172), Some(2_800)));
    assert!(
        first
            .thumbs
            .iter()
            .any(|t| t.url.contains("googleusercontent.com"))
    );
    assert_eq!(page.tracks[1].id, "ccOWvt_7Xig");
    assert_eq!(page.tracks[1].plays, Some(37_000));
    assert_eq!(page.continuation.as_deref(), Some("FIXTURE-NEXT-PAGE"));

    assert_eq!(fake.get_count(), 1);
    assert_eq!(fake.post_count(), 1);
    let get = &fake.gets()[0];
    assert_eq!(get.url, "https://music.youtube.com/");
    assert_eq!(header(&get.headers, "Cookie"), Some("SOCS=CAISAiAD"));
    assert!(header(&get.headers, "User-Agent").is_some_and(|u| u.contains("Chrome/")));

    let post = &fake.posts()[0];
    assert_eq!(
        post.url,
        "https://music.youtube.com/youtubei/v1/search?prettyPrint=false"
    );
    assert_eq!(header(&post.headers, "X-YouTube-Client-Name"), Some("67"));
    assert_eq!(
        header(&post.headers, "X-YouTube-Client-Version"),
        Some("1.20261220.00.00")
    );
    assert_eq!(
        header(&post.headers, "X-Goog-Visitor-Id"),
        Some("Cgt0ZXN0LXZpc2l0b3I=")
    );
    assert_eq!(
        header(&post.headers, "Origin"),
        Some("https://music.youtube.com")
    );
    assert_eq!(
        header(&post.headers, "Referer"),
        Some("https://music.youtube.com")
    );
    assert_eq!(header(&post.headers, "Cookie"), Some("SOCS=CAISAiAD"));
    let body = post.body.as_ref().unwrap();
    assert_eq!(body["query"], "blinding lights");
    assert_eq!(body["params"], Filter::Songs.params());
    assert_eq!(body["context"]["client"]["clientName"], "WEB_REMIX");
    assert_eq!(
        body["context"]["client"]["clientVersion"],
        "1.20261220.00.00"
    );
    assert_eq!(
        body["context"]["client"]["visitorData"],
        "Cgt0ZXN0LXZpc2l0b3I="
    );
    assert_eq!(body["context"]["client"]["hl"], "en");
    assert_eq!(body["context"]["client"]["gl"], "US");
    assert_eq!(body["context"]["request"]["useSsl"], true);
    assert_eq!(body["context"]["user"]["lockedSafetyMode"], false);
    assert!(body["context"]["user"].get("enableSafetyMode").is_none());
    assert_eq!(body["context"]["client"]["timeZone"], "UTC");
    assert_eq!(body["context"]["client"]["utcOffsetMinutes"], 0);

    let more = search_more(&api, "FIXTURE-NEXT-PAGE")
        .await
        .expect("fixture continuation page");
    assert_eq!(more.tracks.len(), 1);
    assert_eq!(more.tracks[0].title, "Alone Again");
    assert_eq!(more.tracks[0].track_nr, Some(1));
    assert_eq!(more.tracks[0].duration, Some(251));
    assert_eq!(more.continuation, None);
    assert_eq!(fake.get_count(), 1, "cached page metadata is reused");
    assert_eq!(fake.post_count(), 2);
    let posts = fake.posts();
    let more_body = posts[1].body.as_ref().unwrap();
    assert_eq!(more_body["continuation"], "FIXTURE-NEXT-PAGE");
    assert!(more_body.get("query").is_none());
}

#[tokio::test]
async fn unfiltered_search_returns_songs_and_collection_cards() {
    let fake = Arc::new(FakeTransport::new());
    let api = test_api(&fake, Arc::new(MemoryStore::new()));
    let mut mixed: Value = serde_json::from_str(LEAD_PAGE).unwrap();
    let songs: Value = serde_json::from_str(SONGS_PAGE).unwrap();
    let song_shelf = songs["contents"]["tabbedSearchResultsRenderer"]["tabs"][0]["tabRenderer"]
        ["content"]["sectionListRenderer"]["contents"][0]
        .clone();
    mixed["contents"]["tabbedSearchResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
        ["sectionListRenderer"]["contents"]
        .as_array_mut()
        .unwrap()
        .push(song_shelf);
    fake.push_post(ok(mixed.to_string()));

    let page = search_page(&api, "dark side of the moon")
        .await
        .expect("mixed fixture search");

    assert_eq!(page.tracks.len(), 2);
    assert_eq!(page.tracks[0].title, "Blinding Lights");
    assert_eq!(page.cards.len(), 5);
    assert!(page.cards.iter().any(|card| card.title == "GNX"));
    assert!(page.cards.iter().any(|card| card.title == "SZA"));
    assert_eq!(page.continuation.as_deref(), Some("FIXTURE-NEXT-PAGE"));
    let posts = fake.posts();
    let body = posts[0].body.as_ref().unwrap();
    assert_eq!(body["query"], "dark side of the moon");
    assert!(body.get("params").is_none());
}

#[tokio::test]
async fn search_lead_reads_spelling_cards_and_sends_locale_and_restricted_flags() {
    let fake = Arc::new(FakeTransport::new());
    let api = test_api(&fake, Arc::new(MemoryStore::new()));
    api.set_locale(Locale { hl: "ja", gl: "JP" });
    api.set_restricted(true);

    let lead = search_lead(&api, "dark side of the moon")
        .await
        .expect("fixture lead");
    assert_eq!(
        lead.spelling,
        Some(ytm_core::Spelling::ShowingFor(
            "dark side of the moon".into()
        ))
    );
    let top = lead.top.expect("top card");
    assert_eq!(top.title, "The Dark Side of the Moon");
    assert_eq!(top.subtitle, "Album • Pink Floyd • 1973");
    assert_eq!(top.target, ytm_core::Target::Album("MPREb_dsotm".into()));
    assert!(!top.round);
    assert_eq!(top.thumbs.len(), 1);
    assert_eq!(
        top.links,
        [ytm_core::Link {
            name: "Pink Floyd".into(),
            id: Some("UCfloyd".into())
        }]
    );
    assert_eq!(
        lead.artists
            .iter()
            .map(|c| c.title.as_str())
            .collect::<Vec<_>>(),
        ["SZA"]
    );
    assert!(lead.artists[0].round);
    assert_eq!(
        lead.albums
            .iter()
            .map(|c| c.title.as_str())
            .collect::<Vec<_>>(),
        ["GNX"]
    );
    assert_eq!(
        lead.playlists
            .iter()
            .map(|c| (c.title.as_str(), &c.target))
            .collect::<Vec<_>>(),
        [(
            "Presenting",
            &ytm_core::Target::Playlist("PLfixture".into())
        )]
    );

    let post = &fake.posts()[0];
    let body = post.body.as_ref().unwrap();
    assert_eq!(body["query"], "dark side of the moon");
    assert!(body.get("params").is_none());
    assert_eq!(body["context"]["client"]["hl"], "ja");
    assert_eq!(body["context"]["client"]["gl"], "JP");
    assert_eq!(body["context"]["user"]["enableSafetyMode"], true);
}

#[tokio::test]
async fn web_cache_is_saved_to_the_injected_store_and_reused_by_another_client() {
    let store = Arc::new(MemoryStore::new());
    let first_fake = Arc::new(FakeTransport::new());
    {
        let api = test_api(&first_fake, store.clone());
        let page = search_songs_page(&api, "cached").await.unwrap();
        assert_eq!(page.tracks.len(), 2);
    }
    assert!(
        store.load().is_some(),
        "transport cache is persisted through the injected seam"
    );

    let second_fake = Arc::new(FakeTransport::new());
    let api = test_api(&second_fake, store);
    let page = search_songs_page(&api, "still cached").await.unwrap();
    assert_eq!(page.tracks.len(), 2);
    assert_eq!(first_fake.get_count(), 1);
    assert_eq!(
        second_fake.get_count(),
        0,
        "fresh cached page metadata avoids a GET"
    );
    assert_eq!(second_fake.post_count(), 1);
}

#[tokio::test]
async fn error_statuses_and_bad_json_map_to_typed_errors_without_echoing_bodies() {
    let fake = Arc::new(FakeTransport::new());
    let api = test_api(&fake, Arc::new(MemoryStore::new()));

    fake.push_post(status(401, "body-with-secret-like-text"));
    let err = search_songs_page(&api, "q").await.unwrap_err();
    assert_eq!(err, CoreError::Unauthorized);
    assert!(!err.to_string().contains("secret"));
    assert_eq!(fake.post_count(), 1, "401 is not retried");

    fake.push_post(status(404, "missing"));
    assert_eq!(
        search_songs_page(&api, "q").await.unwrap_err(),
        CoreError::NotFound
    );
    assert_eq!(fake.post_count(), 2);

    fake.push_post(ok("not json with secret-like-text"));
    let err = search_songs_page(&api, "q").await.unwrap_err();
    assert!(matches!(err, CoreError::Parse(_)));
    assert!(!err.to_string().contains("secret"));
    assert_eq!(fake.post_count(), 3);

    fake.push_post(Scripted::TransportError(CoreError::Network(
        "a transport failure".into(),
    )));
    let err = search_songs_page(&api, "q").await.unwrap_err();
    assert_eq!(err, CoreError::Network("a transport failure".into()));
    assert_eq!(
        fake.post_count(),
        4,
        "non-timeout network failures do not retry"
    );
    assert_eq!(fake.get_count(), 1);
}

#[tokio::test(start_paused = true)]
async fn retryable_failures_back_off_and_refresh_the_page_on_the_last_try() {
    let fake = Arc::new(FakeTransport::new());
    let api = test_api(&fake, Arc::new(MemoryStore::new()));

    for _ in 0..4 {
        fake.push_post(status(503, "server secret body"));
    }
    let err = search_songs_page(&api, "q").await.unwrap_err();
    assert_eq!(
        err,
        CoreError::Unavailable("YouTube Music answered HTTP 503".into())
    );
    assert_eq!(fake.post_count(), 4, "one initial try plus three retries");
    assert_eq!(
        fake.get_count(),
        2,
        "the final retry re-reads the page metadata"
    );

    // A transient refusal that clears on retry succeeds without surfacing an error.
    let fake = Arc::new(FakeTransport::new());
    let api = test_api(&fake, Arc::new(MemoryStore::new()));
    fake.push_post(status(403, "refused"));
    let page = search_songs_page(&api, "works on retry").await.unwrap();
    assert_eq!(page.tracks.len(), 2);
    assert_eq!(fake.post_count(), 2);

    // A 400 looks stale: the retry re-reads the page immediately.
    let fake = Arc::new(FakeTransport::new());
    let api = test_api(&fake, Arc::new(MemoryStore::new()));
    fake.push_post(status(400, "stale visitor"));
    let page = search_songs_page(&api, "fresh on retry").await.unwrap();
    assert_eq!(page.tracks.len(), 2);
    assert_eq!(fake.post_count(), 2);
    assert_eq!(fake.get_count(), 2);
}

#[tokio::test(start_paused = true)]
async fn timeouts_retry_but_other_network_errors_do_not() {
    let fake = Arc::new(FakeTransport::new());
    let api = test_api(&fake, Arc::new(MemoryStore::new()));
    for _ in 0..4 {
        fake.push_post(Scripted::TransportError(CoreError::Timeout));
    }
    assert_eq!(
        search_songs_page(&api, "timeout").await.unwrap_err(),
        CoreError::Timeout
    );
    assert_eq!(fake.post_count(), 4);
    assert_eq!(fake.get_count(), 2);
}

#[tokio::test]
async fn region_short_page_refuses_requests_as_unavailable() {
    let fake = Arc::new(FakeTransport::new());
    fake.push_get(ok(
        "<html><body>YouTube Music isn't available in your country</body></html>",
    ));
    let api = test_api(&fake, Arc::new(MemoryStore::new()));

    let err = search_songs_page(&api, "q").await.unwrap_err();
    assert!(matches!(err, CoreError::Unavailable(ref m) if m.contains("region")));
    assert_eq!(fake.get_count(), 1);
    assert_eq!(
        fake.post_count(),
        0,
        "requests are not sent after a region refusal"
    );
}

#[tokio::test]
async fn bot_check_page_is_rate_limited_and_empty_page_is_unavailable() {
    let fake = Arc::new(FakeTransport::new());
    fake.push_get(ok(
        r#"<form action="https://www.google.com/sorry/index"></form>"#,
    ));
    let api = test_api(&fake, Arc::new(MemoryStore::new()));
    assert_eq!(
        search_songs_page(&api, "q").await.unwrap_err(),
        CoreError::RateLimited
    );
    assert_eq!(fake.get_count(), 1);
    assert_eq!(fake.post_count(), 0);

    let fake = Arc::new(FakeTransport::new());
    fake.push_get(ok("   \n"));
    let api = test_api(&fake, Arc::new(MemoryStore::new()));
    let err = search_songs_page(&api, "q").await.unwrap_err();
    assert!(matches!(err, CoreError::Unavailable(_)));
    assert_eq!(fake.post_count(), 0);
}
