use frust::{
    AsyncValue, CrossAxisAlignment, EdgeInsets, Padding, any, column, icon, row, scroll_view,
};
use frust_material::{ProgressValue, linear_progress};

use super::widgets::*;
use super::{icons, theme};
use crate::home::ui_shelf;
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
    let mut col = column()
        .cross_axis(CrossAxisAlignment::Stretch)
        .child(header());
    let Some(session) = s.home.as_ref() else {
        col = col.child(label(
            "Home feed is unavailable. Restart the app to try again.",
            13.0,
            theme::TEXT_DIM,
        ));
        return any(scroll_view(col.child(gap(24.0))));
    };
    match session.state() {
        AsyncValue::Idle => {
            col = col.child(label(
                "Loading your YouTube Music feed…",
                13.0,
                theme::TEXT_DIM,
            ));
        }
        AsyncValue::Loading(page) => {
            if let Some(page) = page {
                let chips = page
                    .chips
                    .iter()
                    .enumerate()
                    .map(|(i, chip)| {
                        let on = s.chip == Some(i);
                        let params = chip.params.clone();
                        pill(chip.title.clone(), on, move |s| {
                            s.chip = (!on).then_some(i);
                            if let Some(session) = s.home.as_ref() {
                                session.set_chip(params.clone());
                            }
                        })
                    })
                    .collect();
                col = col.child(strip(chips, 8.0));
                for shelf in page.shelves.iter().filter_map(ui_shelf) {
                    for node in shelves(s, vec![shelf]) {
                        col = col.child(node);
                    }
                }
            }
            col = col
                .child(any(Padding(
                    EdgeInsets::symmetric(GUTTER, 16.0),
                    linear_progress(ProgressValue::Indeterminate),
                )))
                .child(label(
                    "Loading your YouTube Music feed…",
                    13.0,
                    theme::TEXT_DIM,
                ));
        }
        AsyncValue::Error(err) => {
            col = col
                .child(label("Home feed failed", 15.0, theme::RED))
                .child(label(err.to_string(), 13.0, theme::TEXT_DIM).max_lines(3))
                .child(Padding(
                    EdgeInsets::symmetric(GUTTER, 8.0),
                    pill("Retry", false, |s| {
                        if let Some(session) = s.home.as_ref() {
                            session.retry();
                        }
                    }),
                ));
        }
        AsyncValue::Ready(page) => {
            let chips = page
                .chips
                .iter()
                .enumerate()
                .map(|(i, chip)| {
                    let on = s.chip == Some(i);
                    let params = chip.params.clone();
                    pill(chip.title.clone(), on, move |s| {
                        s.chip = (!on).then_some(i);
                        if let Some(session) = s.home.as_ref() {
                            session.set_chip(params.clone());
                        }
                    })
                })
                .collect();
            col = col.child(strip(chips, 8.0));
            for shelf in page.shelves.iter().filter_map(ui_shelf) {
                for node in shelves(s, vec![shelf]) {
                    col = col.child(node);
                }
            }
            if page.shelves.is_empty() {
                col = col.child(label(
                    "No music is available in this feed.",
                    13.0,
                    theme::TEXT_DIM,
                ));
            }
            if page.continuation.is_some() {
                col = col.child(Padding(
                    EdgeInsets::symmetric(GUTTER, 10.0),
                    pill("Load more", false, |s| {
                        if let Some(session) = s.home.as_ref() {
                            session.load_more();
                        }
                    }),
                ));
            }
        }
    }
    any(scroll_view(col.child(gap(24.0))))
}
