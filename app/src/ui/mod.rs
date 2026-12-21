//! The shell: the current screen, the mini player, the bottom tabs and the song sheet.

pub mod art;
mod explore;
mod home;
mod icons;
mod library;
mod now_playing;
mod pages;
mod search;
pub mod theme;
mod widgets;

use frust::{
    Alignment, CrossAxisAlignment, EdgeInsets, MainAxisAlignment, Padding, any, colored_box,
    column, container, icon, indexed_stack, row, safe_area, stack,
};

use crate::model::Track;
use crate::state::{AppState, Page, Tab};
use widgets::*;

fn tab_bar(s: &AppState) -> Node {
    let mut line = row().cross_axis(CrossAxisAlignment::Center);
    let tabs = [
        (Tab::Home, "Home", &*icons::HOME),
        (Tab::Explore, "Explore", &*icons::EXPLORE),
        (Tab::Search, "Search", &*icons::SEARCH),
        (Tab::Library, "Library", &*icons::LIBRARY),
    ];
    for (tab, name, glyph) in tabs {
        let ink = if s.tab == tab {
            theme::TEXT
        } else {
            theme::TEXT_FAINT
        };
        let item = column()
            .child(icon(glyph.clone()).size(23.0).color(ink))
            .child(label(name, 11.0, ink))
            .gap(4.0)
            .cross_axis(CrossAxisAlignment::Center);
        line = line.flex(
            1,
            tap(
                container(Padding(
                    EdgeInsets::symmetric(0.0, 9.0),
                    centered_line(item),
                ))
                .fill(theme::CLEAR),
                move |s| s.select_tab(tab),
            ),
        );
    }
    any(container(line).fill(theme::BAR))
}

/// Centres a view across its flex slot without taking the full height.
fn centered_line<V: frust::View<AppState>>(child: V) -> Node {
    any(row().main_axis(MainAxisAlignment::Center).child(child))
}

fn sheet_item(
    glyph: &frust::IconData,
    name: &str,
    on_tap: impl Fn(&mut AppState) + 'static,
) -> Node {
    tap(
        container(Padding(
            EdgeInsets::symmetric(20.0, 14.0),
            row()
                .child(icon(glyph.clone()).size(22.0).color(theme::TEXT))
                .flex(1, label(name, 15.0, theme::TEXT))
                .gap(16.0)
                .cross_axis(CrossAxisAlignment::Center),
        ))
        .fill(theme::CLEAR),
        on_tap,
    )
}

fn song_sheet(track: Track) -> Node {
    let (next, like, download) = (track.clone(), track.id.clone(), track.id.clone());
    let sheet = column()
        .cross_axis(CrossAxisAlignment::Stretch)
        .child(Padding(
            EdgeInsets::all(20.0),
            column()
                .child(bold(track.title.clone(), 17.0, theme::TEXT))
                .child(label(track.artist.clone(), 13.0, theme::TEXT_DIM)),
        ))
        .child(sheet_item(&icons::QUEUE, "Play next", move |s| {
            s.play_next(next.clone());
        }))
        .child(sheet_item(&icons::PLAY, "Start radio", move |s| {
            s.say("Start radio isn't connected yet.");
            s.menu = None;
        }))
        .child(sheet_item(&icons::HEART, "Like or unlike", move |s| {
            s.toggle_like(&like);
            s.menu = None;
        }))
        .child(sheet_item(&icons::DOWNLOAD, "Download", move |s| {
            s.downloaded.insert(download.clone());
            s.menu = None;
            s.say("Marked for download. Saving files needs the ytm-rs backend.");
        }))
        .child(gap(12.0));
    let scrim = tap(
        colored_box()
            .fill(frust::Color::from_rgba8(0, 0, 0, 160))
            .expand(),
        |s| s.menu = None,
    );
    // The sheet swallows taps so they don't reach the scrim.
    let panel = tap(
        container(safe_area(sheet).top(false))
            .fill(theme::SURFACE)
            .radius(18.0),
        |_| {},
    );
    any(stack()
        .child(scrim)
        .child(frust::Align(Alignment { x: 0.0, y: 1.0 }, panel)))
}

pub type Root = widgets::Node;

pub fn root(s: &mut AppState) -> Root {
    let page = s.pages.last().cloned();
    let full_player = page == Some(Page::NowPlaying);
    let screen = match &page {
        Some(Page::NowPlaying) => now_playing::view(s),
        Some(Page::Collection(card)) => pages::collection(s, card),
        Some(Page::CoreCollection(route)) => pages::core_collection(s, route),
        Some(Page::Catalog(route)) => pages::catalog(s, route),
        Some(Page::Settings) => pages::settings(s),
        Some(Page::Together) => pages::together(s),
        None => match s.tab {
            Tab::Home => home::view(s),
            Tab::Explore => explore::view(s),
            Tab::Search => search::view(s),
            Tab::Library => library::view(s),
        },
    };
    // One slot per screen, so one screen's scroll offset never carries into another.
    // Empty slots cost nothing.
    let slot = match &page {
        None => s.tab as usize,
        Some(Page::NowPlaying) => 4 + s.now_view as usize,
        Some(_) => 7 + s.pages.len() % 2,
    };
    let mut screen = Some(screen);
    let mut body = indexed_stack(Some(slot));
    for i in 0..9 {
        body = body.child(match screen.take_if(|_| i == slot) {
            Some(view) => view,
            None => gap(0.0),
        });
    }
    let mut shell = column()
        .cross_axis(CrossAxisAlignment::Stretch)
        .flex(1, body);
    if let Some(notice) = s.notice.as_ref() {
        shell = shell.child(any(container(Padding(
            EdgeInsets::symmetric(GUTTER, 8.0),
            label(notice.clone(), 12.0, theme::TEXT_DIM).max_lines(2),
        ))
        .fill(theme::SURFACE)));
    }
    if !full_player {
        if let Some(track) = s.player.current().cloned() {
            shell = shell.child(now_playing::mini(s, &track));
        }
        shell = shell.child(tab_bar(s));
    }
    let mut layers = stack().child(container(safe_area(shell)).fill(theme::BG).expand());
    if let Some(track) = s.menu.clone() {
        layers = layers.child(song_sheet(track));
    }
    any(layers)
}
