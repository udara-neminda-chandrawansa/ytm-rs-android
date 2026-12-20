//! Platform-neutral playback model shared by the UI and the Android adapter.
//!
//! Extracted/adapted from the playback concepts in upstream `ytm-rs`, but the
//! Android media service is the authoritative owner of actual playback. This
//! module only describes the snapshot the UI renders and the typed commands it
//! sends; it has no Android, Media3, or audio-crate dependency.

use serde::{Deserialize, Serialize};

use crate::CoreError;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackCommand {
    /// Load the bundled synthesized test queue and start playing it.
    StartTestQueue,
    Play,
    Pause,
    SeekTo(u64),
    Next,
    Previous,
    Stop,
}

#[cfg(test)]
mod tests {
    use super::{
        PlaybackCommand, PlaybackError, PlaybackItem, PlaybackSnapshot, PlaybackStatus, RepeatMode,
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
                id: "test-tone-a".to_string(),
                title: "POC Tone A".to_string(),
                artist: "ytm-rs-android".to_string(),
                album: Some("Playback POC".to_string()),
                duration_ms: Some(12_000),
            }),
            position_ms: 1_500,
            duration_ms: Some(12_000),
            buffered_ms: Some(12_000),
            queue: vec![PlaybackItem {
                id: "test-tone-a".to_string(),
                title: "POC Tone A".to_string(),
                artist: "ytm-rs-android".to_string(),
                album: Some("Playback POC".to_string()),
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
    }
}
