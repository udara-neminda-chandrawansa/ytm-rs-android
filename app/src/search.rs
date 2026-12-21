//! Anonymous catalog session behind the Search screen.
//!
//! The session owns a single Frust [`UseTask`] that keeps its work off the UI
//! thread. Query edits restart the task with a debounce sleep before the
//! request, so superseded keystrokes are aborted and only the newest
//! generation's result is written. Load-more pages are appended in the task
//! future. The core [`Api`] is created lazily on the first request, once the
//! Android shell has installed the app-private data directory, and reused for
//! the process lifetime.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use frust::{AsyncValue, Get, GetUntracked, UseTask, use_task};
use ytm_core::{
    Card, CoreError, Filter as CoreFilter, SearchPage, Track, search_filtered_more,
    search_filtered_page, search_more, search_page, search_songs_page,
};

use crate::api::ApiProvider;

/// Delay before a query request starts; a newer keystroke restarts the task
/// and aborts the sleeping request.
pub const SEARCH_DEBOUNCE: Duration = Duration::from_millis(300);

/// What the session task should fetch.
#[derive(Clone)]
enum SearchRequest {
    /// First page for a trimmed query. An empty query returns an empty page
    /// without touching the network.
    Query {
        query: String,
        filter: CoreFilter,
        all: bool,
    },
    /// Next page appended to the previous page's tracks/cards.
    More {
        query: String,
        token: String,
        previous: Vec<Track>,
        previous_cards: Vec<Card>,
        filter: CoreFilter,
        all: bool,
    },
}

impl SearchRequest {
    fn query(&self) -> &str {
        match self {
            SearchRequest::Query { query, .. } => query,
            SearchRequest::More { query, .. } => query,
        }
    }
}

/// Owns the Search screen's request state and async task.
pub struct SearchSession {
    request: Rc<RefCell<SearchRequest>>,
    task: UseTask<SearchPage>,
}

impl SearchSession {
    /// Start a session with an empty query; the initial fetch resolves to an
    /// empty page without touching the network. Must run on the UI thread
    /// while an owner is active, as for every `use_task` caller.
    pub(crate) fn start_with_provider(provider: ApiProvider) -> Self {
        let request = Rc::new(RefCell::new(SearchRequest::Query {
            query: String::new(),
            filter: CoreFilter::Songs,
            all: true,
        }));
        let cell = Rc::clone(&request);
        let task = use_task(move || {
            let request = cell.borrow().clone();
            let provider = provider.clone();
            async move { execute_request(provider, request).await }
        });
        Self { request, task }
    }

    /// Current task state, read reactively from `build`.
    pub fn state(&self) -> AsyncValue<SearchPage> {
        self.task.signal().get()
    }

    /// Whether the newest request is a load-more (the previous page stays
    /// visible while it runs).
    pub fn loading_more(&self) -> bool {
        matches!(&*self.request.borrow(), SearchRequest::More { .. })
    }

    /// Apply an edited search query. Whitespace-only edits that keep the same
    /// trimmed query do not restart the task.
    pub fn set_query(&self, raw: &str) {
        let query = raw.trim();
        if self.request.borrow().query() == query {
            return;
        }
        let (filter, all) = match &*self.request.borrow() {
            SearchRequest::Query { filter, all, .. } => (*filter, *all),
            SearchRequest::More { filter, all, .. } => (*filter, *all),
        };
        *self.request.borrow_mut() = SearchRequest::Query {
            query: query.to_string(),
            filter,
            all,
        };
        self.task.restart();
    }

    /// Apply an All/Songs/Albums/Artists/Playlists filter.
    pub fn set_filter(&self, filter: Option<CoreFilter>) {
        let query = self.request.borrow().query().to_string();
        let (filter, all) = match filter {
            None => (CoreFilter::Songs, true),
            Some(filter) => (filter, false),
        };
        if query.is_empty() {
            *self.request.borrow_mut() = SearchRequest::Query { query, filter, all };
            return;
        }
        *self.request.borrow_mut() = SearchRequest::Query { query, filter, all };
        self.task.restart();
    }

    /// Append the next page of the currently shown ready results.
    pub fn load_more(&self) {
        let page = match self.task.signal().get_untracked() {
            AsyncValue::Ready(page) => page,
            _ => return,
        };
        let Some(token) = page.continuation else {
            return;
        };
        let query = self.request.borrow().query().to_string();
        let (filter, all) = match &*self.request.borrow() {
            SearchRequest::Query { filter, all, .. } => (*filter, *all),
            SearchRequest::More { filter, all, .. } => (*filter, *all),
        };
        *self.request.borrow_mut() = SearchRequest::More {
            query,
            token,
            previous: page.tracks,
            previous_cards: page.cards,
            filter,
            all,
        };
        self.task.restart();
    }

    /// Re-run the current request after an error (or from a retry button).
    pub fn retry(&self) {
        self.task.restart();
    }
}

async fn execute_request(
    provider: ApiProvider,
    request: SearchRequest,
) -> Result<SearchPage, CoreError> {
    match request {
        SearchRequest::Query { query, filter, all } => {
            if query.is_empty() {
                return Ok(SearchPage::default());
            }
            frust::time::sleep(SEARCH_DEBOUNCE).await;
            let api = provider.get()?;
            if all {
                search_page(&api, &query).await
            } else if filter == CoreFilter::Songs {
                search_songs_page(&api, &query).await
            } else {
                search_filtered_page(&api, &query, filter).await
            }
        }
        SearchRequest::More {
            token,
            previous,
            previous_cards,
            filter,
            all,
            ..
        } => {
            let api = provider.get()?;
            if all || filter == CoreFilter::Songs {
                let page = search_more(&api, &token).await?;
                Ok(merge_more(previous, previous_cards, page))
            } else {
                let page = search_filtered_more(&api, &token).await?;
                Ok(merge_more(previous, previous_cards, page))
            }
        }
    }
}

fn merge_more(
    mut previous: Vec<Track>,
    mut previous_cards: Vec<Card>,
    page: SearchPage,
) -> SearchPage {
    previous.extend(page.tracks);
    previous_cards.extend(page.cards);
    SearchPage {
        tracks: previous,
        cards: previous_cards,
        continuation: page.continuation,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use frust::accesskit::Role;
    use frust::authoring::{ImeEvent, InputEvent};
    use frust::kurbo::Size;
    use frust::testing::{Tester, TesterOptions, find};
    use frust::{AnyView, AsyncValue, any, text};
    use ytm_core::{
        Api, BoxFuture, CoreError, HttpResponse, HttpTransport, MemoryStore, PlaybackCommand,
        PlaybackError, PlaybackSnapshot, SearchPage, Track,
    };

    use super::{SearchSession, merge_more};
    use crate::api::ApiProvider;
    use crate::playback::{PlaybackBackend, PlaybackResolver, PlaybackSession};
    use crate::player::Player;
    use crate::state::{AppState, Tab};

    const PAGE_HTML: &str = include_str!("../../crates/ytm-core/tests/fixtures/music_page.html");
    const SONGS_PAGE: &str =
        include_str!("../../crates/ytm-core/tests/fixtures/search_songs_page.json");
    const MORE_PAGE: &str = include_str!("../../crates/ytm-core/tests/fixtures/search_more.json");
    const PHONE: Size = Size::new(412.0, 915.0);

    fn track(id: &str) -> Track {
        Track {
            id: id.to_string(),
            title: format!("Track {id}"),
            ..Track::default()
        }
    }

    #[test]
    fn load_more_appends_tracks_and_keeps_the_next_token() {
        let page = SearchPage {
            tracks: vec![track("3")],
            cards: Vec::new(),
            continuation: Some("next".to_string()),
        };
        let merged = merge_more(vec![track("1"), track("2")], Vec::new(), page);
        let ids: Vec<_> = merged.tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["1", "2", "3"]);
        assert_eq!(merged.continuation.as_deref(), Some("next"));
    }

    /// Fixture-backed transport: no test touches a live endpoint.
    const PLAYER_PAGE: &str = r#"{
        "playabilityStatus": {"status": "OK"},
        "streamingData": {"adaptiveFormats": [{
            "itag": 251,
            "url": "https://stream.example/audio",
            "mimeType": "audio/webm; codecs=\"opus\"",
            "approxDurationMs": "172000",
            "averageBitrate": 150000
        }]}
    }"#;

    #[derive(Default)]
    struct FakeTransport {
        posts: Mutex<Vec<serde_json::Value>>,
        fail_next: AtomicBool,
        player_unplayable: AtomicBool,
    }

    impl FakeTransport {
        fn fail_next_post(&self) {
            self.fail_next.store(true, Ordering::SeqCst);
        }

        fn posted_queries(&self) -> Vec<String> {
            self.posts
                .lock()
                .unwrap()
                .iter()
                .filter_map(|body| body["query"].as_str().map(str::to_owned))
                .collect()
        }

        fn posts(&self) -> Vec<serde_json::Value> {
            self.posts.lock().unwrap().clone()
        }
    }

    impl HttpTransport for FakeTransport {
        fn post_json(
            &self,
            url: String,
            _headers: Vec<(String, String)>,
            body: serde_json::Value,
        ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
            let fail = self.fail_next.swap(false, Ordering::SeqCst);
            let continuation = body.get("continuation").is_some();
            self.posts.lock().unwrap().push(body);
            if fail {
                return Box::pin(async { Err(CoreError::Network("test offline".to_string())) });
            }
            let fixture = if url.contains("/player") {
                if self.player_unplayable.load(Ordering::SeqCst) {
                    r#"{"playabilityStatus":{"status":"UNPLAYABLE","reason":"Video unavailable"}}"#
                } else {
                    PLAYER_PAGE
                }
            } else if continuation {
                MORE_PAGE
            } else {
                SONGS_PAGE
            };
            Box::pin(async move {
                Ok(HttpResponse {
                    status: 200,
                    body: fixture.to_owned(),
                    set_cookie: vec![],
                    final_url: None,
                })
            })
        }

        fn get_text(
            &self,
            _url: String,
            _headers: Vec<(String, String)>,
        ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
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

    fn fixture_provider(fake: Arc<FakeTransport>) -> ApiProvider {
        ApiProvider::with_factory(Arc::new(move || {
            let transport: Arc<dyn HttpTransport> = fake.clone();
            Ok(Api::with_transport(transport, Arc::new(MemoryStore::new())))
        }))
    }

    fn fixture_session(fake: Arc<FakeTransport>) -> SearchSession {
        SearchSession::start_with_provider(fixture_provider(fake))
    }

    #[derive(Default)]
    struct FakeBackend {
        sent: Mutex<Vec<PlaybackCommand>>,
    }

    impl PlaybackBackend for FakeBackend {
        fn send(&self, command: PlaybackCommand) -> Result<(), PlaybackError> {
            self.sent.lock().unwrap().push(command);
            Ok(())
        }
    }

    type SessionTester = Tester<SearchSession, AnyView<SearchSession>>;

    fn session_tester(fake: Arc<FakeTransport>) -> SessionTester {
        Tester::new_with(PHONE, &TesterOptions::default(), move || {
            let session = fixture_session(fake);
            (session, |_: &mut SearchSession| -> AnyView<SearchSession> {
                any(text("session"))
            })
        })
    }

    fn wait_until(
        tester: &mut SessionTester,
        what: &str,
        mut ready: impl FnMut(&SearchSession) -> bool,
    ) {
        tester.pump_until(what, Duration::from_secs(10), |t| ready(t.state()));
        assert!(ready(tester.state()), "{what}");
    }

    #[test]
    fn session_debounces_superseded_queries_and_paginates_fixture_results() {
        let fake = Arc::new(FakeTransport::default());
        let mut tester = session_tester(Arc::clone(&fake));
        wait_until(
            &mut tester,
            "the initial empty page",
            |session| matches!(session.state(), AsyncValue::Ready(page) if page.tracks.is_empty()),
        );

        let session = tester.state();
        session.set_query("first draft");
        session.set_query("blinding lights");
        wait_until(
            &mut tester,
            "the fixture results",
            |session| matches!(session.state(), AsyncValue::Ready(page) if page.tracks.len() == 2),
        );
        assert_eq!(
            fake.posted_queries(),
            ["blinding lights"],
            "the superseded query must never reach the transport"
        );
        let AsyncValue::Ready(page) = tester.state().state() else {
            panic!("expected ready results");
        };
        assert_eq!(page.continuation.as_deref(), Some("FIXTURE-NEXT-PAGE"));

        tester.state().load_more();
        wait_until(&mut tester, "the appended continuation page", |session| {
            matches!(session.state(), AsyncValue::Ready(page)
                if page.tracks.len() == 3 && page.continuation.is_none())
        });
        let posts = fake.posts();
        assert_eq!(posts.len(), 2);
        assert_eq!(posts[1]["continuation"], "FIXTURE-NEXT-PAGE");
        assert!(posts[1].get("query").is_none());
    }

    #[test]
    fn session_surfaces_transport_errors_and_recovers_on_retry() {
        let fake = Arc::new(FakeTransport::default());
        let mut tester = session_tester(Arc::clone(&fake));
        wait_until(
            &mut tester,
            "the initial empty page",
            |session| matches!(session.state(), AsyncValue::Ready(page) if page.tracks.is_empty()),
        );

        fake.fail_next_post();
        tester.state().set_query("offline search");
        wait_until(
            &mut tester,
            "the transport error",
            |session| matches!(session.state(), AsyncValue::Error(err) if err.to_string().contains("test offline")),
        );

        tester.state().retry();
        wait_until(
            &mut tester,
            "the retried results",
            |session| matches!(session.state(), AsyncValue::Ready(page) if page.tracks.len() == 2),
        );
        assert_eq!(fake.posted_queries(), ["offline search", "offline search"]);
    }

    #[test]
    fn search_screen_takes_input_renders_rows_and_loads_more() {
        frust_material::install();
        let fake = Arc::new(FakeTransport::default());
        let fake_for_setup = Arc::clone(&fake);
        let mut tester = Tester::new_with(PHONE, &TesterOptions::default(), move || {
            let state = AppState {
                tab: Tab::Search,
                search: Some(fixture_session(fake_for_setup)),
                ..Default::default()
            };
            (state, |state: &mut AppState| -> AnyView<AppState> {
                any(crate::ui::root(state))
            })
        });

        assert!(
            !tester
                .find(&find::text(
                    "Search across songs, albums, artists and playlists."
                ))
                .is_empty(),
            "the empty-query prompt is shown first"
        );
        tester.tap(find::role(Role::TextInput));
        tester.pump(Duration::ZERO);
        tester.send(&InputEvent::Ime(ImeEvent::Commit(
            "blinding lights".to_string(),
        )));
        tester.pump_until("the first fixture row", Duration::from_secs(10), |t| {
            !t.find(&find::text("Blinding Lights")).is_empty()
        });
        assert_eq!(tester.state().query, "blinding lights");
        assert!(
            !tester
                .find(&find::text("Emily Dawn, Vive, Sandy Beach • 2.8K plays"))
                .is_empty()
        );
        assert_eq!(tester.find(&find::text("Load more")).len(), 1);

        tester.tap(find::text("Load more"));
        tester.pump_until("the continuation row", Duration::from_secs(10), |t| {
            !t.find(&find::text("Alone Again")).is_empty()
        });
        assert!(tester.find(&find::text("Load more")).is_empty());
    }

    #[test]
    fn tapping_a_search_row_resolves_and_plays_the_track() {
        frust_material::install();
        let fake = Arc::new(FakeTransport::default());
        let backend = Arc::new(FakeBackend::default());
        let fake_for_setup = Arc::clone(&fake);
        let backend_for_setup = Arc::clone(&backend);
        let mut tester = Tester::new_with(PHONE, &TesterOptions::default(), move || {
            let provider = fixture_provider(fake_for_setup);
            let search = SearchSession::start_with_provider(provider.clone());
            let playback =
                PlaybackSession::start_with(backend_for_setup, PlaybackSnapshot::default());
            let resolver = PlaybackResolver::start(provider, playback.command_sender());
            let state = AppState {
                tab: Tab::Search,
                search: Some(search),
                player: Player::new(playback),
                resolver: Some(resolver),
                ..Default::default()
            };
            (state, |state: &mut AppState| -> AnyView<AppState> {
                any(crate::ui::root(state))
            })
        });

        tester.tap(find::role(Role::TextInput));
        tester.pump(Duration::ZERO);
        tester.send(&InputEvent::Ime(ImeEvent::Commit(
            "blinding lights".to_string(),
        )));
        tester.pump_until("the first fixture row", Duration::from_secs(10), |t| {
            !t.find(&find::text("Blinding Lights")).is_empty()
        });

        tester.tap(find::text("Blinding Lights"));
        tester.pump_until("the resolved play command", Duration::from_secs(10), |_| {
            !backend.sent.lock().unwrap().is_empty()
        });
        let sent = backend.sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        let PlaybackCommand::PlayQueue(items) = &sent[0] else {
            panic!("expected PlayQueue, got {:?}", sent[0]);
        };
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "_l3v7ZyJZUI");
        assert_eq!(items[0].title, "Blinding Lights");
        assert_eq!(items[0].artist, "Emily Dawn, Vive, Sandy Beach");
        assert_eq!(items[0].url, "https://stream.example/audio");
        assert_eq!(items[0].mime_type.as_deref(), Some("audio/webm"));
        assert_eq!(items[0].duration_ms, Some(172_000));
        assert_eq!(items[0].user_agent.as_deref(), Some(ytm_core::VISIONOS_UA));
        drop(sent);

        tester.pump_until("the resolved state", Duration::from_secs(10), |t| {
            matches!(
                t.state().resolver.as_ref().map(PlaybackResolver::state),
                Some(AsyncValue::Ready(Some(_)))
            )
        });
        let state = tester.state();
        let resolved = state
            .resolver
            .as_ref()
            .map(PlaybackResolver::state)
            .expect("resolver");
        let AsyncValue::Ready(Some(resolved)) = resolved else {
            panic!("expected a resolved track");
        };
        assert_eq!(resolved.id, "_l3v7ZyJZUI");
        assert_eq!(resolved.title, "Blinding Lights");
    }

    #[test]
    fn resolver_reports_unplayable_track_without_sending_a_command() {
        frust_material::install();
        let fake = Arc::new(FakeTransport::default());
        fake.player_unplayable.store(true, Ordering::SeqCst);
        let backend = Arc::new(FakeBackend::default());
        let backend_for_setup = Arc::clone(&backend);
        let fake_for_setup = Arc::clone(&fake);
        let mut tester = Tester::new_with(PHONE, &TesterOptions::default(), move || {
            let provider = fixture_provider(fake_for_setup);
            let playback =
                PlaybackSession::start_with(backend_for_setup, PlaybackSnapshot::default());
            let resolver = PlaybackResolver::start(provider, playback.command_sender());
            let state = AppState {
                player: Player::new(playback),
                resolver: Some(resolver),
                ..Default::default()
            };
            (state, |_state: &mut AppState| -> AnyView<AppState> {
                any(text("resolver"))
            })
        });

        let track = Track {
            id: "unplayable".to_string(),
            title: "Unplayable".to_string(),
            ..Track::default()
        };
        tester.state().resolver.as_ref().unwrap().play(track);
        tester.pump_until("the resolver error", Duration::from_secs(10), |t| {
            matches!(
                t.state().resolver.as_ref().map(PlaybackResolver::state),
                Some(AsyncValue::Error(_))
            )
        });
        let state = tester.state();
        let resolver = state.resolver.as_ref().unwrap();
        let AsyncValue::Error(error) = resolver.state() else {
            panic!("expected a resolver error");
        };
        assert_eq!(error.to_string(), "This track is not available to play");
        assert!(backend.sent.lock().unwrap().is_empty());
    }
}
