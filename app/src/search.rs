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
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use frust::{AsyncValue, Get, GetUntracked, UseTask, use_task};
use ytm_core::{
    Api, CoreError, FileStore, MemoryStore, SearchPage, StateStore, Track, search_more,
    search_songs_page,
};

/// Delay before a query request starts; a newer keystroke restarts the task
/// and aborts the sleeping request.
pub const SEARCH_DEBOUNCE: Duration = Duration::from_millis(300);

/// Lazily constructs the core client on first network use. Tests inject a
/// fixture-backed [`Api`]; production opens the app-private cache store.
type ApiFactory = Arc<dyn Fn() -> Result<Api, CoreError> + Send + Sync>;

/// What the session task should fetch.
#[derive(Clone)]
enum SearchRequest {
    /// First page for a trimmed query. An empty query returns an empty page
    /// without touching the network.
    Query(String),
    /// Next page appended to the previous page's tracks.
    More {
        query: String,
        token: String,
        previous: Vec<Track>,
    },
}

impl SearchRequest {
    fn query(&self) -> &str {
        match self {
            SearchRequest::Query(query) => query,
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
    pub fn start() -> Self {
        Self::start_with(Arc::new(open_api))
    }

    fn start_with(factory: ApiFactory) -> Self {
        let request = Rc::new(RefCell::new(SearchRequest::Query(String::new())));
        let api = Arc::new(Mutex::new(None));
        let cell = Rc::clone(&request);
        let api_slot = Arc::clone(&api);
        let task = use_task(move || {
            let request = cell.borrow().clone();
            let api_slot = Arc::clone(&api_slot);
            let factory = Arc::clone(&factory);
            async move { execute_request(api_slot, factory, request).await }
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
        *self.request.borrow_mut() = SearchRequest::Query(query.to_string());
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
        *self.request.borrow_mut() = SearchRequest::More {
            query,
            token,
            previous: page.tracks,
        };
        self.task.restart();
    }

    /// Re-run the current request after an error (or from a retry button).
    pub fn retry(&self) {
        self.task.restart();
    }
}

async fn execute_request(
    api_slot: Arc<Mutex<Option<Arc<Api>>>>,
    factory: ApiFactory,
    request: SearchRequest,
) -> Result<SearchPage, CoreError> {
    match request {
        SearchRequest::Query(query) => {
            if query.is_empty() {
                return Ok(SearchPage::default());
            }
            frust::time::sleep(SEARCH_DEBOUNCE).await;
            let api = ensure_api(&api_slot, &factory)?;
            search_songs_page(&api, &query).await
        }
        SearchRequest::More {
            token, previous, ..
        } => {
            let api = ensure_api(&api_slot, &factory)?;
            let page = search_more(&api, &token).await?;
            Ok(merge_more(previous, page))
        }
    }
}

fn ensure_api(slot: &Mutex<Option<Arc<Api>>>, factory: &ApiFactory) -> Result<Arc<Api>, CoreError> {
    let mut guard = slot.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(api) = guard.as_ref() {
        return Ok(Arc::clone(api));
    }
    let api = Arc::new(factory()?);
    *guard = Some(Arc::clone(&api));
    Ok(api)
}

/// Build the core client over an app-private cache file when the platform
/// data directory is available, otherwise an in-memory store.
fn open_api() -> Result<Api, CoreError> {
    let store: Arc<dyn StateStore> = match frust::paths::data_dir() {
        Some(base) => {
            let dir = base.join("ytm-android");
            if std::fs::create_dir_all(&dir).is_ok() {
                Arc::new(FileStore::new(dir.join("web-state.json")))
            } else {
                Arc::new(MemoryStore::new())
            }
        }
        None => Arc::new(MemoryStore::new()),
    };
    Api::new(store)
}

fn merge_more(mut previous: Vec<Track>, page: SearchPage) -> SearchPage {
    previous.extend(page.tracks);
    SearchPage {
        tracks: previous,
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
        Api, BoxFuture, CoreError, HttpResponse, HttpTransport, MemoryStore, SearchPage, Track,
    };

    use super::{SearchSession, merge_more};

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
            continuation: Some("next".to_string()),
        };
        let merged = merge_more(vec![track("1"), track("2")], page);
        let ids: Vec<_> = merged.tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["1", "2", "3"]);
        assert_eq!(merged.continuation.as_deref(), Some("next"));
    }

    /// Fixture-backed transport: no test touches a live endpoint.
    #[derive(Default)]
    struct FakeTransport {
        posts: Mutex<Vec<serde_json::Value>>,
        fail_next: AtomicBool,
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
            _url: String,
            _headers: Vec<(String, String)>,
            body: serde_json::Value,
        ) -> BoxFuture<'_, Result<HttpResponse, CoreError>> {
            let fail = self.fail_next.swap(false, Ordering::SeqCst);
            let continuation = body.get("continuation").is_some();
            self.posts.lock().unwrap().push(body);
            if fail {
                return Box::pin(async { Err(CoreError::Network("test offline".to_string())) });
            }
            let fixture = if continuation { MORE_PAGE } else { SONGS_PAGE };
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
    }

    fn fixture_session(fake: Arc<FakeTransport>) -> SearchSession {
        SearchSession::start_with(Arc::new(move || {
            let transport: Arc<dyn HttpTransport> = fake.clone();
            Ok(Api::with_transport(transport, Arc::new(MemoryStore::new())))
        }))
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
        let mut tester = Tester::new_with(PHONE, &TesterOptions::default(), move || {
            let session = fixture_session(fake);
            let state = crate::app::AppState {
                search: Some(session),
                ..Default::default()
            };
            (
                state,
                |state: &mut crate::app::AppState| -> AnyView<crate::app::AppState> {
                    any(crate::screens::search_screen(state))
                },
            )
        });

        assert!(
            !tester.find(&find::text("Search YouTube Music")).is_empty(),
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
        assert_eq!(tester.state().search_query, "blinding lights");
        assert!(
            !tester
                .find(&find::text(
                    "Emily Dawn, Vive, Sandy Beach • Blinding Lights • 2:52 • 2.8K plays"
                ))
                .is_empty()
        );
        assert!(
            !tester
                .find(&find::text("2 songs for \"blinding lights\""))
                .is_empty()
        );
        assert_eq!(
            tester.find(&find::label(Role::Button, "Load more")).len(),
            1
        );

        tester.tap(find::label(Role::Button, "Load more"));
        tester.pump_until("the continuation row", Duration::from_secs(10), |t| {
            !t.find(&find::text("Alone Again")).is_empty()
        });
        assert!(
            !tester
                .find(&find::text("3 songs for \"blinding lights\""))
                .is_empty()
        );
        assert!(
            tester
                .find(&find::label(Role::Button, "Load more"))
                .is_empty()
        );
    }
}
