//! Search destination: a controlled Material 3 text field over the anonymous
//! catalog session, with explicit prompt, loading, empty, error and ready
//! states plus pagination.

use frust::{
    AnyView, AsyncValue, CrossAxisAlignment, EdgeInsets, Padding, View, any, column, icon,
    scroll_view, text,
};
use frust_material::{
    ProgressValue, TextFieldVariant, card_list_items, icons, linear_progress, list_item,
    outlined_button, outlined_card, text_field,
};
use ytm_core::{PlaybackSnapshot, PlaybackStatus, SearchPage, Track};

use crate::app::AppState;
use crate::playback::PlaybackResolver;
use crate::search::SearchSession;

pub fn search_screen(state: &AppState) -> impl View<AppState> {
    let query = state.search_query.trim().to_string();
    let snapshot = state
        .playback
        .as_ref()
        .map(|playback| playback.snapshot())
        .unwrap_or_default();
    let resolver = state.resolver.as_ref();
    let body: AnyView<AppState> = if query.is_empty() {
        any(prompt_card())
    } else if let Some(session) = state.search.as_ref() {
        search_body(&query, session, resolver, &snapshot)
    } else {
        any(unavailable_card())
    };

    Padding(
        EdgeInsets::all(16.0),
        scroll_view(
            column::<AppState>()
                .cross_axis(CrossAxisAlignment::Stretch)
                .gap(16.0)
                .child(
                    text_field::<AppState, _>(state.search_query.clone(), |state, value| {
                        state.search_query = value;
                        if let Some(session) = state.search.as_ref() {
                            session.set_query(&state.search_query);
                        }
                    })
                    .label("Search YouTube Music")
                    .supporting_text("Search songs in the anonymous YouTube Music catalog")
                    .variant(TextFieldVariant::Outlined)
                    .leading(icon(icons::SEARCH)),
                )
                .child(body),
        ),
    )
}

fn search_body(
    query: &str,
    session: &SearchSession,
    resolver: Option<&PlaybackResolver>,
    snapshot: &PlaybackSnapshot,
) -> AnyView<AppState> {
    let loading_more = session.loading_more();
    match session.state() {
        AsyncValue::Idle => any(prompt_card()),
        AsyncValue::Loading(Some(page)) if loading_more && !page.tracks.is_empty() => {
            any(results_card(
                query,
                page,
                Some("Loading more songs…"),
                false,
                resolver,
                snapshot,
            ))
        }
        AsyncValue::Loading(_) => any(loading_card(query)),
        AsyncValue::Ready(page) if page.tracks.is_empty() => {
            any(empty_card(query, page.continuation.is_some()))
        }
        AsyncValue::Ready(page) => any(results_card(query, page, None, true, resolver, snapshot)),
        AsyncValue::Error(err) => any(error_card(query, loading_more, &err.to_string())),
    }
}

fn prompt_card() -> impl View<AppState> {
    outlined_card(Padding(
        EdgeInsets::all(16.0),
        column::<AppState>()
            .cross_axis(CrossAxisAlignment::Stretch)
            .gap(8.0)
            .child(text("Search YouTube Music").size(20.0))
            .child(
                text(
                    "Type a song, album, artist or playlist. Results come from the anonymous YouTube Music catalog; no account is needed and no credentials are stored.",
                )
                .size(14.0),
            ),
    ))
}

fn unavailable_card() -> impl View<AppState> {
    outlined_card(Padding(
        EdgeInsets::all(16.0),
        column::<AppState>()
            .cross_axis(CrossAxisAlignment::Stretch)
            .gap(8.0)
            .child(text("Search is unavailable").size(20.0))
            .child(
                text("The catalog session was not initialized by the app shell. Restart the app to try again.")
                    .size(14.0),
            ),
    ))
}

fn loading_card(query: &str) -> impl View<AppState> {
    outlined_card(Padding(
        EdgeInsets::all(16.0),
        column::<AppState>()
            .cross_axis(CrossAxisAlignment::Stretch)
            .gap(12.0)
            .child(text(format!("Searching for \"{query}\"")).size(20.0))
            .child(linear_progress(ProgressValue::Indeterminate))
            .child(text("Requesting songs from YouTube Music…").size(14.0)),
    ))
}

fn empty_card(query: &str, has_more: bool) -> impl View<AppState> {
    let mut content = column::<AppState>()
        .cross_axis(CrossAxisAlignment::Stretch)
        .gap(8.0)
        .child(text(format!("No songs found for \"{query}\"")).size(20.0))
        .child(
            text("Try another spelling or fewer words. This was an answer from the catalog, not a failed request.")
                .size(14.0),
        );
    if has_more {
        content = content.child(outlined_button::<AppState, _>(
            "Load more",
            |state: &mut AppState| {
                if let Some(session) = state.search.as_ref() {
                    session.load_more();
                }
            },
        ));
    }
    outlined_card(Padding(EdgeInsets::all(16.0), content))
}

fn error_card(query: &str, loading_more: bool, message: &str) -> impl View<AppState> {
    let title = if loading_more {
        format!("Could not load more results for \"{query}\"")
    } else {
        format!("Search failed for \"{query}\"")
    };
    outlined_card(Padding(
        EdgeInsets::all(16.0),
        column::<AppState>()
            .cross_axis(CrossAxisAlignment::Stretch)
            .gap(8.0)
            .child(text(title).size(20.0))
            .child(text(message.to_string()).size(14.0))
            .child(outlined_button::<AppState, _>(
                "Retry",
                |state: &mut AppState| {
                    if let Some(session) = state.search.as_ref() {
                        session.retry();
                    }
                },
            )),
    ))
}

fn results_card(
    query: &str,
    page: SearchPage,
    status: Option<&str>,
    allow_more: bool,
    resolver: Option<&PlaybackResolver>,
    snapshot: &PlaybackSnapshot,
) -> impl View<AppState> {
    let count = page.tracks.len();
    let heading = match count {
        1 => format!("1 song for \"{query}\""),
        n => format!("{n} songs for \"{query}\""),
    };
    let has_more = allow_more && page.continuation.is_some();
    let can_play = resolver.is_some();

    let mut resolving: Option<Track> = None;
    let mut resolve_error: Option<String> = None;
    if let Some(resolver) = resolver {
        match resolver.state() {
            AsyncValue::Loading(_) => resolving = resolver.current_track(),
            AsyncValue::Error(err) => {
                resolve_error = Some(match resolver.current_track() {
                    Some(track) => format!("Could not play \"{}\": {err}", track.title),
                    None => format!("Could not play track: {err}"),
                });
            }
            _ => {}
        }
    }

    let mut content = column::<AppState>()
        .cross_axis(CrossAxisAlignment::Stretch)
        .gap(12.0)
        .child(text(heading).size(18.0));

    if can_play {
        content = content.child(
            text("Tap a song to resolve and play it through the Android media service.").size(12.0),
        );
    }

    if let Some(status) = status {
        content = content
            .child(linear_progress(ProgressValue::Indeterminate))
            .child(text(status.to_string()).size(14.0));
    }

    if let Some(track) = resolving.as_ref() {
        content = content
            .child(linear_progress(ProgressValue::Indeterminate))
            .child(text(format!("Resolving \"{}\"…", track.title)).size(14.0));
    }

    if let Some(message) = resolve_error {
        content = content.child(text(message).size(14.0));
        if can_play {
            content = content.child(outlined_button::<AppState, _>(
                "Retry play",
                |state: &mut AppState| {
                    if let Some(resolver) = state.resolver.as_ref() {
                        resolver.retry();
                    }
                },
            ));
        }
    }

    if let Some(item) = snapshot.current.as_ref()
        && !matches!(
            snapshot.status,
            PlaybackStatus::Idle | PlaybackStatus::Error
        )
    {
        content = content.child(
            text(format!(
                "Player: {} — {}",
                playback_status_label(snapshot.status),
                item.title
            ))
            .size(14.0),
        );
    }

    if let Some(error) = snapshot.error.as_ref() {
        content = content.child(text(format!("Playback error: {}", error.message)).size(14.0));
    }

    let current_id = snapshot.current.as_ref().map(|item| item.id.as_str());
    content = content.child(card_list_items(page.tracks.iter().map(|track| {
        let selected = current_id == Some(track.id.as_str())
            || resolving.as_ref().is_some_and(|item| item.id == track.id);
        let mut row = list_item::<AppState>(track.title.clone())
            .supporting(track_supporting_line(track))
            .selected(selected);
        if can_play {
            let track = track.clone();
            row = row.on_press(move |state: &mut AppState| {
                if let Some(resolver) = state.resolver.as_ref() {
                    resolver.play(track.clone());
                }
            });
        }
        row
    })));

    if has_more {
        content = content.child(outlined_button::<AppState, _>(
            "Load more",
            |state: &mut AppState| {
                if let Some(session) = state.search.as_ref() {
                    session.load_more();
                }
            },
        ));
    }

    content
}

fn playback_status_label(status: PlaybackStatus) -> &'static str {
    match status {
        PlaybackStatus::Idle => "Idle",
        PlaybackStatus::Loading => "Loading",
        PlaybackStatus::Playing => "Playing",
        PlaybackStatus::Paused => "Paused",
        PlaybackStatus::Buffering => "Buffering",
        PlaybackStatus::Ended => "Ended",
        PlaybackStatus::Error => "Error",
    }
}

/// M:ss duration shown in a search result row; unknown durations return `None`.
fn format_duration(seconds: u32) -> Option<String> {
    if seconds == 0 {
        return None;
    }
    let minutes = seconds / 60;
    let seconds = seconds % 60;
    Some(format!("{minutes}:{seconds:02}"))
}

fn track_supporting_line(track: &Track) -> String {
    let mut parts = Vec::new();
    let artists = track.artist_line();
    if !artists.is_empty() {
        parts.push(artists);
    }
    if let Some(album) = track.album.as_ref()
        && !album.name.is_empty()
    {
        parts.push(album.name.clone());
    }
    if let Some(duration) = track.duration.and_then(format_duration) {
        parts.push(duration);
    }
    if let Some(plays) = format_plays(track.plays) {
        parts.push(plays);
    }
    if track.explicit {
        parts.push("Explicit".to_string());
    }
    if track.has_video() {
        parts.push("Video".to_string());
    }
    parts.join(" • ")
}

/// Compact play count as YouTube Music shows it (`2.8K plays`); zero is hidden.
fn format_plays(plays: Option<u64>) -> Option<String> {
    let plays = plays.filter(|n| *n > 0)?;
    let count = if plays >= 1_000_000_000 {
        compact_count(plays, 1_000_000_000, "B")
    } else if plays >= 1_000_000 {
        compact_count(plays, 1_000_000, "M")
    } else if plays >= 1_000 {
        compact_count(plays, 1_000, "K")
    } else {
        plays.to_string()
    };
    Some(format!("{count} plays"))
}

fn compact_count(plays: u64, unit: u64, suffix: &str) -> String {
    let whole = plays / unit;
    let tenths = (plays % unit) * 10 / unit;
    if tenths == 0 {
        format!("{whole}{suffix}")
    } else {
        format!("{whole}.{tenths}{suffix}")
    }
}

#[cfg(test)]
mod tests {
    use super::{format_duration, format_plays, track_supporting_line};
    use ytm_core::{Link, Track};

    fn track(artists: &[&str], album: Option<&str>, duration: Option<u32>) -> Track {
        Track {
            title: "Song".to_string(),
            artists: artists
                .iter()
                .map(|name| Link {
                    name: (*name).to_string(),
                    id: None,
                })
                .collect(),
            album: album.map(|name| Link {
                name: name.to_string(),
                id: None,
            }),
            duration,
            ..Track::default()
        }
    }

    #[test]
    fn durations_are_mm_ss_and_zero_is_unknown() {
        assert_eq!(format_duration(0), None);
        assert_eq!(format_duration(59).as_deref(), Some("0:59"));
        assert_eq!(format_duration(125).as_deref(), Some("2:05"));
        assert_eq!(format_duration(3600).as_deref(), Some("60:00"));
    }

    #[test]
    fn supporting_line_joins_only_present_fields() {
        assert_eq!(
            track_supporting_line(&track(&["Artist A", "Artist B"], Some("Album"), Some(65))),
            "Artist A, Artist B • Album • 1:05"
        );
        assert_eq!(track_supporting_line(&track(&[], None, None)), "");
        assert_eq!(
            track_supporting_line(&track(&["Artist"], Some("Album"), Some(0))),
            "Artist • Album"
        );
    }

    #[test]
    fn play_counts_are_compact_and_zero_is_hidden() {
        assert_eq!(format_plays(None), None);
        assert_eq!(format_plays(Some(0)), None);
        assert_eq!(format_plays(Some(999)).as_deref(), Some("999 plays"));
        assert_eq!(format_plays(Some(2_800)).as_deref(), Some("2.8K plays"));
        assert_eq!(format_plays(Some(37_000)).as_deref(), Some("37K plays"));
        assert_eq!(format_plays(Some(1_250_000)).as_deref(), Some("1.2M plays"));
        assert_eq!(
            format_plays(Some(2_000_000_000)).as_deref(),
            Some("2B plays")
        );
    }

    #[test]
    fn supporting_line_adds_plays_and_badges() {
        let mut song = track(&["Artist"], None, Some(61));
        song.plays = Some(2_800);
        song.explicit = true;
        assert_eq!(
            track_supporting_line(&song),
            "Artist • 1:01 • 2.8K plays • Explicit"
        );
        song.video = true;
        assert_eq!(
            track_supporting_line(&song),
            "Artist • 1:01 • 2.8K plays • Explicit • Video"
        );
    }
}
