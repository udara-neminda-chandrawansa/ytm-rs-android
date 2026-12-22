//! Platform-neutral playback model shared by the UI and the Android adapter.
//!
//! Extracted/adapted from the playback concepts in upstream `ytm-rs`, but the
//! Android media service is the authoritative owner of actual playback. This
//! module only describes the snapshot the UI renders and the typed commands it
//! sends; it has no Android, Media3, or audio-crate dependency.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::CoreError;
use crate::model::Track;
use crate::stream::AudioStream;

/// One item in the current queue, with display metadata only.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
}

/// One resolved track sent to the authoritative platform playback service.
///
/// This is command input only: it carries the stream URL, so it is never
/// logged, never included in snapshots, and `Debug` redacts the URL.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackSource {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    pub url: String,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
}

impl fmt::Debug for PlaybackSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlaybackSource")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("artist", &self.artist)
            .field("album", &self.album)
            .field("duration_ms", &self.duration_ms)
            .field("url", &"<redacted>")
            .field("mime_type", &self.mime_type)
            .field("user_agent", &self.user_agent)
            .finish()
    }
}

impl PlaybackSource {
    /// Combine a search-result track's display metadata with its resolved stream.
    pub fn from_track(track: &Track, stream: AudioStream) -> Self {
        Self {
            id: track.id.clone(),
            title: track.title.clone(),
            artist: track.artist_line(),
            album: track
                .album
                .as_ref()
                .map(|album| album.name.clone())
                .filter(|album| !album.is_empty()),
            duration_ms: stream
                .duration_ms
                .filter(|duration| *duration > 0)
                .or_else(|| track.duration.map(|seconds| u64::from(seconds) * 1_000)),
            url: stream.url,
            mime_type: Some(stream.mime_type),
            user_agent: (!stream.user_agent.is_empty()).then_some(stream.user_agent),
        }
    }
}

/// Encode a resolved play queue for the platform adapter's JSON bridge.
///
/// The encoded string contains stream URLs: callers must pass it straight to
/// the platform bridge and never log or persist it.
pub fn encode_play_queue(items: &[PlaybackSource]) -> Result<String, CoreError> {
    serde_json::to_string(items)
        .map_err(|_| CoreError::Internal("could not encode playback queue".into()))
}

/// Coarse playback lifecycle, independent of any platform player state enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackStatus {
    /// Nothing loaded, or playback was stopped by the user.
    #[default]
    Idle,
    /// Preparing the first item.
    Loading,
    Playing,
    Paused,
    /// Refilling the buffer during playback.
    Buffering,
    /// Reached the end of the queue.
    Ended,
    Error,
}

/// Repeat mode for the queue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatMode {
    #[default]
    Off,
    One,
    All,
}

/// User-safe playback failure plus whether retrying the same action may help.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackError {
    pub message: String,
    pub retryable: bool,
}

/// Authoritative playback snapshot sent from the Android media service to Rust.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackSnapshot {
    #[serde(default)]
    pub status: PlaybackStatus,
    #[serde(default)]
    pub current: Option<PlaybackItem>,
    #[serde(default)]
    pub position_ms: u64,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub buffered_ms: Option<u64>,
    #[serde(default)]
    pub queue: Vec<PlaybackItem>,
    #[serde(default)]
    pub current_index: Option<usize>,
    #[serde(default)]
    pub repeat: RepeatMode,
    #[serde(default)]
    pub shuffle: bool,
    #[serde(default)]
    pub error: Option<PlaybackError>,
    #[serde(default)]
    pub audio_route: Option<String>,
}

impl fmt::Display for PlaybackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PlaybackError {}

impl Default for PlaybackSnapshot {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Idle,
            current: None,
            position_ms: 0,
            duration_ms: None,
            buffered_ms: None,
            queue: Vec::new(),
            current_index: None,
            repeat: RepeatMode::Off,
            shuffle: false,
            error: None,
            audio_route: None,
        }
    }
}

impl PlaybackSnapshot {
    /// Decode a snapshot emitted by the Android media service.
    pub fn from_json(json: &str) -> Result<Self, CoreError> {
        serde_json::from_str(json)
            .map_err(|err| CoreError::Parse(format!("invalid playback snapshot: {err}")))
    }

    /// Encode this snapshot for transport to the platform adapter.
    pub fn to_json(&self) -> Result<String, CoreError> {
        serde_json::to_string(self)
            .map_err(|err| CoreError::Internal(format!("could not encode snapshot: {err}")))
    }

    /// Whether the snapshot represents a loaded or active queue item.
    pub fn has_active_item(&self) -> bool {
        self.current.is_some() || self.status != PlaybackStatus::Idle
    }
}

/// Commands the UI sends to the authoritative platform playback service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaybackCommand {
    /// Replace the queue with resolved tracks and start playing the first one.
    PlayQueue(Vec<PlaybackSource>),
    /// Insert resolved tracks immediately after the current item without
    /// interrupting or restarting playback.
    InsertNext(Vec<PlaybackSource>),
    /// Append resolved tracks to the end of the queue.
    AppendToQueue(Vec<PlaybackSource>),
    Play,
    Pause,
    SeekTo(u64),
    /// Jump to a queue entry by index and start it.
    JumpTo(usize),
    Next,
    Previous,
    /// Set the queue repeat behavior (authoritative service applies it).
    SetRepeat(RepeatMode),
    /// Enable or disable shuffle (authoritative service applies it).
    SetShuffle(bool),
    Stop,
}

#[cfg(test)]
mod tests {
    use super::{
        PlaybackCommand, PlaybackError, PlaybackItem, PlaybackSnapshot, PlaybackSource,
        PlaybackStatus, RepeatMode, encode_play_queue,
    };

    #[test]
    fn default_snapshot_is_idle_and_empty() {
        let snapshot = PlaybackSnapshot::default();
        assert_eq!(snapshot.status, PlaybackStatus::Idle);
        assert!(snapshot.current.is_none());
        assert!(snapshot.queue.is_empty());
        assert!(!snapshot.has_active_item());
        assert_eq!(snapshot.repeat, RepeatMode::Off);
        assert!(!snapshot.shuffle);
    }

    #[test]
    fn service_snapshot_json_round_trips() {
        let snapshot = PlaybackSnapshot {
            status: PlaybackStatus::Playing,
            current: Some(PlaybackItem {
                id: "song-a".to_string(),
                title: "Song A".to_string(),
                artist: "Artist".to_string(),
                album: Some("Album".to_string()),
                duration_ms: Some(12_000),
            }),
            position_ms: 1_500,
            duration_ms: Some(12_000),
            buffered_ms: Some(12_000),
            queue: vec![PlaybackItem {
                id: "song-a".to_string(),
                title: "Song A".to_string(),
                artist: "Artist".to_string(),
                album: Some("Album".to_string()),
                duration_ms: Some(12_000),
            }],
            current_index: Some(0),
            repeat: RepeatMode::All,
            shuffle: false,
            error: None,
            audio_route: Some("Speaker".to_string()),
        };

        let json = snapshot.to_json().expect("encode snapshot");
        let decoded = PlaybackSnapshot::from_json(&json).expect("decode snapshot");
        assert_eq!(decoded, snapshot);
        assert!(decoded.has_active_item());
    }

    #[test]
    fn service_snapshot_json_accepts_missing_optional_fields() {
        let decoded = PlaybackSnapshot::from_json(
            r#"{"status":"paused","current":{"id":"a","title":"Tone"}}"#,
        )
        .expect("decode minimal snapshot");
        assert_eq!(decoded.status, PlaybackStatus::Paused);
        assert_eq!(decoded.current.unwrap().title, "Tone");
        assert_eq!(decoded.position_ms, 0);
        assert!(decoded.error.is_none());
    }

    #[test]
    fn malformed_snapshot_is_a_parse_error() {
        let err = PlaybackSnapshot::from_json("not json").unwrap_err();
        assert!(err.to_string().starts_with("Invalid response:"));
    }

    #[test]
    fn error_snapshot_carries_retryability() {
        let snapshot = PlaybackSnapshot {
            status: PlaybackStatus::Error,
            error: Some(PlaybackError {
                message: "Playback failed".to_string(),
                retryable: true,
            }),
            ..PlaybackSnapshot::default()
        };
        assert!(snapshot.has_active_item());
        assert!(snapshot.error.unwrap().retryable);
    }

    #[test]
    fn commands_are_plain_typed_values() {
        assert_ne!(PlaybackCommand::Play, PlaybackCommand::Pause);
        assert_eq!(
            PlaybackCommand::SeekTo(1_000),
            PlaybackCommand::SeekTo(1_000)
        );
        assert_eq!(
            PlaybackCommand::JumpTo(2),
            PlaybackCommand::JumpTo(2)
        );
    }

    #[test]
    fn play_queue_encoding_redacts_debug_but_keeps_bridge_payload() {
        let source = PlaybackSource {
            id: "video-id".to_string(),
            title: "Song".to_string(),
            artist: "Artist".to_string(),
            album: Some("Album".to_string()),
            duration_ms: Some(180_000),
            url: "https://stream.example/secret".to_string(),
            mime_type: Some("audio/webm".to_string()),
            user_agent: Some("test-agent".to_string()),
        };
        assert!(!format!("{source:?}").contains("stream.example"));
        let encoded = encode_play_queue(&[source]).expect("encode queue");
        assert!(encoded.contains("https://stream.example/secret"));
        assert!(encoded.contains("\"mime_type\":\"audio/webm\""));
        assert!(encoded.contains("\"user_agent\":\"test-agent\""));
    }
}
