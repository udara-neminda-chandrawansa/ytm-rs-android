//! Fixture-driven tests of the signed-in Library fetchers.
//!
//! No test calls a live endpoint: the injected transport serves trimmed
//! response shapes under `tests/fixtures/` (derived from upstream ytm-rs).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;
use ytm_core::{
    Api, BoxFuture, CoreError, HttpResponse, HttpTransport, LIBRARY_SONGS, LIKED_MUSIC,
    MemoryStore, Session, library_songs, library_songs_more, liked_music, liked_music_more,
    playlist, saved_albums, saved_playlists, subscribed_artists,
};

const PAGE_HTML: &str = include_str!("fixtures/music_page.html");
const PLAYLISTS_PAGE1: &str = include_str!("fixtures/library_playlists_page1.json");
const PLAYLISTS_PAGE2: &str = include_str!("fixtures/library_playlists_page2.json");
const ALBUMS: &str = include_str!("fixtures/library_albums.json");
const ARTISTS: &str = include_str!("fixtures/library_artists.json");
const SONGS_PAGE1: &str = include_str!("fixtures/library_songs_page1.json");
const SONGS_PAGE2: &str = include_str!("fixtures/library_songs_page2.json");
const LIKED: &str = include_str!("fixtures/library_liked.json");
const LIKED_PAGE2: &str = include_str!("fixtures/library_liked_page2.json");

#[derive(Clone, Debug)]
struct Recorded {
    url: String,
    headers: Vec<(String, String)>,
    body: Value,
}

#[derive(Default)]
struct FakeTransport {
    posts: Mutex<VecDeque<String>>,
    requests: Mutex<Vec<Recorded>>,
    post_count: AtomicUsize,
    get_count: AtomicUsize,
    fail_on_post: AtomicUsize,
}

impl FakeTransport {
    fn with_posts(fixtures: &[&str]) -> Self {
        Self {
            posts: Mutex::new(fixtures.iter().map(|f| (*f).to_owned()).collect()),
            ..Self::default()
        }
    }

    fn posts(&self) -> Vec<Recorded> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|r| !r.body.is_null())
            .cloned()
            .collect()
    }
}

impl HttpTransport for FakeTransport {
    fn post_json(
        &self,
        url: String,
        headers: Vec<(String, String)>,
        body: Value,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
        let post_number = self.post_count.fetch_add(1, Ordering::SeqCst) + 1;
        self.requests
            .lock()
            .unwrap()
            .push(Recorded { url, headers, body });
        if self.fail_on_post.load(Ordering::SeqCst) == post_number {
            return Box::pin(async { Err(CoreError::Network("test offline".to_string())) });
        }
        let fixture = self
            .posts
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected POST in fixture test");
        Box::pin(async move {
            Ok(HttpResponse {
                status: 200,
                body: fixture,
                set_cookie: vec![],
                final_url: None,
            })
        })
    }

    fn get_text(
        &self,
        url: String,
        headers: Vec<(String, String)>,
    ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
        self.get_count.fetch_add(1, Ordering::SeqCst);
        self.requests.lock().unwrap().push(Recorded {
            url,
            headers,
            body: Value::Null,
        });
        Box::pin(async {
            Ok(HttpResponse {
                status: 200,
                body: PAGE_HTML.to_owned(),
                set_cookie: vec![],
                final_url: None,
            })
        })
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

fn signed_in_api(transport: Arc<FakeTransport>) -> Api {
    let api = Api::with_transport(transport, Arc::new(MemoryStore::new()));
    api.sign_in(Session {
        cookie: "SAPISID=sapi_secret; SID=sid_secret".to_string(),
        session_index: 0,
        page_id: None,
        visitor_data: Some("signed_visitor".to_string()),
    });
    api
}

#[tokio::test]
async fn signed_out_library_requests_fail_without_touching_the_network() {
    let transport = Arc::new(FakeTransport::default());
    let api = Api::with_transport(transport.clone(), Arc::new(MemoryStore::new()));

    assert_eq!(saved_playlists(&api).await, Err(CoreError::Unauthorized));
    assert_eq!(saved_albums(&api).await, Err(CoreError::Unauthorized));
    assert_eq!(subscribed_artists(&api).await, Err(CoreError::Unauthorized));
    assert_eq!(library_songs(&api).await, Err(CoreError::Unauthorized));
    assert_eq!(
        library_songs_more(&api, "token").await,
        Err(CoreError::Unauthorized)
    );
    assert_eq!(liked_music(&api).await, Err(CoreError::Unauthorized));
    assert_eq!(
        liked_music_more(&api, "token").await,
        Err(CoreError::Unauthorized)
    );

    assert_eq!(transport.post_count.load(Ordering::SeqCst), 0);
    assert_eq!(transport.get_count.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn signed_in_library_fetches_all_pages_with_signed_browse_requests() {
    let transport = Arc::new(FakeTransport::with_posts(&[
        PLAYLISTS_PAGE1,
        PLAYLISTS_PAGE2,
        ALBUMS,
        ARTISTS,
        SONGS_PAGE1,
        SONGS_PAGE2,
        LIKED,
        LIKED_PAGE2,
    ]));
    let api = signed_in_api(transport.clone());

    let playlists = saved_playlists(&api).await.unwrap();
    let titles: Vec<&str> = playlists.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Road Trip", "Chill Mix"]);
    assert_eq!(
        playlists[0].target,
        ytm_core::Target::Playlist("PLroad".to_string())
    );

    let albums = saved_albums(&api).await.unwrap();
    assert_eq!(albums.len(), 1);
    assert_eq!(albums[0].title, "After Hours");
    assert_eq!(
        albums[0].target,
        ytm_core::Target::Album("MPREb_afterhours".to_string())
    );

    let artists = subscribed_artists(&api).await.unwrap();
    assert_eq!(artists.len(), 1);
    assert_eq!(artists[0].title, "The Weeknd");
    assert!(artists[0].round);
    assert_eq!(
        artists[0].target,
        ytm_core::Target::Artist("UClYV6hHlupm_S_ObS1W-DYw".to_string())
    );

    let songs = library_songs(&api).await.unwrap();
    assert_eq!(songs.tracks.len(), 1);
    assert_eq!(songs.tracks[0].id, "saved1");
    assert_eq!(songs.tracks[0].title, "Saved Song");
    assert_eq!(songs.tracks[0].artist_line(), "Artist One");
    assert_eq!(
        songs.tracks[0].album.as_ref().map(|a| a.name.as_str()),
        Some("Saved Album")
    );
    assert_eq!(songs.tracks[0].duration, Some(195));
    assert_eq!(songs.continuation.as_deref(), Some("SONGS-NEXT"));

    let more = library_songs_more(&api, "SONGS-NEXT").await.unwrap();
    assert_eq!(more.tracks.len(), 1);
    assert_eq!(more.tracks[0].id, "saved2");
    assert_eq!(more.tracks[0].title, "More Saved Song");
    assert!(more.continuation.is_none());

    let liked = liked_music(&api).await.unwrap();
    assert_eq!(liked.title, "Liked Music");
    assert_eq!(liked.tracks.len(), 1);
    assert_eq!(liked.tracks[0].id, "liked1");
    assert_eq!(liked.tracks[0].title, "Liked Song");
    assert_eq!(liked.continuation.as_deref(), Some("LIKED-NEXT"));

    let more = liked_music_more(&api, "LIKED-NEXT").await.unwrap();
    assert_eq!(more.tracks.len(), 1);
    assert_eq!(more.tracks[0].id, "liked2");
    assert_eq!(more.tracks[0].title, "More Liked Song");
    assert!(more.continuation.is_none());

    let posts = transport.posts();
    assert_eq!(posts.len(), 8);
    assert!(posts.iter().all(|r| r.url.contains("/youtubei/v1/browse")));
    assert!(posts.iter().all(|r| {
        r.headers
            .iter()
            .any(|(name, value)| name == "Authorization" && value.starts_with("SAPISIDHASH "))
    }));
    assert!(posts.iter().all(|r| {
        r.headers
            .iter()
            .any(|(name, value)| name == "Cookie" && value.contains("SAPISID="))
    }));
    assert_eq!(posts[1].body["continuation"], "PLAYLISTS-NEXT");
    assert_eq!(posts[3].body["browseId"], "FEmusic_library_corpus_artists");
    assert_eq!(posts[4].body["browseId"], "FEmusic_liked_videos");
    assert_eq!(posts[6].body["browseId"], "VLLM");
    assert_eq!(posts[7].body["continuation"], "LIKED-NEXT");
}

#[tokio::test]
async fn signed_out_liked_and_library_song_routes_fail_without_network() {
    let transport = Arc::new(FakeTransport::default());
    let api = Api::with_transport(transport.clone(), Arc::new(MemoryStore::new()));

    assert_eq!(
        playlist(&api, LIKED_MUSIC).await,
        Err(CoreError::Unauthorized)
    );
    assert_eq!(
        playlist(&api, LIBRARY_SONGS).await,
        Err(CoreError::Unauthorized)
    );
    assert_eq!(transport.post_count.load(Ordering::SeqCst), 0);
    assert_eq!(transport.get_count.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn signed_in_playlist_route_loads_liked_music_and_library_songs() {
    let transport = Arc::new(FakeTransport::with_posts(&[LIKED, SONGS_PAGE1]));
    let api = signed_in_api(transport.clone());

    let liked = playlist(&api, LIKED_MUSIC).await.unwrap();
    assert_eq!(liked.title, "Liked Music");
    assert_eq!(liked.tracks.len(), 1);
    assert_eq!(liked.tracks[0].id, "liked1");

    let songs = playlist(&api, LIBRARY_SONGS).await.unwrap();
    assert_eq!(songs.tracks.len(), 1);
    assert_eq!(songs.tracks[0].id, "saved1");

    let posts = transport.posts();
    assert_eq!(posts[0].body["browseId"], "VLLM");
    assert_eq!(posts[1].body["browseId"], "FEmusic_liked_videos");
}

#[tokio::test]
async fn later_page_failure_keeps_the_pages_already_loaded() {
    let transport = Arc::new(FakeTransport::with_posts(&[PLAYLISTS_PAGE1]));
    transport.fail_on_post.store(2, Ordering::SeqCst);
    let api = signed_in_api(transport.clone());

    let playlists = saved_playlists(&api).await.unwrap();
    let titles: Vec<&str> = playlists.iter().map(|card| card.title.as_str()).collect();
    assert_eq!(titles, ["Road Trip"]);
    assert_eq!(transport.post_count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn first_page_failure_is_returned_to_the_caller() {
    let transport = Arc::new(FakeTransport::default());
    transport.fail_on_post.store(1, Ordering::SeqCst);
    let api = signed_in_api(transport.clone());

    assert_eq!(
        saved_albums(&api).await,
        Err(CoreError::Network("test offline".to_string()))
    );
    assert_eq!(transport.post_count.load(Ordering::SeqCst), 1);
}
