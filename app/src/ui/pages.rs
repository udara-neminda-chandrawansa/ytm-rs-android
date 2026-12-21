//! Screens stacked over the tabs: a collection, Settings and Listen together.

use frust::{
    CrossAxisAlignment, EdgeInsets, MainAxisAlignment, Padding, any, column, container, row,
    scroll_view,
};
use frust_material::switch;

use super::theme;
use super::widgets::*;
use crate::model::{Card, CardKind};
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

pub fn settings(s: &mut AppState) -> Node {
    any(scroll_view(
        column()
            .cross_axis(CrossAxisAlignment::Stretch)
            .child(back_bar("Settings"))
            .child(heading("Account", None))
            .child(centered(pill("Sign in with Google", true, |s| {
                s.say("Sign-in needs the ytm-rs backend, not connected yet.")
            })))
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
