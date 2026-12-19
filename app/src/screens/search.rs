//! Search destination: a controlled Material 3 search bar plus explicit empty
//! and not-yet-connected states. No backend call is made in this milestone.

use frust::{EdgeInsets, Padding, View, column, scroll_view, text};
use frust_material::{outlined_card, search_bar};

use crate::app::AppState;

pub fn search_screen(state: &AppState) -> impl View<AppState> {
    let trimmed = state.search_query.trim().to_string();
    let is_empty = trimmed.is_empty();

    let body = if is_empty {
        outlined_card(Padding(
            EdgeInsets::all(16.0),
            column::<AppState>()
                .cross_axis(frust::CrossAxisAlignment::Stretch)
                .gap(8.0)
                .child(text("Search YouTube Music").size(20.0))
                .child(
                    text("Type a song, album, artist or playlist. The query is kept on this screen, but results are not connected to a catalog backend yet.")
                        .size(14.0),
                ),
        ))
    } else {
        outlined_card(Padding(
            EdgeInsets::all(16.0),
            column::<AppState>()
                .cross_axis(frust::CrossAxisAlignment::Stretch)
                .gap(8.0)
                .child(text(format!("Query: {trimmed}")).size(20.0))
                .child(
                    text("Search is not connected to a catalog backend yet, so no results are shown and no network request was made.")
                        .size(14.0),
                ),
        ))
    };

    Padding(
        EdgeInsets::all(16.0),
        scroll_view(
            column::<AppState>()
                .cross_axis(frust::CrossAxisAlignment::Stretch)
                .gap(16.0)
                .child(
                    search_bar::<AppState, _>(state.search_query.clone(), |state, value| {
                        state.search_query = value;
                    })
                    .hint("Search songs, albums, artists, playlists"),
                )
                .child(body),
        ),
    )
}
