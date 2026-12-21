use frust::{CrossAxisAlignment, EdgeInsets, Padding, any, column, row, scroll_view};

use super::theme;
use super::widgets::*;
use crate::model::{CardKind, Track};
use crate::state::{AppState, LibTab};

fn song_list(s: &mut AppState, tracks: Vec<Track>, empty: &str) -> Vec<Node> {
    if tracks.is_empty() {
        return vec![any(Padding(
            EdgeInsets::all(GUTTER * 2.0),
            label(empty, 13.0, theme::TEXT_DIM).max_lines(3),
        ))];
    }
    (0..tracks.len())
        .map(|i| {
            any(Padding(
                EdgeInsets::symmetric(GUTTER, 4.0),
                song_row(s, &tracks, i),
            ))
        })
        .collect()
}

fn grid(s: &mut AppState, kind: CardKind) -> Vec<Node> {
    let cards = s.source.cards(kind);
    cards
        .chunks(2)
        .map(|pair| {
            let mut line = row().gap(14.0);
            for card in pair {
                line = line.flex(1, centered(card_tile(s, card, 156.0)));
            }
            if pair.len() == 1 {
                line = line.flex(1, gap(1.0));
            }
            any(Padding(EdgeInsets::symmetric(GUTTER, 8.0), line))
        })
        .collect()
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
    let body = match s.lib_tab {
        T::Playlists => grid(s, CardKind::Playlist),
        T::Albums => grid(s, CardKind::Album),
        T::Artists => grid(s, CardKind::Artist),
        T::Songs => {
            let all = s.source.songs();
            song_list(s, all, "No saved songs yet.")
        }
        T::Liked => {
            let liked = s
                .source
                .songs()
                .into_iter()
                .filter(|t| s.liked.contains(&t.id))
                .collect();
            song_list(
                s,
                liked,
                "Songs you like show up here. Tap the heart on Now playing.",
            )
        }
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
