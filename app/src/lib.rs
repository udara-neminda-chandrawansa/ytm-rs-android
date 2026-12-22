//! Mobile frontend for ytm-rs, built with Frust.

pub mod model;
pub mod player;
pub mod state;
pub mod ui;

mod api;
mod auth;
mod collection;
mod explore;
mod home;
mod library;
mod playback;
mod queue;
mod search;

use std::time::Duration;

use frust::{Component, Get, Update, View, any, back_fallback};

pub use state::AppState;

#[derive(Default)]
pub struct YtmApp;

impl Component for YtmApp {
    type State = AppState;

    fn init(&self) -> AppState {
        frust::set_app_theme(ui::theme::theme());
        let api = api::ApiProvider::production();
        let playback = playback::PlaybackSession::start();
        let queue = queue::QueueSession::start(api.clone(), playback.command_sender());
        let resolver = playback::PlaybackResolver::start(api.clone(), playback.command_sender());
        let search = search::SearchSession::start_with_provider(api.clone());
        let auth = auth::AuthSession::start(api.clone());
        let home = home::HomeSession::start_with_provider(api.clone());
        let explore = explore::ExploreSession::start_with_provider(api.clone());
        let collection = collection::CollectionSession::start_with_provider(api.clone());
        let library = library::LibrarySession::start_with_provider(api.clone());
        let mut state = AppState::with_sessions(
            search,
            player::Player::new(playback),
            queue,
            resolver,
            auth,
            Some(home),
            Some(explore),
            Some(collection),
            Some(library),
        );
        state.wire_back();
        let tick = state.tick;
        frust::spawn_local_scoped(async move {
            loop {
                frust::time::sleep(Duration::from_millis(500)).await;
                tick.update(|n| *n += 1);
            }
        });
        state
    }

    fn build(&self, state: &mut AppState) -> impl View<AppState> {
        // Keep the presentation player and auth state in step with their
        // background tasks / Android services.
        state.player.sync();
        if let Some(auth) = state.auth.as_ref() {
            auth.sync();
        }
        if let Some(home) = state.home.as_ref() {
            home.sync();
        }
        if let Some(explore) = state.explore.as_ref() {
            explore.sync();
        }
        if let Some(collection) = state.collection.as_ref() {
            collection.sync();
        }
        if let Some(library) = state.library.as_ref() {
            library.sync();
        }
        // Reading the signals subscribes this build to them.
        let _ = state.tick.get();
        let presses = state.back_presses.get();
        if presses != state.back_handled {
            state.back_handled = presses;
            state.go_back();
        }
        state.can_back.set(state.wants_back());
        let screen = ui::root(state);
        match &state.back {
            Some(back) => any(back_fallback(back, screen)),
            None => screen,
        }
    }
}

frust::app!(
    YtmApp,
    setup = {
        frust_material::install();
        frust_network_image::NetworkImages::install();
        frust::set_default_theme(ui::theme::theme());
    }
);
