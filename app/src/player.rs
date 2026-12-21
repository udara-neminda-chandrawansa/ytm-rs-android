//! Playback presentation for the UI.
//!
//! The Android Media3 service remains the authoritative playback owner. This
//! adapter mirrors its latest snapshot into the shape the screens render and
//! turns UI actions into typed [`PlaybackCommand`]s.

use ytm_core::{
    PlaybackCommand, PlaybackError, PlaybackItem, PlaybackSnapshot, PlaybackStatus, RepeatMode,
};

use crate::model::Track;
use crate::playback::PlaybackSession;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl From<RepeatMode> for Repeat {
    fn from(mode: RepeatMode) -> Self {
        match mode {
            RepeatMode::Off => Repeat::Off,
            RepeatMode::All => Repeat::All,
            RepeatMode::One => Repeat::One,
        }
    }
}

impl From<Repeat> for RepeatMode {
    fn from(mode: Repeat) -> Self {
        match mode {
            Repeat::Off => RepeatMode::Off,
            Repeat::All => RepeatMode::All,
            Repeat::One => RepeatMode::One,
        }
    }
}

#[derive(Default)]
pub struct Player {
    pub queue: Vec<Track>,
    pub index: usize,
    pub playing: bool,
    /// Seconds into the current song.
    pub position: f64,
    pub shuffle: bool,
    pub repeat: Repeat,
    snapshot: PlaybackSnapshot,
    session: Option<PlaybackSession>,
}

impl Player {
    pub fn new(session: PlaybackSession) -> Self {
        let mut player = Self {
            session: Some(session),
            ..Self::default()
        };
        player.sync();
        player
    }

    /// Refresh the presentation fields from the authoritative playback
    /// snapshot. Reading the snapshot also subscribes the current build to it.
    pub fn sync(&mut self) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let snapshot = session.snapshot();
        self.queue = snapshot.queue.iter().map(track_from_item).collect();
        self.index = snapshot
            .current_index
            .filter(|index| *index < self.queue.len())
            .unwrap_or(0);
        self.playing = matches!(
            snapshot.status,
            PlaybackStatus::Playing | PlaybackStatus::Buffering | PlaybackStatus::Loading
        );
        self.position = snapshot.position_ms as f64 / 1000.0;
        self.shuffle = snapshot.shuffle;
        self.repeat = snapshot.repeat.into();
        self.snapshot = snapshot;
    }

    pub fn current(&self) -> Option<&Track> {
        self.queue.get(self.index)
    }

    pub fn progress(&self) -> f64 {
        let duration = self
            .snapshot
            .duration_ms
            .map(|ms| ms as f64 / 1000.0)
            .or_else(|| self.current().map(|track| f64::from(track.duration)))
            .unwrap_or(0.0);
        if duration > 0.0 {
            (self.position / duration).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    pub fn error(&self) -> Option<&PlaybackError> {
        self.snapshot.error.as_ref()
    }

    pub fn status(&self) -> PlaybackStatus {
        self.snapshot.status
    }

    pub fn toggle(&mut self) {
        if self.current().is_none() {
            return;
        }
        self.command(if self.playing {
            PlaybackCommand::Pause
        } else {
            PlaybackCommand::Play
        });
    }

    pub fn next(&mut self) {
        if self.current().is_some() {
            self.command(PlaybackCommand::Next);
        }
    }

    pub fn prev(&mut self) {
        if self.current().is_some() {
            self.command(PlaybackCommand::Previous);
        }
    }

    pub fn seek(&mut self, fraction: f64) {
        let Some(duration_ms) = self
            .snapshot
            .duration_ms
            .or_else(|| self.current().map(|t| u64::from(t.duration) * 1_000))
        else {
            return;
        };
        let target = (duration_ms as f64 * fraction.clamp(0.0, 1.0)).round() as u64;
        self.command(PlaybackCommand::SeekTo(target));
    }

    pub fn jump(&mut self, index: usize) {
        // The snapshot queue currently follows the service's media items; the
        // bridge exposes seeking to a queue index only once multi-item queues
        // are connected. Re-selecting the current item restarts it.
        if index == self.index && self.current().is_some() {
            self.command(PlaybackCommand::SeekTo(0));
        }
    }

    pub fn cycle_repeat(&mut self) {
        let next = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
        self.repeat = next;
        self.command(PlaybackCommand::SetRepeat(next.into()));
    }

    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        self.command(PlaybackCommand::SetShuffle(self.shuffle));
    }

    fn command(&mut self, command: PlaybackCommand) {
        if let Some(session) = self.session.as_ref() {
            session.command(command);
        }
    }
}

fn track_from_item(item: &PlaybackItem) -> Track {
    let album = item
        .album
        .clone()
        .filter(|album| !album.is_empty())
        .unwrap_or_else(|| item.title.clone());
    let core_track = ytm_core::Track {
        id: item.id.clone(),
        title: item.title.clone(),
        artists: vec![ytm_core::Link {
            name: item.artist.clone(),
            id: None,
        }],
        album: item.album.as_ref().map(|name| ytm_core::Link {
            name: name.clone(),
            id: None,
        }),
        duration: Some(item.duration_ms.unwrap_or(0) as u32 / 1_000),
        ..ytm_core::Track::default()
    };
    Track {
        id: item.id.clone(),
        title: item.title.clone(),
        artist: item.artist.clone(),
        album,
        duration: item.duration_ms.unwrap_or(0) as u32 / 1_000,
        plays: String::new(),
        thumbs: Vec::new(),
        core_track: Some(core_track),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use ytm_core::{
        PlaybackCommand, PlaybackError, PlaybackItem, PlaybackSnapshot, PlaybackStatus, RepeatMode,
    };

    use super::{Player, Repeat};
    use crate::playback::{PlaybackBackend, PlaybackSession};

    #[derive(Default)]
    struct Recorder(Mutex<Vec<PlaybackCommand>>);

    impl PlaybackBackend for Recorder {
        fn send(&self, command: PlaybackCommand) -> Result<(), PlaybackError> {
            self.0.lock().unwrap().push(command);
            Ok(())
        }
    }

    fn item(id: &str, title: &str) -> PlaybackItem {
        PlaybackItem {
            id: id.to_string(),
            title: title.to_string(),
            artist: "Artist".to_string(),
            album: Some("Album".to_string()),
            duration_ms: Some(120_000),
        }
    }

    #[test]
    fn player_syncs_presentation_and_forwards_transport_commands() {
        let backend = Arc::new(Recorder::default());
        let snapshot = PlaybackSnapshot {
            status: PlaybackStatus::Playing,
            current: Some(item("a", "First")),
            position_ms: 60_000,
            duration_ms: Some(120_000),
            queue: vec![item("a", "First"), item("b", "Second")],
            current_index: Some(1),
            repeat: RepeatMode::One,
            shuffle: true,
            ..PlaybackSnapshot::default()
        };
        let session = PlaybackSession::start_with(backend.clone(), snapshot);
        let mut player = Player::new(session);

        assert_eq!(
            player.current().map(|track| track.title.as_str()),
            Some("Second")
        );
        assert!(player.playing);
        assert_eq!(player.position, 60.0);
        assert_eq!(player.repeat, Repeat::One);
        assert!(player.shuffle);

        player.toggle();
        player.next();
        player.prev();
        player.seek(0.5);
        player.cycle_repeat();
        player.toggle_shuffle();

        assert_eq!(
            *backend.0.lock().unwrap(),
            vec![
                PlaybackCommand::Pause,
                PlaybackCommand::Next,
                PlaybackCommand::Previous,
                PlaybackCommand::SeekTo(60_000),
                PlaybackCommand::SetRepeat(RepeatMode::Off),
                PlaybackCommand::SetShuffle(false),
            ]
        );
    }
}
