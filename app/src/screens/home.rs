//! Home destination: welcome, search entry, an explicit not-loaded-yet feed
//! state, and the playback proof-of-concept controls.

use frust::{
    AnyView, CrossAxisAlignment, EdgeInsets, Padding, View, any, column, scroll_view, text, wrap,
};
use frust_material::{
    ProgressValue, filled_button, filled_card, linear_progress, outlined_button, outlined_card,
};
use ytm_core::{PlaybackCommand, PlaybackSnapshot, PlaybackStatus};

use crate::app::{AppState, Tab};

pub fn home_screen(state: &AppState) -> impl View<AppState> {
    let playback_card: AnyView<AppState> = match state.playback.as_ref() {
        Some(session) => any(playback_card(session.snapshot())),
        None => any(unavailable_playback_card()),
    };

    Padding(
        EdgeInsets::all(16.0),
        scroll_view(
            column::<AppState>()
                .cross_axis(CrossAxisAlignment::Stretch)
                .gap(16.0)
                .child(text("Welcome to ytm-rs-android").size(28.0))
                .child(
                    text("A native Android music client built with Frust and portable ytm-rs logic.")
                        .size(16.0),
                )
                .child(playback_card)
                .child(
                    filled_card(Padding(
                        EdgeInsets::all(16.0),
                        column::<AppState>()
                            .cross_axis(CrossAxisAlignment::Stretch)
                            .gap(8.0)
                            .child(text("Find something to play").size(20.0))
                            .child(
                                text("Search the anonymous YouTube Music catalog for songs.")
                                    .size(14.0),
                            )
                            .child(filled_button::<AppState, _>(
                                "Open search",
                                |state: &mut AppState| {
                                    state.tab = Tab::Search;
                                },
                            )),
                    )),
                )
                .child(
                    outlined_card(Padding(
                        EdgeInsets::all(16.0),
                        column::<AppState>()
                            .cross_axis(CrossAxisAlignment::Stretch)
                            .gap(8.0)
                            .child(text("Home feed").size(20.0))
                            .child(
                                text("Personalized shelves, recent listens and quick picks will appear here in a later milestone. No home data has been loaded.")
                                    .size(14.0),
                            ),
                    )),
                ),
        ),
    )
}

fn playback_card(snapshot: PlaybackSnapshot) -> impl View<AppState> {
    let status = status_label(snapshot.status);
    let position = format_time(snapshot.position_ms);
    let duration = snapshot.duration_ms.map(format_time);
    let position_line = match duration {
        Some(duration) => format!("{position} / {duration}"),
        None => position,
    };
    let progress = match snapshot.duration_ms {
        Some(total) if total > 0 => {
            let fraction = (snapshot.position_ms as f64 / total as f64).clamp(0.0, 1.0);
            ProgressValue::Determinate(fraction)
        }
        _ => ProgressValue::Determinate(0.0),
    };
    let active = snapshot.current.is_some() || snapshot.status != PlaybackStatus::Idle;
    let playing = matches!(
        snapshot.status,
        PlaybackStatus::Playing | PlaybackStatus::Buffering | PlaybackStatus::Loading
    );
    let current_position = snapshot.position_ms;
    let seek_forward_target = snapshot
        .duration_ms
        .map(|total| current_position.saturating_add(5_000).min(total))
        .unwrap_or_else(|| current_position.saturating_add(5_000));

    let mut content = column::<AppState>()
        .cross_axis(CrossAxisAlignment::Stretch)
        .gap(10.0)
        .child(text("Playback").size(20.0))
        .child(
            text("Plays songs resolved from Search and bundled synthesized test tones through Android Media3/MediaSession. Background playback, lock-screen controls and audio focus are owned by the Android media service.")
                .size(14.0),
        )
        .child(text(format!("Status: {status}")).size(16.0));

    if let Some(item) = snapshot.current.as_ref() {
        content = content
            .child(text(item.title.clone()).size(18.0))
            .child(text(item_metadata_line(item)).size(14.0));
    } else if snapshot.status == PlaybackStatus::Idle {
        content = content.child(text("No audio loaded").size(14.0));
    }

    if active {
        content = content
            .child(linear_progress(progress))
            .child(text(position_line).size(14.0));
        if let Some(buffered) = snapshot.buffered_ms {
            content =
                content.child(text(format!("Buffered: {}", format_time(buffered))).size(12.0));
        }
        if !snapshot.queue.is_empty() {
            let index = snapshot
                .current_index
                .map(|index| index + 1)
                .unwrap_or_default();
            content = content.child(
                text(format!(
                    "Queue: item {index} of {} · repeat {} · shuffle {}",
                    snapshot.queue.len(),
                    repeat_label(snapshot.repeat),
                    if snapshot.shuffle { "on" } else { "off" },
                ))
                .size(12.0),
            );
        }
    }

    if let Some(route) = snapshot.audio_route.as_ref() {
        content = content.child(text(format!("Audio output: {route}")).size(12.0));
    }

    if let Some(error) = snapshot.error.as_ref() {
        let retry = if error.retryable { " (retryable)" } else { "" };
        content =
            content.child(text(format!("Playback error: {}{retry}", error.message)).size(14.0));
    }

    let mut controls = wrap::<AppState>()
        .spacing(8.0)
        .run_spacing(8.0)
        .child(filled_button::<AppState, _>(
            "Play test audio",
            |state: &mut AppState| {
                if let Some(session) = state.playback.as_ref() {
                    session.command(PlaybackCommand::StartTestQueue);
                }
            },
        ));

    if playing {
        controls = controls.child(outlined_button::<AppState, _>(
            "Pause",
            |state: &mut AppState| {
                if let Some(session) = state.playback.as_ref() {
                    session.command(PlaybackCommand::Pause);
                }
            },
        ));
    } else {
        controls = controls.child(
            outlined_button::<AppState, _>("Play", |state: &mut AppState| {
                if let Some(session) = state.playback.as_ref() {
                    session.command(PlaybackCommand::Play);
                }
            })
            .enabled(active),
        );
    }

    controls = controls
        .child(
            outlined_button::<AppState, _>("Previous", |state: &mut AppState| {
                if let Some(session) = state.playback.as_ref() {
                    session.command(PlaybackCommand::Previous);
                }
            })
            .enabled(active),
        )
        .child(
            outlined_button::<AppState, _>("Next", |state: &mut AppState| {
                if let Some(session) = state.playback.as_ref() {
                    session.command(PlaybackCommand::Next);
                }
            })
            .enabled(active),
        )
        .child(
            outlined_button::<AppState, _>("Back 5 s", |state: &mut AppState| {
                if let Some(session) = state.playback.as_ref() {
                    session.command(PlaybackCommand::SeekTo(
                        state
                            .playback
                            .as_ref()
                            .map(|session| session.snapshot().position_ms)
                            .unwrap_or(0)
                            .saturating_sub(5_000),
                    ));
                }
            })
            .enabled(active),
        )
        .child(
            outlined_button::<AppState, _>("Forward 5 s", move |state: &mut AppState| {
                if let Some(session) = state.playback.as_ref() {
                    let target = state
                        .playback
                        .as_ref()
                        .map(|session| {
                            let snapshot = session.snapshot();
                            snapshot
                                .duration_ms
                                .map(|total| snapshot.position_ms.saturating_add(5_000).min(total))
                                .unwrap_or_else(|| snapshot.position_ms.saturating_add(5_000))
                        })
                        .unwrap_or(seek_forward_target);
                    session.command(PlaybackCommand::SeekTo(target));
                }
            })
            .enabled(active),
        )
        .child(
            outlined_button::<AppState, _>("Stop", |state: &mut AppState| {
                if let Some(session) = state.playback.as_ref() {
                    session.command(PlaybackCommand::Stop);
                }
            })
            .enabled(active),
        );

    content.child(controls)
}

fn unavailable_playback_card() -> impl View<AppState> {
    outlined_card(Padding(
        EdgeInsets::all(16.0),
        column::<AppState>()
            .cross_axis(CrossAxisAlignment::Stretch)
            .gap(8.0)
            .child(text("Playback proof of concept").size(20.0))
            .child(
                text("The playback session was not initialized by the app shell. Restart the app to try again.")
                    .size(14.0),
            ),
    ))
}

fn item_metadata_line(item: &ytm_core::PlaybackItem) -> String {
    let mut parts = Vec::new();
    if !item.artist.is_empty() {
        parts.push(item.artist.clone());
    }
    if let Some(album) = item.album.as_ref()
        && !album.is_empty()
    {
        parts.push(album.clone());
    }
    parts.join(" · ")
}

fn status_label(status: PlaybackStatus) -> &'static str {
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

fn repeat_label(repeat: ytm_core::RepeatMode) -> &'static str {
    match repeat {
        ytm_core::RepeatMode::Off => "off",
        ytm_core::RepeatMode::One => "one",
        ytm_core::RepeatMode::All => "all",
    }
}

fn format_time(ms: u64) -> String {
    let total_seconds = ms / 1_000;
    let seconds = total_seconds % 60;
    let minutes = (total_seconds / 60) % 60;
    let hours = total_seconds / 3_600;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use frust::accesskit::Role;
    use frust::kurbo::Size;
    use frust::testing::{Tester, TesterOptions, find};
    use frust::{AnyView, any};
    use ytm_core::{
        PlaybackCommand, PlaybackError, PlaybackItem, PlaybackSnapshot, PlaybackStatus,
    };

    use super::{format_time, home_screen, item_metadata_line, status_label};
    use crate::app::AppState;
    use crate::playback::{PlaybackBackend, PlaybackSession, update_from_service};
    use ytm_core::PlaybackItem as Item;

    const PHONE: Size = Size::new(412.0, 915.0);

    #[derive(Default)]
    struct RecordingBackend {
        sent: Mutex<Vec<PlaybackCommand>>,
    }

    impl PlaybackBackend for RecordingBackend {
        fn send(&self, command: PlaybackCommand) -> Result<(), PlaybackError> {
            self.sent.lock().unwrap().push(command);
            Ok(())
        }
    }

    #[test]
    fn times_format_as_minutes_and_seconds() {
        assert_eq!(format_time(0), "0:00");
        assert_eq!(format_time(12_000), "0:12");
        assert_eq!(format_time(61_999), "1:01");
        assert_eq!(format_time(3_600_000), "1:00:00");
    }

    #[test]
    fn metadata_line_joins_artist_and_album() {
        let item = PlaybackItem {
            id: "id".to_string(),
            title: "Title".to_string(),
            artist: "Artist".to_string(),
            album: Some("Album".to_string()),
            duration_ms: Some(12_000),
        };
        assert_eq!(item_metadata_line(&item), "Artist · Album");
    }

    #[test]
    fn statuses_have_display_labels() {
        assert_eq!(status_label(PlaybackStatus::Playing), "Playing");
        assert_eq!(status_label(PlaybackStatus::Error), "Error");
    }

    #[test]
    fn home_playback_card_sends_commands_and_renders_service_snapshots() {
        frust_material::install();
        let backend = Arc::new(RecordingBackend::default());
        let backend_for_init = Arc::clone(&backend);
        let mut tester = Tester::new_with(PHONE, &TesterOptions::default(), move || {
            let session =
                PlaybackSession::start_with(backend_for_init.clone(), PlaybackSnapshot::default());
            let state = AppState {
                playback: Some(session),
                ..Default::default()
            };
            (state, |state: &mut AppState| -> AnyView<AppState> {
                any(home_screen(state))
            })
        });

        assert!(!tester.find(&find::text("Status: Idle")).is_empty());
        assert_eq!(
            tester
                .find(&find::label(Role::Button, "Play test audio"))
                .len(),
            1
        );

        tester.tap(find::label(Role::Button, "Play test audio"));
        tester.pump(Duration::ZERO);
        assert_eq!(
            *backend.sent.lock().unwrap(),
            vec![PlaybackCommand::StartTestQueue]
        );

        let snapshot = PlaybackSnapshot {
            status: PlaybackStatus::Playing,
            current: Some(Item {
                id: "test-tone-a".to_string(),
                title: "POC Tone A".to_string(),
                artist: "ytm-rs-android synthesized test tone".to_string(),
                album: Some("Playback POC".to_string()),
                duration_ms: Some(12_000),
            }),
            position_ms: 1_000,
            duration_ms: Some(12_000),
            buffered_ms: Some(12_000),
            queue: vec![Item {
                id: "test-tone-a".to_string(),
                title: "POC Tone A".to_string(),
                artist: "ytm-rs-android synthesized test tone".to_string(),
                album: Some("Playback POC".to_string()),
                duration_ms: Some(12_000),
            }],
            current_index: Some(0),
            audio_route: Some("Speaker".to_string()),
            ..PlaybackSnapshot::default()
        };
        update_from_service(snapshot);
        tester.pump(Duration::ZERO);

        assert!(!tester.find(&find::text("Status: Playing")).is_empty());
        assert!(!tester.find(&find::text("POC Tone A")).is_empty());
        assert!(!tester.find(&find::text("0:01 / 0:12")).is_empty());
        assert!(!tester.find(&find::text("Audio output: Speaker")).is_empty());
        assert!(!tester.find(&find::label(Role::Button, "Pause")).is_empty());
    }
}
