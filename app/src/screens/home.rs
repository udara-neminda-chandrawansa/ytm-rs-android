//! Home destination: welcome, search entry and an explicit not-yet-connected state.

use frust::{EdgeInsets, Padding, View, button, column, scroll_view, text};
use frust_material::{filled_card, outlined_card};

use crate::app::{AppState, Tab};

pub fn home_screen() -> impl View<AppState> {
    Padding(
        EdgeInsets::all(16.0),
        scroll_view(
            column::<AppState>()
                .cross_axis(frust::CrossAxisAlignment::Stretch)
                .gap(16.0)
                .child(text("Welcome to ytm-rs-android").size(28.0))
                .child(
                    text("A native Android music client built with Frust and portable ytm-rs logic.")
                        .size(16.0),
                )
                .child(
                    filled_card(Padding(
                        EdgeInsets::all(16.0),
                        column::<AppState>()
                .cross_axis(frust::CrossAxisAlignment::Stretch)
                            .gap(8.0)
                            .child(text("Find something to play").size(20.0))
                            .child(
                                text("Search will look up songs, albums, artists and playlists once the catalog client is connected.")
                                    .size(14.0),
                            )
                            .child(button::<AppState, _>("Open search", |state: &mut AppState| {
                                state.tab = Tab::Search;
                            })),
                    )),
                )
                .child(
                    outlined_card(Padding(
                        EdgeInsets::all(16.0),
                        column::<AppState>()
                .cross_axis(frust::CrossAxisAlignment::Stretch)
                            .gap(8.0)
                            .child(text("Home feed").size(20.0))
                            .child(
                                text("Personalized shelves, recent listens and quick picks will appear here in a later milestone. No home data has been loaded.")
                                    .size(14.0),
                            ),
                    )),
                ),
        ),
    )
}
