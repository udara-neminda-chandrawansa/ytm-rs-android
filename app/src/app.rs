//! Root state and navigation destinations for the app shell.

/// The top-level destinations of the shell, in navigation-bar order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Home,
    Search,
    Library,
    Settings,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Home, Tab::Search, Tab::Library, Tab::Settings];

    /// Position in [`Tab::ALL`], matching the navigation bar's selected index.
    pub fn index(self) -> usize {
        match self {
            Tab::Home => 0,
            Tab::Search => 1,
            Tab::Library => 2,
            Tab::Settings => 3,
        }
    }

    /// Resolve a navigation-bar index; out-of-range indices fall back to Home.
    pub fn from_index(index: usize) -> Tab {
        Self::ALL.get(index).copied().unwrap_or(Tab::Home)
    }

    /// Navigation-bar label and app-bar title.
    pub fn label(self) -> &'static str {
        match self {
            Tab::Home => "Home",
            Tab::Search => "Search",
            Tab::Library => "Library",
            Tab::Settings => "Settings",
        }
    }
}

/// Initial theme brightness for the shell; must match [`AppState::dark_mode`].
pub const DEFAULT_DARK_MODE: bool = false;

/// The shell's whole retained state.
pub struct AppState {
    /// The selected bottom-navigation destination.
    pub tab: Tab,
    /// Controlled search-field text (kept across tab switches).
    pub search_query: String,
    /// Whether the dark Material 3 color scheme is applied.
    pub dark_mode: bool,
    /// Anonymous catalog session started by the root component's `init`.
    pub(crate) search: Option<crate::search::SearchSession>,
    /// Playback session started by the root component's `init`; owns the
    /// reactive snapshot fed by the Android media service.
    pub(crate) playback: Option<crate::playback::PlaybackSession>,
    /// Off-thread stream resolution task started by the root component's `init`.
    pub(crate) resolver: Option<crate::playback::PlaybackResolver>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            tab: Tab::Home,
            search_query: String::new(),
            dark_mode: DEFAULT_DARK_MODE,
            search: None,
            playback: None,
            resolver: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AppState, Tab};

    #[test]
    fn tab_indices_round_trip() {
        for (index, tab) in Tab::ALL.into_iter().enumerate() {
            assert_eq!(tab.index(), index);
            assert_eq!(Tab::from_index(index), tab);
        }
    }

    #[test]
    fn out_of_range_index_falls_back_to_home() {
        assert_eq!(Tab::from_index(Tab::ALL.len()), Tab::Home);
        assert_eq!(Tab::from_index(usize::MAX), Tab::Home);
    }

    #[test]
    fn default_state_starts_home_light_and_empty() {
        let state = AppState::default();
        assert_eq!(state.tab, Tab::Home);
        assert!(state.search_query.is_empty());
        assert!(!state.dark_mode);
    }
}
