//! Reactive signed-in Library sessions.
//!
//! Each Library tab owns an off-thread [`UseTask`], so one failed section does
//! not blank the others and Songs/Liked Music can append continuation pages
//! independently. Every core request goes through `Api::call_signed_in`; while
//! signed out the tasks resolve to `Unauthorized` without touching the network,
//! and account epoch changes restart them for the new account.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use frust::{AsyncValue, Get, GetUntracked, UseTask, use_task};
use ytm_core::{
    Card, CollectionPage, CoreError, PlaylistPage, library_songs, library_songs_more, liked_music,
    liked_music_more, saved_albums, saved_playlists, subscribed_artists,
};

use crate::api::ApiProvider;

#[derive(Clone, Copy)]
enum TrackKind {
    Songs,
    Liked,
}

#[derive(Clone)]
enum TrackRequest {
    Initial,
    More {
        token: String,
        previous: Box<CollectionPage>,
    },
}

/// Owns the off-thread requests behind the five Library tabs.
pub struct LibrarySession {
    provider: ApiProvider,
    playlists: UseTask<Vec<Card>>,
    albums: UseTask<Vec<Card>>,
    artists: UseTask<Vec<Card>>,
    songs_request: Rc<RefCell<TrackRequest>>,
    songs_task: UseTask<CollectionPage>,
    liked_request: Rc<RefCell<TrackRequest>>,
    liked_task: UseTask<CollectionPage>,
    epoch: Cell<u64>,
}

impl LibrarySession {
    pub(crate) fn start_with_provider(provider: ApiProvider) -> Self {
        let epoch = provider.get().map(|api| api.epoch()).unwrap_or_default();

        let playlists = {
            let provider = provider.clone();
            use_task(move || {
                let provider = provider.clone();
                async move {
                    let api = provider.get()?;
                    saved_playlists(&api).await
                }
            })
        };
        let albums = {
            let provider = provider.clone();
            use_task(move || {
                let provider = provider.clone();
                async move {
                    let api = provider.get()?;
                    saved_albums(&api).await
                }
            })
        };
        let artists = {
            let provider = provider.clone();
            use_task(move || {
                let provider = provider.clone();
                async move {
                    let api = provider.get()?;
                    subscribed_artists(&api).await
                }
            })
        };

        let songs_request = Rc::new(RefCell::new(TrackRequest::Initial));
        let songs_task = {
            let request = Rc::clone(&songs_request);
            let provider = provider.clone();
            use_task(move || {
                let request = request.borrow().clone();
                let provider = provider.clone();
                async move { execute_tracks(provider, request, TrackKind::Songs).await }
            })
        };

        let liked_request = Rc::new(RefCell::new(TrackRequest::Initial));
        let liked_task = {
            let request = Rc::clone(&liked_request);
            let provider = provider.clone();
            use_task(move || {
                let request = request.borrow().clone();
                let provider = provider.clone();
                async move { execute_tracks(provider, request, TrackKind::Liked).await }
            })
        };

        Self {
            provider,
            playlists,
            albums,
            artists,
            songs_request,
            songs_task,
            liked_request,
            liked_task,
            epoch: Cell::new(epoch),
        }
    }

    pub fn playlists_state(&self) -> AsyncValue<Vec<Card>> {
        self.playlists.signal().get()
    }

    pub fn albums_state(&self) -> AsyncValue<Vec<Card>> {
        self.albums.signal().get()
    }

    pub fn artists_state(&self) -> AsyncValue<Vec<Card>> {
        self.artists.signal().get()
    }

    pub fn songs_state(&self) -> AsyncValue<CollectionPage> {
        self.songs_task.signal().get()
    }

    pub fn liked_state(&self) -> AsyncValue<CollectionPage> {
        self.liked_task.signal().get()
    }

    pub fn retry_playlists(&self) {
        self.playlists.restart();
    }

    pub fn retry_albums(&self) {
        self.albums.restart();
    }

    pub fn retry_artists(&self) {
        self.artists.restart();
    }

    pub fn retry_songs(&self) {
        self.songs_task.restart();
    }

    pub fn retry_liked(&self) {
        self.liked_task.restart();
    }

    /// Append the next page of Library › Songs.
    pub fn load_more_songs(&self) {
        load_more_tracks(&self.songs_task, &self.songs_request);
    }

    /// Append the next page of Liked Music.
    pub fn load_more_liked(&self) {
        load_more_tracks(&self.liked_task, &self.liked_request);
    }

    /// Restart all tabs when sign-in or sign-out changes the account epoch.
    pub fn sync(&self) {
        let epoch = self
            .provider
            .get()
            .map(|api| api.epoch())
            .unwrap_or_default();
        if self.epoch.replace(epoch) != epoch {
            // A continuation page belongs to the previous account; start fresh.
            *self.songs_request.borrow_mut() = TrackRequest::Initial;
            *self.liked_request.borrow_mut() = TrackRequest::Initial;
            self.playlists.restart();
            self.albums.restart();
            self.artists.restart();
            self.songs_task.restart();
            self.liked_task.restart();
        }
    }
}

fn load_more_tracks(task: &UseTask<CollectionPage>, request: &Rc<RefCell<TrackRequest>>) {
    let page = match task.signal().get_untracked() {
        AsyncValue::Ready(page) => page,
        _ => return,
    };
    let Some(token) = page.continuation.clone() else {
        return;
    };
    *request.borrow_mut() = TrackRequest::More {
        token,
        previous: Box::new(page),
    };
    task.restart();
}

async fn execute_tracks(
    provider: ApiProvider,
    request: TrackRequest,
    kind: TrackKind,
) -> Result<CollectionPage, CoreError> {
    match request {
        TrackRequest::Initial => {
            let api = provider.get()?;
            match kind {
                TrackKind::Songs => library_songs(&api).await,
                TrackKind::Liked => liked_music(&api).await,
            }
        }
        TrackRequest::More { token, previous } => {
            let api = provider.get()?;
            let page = match kind {
                TrackKind::Songs => library_songs_more(&api, &token).await?,
                TrackKind::Liked => liked_music_more(&api, &token).await?,
            };
            Ok(merge_more(*previous, page))
        }
    }
}

fn merge_more(mut previous: CollectionPage, page: PlaylistPage) -> CollectionPage {
    previous.tracks.extend(page.tracks);
    previous.continuation = page.continuation;
    previous
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use frust::kurbo::Size;
    use frust::testing::{Tester, TesterOptions, find};
    use frust::{AnyView, AsyncValue, any, text};
    use serde_json::Value;
    use ytm_core::{
        Api, BoxFuture, CollectionPage, CoreError, HttpResponse, HttpTransport, MemoryStore,
        PlaylistPage, Session, Track,
    };

    use super::{LibrarySession, merge_more};
    use crate::api::ApiProvider;
    use crate::auth::{AuthSession, AuthStatus, SignInBackend};
    use crate::collection::CollectionRoute;
    use crate::state::{AppState, LibTab, Page, Tab};

    const PHONE: Size = Size::new(412.0, 915.0);
    const PAGE_HTML: &str = include_str!("../../crates/ytm-core/tests/fixtures/music_page.html");
    const PLAYLISTS_PAGE1: &str =
        include_str!("../../crates/ytm-core/tests/fixtures/library_playlists_page1.json");
    const PLAYLISTS_PAGE2: &str =
        include_str!("../../crates/ytm-core/tests/fixtures/library_playlists_page2.json");
    const ALBUMS: &str = include_str!("../../crates/ytm-core/tests/fixtures/library_albums.json");
    const ARTISTS: &str = include_str!("../../crates/ytm-core/tests/fixtures/library_artists.json");
    const SONGS_PAGE1: &str =
        include_str!("../../crates/ytm-core/tests/fixtures/library_songs_page1.json");
    const SONGS_PAGE2: &str =
        include_str!("../../crates/ytm-core/tests/fixtures/library_songs_page2.json");
    const LIKED: &str = include_str!("../../crates/ytm-core/tests/fixtures/library_liked.json");
    const LIKED_PAGE2: &str =
        include_str!("../../crates/ytm-core/tests/fixtures/library_liked_page2.json");

    const PLAYLIST_START: &str =
        "4qmFsgIrEhdGRW11c2ljX2xpa2VkX3BsYXlsaXN0cxoQZ2dNR0tnUUlBQkFCb0FZQg%3D%3D";
    const ALBUM_START: &str =
        "4qmFsgIoEhRGRW11c2ljX2xpa2VkX2FsYnVtcxoQZ2dNR0tnUUlBQkFCb0FZQg%3D%3D";

    const AUTH_PAGE_HTML: &str =
        r#"<html>"USER_SESSION_ID":"u1","SESSION_INDEX":"0","VISITOR_DATA":"vis_1"</html>"#;
    const ACCOUNT_MENU: &str = r#"{"actions":[{"openPopupAction":{"popup":{"multiPageMenuRenderer":{"header":{"activeAccountHeaderRenderer":{"accountName":{"runs":[{"text":"Neminda"}]}}}}}}}]}"#;

    fn track(id: &str) -> Track {
        Track {
            id: id.to_string(),
            title: format!("Track {id}"),
            ..Track::default()
        }
    }

    #[test]
    fn load_more_appends_tracks_and_replaces_the_token() {
        let previous = CollectionPage {
            tracks: vec![track("1")],
            continuation: Some("next".to_string()),
            ..CollectionPage::default()
        };
        let merged = merge_more(
            previous,
            PlaylistPage {
                tracks: vec![track("2"), track("3")],
                continuation: None,
            },
        );
        assert_eq!(
            merged
                .tracks
                .iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>(),
            ["1", "2", "3"]
        );
        assert!(merged.continuation.is_none());
    }

    #[derive(Debug)]
    struct RecordedPost {
        url: String,
        headers: Vec<(String, String)>,
        body: Value,
    }

    #[derive(Default)]
    struct FakeLibraryTransport {
        posts: Mutex<Vec<RecordedPost>>,
        gets: AtomicUsize,
        fail_albums_once: AtomicBool,
    }

    impl FakeLibraryTransport {
        fn with_failing_albums() -> Self {
            let transport = Self::default();
            transport.fail_albums_once.store(true, Ordering::SeqCst);
            transport
        }

        fn posts(&self) -> Vec<RecordedPost> {
            self.posts
                .lock()
                .unwrap()
                .iter()
                .map(|p| RecordedPost {
                    url: p.url.clone(),
                    headers: p.headers.clone(),
                    body: p.body.clone(),
                })
                .collect()
        }

        fn browse_posts(&self) -> Vec<RecordedPost> {
            self.posts()
                .into_iter()
                .filter(|p| p.url.contains("/youtubei/v1/browse"))
                .collect()
        }

        fn get_count(&self) -> usize {
            self.gets.load(Ordering::SeqCst)
        }

        fn browse_response(&self, body: &Value) -> Result<String, CoreError> {
            let browse = body["browseId"].as_str();
            let continuation = body["continuation"].as_str();
            match (browse, continuation) {
                (Some("FEmusic_liked_videos"), _) => Ok(SONGS_PAGE1.to_owned()),
                (_, Some("SONGS-NEXT")) => Ok(SONGS_PAGE2.to_owned()),
                (Some("VLLM"), _) => Ok(LIKED.to_owned()),
                (_, Some("LIKED-NEXT")) => Ok(LIKED_PAGE2.to_owned()),
                (Some("FEmusic_library_corpus_artists"), _) => Ok(ARTISTS.to_owned()),
                (_, Some(token)) if token == PLAYLIST_START => Ok(PLAYLISTS_PAGE1.to_owned()),
                (_, Some("PLAYLISTS-NEXT")) => Ok(PLAYLISTS_PAGE2.to_owned()),
                (_, Some(token)) if token == ALBUM_START => {
                    if self.fail_albums_once.swap(false, Ordering::SeqCst) {
                        Err(CoreError::Network("test offline".to_string()))
                    } else {
                        Ok(ALBUMS.to_owned())
                    }
                }
                _ => panic!("unexpected browse request body: {body}"),
            }
        }
    }

    impl HttpTransport for FakeLibraryTransport {
        fn post_json(
            &self,
            url: String,
            headers: Vec<(String, String)>,
            body: Value,
        ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
            self.posts.lock().unwrap().push(RecordedPost {
                url: url.clone(),
                headers,
                body: body.clone(),
            });
            let result = if url.contains("/RotateCookies") {
                Ok("{}".to_string())
            } else if url.contains("/account/account_menu") {
                Ok(ACCOUNT_MENU.to_string())
            } else if url.contains("/youtubei/v1/browse") {
                self.browse_response(&body)
            } else {
                panic!("unexpected POST {url}");
            };
            match result {
                Ok(body) => Box::pin(async move {
                    Ok(HttpResponse {
                        status: 200,
                        body,
                        set_cookie: vec![],
                        final_url: None,
                    })
                }),
                Err(err) => Box::pin(async move { Err(err) }),
            }
        }

        fn get_text(
            &self,
            url: String,
            _headers: Vec<(String, String)>,
        ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
            self.gets.fetch_add(1, Ordering::SeqCst);
            let body = if url.contains("/results?search_query=") {
                AUTH_PAGE_HTML
            } else {
                PAGE_HTML
            };
            let body = body.to_owned();
            Box::pin(async move {
                Ok(HttpResponse {
                    status: 200,
                    body,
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

    fn fixture_provider(transport: Arc<FakeLibraryTransport>, signed_in: bool) -> ApiProvider {
        ApiProvider::with_factory(Arc::new(move || {
            let api = Api::with_transport(transport.clone(), Arc::new(MemoryStore::new()));
            if signed_in {
                api.sign_in(Session {
                    cookie: "SAPISID=sapi_test; SID=sid_test".to_string(),
                    session_index: 0,
                    page_id: None,
                    visitor_data: Some("signed_visitor".to_string()),
                });
            }
            Ok(api)
        }))
    }

    #[derive(Default)]
    struct FakeSignInBackend {
        started: AtomicBool,
    }

    impl SignInBackend for FakeSignInBackend {
        fn start_sign_in(&self) -> Result<(), String> {
            self.started.store(true, Ordering::Relaxed);
            Ok(())
        }

        fn clear_web_cookies(&self) {}
    }

    fn is_unauthorized<T>(value: &AsyncValue<T>) -> bool {
        matches!(value, AsyncValue::Error(err) if err.to_string() == CoreError::Unauthorized.to_string())
    }

    fn all_unauthorized(session: &LibrarySession) -> bool {
        is_unauthorized(&session.playlists_state())
            && is_unauthorized(&session.albums_state())
            && is_unauthorized(&session.artists_state())
            && is_unauthorized(&session.songs_state())
            && is_unauthorized(&session.liked_state())
    }

    fn all_ready(session: &LibrarySession) -> bool {
        matches!(session.playlists_state(), AsyncValue::Ready(cards) if cards.len() == 2)
            && matches!(session.albums_state(), AsyncValue::Ready(cards) if cards.len() == 1)
            && matches!(session.artists_state(), AsyncValue::Ready(cards) if cards.len() == 1)
            && matches!(
                session.songs_state(),
                AsyncValue::Ready(page)
                    if page.tracks.len() == 1 && page.continuation.as_deref() == Some("SONGS-NEXT")
            )
            && matches!(
                session.liked_state(),
                AsyncValue::Ready(page)
                    if page.tracks.len() == 1 && page.continuation.as_deref() == Some("LIKED-NEXT")
            )
    }

    type SessionTester = Tester<LibrarySession, AnyView<LibrarySession>>;

    fn session_tester(
        transport: Arc<FakeLibraryTransport>,
        signed_in: bool,
    ) -> (SessionTester, ApiProvider) {
        let provider = fixture_provider(transport, signed_in);
        let provider_for_setup = provider.clone();
        let tester = Tester::new_with(PHONE, &TesterOptions::default(), move || {
            let session = LibrarySession::start_with_provider(provider_for_setup);
            (
                session,
                |_: &mut LibrarySession| -> AnyView<LibrarySession> { any(text("session")) },
            )
        });
        (tester, provider)
    }

    fn wait_until(
        tester: &mut SessionTester,
        what: &str,
        mut ready: impl FnMut(&LibrarySession) -> bool,
    ) {
        tester.pump_until(what, Duration::from_secs(10), |t| ready(t.state()));
        assert!(ready(tester.state()), "{what}");
    }

    #[test]
    fn session_is_unauthorized_offline_and_refreshes_on_account_epoch() {
        let transport = Arc::new(FakeLibraryTransport::default());
        let (mut tester, provider) = session_tester(transport.clone(), false);
        wait_until(&mut tester, "signed-out Unauthorized states", |session| {
            all_unauthorized(session)
        });
        assert!(transport.posts().is_empty());
        assert_eq!(transport.get_count(), 0);

        let api = provider.get().unwrap();
        api.sign_in(Session {
            cookie: "SAPISID=sapi_once; SID=sid_once".to_string(),
            session_index: 0,
            page_id: None,
            visitor_data: Some("signed_visitor".to_string()),
        });
        tester.state().sync();
        wait_until(&mut tester, "signed-in library tabs", all_ready);

        let session = tester.state();
        let AsyncValue::Ready(playlists) = session.playlists_state() else {
            panic!("expected playlists");
        };
        assert_eq!(
            playlists
                .iter()
                .map(|card| card.title.as_str())
                .collect::<Vec<_>>(),
            ["Road Trip", "Chill Mix"]
        );
        let AsyncValue::Ready(albums) = session.albums_state() else {
            panic!("expected albums");
        };
        assert_eq!(albums[0].title, "After Hours");
        let AsyncValue::Ready(artists) = session.artists_state() else {
            panic!("expected artists");
        };
        assert_eq!(artists[0].title, "The Weeknd");
        session.load_more_songs();
        wait_until(&mut tester, "appended library songs", |session| {
            matches!(
                session.songs_state(),
                AsyncValue::Ready(page)
                    if page.tracks.len() == 2
                        && page.tracks[1].title == "More Saved Song"
                        && page.continuation.is_none()
            )
        });
        tester.state().load_more_liked();
        wait_until(&mut tester, "appended liked songs", |session| {
            matches!(
                session.liked_state(),
                AsyncValue::Ready(page)
                    if page.tracks.len() == 2
                        && page.tracks[1].title == "More Liked Song"
                        && page.continuation.is_none()
            )
        });

        let posts = transport.browse_posts();
        assert_eq!(posts.len(), 8);
        for post in &posts {
            assert!(
                post.headers
                    .iter()
                    .any(|(name, value)| name == "Authorization"
                        && value.starts_with("SAPISIDHASH ")),
                "every library browse must be signed in"
            );
        }
        let browse_count = posts.len();
        let get_count = transport.get_count();

        api.sign_out();
        tester.state().sync();
        wait_until(&mut tester, "signed-out tasks after sign-out", |session| {
            all_unauthorized(session)
        });
        assert_eq!(transport.browse_posts().len(), browse_count);
        assert_eq!(transport.get_count(), get_count);
    }

    #[test]
    fn library_screen_prompts_sign_in_loads_tabs_paginates_and_signs_out() {
        frust_material::install();
        let transport = Arc::new(FakeLibraryTransport::default());
        let backend = Arc::new(FakeSignInBackend::default());
        let transport_for_setup = Arc::clone(&transport);
        let backend_for_setup = Arc::clone(&backend);
        let mut tester = Tester::new_with(PHONE, &TesterOptions::default(), move || {
            let provider = fixture_provider(transport_for_setup, false);
            let auth = AuthSession::start_with(provider.clone(), backend_for_setup);
            let library = LibrarySession::start_with_provider(provider);
            let state = AppState {
                tab: Tab::Library,
                auth: Some(auth),
                library: Some(library),
                ..Default::default()
            };
            (state, |state: &mut AppState| -> AnyView<AppState> {
                if let Some(auth) = state.auth.as_ref() {
                    auth.sync();
                }
                if let Some(library) = state.library.as_ref() {
                    library.sync();
                }
                any(crate::ui::root(state))
            })
        });

        tester.pump(Duration::from_millis(20));
        assert!(!tester.find(&find::text("Sign in with Google")).is_empty());
        assert!(
            tester
                .find(&find::text("Sign in with your Google account to load your playlists, liked songs, saved songs, albums and artists."))
                .len()
                == 1
        );
        assert!(transport.posts().is_empty());

        tester.tap(find::text("Sign in with Google"));
        tester.pump(Duration::from_millis(20));
        assert!(backend.started.load(Ordering::Relaxed));
        assert!(!tester.find(&find::text("Cancel sign-in")).is_empty());

        crate::auth::deliver_cookie("SAPISID=sapi_test; SID=sid_test".to_string());
        tester.pump_until(
            "the signed-in playlist cards",
            Duration::from_secs(10),
            |t| {
                !t.find(&find::text("Road Trip")).is_empty()
                    && !t.find(&find::text("Chill Mix")).is_empty()
            },
        );
        assert!(matches!(
            tester.state().auth_status(),
            AuthStatus::SignedIn(_)
        ));
        let browse = transport.browse_posts();
        assert!(!browse.is_empty());
        assert!(browse.iter().all(|post| {
            post.headers
                .iter()
                .any(|(name, value)| name == "Authorization" && value.starts_with("SAPISIDHASH "))
        }));

        tester.tap(find::text("Songs"));
        tester.pump_until("the saved songs tab", Duration::from_secs(10), |t| {
            !t.find(&find::text("Saved Song")).is_empty()
        });
        assert!(tester.find(&find::text("More Saved Song")).is_empty());
        tester.tap(find::text("Load more"));
        tester.pump_until("the appended saved song", Duration::from_secs(10), |t| {
            !t.find(&find::text("More Saved Song")).is_empty()
        });
        assert!(tester.find(&find::text("Load more")).is_empty());

        tester.tap(find::text("Liked"));
        tester.pump_until("the liked tab", Duration::from_secs(10), |t| {
            !t.find(&find::text("Liked Song")).is_empty()
        });
        tester.tap(find::text("Load more"));
        tester.pump_until("the appended liked song", Duration::from_secs(10), |t| {
            !t.find(&find::text("More Liked Song")).is_empty()
        });
        assert!(tester.find(&find::text("Load more")).is_empty());

        tester.tap(find::text("Albums"));
        tester.pump_until("the albums tab", Duration::from_secs(10), |t| {
            !t.find(&find::text("After Hours")).is_empty()
        });
        tester.tap(find::text("Artists"));
        tester.pump_until("the artists tab", Duration::from_secs(10), |t| {
            !t.find(&find::text("The Weeknd")).is_empty()
        });

        tester.tap(find::text("Playlists"));
        tester.pump_until("the playlists tab", Duration::from_secs(10), |t| {
            !t.find(&find::text("Chill Mix")).is_empty()
        });
        tester.tap(find::text("Chill Mix"));
        tester.pump(Duration::from_millis(20));
        assert_eq!(
            tester.state().pages,
            vec![Page::CoreCollection(CollectionRoute::Playlist(
                "PLchill".to_string()
            ))]
        );
        tester.state_mut().go_back();
        tester.pump(Duration::from_millis(20));

        let before_signout = transport.browse_posts().len();
        tester.state_mut().sign_out();
        tester.pump_until(
            "the signed-out library prompt",
            Duration::from_secs(10),
            |t| {
                !t.find(&find::text("Sign in with Google")).is_empty()
                    && t.state().library.as_ref().is_some_and(all_unauthorized)
            },
        );
        assert_eq!(transport.browse_posts().len(), before_signout);
    }

    #[test]
    fn library_screen_shows_errors_retries_and_opens_album_cards() {
        frust_material::install();
        let transport = Arc::new(FakeLibraryTransport::with_failing_albums());
        let backend = Arc::new(FakeSignInBackend::default());
        let transport_for_setup = Arc::clone(&transport);
        let backend_for_setup = Arc::clone(&backend);
        let mut tester = Tester::new_with(PHONE, &TesterOptions::default(), move || {
            let provider = fixture_provider(transport_for_setup, true);
            let auth = AuthSession::start_with(provider.clone(), backend_for_setup);
            let library = LibrarySession::start_with_provider(provider);
            let state = AppState {
                tab: Tab::Library,
                lib_tab: LibTab::Albums,
                auth: Some(auth),
                library: Some(library),
                ..Default::default()
            };
            (state, |state: &mut AppState| -> AnyView<AppState> {
                if let Some(auth) = state.auth.as_ref() {
                    auth.sync();
                }
                if let Some(library) = state.library.as_ref() {
                    library.sync();
                }
                any(crate::ui::root(state))
            })
        });

        tester.pump_until("the albums error", Duration::from_secs(10), |t| {
            !t.find(&find::text("albums failed")).is_empty()
                && !t
                    .find(&find::text("Network error: test offline"))
                    .is_empty()
        });
        tester.tap(find::text("Retry"));
        tester.pump_until("the retried albums card", Duration::from_secs(10), |t| {
            !t.find(&find::text("After Hours")).is_empty()
        });
        assert!(tester.find(&find::text("albums failed")).is_empty());

        tester.tap(find::text("After Hours"));
        tester.pump(Duration::from_millis(20));
        assert_eq!(
            tester.state().pages,
            vec![Page::CoreCollection(CollectionRoute::Album(
                "MPREb_afterhours".to_string()
            ))]
        );
    }
}
