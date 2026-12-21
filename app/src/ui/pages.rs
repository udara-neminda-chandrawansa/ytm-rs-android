//! Screens stacked over the tabs: a collection, Settings and Listen together.

use frust::{
    AsyncValue, CrossAxisAlignment, EdgeInsets, MainAxisAlignment, Padding, any, column, container,
    row, scroll_view,
};
use frust_material::switch;
use frust_material::{ProgressValue, linear_progress};

use super::home;
use super::theme;
use super::widgets::*;
use crate::auth::AuthStatus;
use crate::collection::CollectionRoute;
use crate::explore::CatalogRoute;
use crate::home::ui_shelf;
use crate::model::{Card, CardKind, Track};
use crate::state::AppState;

pub fn collection(s: &mut AppState, card: &Card) -> Node {
    let tracks = s.source.tracks_of(card);
    let cover = s.art(&card.title);
    let round = card.kind == CardKind::Artist;
    let seconds: u32 = tracks.iter().map(|t| t.duration).sum();
    let mut col = column()
        .cross_axis(CrossAxisAlignment::Stretch)
        .child(back_bar(""))
        .child(centered(art_view(
            cover,
            200.0,
            if round { 100.0 } else { 12.0 },
        )))
        .child(gap(14.0))
        .child(centered(bold(card.title.clone(), 22.0, theme::TEXT)))
        .child(centered(label(
            card.subtitle.clone(),
            13.0,
            theme::TEXT_DIM,
        )))
        .child(centered(label(
            format!("{} songs • {} min", tracks.len(), seconds / 60),
            12.0,
            theme::TEXT_FAINT,
        )))
        .child(gap(14.0))
        .child(
            row()
                .child(pill("▶  Play", true, |s| {
                    s.say("Sample collections are demo content. Search to play real tracks.")
                }))
                .child(pill("Shuffle", false, |s| {
                    s.say("Sample collections are demo content. Search to play real tracks.")
                }))
                .gap(12.0)
                .main_axis(MainAxisAlignment::Center),
        )
        .child(gap(14.0));
    for i in 0..tracks.len() {
        col = col.child(Padding(
            EdgeInsets::symmetric(GUTTER, 4.0),
            song_row(s, &tracks, i),
        ));
    }
    any(scroll_view(col.child(gap(24.0))))
}

pub fn catalog(s: &mut AppState, route: &CatalogRoute) -> Node {
    let mut col = column()
        .cross_axis(CrossAxisAlignment::Stretch)
        .child(back_bar(route.title()));
    let Some(session) = s.explore.as_ref() else {
        col = col.child(Padding(
            EdgeInsets::symmetric(GUTTER, 16.0),
            label("Explore catalog is unavailable.", 13.0, theme::TEXT_DIM),
        ));
        return any(scroll_view(col.child(gap(24.0))));
    };
    match session.catalog_state() {
        AsyncValue::Idle => {
            col = col.child(Padding(
                EdgeInsets::symmetric(GUTTER, 16.0),
                label("Loading catalog…", 13.0, theme::TEXT_DIM),
            ));
        }
        AsyncValue::Loading(page) => {
            if let Some(page) = page {
                for shelf in page.shelves.iter().filter_map(ui_shelf) {
                    for node in home::shelves(s, vec![shelf]) {
                        col = col.child(node);
                    }
                }
            }
            col = col
                .child(any(Padding(
                    EdgeInsets::symmetric(GUTTER, 16.0),
                    linear_progress(ProgressValue::Indeterminate),
                )))
                .child(Padding(
                    EdgeInsets::symmetric(GUTTER, 8.0),
                    label("Loading catalog…", 13.0, theme::TEXT_DIM),
                ));
        }
        AsyncValue::Error(err) => {
            col = col
                .child(Padding(
                    EdgeInsets::symmetric(GUTTER, 16.0),
                    label("Catalog failed", 15.0, theme::RED),
                ))
                .child(Padding(
                    EdgeInsets::symmetric(GUTTER, 8.0),
                    label(err.to_string(), 13.0, theme::TEXT_DIM).max_lines(3),
                ))
                .child(Padding(
                    EdgeInsets::symmetric(GUTTER, 8.0),
                    pill("Retry", false, |s| {
                        if let Some(session) = s.explore.as_ref() {
                            session.retry_catalog();
                        }
                    }),
                ));
        }
        AsyncValue::Ready(page) => {
            for shelf in page.shelves.iter().filter_map(ui_shelf) {
                for node in home::shelves(s, vec![shelf]) {
                    col = col.child(node);
                }
            }
            if page.shelves.is_empty() {
                col = col.child(Padding(
                    EdgeInsets::symmetric(GUTTER, 16.0),
                    label("No catalog content is available.", 13.0, theme::TEXT_DIM),
                ));
            }
        }
    }
    any(scroll_view(col.child(gap(24.0))))
}

pub fn core_collection(s: &mut AppState, route: &CollectionRoute) -> Node {
    let mut col = column()
        .cross_axis(CrossAxisAlignment::Stretch)
        .child(back_bar(route.title()));
    let Some(session) = s.collection.as_ref() else {
        col = col.child(Padding(
            EdgeInsets::symmetric(GUTTER, 16.0),
            label("Collection is unavailable.", 13.0, theme::TEXT_DIM),
        ));
        return any(scroll_view(col.child(gap(24.0))));
    };
    match session.state() {
        AsyncValue::Idle | AsyncValue::Loading(None) => {
            col = col
                .child(any(Padding(
                    EdgeInsets::symmetric(GUTTER, 16.0),
                    linear_progress(ProgressValue::Indeterminate),
                )))
                .child(Padding(
                    EdgeInsets::symmetric(GUTTER, 8.0),
                    label("Loading collection…", 13.0, theme::TEXT_DIM),
                ));
        }
        AsyncValue::Loading(Some(page)) => {
            col = render_collection(s, col, &page);
        }
        AsyncValue::Error(err) => {
            col = col
                .child(Padding(
                    EdgeInsets::symmetric(GUTTER, 16.0),
                    label("Collection failed", 15.0, theme::RED),
                ))
                .child(Padding(
                    EdgeInsets::symmetric(GUTTER, 8.0),
                    label(err.to_string(), 13.0, theme::TEXT_DIM).max_lines(3),
                ))
                .child(Padding(
                    EdgeInsets::symmetric(GUTTER, 8.0),
                    pill("Retry", false, |s| {
                        if let Some(session) = s.collection.as_ref() {
                            session.retry();
                        }
                    }),
                ));
        }
        AsyncValue::Ready(page) => {
            col = render_collection(s, col, &page);
        }
    }
    any(scroll_view(col.child(gap(24.0))))
}

fn render_collection(
    s: &mut AppState,
    mut col: frust::FlexView<AppState>,
    page: &ytm_core::CollectionPage,
) -> frust::FlexView<AppState> {
    col = col
        .child(gap(14.0))
        .child(centered(bold(page.title.clone(), 22.0, theme::TEXT)))
        .child(centered(label(
            page.subtitle.clone(),
            13.0,
            theme::TEXT_DIM,
        )))
        .child(gap(14.0));
    let tracks: Vec<Track> = page.tracks.iter().map(crate::home::ui_track).collect();
    for i in 0..tracks.len() {
        col = col.child(Padding(
            EdgeInsets::symmetric(GUTTER, 4.0),
            song_row(s, &tracks, i),
        ));
    }
    for shelf in page.shelves.iter().filter_map(ui_shelf) {
        for node in super::home::shelves(s, vec![shelf]) {
            col = col.child(node);
        }
    }
    if page.continuation.is_some() {
        col = col.child(Padding(
            EdgeInsets::symmetric(GUTTER, 10.0),
            pill("Load more", false, |s| {
                if let Some(session) = s.collection.as_ref() {
                    session.load_more();
                }
            }),
        ));
    }
    col
}

fn setting(title: &str, detail: &str, on: bool, set: fn(&mut AppState, bool)) -> Node {
    any(Padding(
        EdgeInsets::symmetric(GUTTER, 10.0),
        row()
            .flex(
                1,
                column()
                    .child(bold(title, 15.0, theme::TEXT))
                    .child(label(detail, 12.0, theme::TEXT_DIM).max_lines(2))
                    .gap(3.0),
            )
            .child(switch(on, move |s: &mut AppState, v| {
                set(s, v);
                s.refresh();
            }))
            .gap(12.0)
            .cross_axis(CrossAxisAlignment::Center),
    ))
}

fn account_section(s: &AppState) -> Node {
    let body = match s.auth_status() {
        AuthStatus::SignedOut => any(column()
            .cross_axis(CrossAxisAlignment::Stretch)
            .gap(10.0)
            .child(
                label(
                    "Sign in with your Google account to use your YouTube Music session.",
                    13.0,
                    theme::TEXT_DIM,
                )
                .max_lines(2),
            )
            .child(centered(pill("Sign in with Google", true, |s| {
                s.start_sign_in();
            })))),
        AuthStatus::SigningIn => any(column()
            .cross_axis(CrossAxisAlignment::Stretch)
            .gap(10.0)
            .child(
                label(
                    "Signing in with Google… complete login in the browser view.",
                    13.0,
                    theme::TEXT_DIM,
                )
                .max_lines(2),
            )
            .child(centered(pill("Cancel sign-in", false, |s| {
                s.cancel_sign_in();
            })))),
        AuthStatus::SignedIn(info) => {
            let display_name = info
                .name
                .as_deref()
                .filter(|n| !n.is_empty())
                .unwrap_or("YouTube Music account");
            any(row()
                .cross_axis(CrossAxisAlignment::Center)
                .gap(12.0)
                .flex(
                    1,
                    column()
                        .child(bold(display_name.to_owned(), 15.0, theme::TEXT))
                        .child(label("Signed in", 12.0, theme::TEXT_DIM))
                        .gap(3.0),
                )
                .child(pill("Sign out", false, |s| {
                    s.sign_out();
                })))
        }
        AuthStatus::Error(err) => any(column()
            .cross_axis(CrossAxisAlignment::Stretch)
            .gap(10.0)
            .child(label(err, 13.0, theme::RED).max_lines(3))
            .child(centered(pill("Try again", true, |s| {
                s.start_sign_in();
            })))),
    };
    any(Padding(EdgeInsets::symmetric(GUTTER, 8.0), body))
}

pub fn settings(s: &mut AppState) -> Node {
    any(scroll_view(
        column()
            .cross_axis(CrossAxisAlignment::Stretch)
            .child(back_bar("Settings"))
            .child(heading("Account", None))
            .child(account_section(s))
            .child(heading("Playback", None))
            .child(setting(
                "Skip non-music parts",
                "Talking and sponsor breaks, via SponsorBlock",
                s.skip_non_music,
                |s, v| s.skip_non_music = v,
            ))
            .child(setting(
                "Volume normalization",
                "Keep songs at a similar loudness",
                s.normalize,
                |s, v| s.normalize = v,
            ))
            .child(heading("About", None))
            .child(Padding(
                EdgeInsets::symmetric(GUTTER, 4.0),
                label(
                    "Mobile frontend for ytm-rs, built with Frust",
                    13.0,
                    theme::TEXT_DIM,
                )
                .max_lines(2),
            )),
    ))
}

pub fn together(_s: &mut AppState) -> Node {
    let button = |title: &str, fill| {
        tap(
            container(Padding(
                EdgeInsets::symmetric(20.0, 14.0),
                centered(bold(title, 15.0, theme::TEXT)),
            ))
            .fill(fill)
            .radius(12.0),
            |s| s.say("Jams need the ytm-rs relay client, not connected yet."),
        )
    };
    any(column()
        .cross_axis(CrossAxisAlignment::Stretch)
        .child(back_bar("Listen together"))
        .child(Padding(
            EdgeInsets::all(GUTTER),
            label("Start a jam and share the code. Up to 16 people hear the same song at the same moment.", 14.0, theme::TEXT_DIM).max_lines(4),
        ))
        .child(Padding(EdgeInsets::symmetric(GUTTER, 6.0), button("Start a jam", theme::RED)))
        .child(Padding(EdgeInsets::symmetric(GUTTER, 6.0), button("Join with a code", theme::CHIP))))
}
