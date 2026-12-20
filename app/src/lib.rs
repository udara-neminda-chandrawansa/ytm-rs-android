//! `ytm-rs-android`: a native Android music client built with Frust.
//!
//! This milestone wires anonymous catalog search and anonymous track playback
//! into the Material 3 shell: four destinations behind a bottom navigation
//! bar, a working light/dark theme toggle, an off-thread search flow with
//! explicit loading, empty, error and ready states, an off-thread stream
//! resolver, and Media3/MediaSession playback owned by the Android media
//! service. Account features, playlists/queues beyond the tapped track, and
//! signed-in Premium paths are not implemented yet.
//!
//! The initial theme is pinned in the `setup` block below so the first frame
//! matches `AppState::dark_mode` instead of inheriting the platform's dark
//! mode until the first toggle.

mod api;
mod app;
mod playback;
mod screens;
mod search;
mod theme;

use frust::{AnyView, Component, Theme, View, any, icon, safe_area, scaffold, use_context};
use frust_material::{app_bar, icons, nav_item, navigation_bar};

use app::{AppState, Tab};

#[derive(Default)]
pub struct YtmAndroidApp;

impl Component for YtmAndroidApp {
    type State = AppState;

    fn init(&self) -> AppState {
        let api = api::ApiProvider::production();
        let playback = playback::PlaybackSession::start();
        let resolver = playback::PlaybackResolver::start(api.clone(), playback.command_sender());
        AppState {
            search: Some(search::SearchSession::start_with_provider(api)),
            playback: Some(playback),
            resolver: Some(resolver),
            ..AppState::default()
        }
    }

    fn build(&self, state: &mut AppState) -> impl View<AppState> {
        let theme = use_context::<Theme>().unwrap_or_else(frust_material::baseline);
        let selected = state.tab.index();
        let title = state.tab.label();

        let destinations = Tab::ALL
            .into_iter()
            .map(|tab| {
                let glyph = match tab {
                    Tab::Home => icons::HOME,
                    Tab::Search => icons::SEARCH,
                    Tab::Library => icons::FAVORITE,
                    Tab::Settings => icons::TUNE,
                };
                nav_item::<AppState>(tab.label()).icon(icon(glyph))
            })
            .collect();

        let nav_bar = navigation_bar(
            destinations,
            selected,
            |state: &mut AppState, index: usize| {
                state.tab = Tab::from_index(index);
            },
        );

        let body: AnyView<AppState> = match state.tab {
            Tab::Home => any(screens::home_screen(state)),
            Tab::Search => any(screens::search_screen(state)),
            Tab::Library => any(screens::library_screen()),
            Tab::Settings => any(screens::settings_screen(state)),
        };

        scaffold::<AppState, _>(safe_area::<AppState, _>(body).top(false).bottom(false))
            .app_bar(app_bar::<AppState>(title))
            .bottom_bar(nav_bar)
            .background(theme.scheme().surface)
    }
}

// `setup` runs once on the UI thread before the root `init`. Material 3 is the
// design system; swap in `frust_glyph::install()` or `frust_cupertino::install()`
// (and the matching `Cargo.toml` dependency) to change it.
frust::app!(
    YtmAndroidApp,
    setup = {
        frust_material::install();
        // Pin the first frame to the shell's initial `dark_mode` value;
        // `install()` alone follows the platform dark setting until a toggle.
        theme::apply(app::DEFAULT_DARK_MODE);
    }
);
