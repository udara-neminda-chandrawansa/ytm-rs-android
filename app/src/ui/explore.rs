use frust::{
    AsyncValue, CrossAxisAlignment, EdgeInsets, FlexView, Padding, any, column, container, row,
    scroll_view,
};
use frust_material::{ProgressValue, linear_progress};

use super::widgets::*;
use super::{home, theme};
use crate::explore::CatalogRoute;
use crate::home::ui_shelf;
use crate::state::AppState;

fn mood(name: String, params: String, color: u32) -> Node {
    let r = ((color >> 16) & 0xff) as u8;
    let g = ((color >> 8) & 0xff) as u8;
    let b = (color & 0xff) as u8;
    let route = CatalogRoute::Mood {
        title: name.clone(),
        params,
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
        move |s| s.open_catalog(route.clone()),
    )
}

pub fn view(s: &mut AppState) -> Node {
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
    let Some(session) = s.explore.as_ref() else {
        col = col.child(label(
            "Explore feed is unavailable. Restart the app to try again.",
            13.0,
            theme::TEXT_DIM,
        ));
        return any(scroll_view(col.child(gap(24.0))));
    };
    match session.state() {
        AsyncValue::Idle => {
            col = col.child(label("Loading Explore…", 13.0, theme::TEXT_DIM));
        }
        AsyncValue::Loading(page) => {
            if let Some(page) = page {
                col = render_page(s, col, &page);
            }
            col = col
                .child(any(Padding(
                    EdgeInsets::symmetric(GUTTER, 16.0),
                    linear_progress(ProgressValue::Indeterminate),
                )))
                .child(label("Loading Explore…", 13.0, theme::TEXT_DIM));
        }
        AsyncValue::Error(err) => {
            col = col
                .child(label("Explore failed", 15.0, theme::RED))
                .child(label(err.to_string(), 13.0, theme::TEXT_DIM).max_lines(3))
                .child(Padding(
                    EdgeInsets::symmetric(GUTTER, 8.0),
                    pill("Retry", false, |s| {
                        if let Some(session) = s.explore.as_ref() {
                            session.retry();
                        }
                    }),
                ));
        }
        AsyncValue::Ready(page) => {
            col = render_page(s, col, &page);
            if page.navigation.is_empty() && page.shelves.is_empty() && page.moods.is_empty() {
                col = col.child(label(
                    "No Explore content is available.",
                    13.0,
                    theme::TEXT_DIM,
                ));
            }
        }
    }
    any(scroll_view(col.child(gap(24.0))))
}

fn render_page(
    s: &mut AppState,
    mut col: FlexView<AppState>,
    page: &ytm_core::ExplorePage,
) -> FlexView<AppState> {
    if !page.navigation.is_empty() {
        col = col.child(heading("Browse", None));
        let mut items = Vec::new();
        for button in &page.navigation {
            let title = button.title.clone();
            let lower = format!(
                "{} {}",
                title.to_lowercase(),
                button.browse_id.to_lowercase()
            );
            let route = if lower.contains("chart") {
                Some(CatalogRoute::Charts)
            } else if lower.contains("release") {
                Some(CatalogRoute::NewReleases)
            } else {
                None
            };
            let node = if let Some(route) = route {
                pill(title, false, move |s| s.open_catalog(route.clone()))
            } else {
                let title_for_notice = title.clone();
                pill(title, false, move |s| {
                    s.say(format!(
                        "{title_for_notice} is not available in this app yet."
                    ));
                })
            };
            items.push(node);
        }
        col = col.child(strip(items, 10.0));
    }

    for shelf in page.shelves.iter().filter_map(ui_shelf) {
        for node in home::shelves(s, vec![shelf]) {
            col = col.child(node);
        }
    }

    if !page.moods.is_empty() {
        col = col.child(heading("Moods & genres", None));
        for group in &page.moods {
            col = col.child(Padding(
                EdgeInsets::symmetric(GUTTER, 8.0),
                bold(group.title.clone(), 13.0, theme::TEXT_DIM),
            ));
            for pair in group.moods.chunks(2) {
                let mut line = row().gap(10.0);
                for item in pair {
                    let node = mood(item.title.clone(), item.params.clone(), item.color);
                    line = line.flex(1, node);
                }
                col = col.child(Padding(EdgeInsets::symmetric(GUTTER, 5.0), line));
            }
        }
    }
    col
}
