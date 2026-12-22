use frust::{AsyncValue, CrossAxisAlignment, EdgeInsets, Padding, any, column, row, scroll_view};
use frust_material::{ProgressValue, linear_progress};
use ytm_core::{Card as CoreCard, CollectionPage};

use super::theme;
use super::widgets::*;
use crate::auth::AuthStatus;
use crate::home::{ui_card, ui_track};
use crate::library::LibrarySession;
use crate::model::Track;
use crate::state::{AppState, LibTab};

fn loading_body(what: &str) -> Vec<Node> {
    vec![
        any(Padding(
            EdgeInsets::symmetric(GUTTER, 16.0),
            linear_progress(ProgressValue::Indeterminate),
        )),
        any(Padding(
            EdgeInsets::symmetric(GUTTER, 8.0),
            label(format!("Loading {what}…"), 13.0, theme::TEXT_DIM),
        )),
    ]
}

fn empty_body(message: &str) -> Vec<Node> {
    vec![any(Padding(
        EdgeInsets::all(GUTTER * 2.0),
        label(message, 13.0, theme::TEXT_DIM).max_lines(3),
    ))]
}

fn error_body(what: &str, err: &frust::TaskError, retry: fn(&LibrarySession)) -> Vec<Node> {
    vec![
        any(Padding(
            EdgeInsets::symmetric(GUTTER, 16.0),
            label(format!("{what} failed"), 15.0, theme::RED),
        )),
        any(Padding(
            EdgeInsets::symmetric(GUTTER, 8.0),
            label(err.to_string(), 13.0, theme::TEXT_DIM).max_lines(3),
        )),
        any(Padding(
            EdgeInsets::symmetric(GUTTER, 8.0),
            pill("Retry", false, move |s| {
                if let Some(session) = s.library.as_ref() {
                    retry(session);
                }
            }),
        )),
    ]
}

fn cards_grid(s: &mut AppState, cards: &[CoreCard]) -> Vec<Node> {
    cards
        .chunks(2)
        .map(|pair| {
            let mut line = row().gap(14.0);
            for core_card in pair {
                let card = ui_card(core_card);
                line = line.flex(1, centered(card_tile(s, &card, 156.0)));
            }
            if pair.len() == 1 {
                line = line.flex(1, gap(1.0));
            }
            any(Padding(EdgeInsets::symmetric(GUTTER, 8.0), line))
        })
        .collect()
}

fn cards_body(
    s: &mut AppState,
    state: AsyncValue<Vec<CoreCard>>,
    what: &str,
    empty: &str,
    retry: fn(&LibrarySession),
) -> Vec<Node> {
    match state {
        AsyncValue::Idle => loading_body(what),
        AsyncValue::Loading(None) => loading_body(what),
        AsyncValue::Loading(Some(cards)) => {
            let mut nodes = cards_grid(s, &cards);
            nodes.extend(loading_body(what));
            nodes
        }
        AsyncValue::Error(err) => error_body(what, &err, retry),
        AsyncValue::Ready(cards) => {
            if cards.is_empty() {
                empty_body(empty)
            } else {
                cards_grid(s, &cards)
            }
        }
    }
}

fn track_rows(s: &mut AppState, page: &CollectionPage) -> Vec<Node> {
    let tracks: Vec<Track> = page.tracks.iter().map(ui_track).collect();
    (0..tracks.len())
        .map(|i| {
            any(Padding(
                EdgeInsets::symmetric(GUTTER, 4.0),
                song_row(s, &tracks, i),
            ))
        })
        .collect()
}

fn tracks_body(
    s: &mut AppState,
    state: AsyncValue<CollectionPage>,
    what: &str,
    empty: &str,
    retry: fn(&LibrarySession),
    load_more: fn(&LibrarySession),
) -> Vec<Node> {
    match state {
        AsyncValue::Idle | AsyncValue::Loading(None) => loading_body(what),
        AsyncValue::Loading(Some(page)) => {
            let mut nodes = track_rows(s, &page);
            nodes.extend(loading_body(what));
            nodes
        }
        AsyncValue::Error(err) => error_body(what, &err, retry),
        AsyncValue::Ready(page) => {
            let mut nodes = track_rows(s, &page);
            if page.tracks.is_empty() {
                return empty_body(empty);
            }
            if page.continuation.is_some() {
                nodes.push(any(Padding(
                    EdgeInsets::symmetric(GUTTER, 10.0),
                    pill("Load more", false, move |s| {
                        if let Some(session) = s.library.as_ref() {
                            load_more(session);
                        }
                    }),
                )));
            }
            nodes
        }
    }
}

fn auth_prompt(s: &mut AppState) -> Vec<Node> {
    match s.auth_status() {
        AuthStatus::SignedIn(_) => Vec::new(),
        AuthStatus::SignedOut => vec![any(Padding(
            EdgeInsets {
                left: GUTTER,
                top: 12.0,
                right: GUTTER,
                bottom: 8.0,
            },
            column()
                .cross_axis(CrossAxisAlignment::Stretch)
                .gap(12.0)
                .child(
                    label(
                        "Sign in with your Google account to load your playlists, liked songs, saved songs, albums and artists.",
                        13.0,
                        theme::TEXT_DIM,
                    )
                    .max_lines(3),
                )
                .child(Padding(
                    EdgeInsets::symmetric(0.0, 4.0),
                    pill("Sign in with Google", true, |s| {
                        s.start_sign_in();
                    }),
                )),
        ))],
        AuthStatus::SigningIn => vec![any(Padding(
            EdgeInsets {
                left: GUTTER,
                top: 12.0,
                right: GUTTER,
                bottom: 8.0,
            },
            column()
                .cross_axis(CrossAxisAlignment::Stretch)
                .gap(12.0)
                .child(
                    label(
                        "Signing in with Google… complete login in the browser view.",
                        13.0,
                        theme::TEXT_DIM,
                    )
                    .max_lines(2),
                )
                .child(Padding(
                    EdgeInsets::symmetric(0.0, 4.0),
                    pill("Cancel sign-in", false, |s| {
                        s.cancel_sign_in();
                    }),
                )),
        ))],
        AuthStatus::Error(err) => vec![any(Padding(
            EdgeInsets {
                left: GUTTER,
                top: 12.0,
                right: GUTTER,
                bottom: 8.0,
            },
            column()
                .cross_axis(CrossAxisAlignment::Stretch)
                .gap(12.0)
                .child(label(err, 13.0, theme::RED).max_lines(3))
                .child(Padding(
                    EdgeInsets::symmetric(0.0, 4.0),
                    pill("Try again", true, |s| {
                        s.start_sign_in();
                    }),
                )),
        ))],
    }
}

fn unavailable_body() -> Vec<Node> {
    vec![any(Padding(
        EdgeInsets::symmetric(GUTTER, 16.0),
        label(
            "Library is unavailable. Restart the app to try again.",
            13.0,
            theme::TEXT_DIM,
        ),
    ))]
}

fn tab_body(s: &mut AppState) -> Vec<Node> {
    let tab = s.lib_tab;
    match tab {
        LibTab::Playlists => {
            let Some(state) = s.library.as_ref().map(LibrarySession::playlists_state) else {
                return unavailable_body();
            };
            cards_body(
                s,
                state,
                "playlists",
                "No playlists saved yet.",
                LibrarySession::retry_playlists,
            )
        }
        LibTab::Albums => {
            let Some(state) = s.library.as_ref().map(LibrarySession::albums_state) else {
                return unavailable_body();
            };
            cards_body(
                s,
                state,
                "albums",
                "No albums saved yet.",
                LibrarySession::retry_albums,
            )
        }
        LibTab::Artists => {
            let Some(state) = s.library.as_ref().map(LibrarySession::artists_state) else {
                return unavailable_body();
            };
            cards_body(
                s,
                state,
                "artists",
                "No artists followed yet.",
                LibrarySession::retry_artists,
            )
        }
        LibTab::Songs => {
            let Some(state) = s.library.as_ref().map(LibrarySession::songs_state) else {
                return unavailable_body();
            };
            tracks_body(
                s,
                state,
                "saved songs",
                "No songs saved to your library yet.",
                LibrarySession::retry_songs,
                LibrarySession::load_more_songs,
            )
        }
        LibTab::Liked => {
            let Some(state) = s.library.as_ref().map(LibrarySession::liked_state) else {
                return unavailable_body();
            };
            tracks_body(
                s,
                state,
                "Liked Music",
                "No liked songs yet.",
                LibrarySession::retry_liked,
                LibrarySession::load_more_liked,
            )
        }
    }
}

pub fn view(s: &mut AppState) -> Node {
    use LibTab as T;
    let tabs = [
        (T::Playlists, "Playlists"),
        (T::Liked, "Liked"),
        (T::Songs, "Songs"),
        (T::Albums, "Albums"),
        (T::Artists, "Artists"),
    ]
    .into_iter()
    .map(|(t, name)| pill(name, s.lib_tab == t, move |s| s.lib_tab = t))
    .collect();
    let body = if matches!(s.auth_status(), AuthStatus::SignedIn(_)) {
        tab_body(s)
    } else {
        auth_prompt(s)
    };
    let mut col = column()
        .cross_axis(CrossAxisAlignment::Stretch)
        .child(Padding(
            EdgeInsets {
                left: GUTTER,
                top: 14.0,
                right: GUTTER,
                bottom: 12.0,
            },
            bold("Library", 26.0, theme::TEXT),
        ))
        .child(strip(tabs, 8.0))
        .child(gap(10.0));
    for node in body {
        col = col.child(node);
    }
    any(scroll_view(col.child(gap(24.0))))
}
