use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use frust::{BackFallback, ImageSource, RwSignal, Set, Update};

use crate::auth::{AuthSession, AuthStatus};
use crate::collection::{CollectionRoute, CollectionSession};
use crate::explore::{CatalogRoute, ExploreSession};
use crate::home::HomeSession;
use crate::library::LibrarySession;
use crate::model::Track;
use crate::playback::PlaybackResolver;
use crate::player::Player;
use crate::queue::QueueSession;
use crate::search::SearchSession;
use crate::ui::art;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Home,
    Explore,
    Search,
    Library,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LibTab {
    #[default]
    Playlists,
    Liked,
    Songs,
    Albums,
    Artists,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchFilter {
    #[default]
    All,
    Songs,
    Albums,
    Artists,
    Playlists,
}

/// What the Now playing screen shows under its header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NowView {
    #[default]
    Cover,
    Lyrics,
    UpNext,
}

/// Screens stacked over the tabs.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    CoreCollection(CollectionRoute),
    Catalog(CatalogRoute),
    Settings,
    Together,
    NowPlaying,
}

pub struct AppState {
    pub player: Player,
    pub queue: Option<QueueSession>,
    pub tab: Tab,
    pub pages: Vec<Page>,
    pub chip: Option<usize>,
    pub query: String,
    pub filter: SearchFilter,
    pub lib_tab: LibTab,
    pub now_view: NowView,
    pub liked: HashSet<String>,
    pub downloaded: HashSet<String>,
    /// The track whose options sheet is open.
    pub menu: Option<Track>,
    pub notice: Option<String>,
    pub skip_non_music: bool,
    pub normalize: bool,
    pub(crate) art: HashMap<String, ImageSource>,
    /// Bumped by the clock task and the back button to force a rebuild.
    pub tick: RwSignal<u64>,
    pub back_presses: RwSignal<u64>,
    pub back_handled: u64,
    pub can_back: Rc<Cell<bool>>,
    /// Claims Android back. Wired by the app; absent in unit tests, which have no runtime.
    pub back: Option<BackFallback>,
    /// Anonymous catalog search task started by the root component.
    pub(crate) search: Option<SearchSession>,
    /// Off-thread stream resolution task started by the root component.
    pub(crate) resolver: Option<PlaybackResolver>,
    /// YouTube Music sign-in session started by the root component.
    pub(crate) auth: Option<AuthSession>,
    /// Real catalog Home feed session started by the root component.
    pub(crate) home: Option<HomeSession>,
    /// Real catalog Explore landing and detail session.
    pub(crate) explore: Option<ExploreSession>,
    pub(crate) collection: Option<CollectionSession>,
    /// Signed-in Library tabs session started by the root component.
    pub(crate) library: Option<LibrarySession>,
}

impl AppState {
    pub fn new() -> Self {
        let tick = RwSignal::new(0u64);
        let back_presses = RwSignal::new(0u64);
        let can_back = Rc::new(Cell::new(false));
        Self {
            player: Player::default(),
            queue: None,
            tab: Tab::Home,
            pages: Vec::new(),
            chip: None,
            query: String::new(),
            filter: SearchFilter::All,
            lib_tab: LibTab::Playlists,
            now_view: NowView::Cover,
            liked: HashSet::new(),
            downloaded: HashSet::new(),
            menu: None,
            notice: None,
            skip_non_music: true,
            normalize: true,
            art: HashMap::new(),
            tick,
            back_presses,
            back_handled: 0,
            can_back,
            back: None,
            search: None,
            resolver: None,
            auth: None,
            home: None,
            explore: None,
            collection: None,
            library: None,
        }
    }

    /// State with the real catalog/search, playback, and auth tasks attached.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn with_sessions(
        search: SearchSession,
        player: Player,
        queue: QueueSession,
        resolver: PlaybackResolver,
        auth: AuthSession,
        home: Option<HomeSession>,
        explore: Option<ExploreSession>,
        collection: Option<CollectionSession>,
        library: Option<LibrarySession>,
    ) -> Self {
        Self {
            player,
            queue: Some(queue),
            search: Some(search),
            resolver: Some(resolver),
            auth: Some(auth),
            home,
            explore,
            collection,
            library,
            ..Self::new()
        }
    }

    pub fn wire_back(&mut self) {
        let interest = Rc::clone(&self.can_back);
        let presses = self.back_presses;
        self.back = Some(BackFallback::new(
            move || interest.get(),
            move || presses.update(|n| *n += 1),
        ));
    }

    /// Generated cover art, cached so each image keeps one identity across rebuilds.
    pub fn art(&mut self, key: &str) -> ImageSource {
        self.art
            .entry(key.to_owned())
            .or_insert_with(|| art::cover(key))
            .clone()
    }

    pub fn open(&mut self, page: Page) {
        self.menu = None;
        if self.pages.last() != Some(&page) {
            self.pages.push(page);
        }
    }

    pub fn open_catalog(&mut self, route: CatalogRoute) {
        if let Some(session) = self.explore.as_ref() {
            session.open_catalog(route.clone());
        }
        self.open(Page::Catalog(route));
    }

    pub fn open_collection(&mut self, route: CollectionRoute) {
        if let Some(session) = self.collection.as_ref() {
            session.open(route.clone());
        }
        self.open(Page::CoreCollection(route));
    }

    pub fn open_target(&mut self, target: ytm_core::Target) {
        match target {
            ytm_core::Target::Song(track) => {
                if let Some(resolver) = self.resolver.as_ref() {
                    resolver.play(track);
                }
            }
            ytm_core::Target::Album(id) => self.open_collection(CollectionRoute::Album(id)),
            ytm_core::Target::Playlist(id) => self.open_collection(CollectionRoute::Playlist(id)),
            ytm_core::Target::Artist(id) => self.open_collection(CollectionRoute::Artist(id)),
        }
    }

    /// One step back: sheet, then page, then search text, then the Home tab.
    pub fn go_back(&mut self) {
        if self.menu.take().is_some() || self.pages.pop().is_some() {
            return;
        }
        if self.tab == Tab::Search && !self.query.is_empty() {
            self.query.clear();
            if let Some(session) = self.search.as_ref() {
                session.set_query("");
            }
        } else {
            self.tab = Tab::Home;
        }
    }

    pub fn wants_back(&self) -> bool {
        self.menu.is_some() || !self.pages.is_empty() || self.tab != Tab::Home
    }

    pub fn select_tab(&mut self, tab: Tab) {
        self.pages.clear();
        self.menu = None;
        self.notice = None;
        self.tab = tab;
    }

    pub fn toggle_like(&mut self, id: &str) {
        if !self.liked.remove(id) {
            self.liked.insert(id.to_owned());
        }
    }

    /// Apply an edited search query to the UI and the real catalog session.
    pub fn set_search_query(&mut self, query: String) {
        self.query = query;
        if let Some(session) = self.search.as_ref() {
            session.set_query(&self.query);
        }
    }

    /// Current YouTube Music sign-in status.
    pub fn auth_status(&self) -> AuthStatus {
        self.auth
            .as_ref()
            .map(AuthSession::status)
            .unwrap_or(AuthStatus::SignedOut)
    }

    pub fn start_sign_in(&mut self) {
        if let Some(auth) = self.auth.as_ref() {
            auth.start_sign_in();
        } else {
            self.say("Sign-in session is not initialized.");
        }
    }

    pub fn cancel_sign_in(&mut self) {
        if let Some(auth) = self.auth.as_ref() {
            auth.cancel_sign_in();
        }
    }

    pub fn sign_out(&mut self) {
        if let Some(auth) = self.auth.as_ref() {
            auth.sign_out();
            self.say("Signed out of YouTube Music.");
        }
    }

    /// Queue insertion is not connected to the Android media service yet.
    pub fn play_next(&mut self, track: Track) {
        self.menu = None;
        if let Some(queue) = self.queue.as_ref() {
            let core_track = ytm_core::Track {
                id: track.id.clone(),
                title: track.title.clone(),
                artists: vec![ytm_core::Link {
                    name: track.artist.clone(),
                    id: None,
                }],
                album: Some(ytm_core::Link {
                    name: track.album.clone(),
                    id: None,
                }),
                duration: None,
                explicit: false,
                music_video: false,
                stands_for: None,
                plays: None,
                video: false,
                thumbs: vec![],
                track_nr: None,
            };
            queue.insert_after_current(vec![core_track], ytm_core::QueueOrigin::Manual);
        } else {
            self.say("Queue isn't connected yet.");
        }
    }

    /// Append `track` to the end of the queue.
    pub fn add_to_queue(&mut self, track: Track) {
        self.menu = None;
        if let Some(queue) = self.queue.as_ref() {
            let core_track = ytm_core::Track {
                id: track.id.clone(),
                title: track.title.clone(),
                artists: vec![ytm_core::Link {
                    name: track.artist.clone(),
                    id: None,
                }],
                album: Some(ytm_core::Link {
                    name: track.album.clone(),
                    id: None,
                }),
                duration: None,
                explicit: false,
                music_video: false,
                stands_for: None,
                plays: None,
                video: false,
                thumbs: vec![],
                track_nr: None,
            };
            queue.append(vec![core_track], ytm_core::QueueOrigin::Manual);
        } else {
            self.say("Queue isn't connected yet.");
        }
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.notice = Some(text.into());
        self.tick.update(|n| *n += 1);
    }

    pub fn refresh(&self) {
        self.tick.set(0);
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{AppState, Tab};

    #[test]
    fn default_state_starts_home_with_search_and_resolver_slots_empty() {
        let state = AppState::default();
        assert_eq!(state.tab, Tab::Home);
        assert!(state.query.is_empty());
        assert!(state.search.is_none());
        assert!(state.resolver.is_none());
    }

    #[test]
    fn back_clears_search_text_before_returning_home() {
        let mut state = AppState {
            tab: Tab::Search,
            query: "blinding lights".to_string(),
            ..AppState::default()
        };
        state.go_back();
        assert!(state.query.is_empty());
        assert_eq!(state.tab, Tab::Search);
        state.go_back();
        assert_eq!(state.tab, Tab::Home);
    }

    #[test]
    fn back_dismisses_the_sheet_then_pages_in_order() {
        use super::Page;
        use crate::model::Track;

        let mut state = AppState {
            tab: Tab::Search,
            ..AppState::default()
        };
        state.open(Page::Settings);
        state.open(Page::Together);
        state.menu = Some(Track {
            id: "song".to_string(),
            title: "Song".to_string(),
            artist: "Artist".to_string(),
            album: "Album".to_string(),
            duration: 0,
            plays: String::new(),
            thumbs: Vec::new(),
            core_track: None,
        });
        assert!(state.wants_back());

        state.go_back();
        assert!(state.menu.is_none());
        assert_eq!(state.pages.len(), 2);

        state.go_back();
        assert_eq!(state.pages, vec![Page::Settings]);
        state.go_back();
        assert!(state.pages.is_empty());
        assert_eq!(state.tab, Tab::Search);
    }

    #[test]
    fn collection_targets_open_dynamic_collection_pages() {
        use super::{CollectionRoute, Page};

        let mut state = AppState::default();
        state.open_target(ytm_core::Target::Album("album-id".to_string()));
        assert_eq!(
            state.pages,
            vec![Page::CoreCollection(CollectionRoute::Album(
                "album-id".to_string()
            ))]
        );
    }

    #[test]
    fn selecting_a_tab_clears_stacked_pages_and_sheet() {
        use super::Page;

        let mut state = AppState::default();
        state.open(Page::Settings);
        state.notice = Some("note".to_string());
        state.select_tab(Tab::Home);
        assert_eq!(state.tab, Tab::Home);
        assert!(state.pages.is_empty());
        assert!(state.notice.is_none());
        assert!(!state.wants_back());
    }
}
