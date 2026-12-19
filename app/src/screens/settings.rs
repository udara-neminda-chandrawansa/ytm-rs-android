//! Settings destination: the light/dark toggle and app information.

use frust::{CrossAxisAlignment, EdgeInsets, Padding, View, column, scroll_view, text};
use frust_material::{card_list_items, list_item, switch};

use crate::app::AppState;

pub fn settings_screen(state: &AppState) -> impl View<AppState> {
    let theme_rows = vec![
        list_item::<AppState>("Dark theme")
            .supporting("Use the dark Material 3 color scheme")
            .trailing(switch(
                state.dark_mode,
                |state: &mut AppState, next: bool| {
                    state.dark_mode = next;
                    crate::theme::apply(next);
                },
            )),
    ];

    let about_rows = vec![
        list_item::<AppState>("ytm-rs-android")
            .supporting("Native Android music client built with Frust"),
        list_item::<AppState>("License").supporting("GPL-3.0-only; portable logic from ytm-rs"),
    ];

    Padding(
        EdgeInsets::all(16.0),
        scroll_view(
            column::<AppState>()
                .gap(16.0)
                .cross_axis(CrossAxisAlignment::Stretch)
                .child(text("Settings").size(28.0))
                .child(text("Theme").size(16.0))
                .child(card_list_items(theme_rows))
                .child(text("About").size(16.0))
                .child(card_list_items(about_rows)),
        ),
    )
}
