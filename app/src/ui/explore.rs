use frust::{CrossAxisAlignment, EdgeInsets, Padding, any, column, container, row, scroll_view};

use super::widgets::*;
use super::{home, theme};
use crate::model::{Card, CardKind};
use crate::state::{AppState, Page};

const STRIPES: [(u8, u8, u8); 4] = [
    (255, 94, 98),
    (62, 142, 222),
    (250, 176, 59),
    (74, 196, 160),
];

fn mood(name: String, i: usize) -> Node {
    let (r, g, b) = STRIPES[i % STRIPES.len()];
    let target = Card {
        id: format!("mood:{name}"),
        title: name.clone(),
        subtitle: "Moods & genres".into(),
        kind: CardKind::Playlist,
    };
    tap(
        container(
            row()
                .child(
                    container(frust::SizedBox::<AppState>(Some(5.0), Some(48.0)))
                        .fill(frust::Color::from_rgb8(r, g, b)),
                )
                .flex(1, bold(name, 14.0, theme::TEXT))
                .gap(12.0)
                .cross_axis(CrossAxisAlignment::Center),
        )
        .fill(theme::CHIP)
        .radius(8.0),
        move |s| s.open(Page::Collection(target.clone())),
    )
}

pub fn view(s: &mut AppState) -> Node {
    let feed = s.source.explore();
    let mut col = column()
        .cross_axis(CrossAxisAlignment::Stretch)
        .child(Padding(
            EdgeInsets {
                left: GUTTER,
                top: 14.0,
                right: GUTTER,
                bottom: 0.0,
            },
            bold("Explore", 26.0, theme::TEXT),
        ));
    for node in home::shelves(s, feed) {
        col = col.child(node);
    }
    col = col.child(heading("Moods & genres", None));
    for (pair_index, pair) in s.source.moods().chunks(2).enumerate() {
        let mut line = row().gap(10.0);
        for (i, name) in pair.iter().enumerate() {
            line = line.flex(1, mood(name.clone(), pair_index * 2 + i));
        }
        col = col.child(Padding(EdgeInsets::symmetric(GUTTER, 5.0), line));
    }
    any(scroll_view(col.child(gap(24.0))))
}
