use frust::{
    AsyncValue, CrossAxisAlignment, EdgeInsets, Padding, SizedBox, any, column, container, icon,
    row, scroll_view, text_input,
};
use frust_material::{ProgressValue, linear_progress};
use ytm_core::{Card as CoreCard, SearchPage, Target, Track as CoreTrack};

use super::widgets::*;
use super::{icons, theme};
use crate::collection::CollectionRoute;
use crate::model::{Card, CardKind, Track, clock};
use crate::state::{AppState, SearchFilter};

fn field(s: &mut AppState) -> Node {
    let mut line = row()
        .child(
            icon(icons::SEARCH.clone())
                .size(20.0)
                .color(theme::TEXT_DIM),
        )
        .flex(
            1,
            text_input(s.query.clone(), |s: &mut AppState, q| {
                s.set_search_query(q);
                s.refresh();
            })
            .placeholder("Songs, albums, artists")
            .placeholder_color(theme::TEXT_FAINT)
            .chromeless(),
        )
        .gap(8.0)
        .cross_axis(CrossAxisAlignment::Center);
    if !s.query.is_empty() {
        line = line.child(icon_tap(
            &icons::CLOSE,
            40.0,
            theme::TEXT_DIM,
            "Clear search",
            |s| {
                s.set_search_query(String::new());
            },
        ));
    }
    any(Padding(
        EdgeInsets {
            left: GUTTER,
            top: 12.0,
            right: GUTTER,
            bottom: 10.0,
        },
        container(Padding(EdgeInsets::symmetric(12.0, 2.0), line))
            .fill(theme::CHIP)
            .radius(12.0),
    ))
}

fn ui_track(track: &CoreTrack) -> Track {
    let artist = track.artist_line();
    let album = track
        .album
        .as_ref()
        .map(|album| album.name.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| track.title.clone());
    Track {
        id: track.id.clone(),
        title: track.title.clone(),
        artist,
        album,
        duration: track.duration.unwrap_or(0),
        plays: short_plays(track.plays),
        core_track: Some(track.clone()),
    }
}

fn short_plays(plays: Option<u64>) -> String {
    let Some(plays) = plays.filter(|n| *n > 0) else {
        return String::new();
    };
    let compact = |unit: u64, suffix: &str| {
        let whole = plays / unit;
        let tenths = (plays % unit) * 10 / unit;
        if tenths == 0 {
            format!("{whole}{suffix}")
        } else {
            format!("{whole}.{tenths}{suffix}")
        }
    };
    if plays >= 1_000_000_000 {
        compact(1_000_000_000, "B")
    } else if plays >= 1_000_000 {
        compact(1_000_000, "M")
    } else if plays >= 1_000 {
        compact(1_000, "K")
    } else {
        plays.to_string()
    }
}

fn supporting_line(track: &Track) -> String {
    if !track.plays.is_empty() {
        format!("{} • {} plays", track.artist, track.plays)
    } else if track.duration > 0 {
        format!("{} • {}", track.artist, clock(f64::from(track.duration)))
    } else {
        track.artist.clone()
    }
}

fn result_row(s: &mut AppState, track: &CoreTrack, selected: bool) -> Node {
    let display = ui_track(track);
    let cover = s.art(&display.album);
    let ink = if selected { theme::RED } else { theme::TEXT };
    let menu_track = display.clone();
    let play_track = track.clone();
    let body = row()
        .child(art_view(cover, 48.0, 5.0))
        .flex(
            1,
            column()
                .child(bold(display.title.clone(), 14.0, ink))
                .child(label(supporting_line(&display), 12.0, theme::TEXT_DIM))
                .gap(3.0),
        )
        .gap(12.0)
        .cross_axis(CrossAxisAlignment::Center);
    any(Padding(
        EdgeInsets::symmetric(GUTTER, 4.0),
        row()
            .flex(
                1,
                tap(container(body).fill(theme::CLEAR), move |s| {
                    if let Some(resolver) = s.resolver.as_ref() {
                        resolver.play(play_track.clone());
                    }
                }),
            )
            .child(icon_tap(
                &icons::MORE,
                36.0,
                theme::TEXT_DIM,
                "Song options",
                move |s| {
                    s.menu = Some(menu_track.clone());
                },
            ))
            .cross_axis(CrossAxisAlignment::Center),
    ))
}

fn prompt(s: &mut AppState) -> Node {
    let _ = s;
    any(Padding(
        EdgeInsets::all(GUTTER * 2.0),
        label(
            "Search across songs, albums, artists and playlists.",
            13.0,
            theme::TEXT_DIM,
        )
        .max_lines(3),
    ))
}

fn notice_line(text: String, color: frust::Color) -> Node {
    any(Padding(
        EdgeInsets::symmetric(GUTTER, 6.0),
        label(text, 12.0, color).max_lines(3),
    ))
}

fn results(
    s: &mut AppState,
    page: &SearchPage,
    filter: SearchFilter,
    resolving: Option<(String, String)>,
    resolve_error: Option<String>,
) -> Vec<Node> {
    let current_id = s.player.current().map(|track| track.id.clone());
    let resolving_id = resolving.as_ref().map(|(id, _)| id.as_str());
    let mut nodes: Vec<Node> = Vec::new();
    if let Some((_, title)) = resolving.as_ref() {
        nodes.push(notice_line(
            format!("Resolving \"{title}\"…"),
            theme::TEXT_DIM,
        ));
    }
    if let Some(message) = resolve_error {
        nodes.push(notice_line(message, theme::RED));
        nodes.push(any(Padding(
            EdgeInsets::symmetric(GUTTER, 4.0),
            row().child(pill("Retry play", false, |s| {
                if let Some(resolver) = s.resolver.as_ref() {
                    resolver.retry();
                }
            })),
        )));
    }
    if let Some(error) = s.player.error() {
        nodes.push(notice_line(
            format!("Playback error: {}", error.message),
            theme::RED,
        ));
    }
    let cards = card_results(s, &page.cards, filter);
    if !cards.is_empty() {
        nodes.push(strip(cards, 12.0));
    }
    for track in &page.tracks {
        let selected = current_id.as_deref() == Some(track.id.as_str())
            || resolving_id == Some(track.id.as_str());
        nodes.push(result_row(s, track, selected));
    }
    if page.continuation.is_some() {
        nodes.push(any(Padding(
            EdgeInsets::symmetric(GUTTER, 10.0),
            row().child(pill("Load more", false, |s| {
                if let Some(session) = s.search.as_ref() {
                    session.load_more();
                }
            })),
        )));
    }
    nodes
}

fn filtered_tracks(page: &SearchPage, filter: SearchFilter) -> Vec<CoreTrack> {
    match filter {
        SearchFilter::All | SearchFilter::Songs => page.tracks.clone(),
        SearchFilter::Albums | SearchFilter::Artists | SearchFilter::Playlists => Vec::new(),
    }
}

fn ui_card(card: &CoreCard) -> Option<(Card, CollectionRoute)> {
    let (kind, route) = match &card.target {
        Target::Album(id) => (CardKind::Album, CollectionRoute::Album(id.clone())),
        Target::Playlist(id) => (CardKind::Playlist, CollectionRoute::Playlist(id.clone())),
        Target::Artist(id) => (CardKind::Artist, CollectionRoute::Artist(id.clone())),
        Target::Song(_) => return None,
    };
    Some((
        Card {
            id: match &card.target {
                Target::Album(id) | Target::Playlist(id) | Target::Artist(id) => id.clone(),
                Target::Song(track) => track.id.clone(),
            },
            title: card.title.clone(),
            subtitle: card.subtitle.clone(),
            kind,
        },
        route,
    ))
}

fn card_results(s: &mut AppState, cards: &[CoreCard], filter: SearchFilter) -> Vec<Node> {
    cards
        .iter()
        .filter_map(ui_card)
        .filter(|(card, _)| match filter {
            SearchFilter::All => true,
            SearchFilter::Albums => card.kind == CardKind::Album,
            SearchFilter::Artists => card.kind == CardKind::Artist,
            SearchFilter::Playlists => card.kind == CardKind::Playlist,
            SearchFilter::Songs => false,
        })
        .map(|(card, route)| {
            let target = card.clone();
            tap(
                SizedBox(Some(148.0), None).child(
                    column()
                        .child(art_view(
                            s.art(&target.title),
                            148.0,
                            if target.kind == CardKind::Artist {
                                74.0
                            } else {
                                8.0
                            },
                        ))
                        .child(gap(8.0))
                        .child(bold(target.title.clone(), 13.0, theme::TEXT))
                        .child(label(target.subtitle.clone(), 12.0, theme::TEXT_DIM))
                        .cross_axis(if target.kind == CardKind::Artist {
                            CrossAxisAlignment::Center
                        } else {
                            CrossAxisAlignment::Start
                        }),
                ),
                move |s| s.open_collection(route.clone()),
            )
        })
        .collect()
}

pub fn view(s: &mut AppState) -> Node {
    use SearchFilter as F;
    use ytm_core::Filter as CoreFilter;
    let filters = [
        (F::All, "All"),
        (F::Songs, "Songs"),
        (F::Albums, "Albums"),
        (F::Artists, "Artists"),
        (F::Playlists, "Playlists"),
    ]
    .into_iter()
    .map(|(f, name)| {
        pill(name, s.filter == f, move |s| {
            s.filter = f;
            if let Some(session) = s.search.as_ref() {
                let filter = match f {
                    F::All => None,
                    F::Songs => Some(CoreFilter::Songs),
                    F::Albums => Some(CoreFilter::Albums),
                    F::Artists => Some(CoreFilter::Artists),
                    F::Playlists => Some(CoreFilter::Playlists),
                };
                session.set_filter(filter);
            }
        })
    })
    .collect();
    let mut col = column()
        .cross_axis(CrossAxisAlignment::Stretch)
        .child(field(s))
        .child(strip(filters, 8.0));

    if s.query.trim().is_empty() {
        return any(scroll_view(col.child(prompt(s))));
    }

    let Some(session) = s.search.as_ref() else {
        return any(scroll_view(col.child(notice_line(
            "Search is unavailable. Restart the app to try again.".into(),
            theme::TEXT_DIM,
        ))));
    };
    let state = session.state();
    let loading_more = session.loading_more();

    let (resolving, resolve_error) = match s.resolver.as_ref() {
        Some(resolver) => match resolver.state() {
            AsyncValue::Loading(_) => (
                resolver
                    .current_track()
                    .map(|track| (track.id.clone(), track.title.clone())),
                None,
            ),
            AsyncValue::Error(err) => (
                None,
                Some(format!(
                    "Could not play {}: {err}",
                    resolver
                        .current_track()
                        .map(|track| format!("\"{}\"", track.title))
                        .unwrap_or_else(|| "track".to_string())
                )),
            ),
            _ => (None, None),
        },
        None => (None, None),
    };

    match state {
        AsyncValue::Idle => {
            col = col.child(prompt(s));
        }
        AsyncValue::Loading(Some(page)) if loading_more => {
            for node in results(s, &page, s.filter, resolving.clone(), resolve_error.clone()) {
                col = col.child(node);
            }
            col = col.child(any(Padding(
                EdgeInsets::symmetric(GUTTER, 10.0),
                linear_progress(ProgressValue::Indeterminate),
            )));
        }
        AsyncValue::Loading(_) => {
            col = col
                .child(any(Padding(
                    EdgeInsets::symmetric(GUTTER, 16.0),
                    linear_progress(ProgressValue::Indeterminate),
                )))
                .child(notice_line(
                    "Searching YouTube Music…".into(),
                    theme::TEXT_DIM,
                ));
        }
        AsyncValue::Error(err) => {
            col = col
                .child(notice_line("Search failed".into(), theme::RED))
                .child(notice_line(err.to_string(), theme::TEXT_DIM))
                .child(any(Padding(
                    EdgeInsets::symmetric(GUTTER, 4.0),
                    row().child(pill("Retry", false, |s| {
                        if let Some(session) = s.search.as_ref() {
                            session.retry();
                        }
                    })),
                )));
        }
        AsyncValue::Ready(page) => {
            let tracks = filtered_tracks(&page, s.filter);
            let cards = card_results(s, &page.cards, s.filter);
            if tracks.is_empty() && cards.is_empty() {
                let message = match s.filter {
                    F::All | F::Songs => {
                        format!("No songs found for \"{}\".", s.query.trim())
                    }
                    F::Albums | F::Artists | F::Playlists => {
                        format!(
                            "No {} found for \"{}\".",
                            match s.filter {
                                F::Albums => "albums",
                                F::Artists => "artists",
                                F::Playlists => "playlists",
                                _ => "results",
                            },
                            s.query.trim()
                        )
                    }
                };
                col = col.child(notice_line(message, theme::TEXT_DIM));
                if page.continuation.is_some() {
                    col = col.child(any(Padding(
                        EdgeInsets::symmetric(GUTTER, 8.0),
                        row().child(pill("Load more", false, |s| {
                            if let Some(session) = s.search.as_ref() {
                                session.load_more();
                            }
                        })),
                    )));
                }
            } else {
                let page = SearchPage {
                    tracks,
                    cards: page.cards,
                    continuation: page.continuation,
                };
                for node in results(s, &page, s.filter, resolving, resolve_error) {
                    col = col.child(node);
                }
            }
        }
    }

    any(scroll_view(col.child(gap(24.0))))
}
