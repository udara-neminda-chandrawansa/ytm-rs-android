use frust::{CrossAxisAlignment, EdgeInsets, Padding, any, column, icon, row, scroll_view};

use super::widgets::*;
use super::{icons, theme};
use crate::model::{Shelf, ShelfKind};
use crate::state::{AppState, Page};

pub fn shelves(s: &mut AppState, shelves: Vec<Shelf>) -> Vec<Node> {
    shelves
        .iter()
        .flat_map(|shelf| {
            let head = heading(&shelf.title, shelf.strapline.as_deref());
            let body = match &shelf.kind {
                ShelfKind::Cards(cards) => card_strip(s, cards),
                ShelfKind::Songs(tracks) => song_columns(s, tracks),
            };
            [head, body]
        })
        .collect()
}

fn header() -> Node {
    any(Padding(
        EdgeInsets {
            left: GUTTER,
            top: 8.0,
            right: 8.0,
            bottom: 8.0,
        },
        row()
            .child(icon(icons::PLAY.clone()).size(20.0).color(theme::RED))
            .flex(1, bold("ytm-rs", 22.0, theme::TEXT))
            .child(icon_tap(
                &icons::TOGETHER,
                44.0,
                theme::TEXT,
                "Listen together",
                |s| s.open(Page::Together),
            ))
            .child(icon_tap(
                &icons::SETTINGS,
                44.0,
                theme::TEXT,
                "Settings",
                |s| s.open(Page::Settings),
            ))
            .gap(8.0)
            .cross_axis(CrossAxisAlignment::Center),
    ))
}

pub fn view(s: &mut AppState) -> Node {
    let chips = s
        .source
        .chips()
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            let on = s.chip == Some(i);
            pill(name, on, move |s| s.chip = (!on).then_some(i))
        })
        .collect();
    let feed = s.source.home(s.chip);
    let mut col = column()
        .cross_axis(CrossAxisAlignment::Stretch)
        .child(header())
        .child(strip(chips, 8.0));
    for node in shelves(s, feed) {
        col = col.child(node);
    }
    any(scroll_view(col.child(gap(24.0))))
}
