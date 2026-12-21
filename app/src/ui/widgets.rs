//! Small building blocks shared by every screen. Touch targets are at least 44 units.

use frust::{
    Alignment, AnyView, Color, CrossAxisAlignment, EdgeInsets, GestureDetector, IconData, Image,
    ImageFit, ImageSource, MainAxisAlignment, Padding, SizedBox, TextView, View, any, clip, column,
    container, icon, item_strip, row, stack, text,
};

use frust::authoring::text::{FontWeight, TextOverflow};
use frust_network_image::network_image;
use ytm_core::{Thumb, pick, sized};

use super::{icons, theme};
use crate::model::{Card, CardKind, Track};
use crate::state::AppState;

pub type Node = AnyView<AppState>;

pub const GUTTER: f64 = 16.0;

/// One line, cut with an ellipsis.
pub fn label(s: impl Into<String>, size: f32, color: Color) -> TextView {
    text(s)
        .size(size)
        .color(color)
        .max_lines(1)
        .overflow(TextOverflow::Ellipsis)
}

pub fn bold(s: impl Into<String>, size: f32, color: Color) -> TextView {
    label(s, size, color).weight(FontWeight::BOLD)
}

pub fn gap(h: f64) -> Node {
    any(SizedBox::<AppState>(Some(1.0), Some(h)))
}

pub fn centered<V: View<AppState>>(child: V) -> Node {
    any(stack().child(frust::Align(Alignment::CENTER, child)))
}

pub fn tap<V: View<AppState>>(child: V, on_tap: impl Fn(&mut AppState) + 'static) -> Node {
    any(GestureDetector(child).on_tap(move |s: &mut AppState| {
        on_tap(s);
        s.refresh();
    }))
}

/// A round touch target of `size` with a centred glyph.
pub fn icon_tap(
    glyph: &IconData,
    size: f64,
    color: Color,
    name: &str,
    on_tap: impl Fn(&mut AppState) + 'static,
) -> Node {
    tap(
        SizedBox(Some(size.max(44.0)), Some(size.max(44.0))).child(frust::Align(
            Alignment::CENTER,
            icon(glyph.clone())
                .size(size * 0.55)
                .color(color)
                .label(name),
        )),
        on_tap,
    )
}

pub fn art_view(source: ImageSource, thumbs: &[Thumb], size: f64, radius: f64) -> Node {
    let px = (size * 2.0).round().max(1.0) as u32;
    let image = if let Some(url) = pick(thumbs, px) {
        any(network_image(sized(url, px))
            .placeholder(Image(source.clone()).fit(ImageFit::Cover))
            .error(Image(source).fit(ImageFit::Cover))
            .fit(ImageFit::Cover)
            .target_px(px, px)
            .semantic_label("Cover art"))
    } else {
        any(Image(source).fit(ImageFit::Cover))
    };
    any(clip(SizedBox(Some(size), Some(size)).child(image)).radius(radius))
}

pub fn pill(title: impl Into<String>, on: bool, on_tap: impl Fn(&mut AppState) + 'static) -> Node {
    let (fill, ink) = if on {
        (theme::TEXT, theme::BG)
    } else {
        (theme::CHIP, theme::TEXT)
    };
    tap(
        container(Padding(
            EdgeInsets::symmetric(16.0, 9.0),
            bold(title, 13.0, ink),
        ))
        .fill(fill)
        .radius(10.0),
        on_tap,
    )
}

/// A side-scrolling row of views, each as wide as it asks to be.
pub fn strip(items: Vec<Node>, spacing: f64) -> Node {
    any(
        item_strip(items.into_iter().enumerate().map(|(i, v)| (i as u64, v)))
            .gap(spacing)
            .insets(GUTTER, GUTTER)
            .hug_cross(true),
    )
}

pub fn heading(title: &str, strapline: Option<&str>) -> Node {
    let mut col = column();
    if let Some(s) = strapline {
        col = col.child(label(s, 11.0, theme::TEXT_DIM));
    }
    any(Padding(
        EdgeInsets {
            left: GUTTER,
            top: 20.0,
            right: GUTTER,
            bottom: 10.0,
        },
        col.child(bold(title, 21.0, theme::TEXT)),
    ))
}

/// A song row: cover, title, artist and plays, then the options button.
pub fn song_row(s: &mut AppState, list: &[Track], index: usize) -> Node {
    let track = list[index].clone();
    let cover = s.art(&track.album);
    let current = s.player.current().is_some_and(|t| t.id == track.id);
    let ink = if current { theme::RED } else { theme::TEXT };
    let menu_track = track.clone();
    let body = row()
        .child(art_view(cover, &track.thumbs, 48.0, 5.0))
        .flex(
            1,
            column()
                .child(bold(track.title.clone(), 14.0, ink))
                .child(label(
                    format!("{} • {} plays", track.artist, track.plays),
                    12.0,
                    theme::TEXT_DIM,
                ))
                .gap(3.0),
        )
        .gap(12.0)
        .cross_axis(CrossAxisAlignment::Center);
    any(row()
        .flex(
            1,
            tap(container(body).fill(theme::CLEAR), move |s| {
                if let Some(core_track) = track.core_track.clone()
                    && let Some(resolver) = s.resolver.as_ref()
                {
                    resolver.play(core_track);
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
        .cross_axis(CrossAxisAlignment::Center))
}

/// A square (round for artists) card that opens its collection.
pub fn card_tile(s: &mut AppState, card: &Card, width: f64) -> Node {
    let cover = s.art(&card.title);
    let round = card.kind == CardKind::Artist;
    let radius = if round { width / 2.0 } else { 8.0 };
    let target = card.clone();
    tap(
        SizedBox(Some(width), None).child(
            column()
                .child(art_view(cover, &card.thumbs, width, radius))
                .child(gap(8.0))
                .child(bold(card.title.clone(), 13.0, theme::TEXT))
                .child(label(card.subtitle.clone(), 12.0, theme::TEXT_DIM))
                .cross_axis(if round {
                    CrossAxisAlignment::Center
                } else {
                    CrossAxisAlignment::Start
                }),
        ),
        move |s| s.open_target(target.target.clone()),
    )
}

pub fn card_strip(s: &mut AppState, cards: &[Card]) -> Node {
    let items = cards.iter().map(|c| card_tile(s, c, 148.0)).collect();
    strip(items, 12.0)
}

/// Quick picks: columns of four rows, swiped sideways, with the next column peeking in.
pub fn song_columns(s: &mut AppState, tracks: &[Track]) -> Node {
    let columns = (0..tracks.len())
        .step_by(4)
        .map(|start| {
            let mut col = column().gap(8.0);
            for i in start..(start + 4).min(tracks.len()) {
                col = col.child(song_row(s, tracks, i));
            }
            any(SizedBox(Some(310.0), None).child(col))
        })
        .collect();
    strip(columns, 14.0)
}

/// A top bar for stacked pages.
pub fn back_bar(title: &str) -> Node {
    any(row()
        .child(icon_tap(
            &icons::BACK,
            44.0,
            theme::TEXT,
            "Back",
            AppState::go_back,
        ))
        .flex(1, bold(title, 18.0, theme::TEXT))
        .gap(4.0)
        .cross_axis(CrossAxisAlignment::Center)
        .main_axis(MainAxisAlignment::Start))
}
