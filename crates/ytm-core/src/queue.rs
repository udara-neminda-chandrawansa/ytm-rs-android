//! Logical playback queue: stable entries, ordering, and resolution state.
//!
//! The queue owns the intended playback order and per-entry resolution
//! state. It never stores resolved stream URLs; those are just-in-time
//! playback inputs owned by the platform player. Resolved URLs expire, so
//! resolution state is tracked per entry and failures are retried rather
//! than persisting streams.

use std::fmt;

use crate::CoreError;
use crate::model::Track;

/// Stable identifier for a queue entry, unique within a queue session.
pub type QueueEntryId = String;

/// One entry in the logical queue.
#[derive(Clone, Debug, PartialEq)]
pub struct QueueEntry {
    pub id: QueueEntryId,
    pub track: Track,
    pub origin: QueueOrigin,
    pub state: ResolutionState,
}

/// Where an entry came from, used for radio and collection continuation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueueOrigin {
    Search,
    Collection { kind: crate::catalog::CollectionKind, id: String },
    Radio { seed: String },
    Manual,
}

/// Resolution state of a queue entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolutionState {
    /// Waiting to be resolved (stream URL fetched and sent to the player).
    Pending,
    /// Resolved and handed to the platform player.
    Resolved,
    /// Resolution failed; the entry offers Retry.
    Failed(CoreError),
}

impl fmt::Display for ResolutionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResolutionState::Pending => f.write_str("pending"),
            ResolutionState::Resolved => f.write_str("resolved"),
            ResolutionState::Failed(err) => write!(f, "failed: {err}"),
        }
    }
}

/// The logical queue: ordered entries, a current position, and a revision.
///
/// The revision increments on every mutation so an older, slowly resolving
/// request cannot overwrite a newer queue.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Queue {
    entries: Vec<QueueEntry>,
    current: Option<usize>,
    revision: u64,
    id_counter: u64,
}

impl Queue {
    pub fn new() -> Self {
        Self::default()
    }

    /// All entries in queue order.
    pub fn entries(&self) -> &[QueueEntry] {
        &self.entries
    }

    /// The current entry, if any.
    pub fn current(&self) -> Option<&QueueEntry> {
        self.current.and_then(|i| self.entries.get(i))
    }

    /// The index of the current entry, if any.
    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    /// The monotonic queue revision.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Replace the queue with entries and start at the first one.
    pub fn replace(&mut self, tracks: Vec<Track>, origin: QueueOrigin) {
        let mut entries = Vec::with_capacity(tracks.len());
        for track in tracks {
            let id = self.next_id();
            entries.push(QueueEntry {
                id,
                track,
                origin: origin.clone(),
                state: ResolutionState::Pending,
            });
        }
        self.entries = entries;
        self.current = if self.entries.is_empty() {
            None
        } else {
            Some(0)
        };
        self.revision += 1;
    }

    /// Append entries to the end of the queue.
    /// If nothing is playing, starts at the first appended entry.
    pub fn append(&mut self, tracks: Vec<Track>, origin: QueueOrigin) {
        let was_empty = self.entries.is_empty();
        for track in tracks {
            let id = self.next_id();
            self.entries.push(QueueEntry {
                id,
                track,
                origin: origin.clone(),
                state: ResolutionState::Pending,
            });
        }
        if was_empty && !self.entries.is_empty() {
            self.current = Some(0);
        }
        self.revision += 1;
    }

    /// Insert entries immediately after the current track.
    /// If nothing is playing, inserts at the front and starts there.
    pub fn insert_after_current(&mut self, tracks: Vec<Track>, origin: QueueOrigin) {
        let insert_at = match self.current {
            Some(i) => i + 1,
            None => 0,
        };
        let mut new_entries = Vec::with_capacity(tracks.len());
        for track in tracks {
            let id = self.next_id();
            new_entries.push(QueueEntry {
                id,
                track,
                origin: origin.clone(),
                state: ResolutionState::Pending,
            });
        }
        self.entries.splice(insert_at..insert_at, new_entries);
        if self.current.is_none() && !self.entries.is_empty() {
            self.current = Some(0);
        }
        self.revision += 1;
    }

    /// Jump to the entry at `index` and make it current.
    pub fn jump_to(&mut self, index: usize) -> bool {
        if index < self.entries.len() {
            self.current = Some(index);
            self.revision += 1;
            true
        } else {
            false
        }
    }

    /// Remove the entry at `index`.
    /// If the current entry is removed, the current position moves to the
    /// next entry (or the previous one if at the end).
    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.entries.len() {
            return false;
        }
        let current = self.current;
        self.entries.remove(index);
        self.current = match current {
            Some(_) if self.entries.is_empty() => None,
            Some(c) if c == index => {
                if c >= self.entries.len() {
                    Some(self.entries.len() - 1)
                } else {
                    Some(c)
                }
            }
            Some(c) if c > index => Some(c - 1),
            Some(c) => Some(c),
            None => None,
        };
        self.revision += 1;
        true
    }

    /// Move the entry at `from` to position `to`.
    pub fn reorder(&mut self, from: usize, to: usize) -> bool {
        if from >= self.entries.len() || to >= self.entries.len() || from == to {
            return false;
        }
        let entry = self.entries.remove(from);
        self.entries.insert(to, entry);
        let current = self.current.map(|c| {
            if c == from {
                to
            } else if c > from && c <= to {
                c - 1
            } else if c < from && c >= to {
                c + 1
            } else {
                c
            }
        });
        self.current = current;
        self.revision += 1;
        true
    }

    /// Shuffle the queue entries using a deterministic seed, keeping the
    /// current entry in place if possible.
    pub fn shuffle(&mut self, seed: u64) {
        if self.entries.len() < 2 {
            return;
        }
        let mut state = seed;
        let mut rng = move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as usize
        };
        let mut entries = std::mem::take(&mut self.entries);
        let current_id = self.current.and_then(|i| entries.get(i).map(|e| e.id.clone()));
        let mut i = entries.len();
        while i > 1 {
            i -= 1;
            let j = rng() % (i + 1);
            entries.swap(i, j);
        }
        self.entries = entries;
        self.current = self
            .entries
            .iter()
            .position(|e| current_id.as_deref() == Some(&e.id));
        self.revision += 1;
    }

    /// Mark an entry as resolved.
    pub fn mark_resolved(&mut self, entry_id: &str) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == entry_id) {
            entry.state = ResolutionState::Resolved;
            true
        } else {
            false
        }
    }

    /// Mark an entry as failed.
    pub fn mark_failed(&mut self, entry_id: &str, error: CoreError) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == entry_id) {
            entry.state = ResolutionState::Failed(error);
            true
        } else {
            false
        }
    }

    /// Clear a failed entry's error and return it to pending for retry.
    pub fn retry(&mut self, entry_id: &str) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == entry_id) {
            if matches!(entry.state, ResolutionState::Failed(_)) {
                entry.state = ResolutionState::Pending;
                self.revision += 1;
                return true;
            }
        }
        false
    }

    /// Pending entries in the bounded playback window starting at current.
    pub fn pending_in_window(&self, window: usize) -> Vec<(usize, &QueueEntry)> {
        let start = self.current.unwrap_or(0);
        self.entries[start..]
            .iter()
            .enumerate()
            .take(window)
            .filter(|(_, e)| matches!(e.state, ResolutionState::Pending))
            .map(|(i, e)| (start + i, e))
            .collect()
    }

    /// Entries that are not failed, starting at current, up to `window`.
    pub fn playable_window(&self, window: usize) -> Vec<&QueueEntry> {
        let start = self.current.unwrap_or(0);
        self.entries[start..]
            .iter()
            .take(window)
            .filter(|e| !matches!(e.state, ResolutionState::Failed(_)))
            .collect()
    }

    /// Entry by stable ID.
    pub fn entry_by_id(&self, entry_id: &str) -> Option<&QueueEntry> {
        self.entries.iter().find(|e| e.id == entry_id)
    }

    /// Index of entry by stable ID.
    pub fn index_of(&self, entry_id: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.id == entry_id)
    }

    /// All failed entries.
    pub fn failed_entries(&self) -> Vec<&QueueEntry> {
        self.entries
            .iter()
            .filter(|e| matches!(e.state, ResolutionState::Failed(_)))
            .collect()
    }

    fn next_id(&mut self) -> String {
        self.id_counter += 1;
        format!("qe-{}", self.id_counter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, title: &str) -> Track {
        Track {
            id: id.to_string(),
            title: title.to_string(),
            artists: vec![],
            album: None,
            duration: None,
            thumbs: vec![],
            track_nr: None,
            plays: None,
            music_video: false,
            video: false,
            explicit: false,
            stands_for: None,
        }
    }

    #[test]
    fn replace_starts_at_first_entry_and_bumps_revision() {
        let mut queue = Queue::new();
        queue.replace(
            vec![track("a", "A"), track("b", "B")],
            QueueOrigin::Manual,
        );
        assert_eq!(queue.len(), 2);
        assert_eq!(queue.current().map(|e| e.track.title.as_str()), Some("A"));
        assert_eq!(queue.revision(), 1);
    }

    #[test]
    fn append_when_empty_starts_at_first_appended() {
        let mut queue = Queue::new();
        queue.append(vec![track("a", "A")], QueueOrigin::Manual);
        assert_eq!(queue.current().map(|e| e.track.title.as_str()), Some("A"));
        queue.append(vec![track("b", "B")], QueueOrigin::Manual);
        assert_eq!(queue.len(), 2);
        assert_eq!(queue.current().map(|e| e.track.title.as_str()), Some("A"));
    }

    #[test]
    fn insert_after_current_plays_without_restarting() {
        let mut queue = Queue::new();
        queue.replace(vec![track("a", "A"), track("b", "B")], QueueOrigin::Manual);
        queue.insert_after_current(
            vec![track("c", "C"), track("d", "D")],
            QueueOrigin::Manual,
        );
        // Current stays A; C and D come right after A.
        assert_eq!(queue.current().map(|e| e.track.title.as_str()), Some("A"));
        let titles: Vec<&str> = queue.entries().iter().map(|e| e.track.title.as_str()).collect();
        assert_eq!(titles, vec!["A", "C", "D", "B"]);
    }

    #[test]
    fn insert_when_nothing_playing_starts_at_front() {
        let mut queue = Queue::new();
        queue.insert_after_current(
            vec![track("a", "A"), track("b", "B")],
            QueueOrigin::Manual,
        );
        assert_eq!(queue.current().map(|e| e.track.title.as_str()), Some("A"));
        let titles: Vec<&str> = queue.entries().iter().map(|e| e.track.title.as_str()).collect();
        assert_eq!(titles, vec!["A", "B"]);
    }

    #[test]
    fn jump_to_changes_current_and_bumps_revision() {
        let mut queue = Queue::new();
        queue.replace(
            vec![track("a", "A"), track("b", "B"), track("c", "C")],
            QueueOrigin::Manual,
        );
        assert!(queue.jump_to(2));
        assert_eq!(queue.current().map(|e| e.track.title.as_str()), Some("C"));
        assert_eq!(queue.revision(), 2);
        assert!(!queue.jump_to(99));
    }

    #[test]
    fn remove_current_moves_to_next_entry() {
        let mut queue = Queue::new();
        queue.replace(
            vec![track("a", "A"), track("b", "B"), track("c", "C")],
            QueueOrigin::Manual,
        );
        assert!(queue.remove(0));
        assert_eq!(queue.current().map(|e| e.track.title.as_str()), Some("B"));
        assert_eq!(queue.len(), 2);
    }

    #[test]
    fn remove_last_moves_to_previous_entry() {
        let mut queue = Queue::new();
        queue.replace(
            vec![track("a", "A"), track("b", "B")],
            QueueOrigin::Manual,
        );
        queue.jump_to(1);
        assert!(queue.remove(1));
        assert_eq!(queue.current().map(|e| e.track.title.as_str()), Some("A"));
    }

    #[test]
    fn reorder_moves_entry_and_adjusts_current() {
        let mut queue = Queue::new();
        queue.replace(
            vec![track("a", "A"), track("b", "B"), track("c", "C")],
            QueueOrigin::Manual,
        );
        assert!(queue.reorder(2, 0));
        let titles: Vec<&str> = queue.entries().iter().map(|e| e.track.title.as_str()).collect();
        assert_eq!(titles, vec!["C", "A", "B"]);
        assert_eq!(queue.current().map(|e| e.track.title.as_str()), Some("A"));
    }

    #[test]
    fn shuffle_keeps_current_entry_in_place() {
        let mut queue = Queue::new();
        queue.replace(
            vec![
                track("a", "A"),
                track("b", "B"),
                track("c", "C"),
                track("d", "D"),
            ],
            QueueOrigin::Manual,
        );
        queue.shuffle(42);
        assert_eq!(queue.current().map(|e| e.track.title.as_str()), Some("A"));
        assert_eq!(queue.revision(), 2);
    }

    #[test]
    fn mark_resolved_and_failed_track_entry_state() {
        let mut queue = Queue::new();
        queue.replace(vec![track("a", "A")], QueueOrigin::Manual);
        assert!(queue.mark_resolved("qe-1"));
        assert!(matches!(
            queue.entry_by_id("qe-1").unwrap().state,
            ResolutionState::Resolved
        ));
        assert!(queue.mark_failed("qe-1", CoreError::Unavailable("down".into())));
        assert!(matches!(
            queue.entry_by_id("qe-1").unwrap().state,
            ResolutionState::Failed(_)
        ));
        assert!(!queue.mark_resolved("qe-999"));
    }

    #[test]
    fn retry_clears_failure_and_bumps_revision() {
        let mut queue = Queue::new();
        queue.replace(vec![track("a", "A")], QueueOrigin::Manual);
        queue.mark_failed("qe-1", CoreError::Unavailable("down".into()));
        assert!(queue.retry("qe-1"));
        assert!(matches!(
            queue.entry_by_id("qe-1").unwrap().state,
            ResolutionState::Pending
        ));
        assert_eq!(queue.revision(), 2);
        assert!(!queue.retry("qe-999"));
    }

    #[test]
    fn pending_in_window_limits_to_window() {
        let mut queue = Queue::new();
        queue.replace(
            vec![
                track("a", "A"),
                track("b", "B"),
                track("c", "C"),
                track("d", "D"),
            ],
            QueueOrigin::Manual,
        );
        queue.mark_resolved("qe-1");
        let pending: Vec<usize> = queue
            .pending_in_window(2)
            .iter()
            .map(|(i, _)| *i)
            .collect();
        assert_eq!(pending, vec![1]);
    }

    #[test]
    fn playable_window_excludes_failed() {
        let mut queue = Queue::new();
        queue.replace(
            vec![track("a", "A"), track("b", "B")],
            QueueOrigin::Manual,
        );
        queue.mark_failed("qe-1", CoreError::Unavailable("down".into()));
        let window: Vec<&str> = queue
            .playable_window(2)
            .iter()
            .map(|e| e.track.title.as_str())
            .collect();
        assert_eq!(window, vec!["B"]);
    }
}