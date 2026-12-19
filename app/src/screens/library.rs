//! Library destination: empty state until library and playlist data exist.

use frust::{EdgeInsets, Padding, View, column, scroll_view, text};
use frust_material::{filled_card, outlined_card};

use crate::app::AppState;

pub fn library_screen() -> impl View<AppState> {
    Padding(
        EdgeInsets::all(16.0),
        scroll_view(
            column::<AppState>()
                .cross_axis(frust::CrossAxisAlignment::Stretch)
                .gap(16.0)
                .child(text("Your library").size(28.0))
                .child(
                    filled_card(Padding(
                        EdgeInsets::all(16.0),
                        column::<AppState>()
                .cross_axis(frust::CrossAxisAlignment::Stretch)
                            .gap(8.0)
                            .child(text("Nothing here yet").size(20.0))
                            .child(
                                text("Liked songs, albums, playlists and history will appear here after the catalog and account milestones. No library data has been loaded.")
                                    .size(14.0),
                            ),
                    )),
                )
                .child(
                    outlined_card(Padding(
                        EdgeInsets::all(16.0),
                        column::<AppState>()
                .cross_axis(frust::CrossAxisAlignment::Stretch)
                            .gap(8.0)
                            .child(text("Sign-in").size(20.0))
                            .child(
                                text("You are signed out. Account sign-in is not implemented, and no credentials or cookies are stored on this device.")
                                    .size(14.0),
                            ),
                    )),
                ),
        ),
    )
}
