//! The full-screen player, and the mini player that opens it.

use frust::{
    CrossAxisAlignment, EdgeInsets, MainAxisAlignment, Padding, SizedBox, any, column, container,
    row, scroll_view, slider,
};

use super::widgets::*;
use super::{icons, theme};
use crate::model::{Track, clock};
use crate::player::Repeat;
use crate::state::{AppState, NowView, Page};

/// The bar above the tabs: progress line, cover, title, like, play and next.
pub fn mini(s: &mut AppState, track: &Track) -> Node {
    let cover = s.art(&track.album);
    let liked = s.liked.contains(&track.id);
    let id = track.id.clone();
    let done = (s.player.progress() * 1000.0) as u32;
    let progress = row()
        .flex(
            done.max(1),
            container(SizedBox::<AppState>(None, Some(2.0))).fill(theme::TEXT),
        )
        .flex(
            (1000 - done).max(1),
            container(SizedBox::<AppState>(None, Some(2.0))).fill(theme::CHIP),
        );
    let info = row()
        .child(art_view(cover, &track.thumbs, 44.0, 5.0))
        .flex(
            1,
            column()
                .child(bold(track.title.clone(), 14.0, theme::TEXT))
                .child(label(track.artist.clone(), 12.0, theme::TEXT_DIM))
                .gap(2.0),
        )
        .gap(10.0)
        .cross_axis(CrossAxisAlignment::Center);
    let play = if s.player.playing {
        &*icons::PAUSE
    } else {
        &*icons::PLAY
    };
    any(container(
        column()
            .cross_axis(CrossAxisAlignment::Stretch)
            .child(progress)
            .child(Padding(
                EdgeInsets {
                    left: 12.0,
                    top: 8.0,
                    right: 4.0,
                    bottom: 8.0,
                },
                row()
                    .flex(
                        1,
                        tap(container(info).fill(theme::CLEAR), |s| {
                            s.open(Page::NowPlaying)
                        }),
                    )
                    .child(icon_tap(
                        if liked {
                            &icons::HEART_FULL
                        } else {
                            &icons::HEART
                        },
                        40.0,
                        if liked { theme::RED } else { theme::TEXT },
                        "Like",
                        move |s| s.toggle_like(&id),
                    ))
                    .child(icon_tap(play, 44.0, theme::TEXT, "Play or pause", |s| {
                        s.player.toggle()
                    }))
                    .child(icon_tap(&icons::NEXT, 40.0, theme::TEXT, "Next", |s| {
                        s.player.next()
                    }))
                    .cross_axis(CrossAxisAlignment::Center),
            )),
    )
    .fill(theme::SURFACE))
}

fn transport(s: &AppState) -> Node {
    let p = &s.player;
    let on = |b| if b { theme::RED } else { theme::TEXT_DIM };
    let play = if p.playing {
        &*icons::PAUSE
    } else {
        &*icons::PLAY
    };
    let repeat = if p.repeat == Repeat::One {
        &*icons::REPEAT_ONE
    } else {
        &*icons::REPEAT
    };
    let big = tap(
        container(
            SizedBox(Some(68.0), Some(68.0)).child(frust::Align(
                frust::Alignment::CENTER,
                frust::icon(play.clone())
                    .size(30.0)
                    .color(theme::BG)
                    .label("Play or pause"),
            )),
        )
        .fill(theme::TEXT)
        .radius(34.0),
        |s| s.player.toggle(),
    );
    any(row()
        .child(icon_tap(
            &icons::SHUFFLE,
            44.0,
            on(p.shuffle),
            "Shuffle",
            |s| s.player.toggle_shuffle(),
        ))
        .child(icon_tap(&icons::PREV, 52.0, theme::TEXT, "Previous", |s| {
            s.player.prev()
        }))
        .child(big)
        .child(icon_tap(&icons::NEXT, 52.0, theme::TEXT, "Next", |s| {
            s.player.next()
        }))
        .child(icon_tap(
            repeat,
            44.0,
            on(p.repeat != Repeat::Off),
            "Repeat",
            |s| s.player.cycle_repeat(),
        ))
        .main_axis(MainAxisAlignment::SpaceEvenly)
        .cross_axis(CrossAxisAlignment::Center))
}

fn seek_bar(s: &AppState, track: &Track) -> Node {
    any(column()
        .cross_axis(CrossAxisAlignment::Stretch)
        .child(
            slider(s.player.progress(), |s: &mut AppState, v| {
                s.player.seek(v);
                s.refresh();
            })
            .label("Seek"),
        )
        .child(
            row()
                .child(label(clock(s.player.position), 12.0, theme::TEXT_DIM))
                .child(label(
                    clock(f64::from(track.duration)),
                    12.0,
                    theme::TEXT_DIM,
                ))
                .main_axis(MainAxisAlignment::SpaceBetween),
        ))
}

fn cover_view(s: &mut AppState, track: &Track) -> Node {
    let cover = s.art(&track.album);
    let liked = s.liked.contains(&track.id);
    let id = track.id.clone();
    any(column()
        .cross_axis(CrossAxisAlignment::Stretch)
        .flex(1, centered(art_view(cover, &track.thumbs, 310.0, 12.0)))
        .child(gap(14.0))
        .child(
            row()
                .flex(
                    1,
                    column()
                        .child(bold(track.title.clone(), 24.0, theme::TEXT))
                        .child(label(track.artist.clone(), 15.0, theme::TEXT_DIM))
                        .gap(4.0),
                )
                .child(icon_tap(
                    if liked {
                        &icons::HEART_FULL
                    } else {
                        &icons::HEART
                    },
                    48.0,
                    if liked { theme::RED } else { theme::TEXT },
                    "Like",
                    move |s| s.toggle_like(&id),
                ))
                .cross_axis(CrossAxisAlignment::Center),
        ))
}

/// Lyrics were not extracted with the anonymous playback slice; show an
/// explicit empty state rather than invented lines.
fn lyrics_view(_s: &mut AppState, _track: &Track) -> Node {
    any(scroll_view(Padding(
        EdgeInsets::symmetric(GUTTER, 24.0),
        label(
            "Lyrics aren't available for this track yet.",
            15.0,
            theme::TEXT_DIM,
        )
        .max_lines(3),
    )))
}

fn queue_view(s: &mut AppState) -> Node {
    let Some(queue_session) = s.queue.as_ref() else {
        return any(column().child(label("Queue isn't connected yet.", 14.0, theme::TEXT_DIM)));
    };
    let queue = queue_session.queue();
    let current = queue.current_index().unwrap_or(0);
    let entries = queue.entries().to_vec();
    let mut col = column().cross_axis(CrossAxisAlignment::Stretch).gap(8.0);
    for (i, entry) in entries.iter().enumerate() {
        let track = &entry.track;
        let album_name = track.album.as_ref().map(|a| a.name.as_str()).unwrap_or("");
        let artist_name = track.artists.first().map(|a| a.name.as_str()).unwrap_or("");
        let duration_secs = track.duration.unwrap_or(0) as f64;
        let cover = s.art(album_name);
        let ink = if i == current {
            theme::RED
        } else {
            theme::TEXT
        };
        col = col.child(
            container(
                row()
                    .flex(
                        1,
                        tap(
                            container(
                                row()
                                    .child(art_view(cover, &track.thumbs, 46.0, 5.0))
                                    .flex(
                                        1,
                                        column().child(bold(track.title.clone(), 14.0, ink)).child(
                                            label(artist_name.to_string(), 12.0, theme::TEXT_DIM),
                                        ),
                                    )
                                    .child(label(clock(duration_secs), 12.0, theme::TEXT_FAINT))
                                    .gap(12.0)
                                    .cross_axis(CrossAxisAlignment::Center),
                            )
                            .fill(theme::CLEAR),
                            move |s| {
                                if let Some(q) = s.queue.as_ref() {
                                    q.jump_to(i);
                                }
                            },
                        ),
                    )
                    .child(icon_tap(
                        &icons::CLOSE,
                        32.0,
                        theme::TEXT_DIM,
                        "Remove from queue",
                        move |s| {
                            if let Some(q) = s.queue.as_ref() {
                                q.remove(i);
                            }
                        },
                    ))
                    .child(if i > 0 {
                        Some(icon_tap(
                            &icons::UP,
                            28.0,
                            theme::TEXT_DIM,
                            "Move up",
                            move |s| {
                                if let Some(q) = s.queue.as_ref() {
                                    q.reorder(i, i - 1);
                                }
                            },
                        ))
                    } else {
                        None
                    })
                    .child(if i + 1 < entries.len() {
                        Some(icon_tap(
                            &icons::DOWN,
                            28.0,
                            theme::TEXT_DIM,
                            "Move down",
                            move |s| {
                                if let Some(q) = s.queue.as_ref() {
                                    q.reorder(i, i + 1);
                                }
                            },
                        ))
                    } else {
                        None
                    })
                    .cross_axis(CrossAxisAlignment::Center),
            )
            .fill(theme::CLEAR),
        );
    }
    any(scroll_view(col))
}

pub fn view(s: &mut AppState) -> Node {
    let Some(track) = s.player.current().cloned() else {
        return any(column().child(back_bar("Now playing")));
    };
    let view = s.now_view;
    let toggle = |target: NowView, name: &str| {
        pill(name, view == target, move |s| {
            s.now_view = if s.now_view == target {
                NowView::Cover
            } else {
                target
            };
        })
    };
    let menu_track = track.clone();
    let header = row()
        .child(icon_tap(
            &icons::DOWN,
            44.0,
            theme::TEXT,
            "Close player",
            AppState::go_back,
        ))
        .flex(
            1,
            row()
                .child(toggle(NowView::Lyrics, "Lyrics"))
                .child(toggle(NowView::UpNext, "Up next"))
                .gap(8.0)
                .main_axis(MainAxisAlignment::Center),
        )
        .child(icon_tap(
            &icons::MORE,
            44.0,
            theme::TEXT,
            "Song options",
            move |s| s.menu = Some(menu_track.clone()),
        ))
        .cross_axis(CrossAxisAlignment::Center);
    let body = match view {
        NowView::Cover => cover_view(s, &track),
        NowView::Lyrics => lyrics_view(s, &track),
        NowView::UpNext => queue_view(s),
    };
    any(Padding(
        EdgeInsets {
            left: 20.0,
            top: 6.0,
            right: 20.0,
            bottom: 20.0,
        },
        column()
            .cross_axis(CrossAxisAlignment::Stretch)
            .child(header)
            .child(gap(8.0))
            .flex(1, body)
            .child(gap(12.0))
            .child(seek_bar(s, &track))
            .child(gap(10.0))
            .child(transport(s)),
    ))
}
