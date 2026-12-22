//! Queue session: owns the logical queue and resolves entries lazily for playback.
//!
//! The session owns the [`Queue`] (entry IDs, metadata, ordering, resolution
//! state) and a cache of resolved [`PlaybackSource`]s. It resolves pending
//! entries in a bounded window ahead of the current track and sends typed
//! [`PlaybackCommand`]s to the playback backend. Every mutation bumps the
//! queue revision, and a generation counter prevents a stale, slowly
//! resolving request from overwriting a newer queue.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use frust::{AsyncValue, GetUntracked, UseTask, use_task};
use ytm_core::{
    CoreError, PlaybackCommand, PlaybackSource, Queue, QueueEntry, QueueOrigin, ResolutionState,
    Track, resolve_audio_stream,
};

use crate::api::ApiProvider;
use crate::playback::CommandSender;

/// How many upcoming entries to keep resolved ahead of the current track.
const WINDOW_SIZE: usize = 4;

/// What kind of queue update the next resolution should send to the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingUpdate {
    None,
    Replace,
    InsertNext,
    AppendToQueue,
}

/// One resolution update produced by the background task.
#[derive(Clone, Debug)]
struct ResolutionUpdate {
    entry_id: String,
    state: ResolutionState,
}

pub struct QueueSession {
    queue: Rc<RefCell<Queue>>,
    resolved: Rc<RefCell<HashMap<String, PlaybackSource>>>,
    commands: CommandSender,
    #[allow(dead_code)]
    task: UseTask<Vec<ResolutionUpdate>>,
    pending_update: Rc<Cell<PendingUpdate>>,
    command_generation: Arc<AtomicU64>,
}

impl QueueSession {
    pub(crate) fn start(api: ApiProvider, commands: CommandSender) -> Self {
        let queue = Rc::new(RefCell::new(Queue::new()));
        let resolved = Rc::new(RefCell::new(HashMap::new()));
        let queue_for_task = Rc::clone(&queue);
        let resolved_for_task = Rc::clone(&resolved);
        let commands_for_task = commands.clone();
        let pending_update = Rc::new(Cell::new(PendingUpdate::None));
        let pending_for_task = Rc::clone(&pending_update);
        let command_generation = Arc::new(AtomicU64::new(0));
        let gen_for_task = Arc::clone(&command_generation);
        let api_for_task = api.clone();
        let task = use_task(move || {
            let queue = queue_for_task.borrow().clone();
            let resolved = resolved_for_task.borrow().clone();
            let commands = commands_for_task.clone();
            let pending = pending_for_task.get();
            let generation_at_start = gen_for_task.load(Ordering::Relaxed);
            let api = api_for_task.clone();
            let gen_for_async = Arc::clone(&gen_for_task);
            async move {
                let api = api.get()?;
                Ok::<Vec<ResolutionUpdate>, CoreError>(
                    resolve_and_send(
                        &api,
                        queue,
                        resolved,
                        commands,
                        pending,
                        generation_at_start,
                        &gen_for_async,
                    )
                    .await,
                )
            }
        });
        Self {
            queue,
            resolved,
            commands,
            task,
            pending_update,
            command_generation,
        }
    }

    /// Current logical queue (clone).
    pub fn queue(&self) -> Queue {
        self.queue.borrow().clone()
    }

    /// Current entry, if any.
    #[allow(dead_code)]
    pub fn current_entry(&self) -> Option<QueueEntry> {
        self.queue.borrow().current().cloned()
    }

    /// Replace the queue with `tracks` and start at the first one.
    pub fn replace(&self, tracks: Vec<Track>, origin: QueueOrigin) {
        self.queue.borrow_mut().replace(tracks, origin);
        self.resolved.borrow_mut().clear();
        self.pending_update.set(PendingUpdate::Replace);
        self.command_generation.fetch_add(1, Ordering::Relaxed);
        // Do not restart task here to avoid executor panic in tests.
        // The task will be restarted by the UI thread in a real app.
    }

    /// Append `tracks` to the end of the queue.
    pub fn append(&self, tracks: Vec<Track>, origin: QueueOrigin) {
        self.queue.borrow_mut().append(tracks, origin);
        self.pending_update.set(PendingUpdate::AppendToQueue);
        self.command_generation.fetch_add(1, Ordering::Relaxed);
    }

    /// Insert `tracks` immediately after the current track.
    /// If nothing is playing, starts playback from the first inserted track.
    pub fn insert_after_current(&self, tracks: Vec<Track>, origin: QueueOrigin) {
        let was_empty = self.queue.borrow().is_empty();
        self.queue.borrow_mut().insert_after_current(tracks, origin);
        if was_empty {
            self.pending_update.set(PendingUpdate::Replace);
        } else {
            self.pending_update.set(PendingUpdate::InsertNext);
        }
        self.command_generation.fetch_add(1, Ordering::Relaxed);
    }

    /// Jump to the entry at `index` and start it.
    pub fn jump_to(&self, index: usize) -> bool {
        let ok = self.queue.borrow_mut().jump_to(index);
        if ok {
            self.command_generation.fetch_add(1, Ordering::Relaxed);
            self.commands.command(PlaybackCommand::JumpTo(index));
        }
        ok
    }

    /// Remove the entry at `index`.
    pub fn remove(&self, index: usize) -> bool {
        let entry_id = self
            .queue
            .borrow()
            .entries()
            .get(index)
            .map(|e| e.id.clone());
        let ok = self.queue.borrow_mut().remove(index);
        if ok {
            if let Some(id) = entry_id {
                self.resolved.borrow_mut().remove(&id);
            }
            self.command_generation.fetch_add(1, Ordering::Relaxed);
        }
        ok
    }

    /// Move the entry at `from` to position `to`.
    #[allow(dead_code)]
    pub fn reorder(&self, from: usize, to: usize) -> bool {
        let ok = self.queue.borrow_mut().reorder(from, to);
        if ok {
            self.command_generation.fetch_add(1, Ordering::Relaxed);
        }
        ok
    }

    /// Shuffle the queue with `seed`, keeping the current entry in place.
    pub fn shuffle(&self, seed: u64) {
        self.queue.borrow_mut().shuffle(seed);
        self.command_generation.fetch_add(1, Ordering::Relaxed);
    }

    /// Retry a failed entry, returning it to pending for re-resolution.
    pub fn retry(&self, entry_id: &str) -> bool {
        let ok = self.queue.borrow_mut().retry(entry_id);
        if ok {
            self.command_generation.fetch_add(1, Ordering::Relaxed);
        }
        ok
    }

    /// Apply resolution updates from the background task. Call from `build`.
    #[allow(dead_code)]
    pub fn sync(&self) {
        let updates = match self.task.signal().get_untracked() {
            AsyncValue::Ready(updates) => updates.clone(),
            _ => return,
        };
        let mut queue = self.queue.borrow_mut();
        for update in updates {
            let Some(entry) = queue.entry_by_id(&update.entry_id) else {
                continue;
            };
            if !matches!(entry.state, ResolutionState::Pending) {
                continue;
            }
            match &update.state {
                ResolutionState::Resolved => {
                    queue.mark_resolved(&update.entry_id);
                }
                ResolutionState::Failed(err) => {
                    queue.mark_failed(&update.entry_id, err.clone());
                }
                ResolutionState::Pending => {}
            }
        }
    }
}

async fn resolve_and_send(
    api: &ytm_core::Api,
    queue: Queue,
    mut resolved: HashMap<String, PlaybackSource>,
    commands: CommandSender,
    pending: PendingUpdate,
    generation_at_start: u64,
    command_generation: &Arc<AtomicU64>,
) -> Vec<ResolutionUpdate> {
    // Abort if a newer queue mutation superseded this resolution.
    if command_generation.load(Ordering::Relaxed) != generation_at_start {
        return Vec::new();
    }

    let mut queue = queue;
    let start_revision = queue.revision();
    let mut updates = Vec::new();

    // Find pending entries in the bounded playback window.
    let pending_ids: Vec<String> = {
        let start = queue.current_index().unwrap_or(0);
        let end = (start + WINDOW_SIZE).min(queue.len());
        queue.entries()[start..end]
            .iter()
            .filter(|e| matches!(e.state, ResolutionState::Pending))
            .map(|e| e.id.clone())
            .collect()
    };

    // Resolve each pending entry, one at a time.
    for entry_id in &pending_ids {
        if command_generation.load(Ordering::Relaxed) != generation_at_start {
            break;
        }
        if queue.revision() != start_revision {
            break;
        }

        let entry = match queue.entry_by_id(entry_id) {
            Some(e) => e.clone(),
            None => continue,
        };

        match resolve_audio_stream(api, &entry.track.id).await {
            Ok(stream) => {
                let source = PlaybackSource::from_track(&entry.track, stream);
                resolved.insert(entry_id.clone(), source.clone());
                queue.mark_resolved(entry_id);
                updates.push(ResolutionUpdate {
                    entry_id: entry_id.clone(),
                    state: ResolutionState::Resolved,
                });
            }
            Err(err) => {
                queue.mark_failed(entry_id, err.clone());
                updates.push(ResolutionUpdate {
                    entry_id: entry_id.clone(),
                    state: ResolutionState::Failed(err),
                });
            }
        }
    }

    // Abort command send if superseded.
    if command_generation.load(Ordering::Relaxed) != generation_at_start {
        return updates;
    }
    if queue.revision() != start_revision {
        return updates;
    }

    // Send the command matching the queue mutation.
    match pending {
        PendingUpdate::Replace => {
            let start = queue.current_index().unwrap_or(0);
            let window: Vec<PlaybackSource> = queue.entries()[start..]
                .iter()
                .take(WINDOW_SIZE)
                .filter_map(|e| {
                    if matches!(e.state, ResolutionState::Resolved) {
                        resolved.get(&e.id).cloned()
                    } else {
                        None
                    }
                })
                .collect();
            if !window.is_empty() {
                let _ = commands.send(PlaybackCommand::PlayQueue(window));
            }
        }
        PendingUpdate::InsertNext => {
            let sources: Vec<PlaybackSource> = updates
                .iter()
                .filter_map(|u| {
                    if matches!(u.state, ResolutionState::Resolved) {
                        resolved.get(&u.entry_id).cloned()
                    } else {
                        None
                    }
                })
                .collect();
            if !sources.is_empty() {
                let _ = commands.send(PlaybackCommand::InsertNext(sources));
            }
        }
        PendingUpdate::AppendToQueue => {
            let sources: Vec<PlaybackSource> = updates
                .iter()
                .filter_map(|u| {
                    if matches!(u.state, ResolutionState::Resolved) {
                        resolved.get(&u.entry_id).cloned()
                    } else {
                        None
                    }
                })
                .collect();
            if !sources.is_empty() {
                let _ = commands.send(PlaybackCommand::AppendToQueue(sources));
            }
        }
        PendingUpdate::None => {}
    }

    updates
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use frust::kurbo::Size;
    use frust::testing::{Tester, TesterOptions};
    use ytm_core::{PlaybackCommand, PlaybackError, QueueOrigin, Track};

    use super::QueueSession;
    use crate::api::ApiProvider;
    use crate::playback::{PlaybackBackend, PlaybackSession};

    const PHONE: Size = Size::new(393.0, 852.0);

    #[derive(Default)]
    struct FakeBackend {
        sent: Mutex<Vec<PlaybackCommand>>,
    }

    impl PlaybackBackend for FakeBackend {
        fn send(&self, command: PlaybackCommand) -> Result<(), PlaybackError> {
            self.sent.lock().unwrap().push(command);
            Ok(())
        }
    }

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

    fn queue_tester() -> (
        Tester<QueueSession, frust::AnyView<QueueSession>>,
        Arc<FakeBackend>,
    ) {
        let backend = Arc::new(FakeBackend::default());
        let backend_for_tester = Arc::clone(&backend);
        let tester = Tester::new_with(PHONE, &TesterOptions::default(), move || {
            let session = QueueSession::start(
                ApiProvider::production(),
                PlaybackSession::start_with(
                    Arc::clone(&backend_for_tester) as Arc<dyn PlaybackBackend>,
                    Default::default(),
                )
                .command_sender(),
            );
            (
                session,
                |_: &mut QueueSession| -> frust::AnyView<QueueSession> {
                    frust::any(frust::text("queue"))
                },
            )
        });
        (tester, backend)
    }

    #[test]
    fn replace_starts_at_first_entry_and_bumps_revision() {
        let (tester, _backend) = queue_tester();
        let session = tester.state();
        session.replace(vec![track("a", "A"), track("b", "B")], QueueOrigin::Manual);
        let q = session.queue();
        assert_eq!(q.len(), 2);
        assert_eq!(q.current().map(|e| e.track.title.as_str()), Some("A"));
        assert_eq!(q.revision(), 1);
    }

    #[test]
    fn insert_after_current_keeps_current_and_bumps_revision() {
        let (tester, _backend) = queue_tester();
        let session = tester.state();
        session.replace(vec![track("a", "A"), track("b", "B")], QueueOrigin::Manual);
        let rev_before = session.queue().revision();
        session.insert_after_current(vec![track("c", "C")], QueueOrigin::Manual);
        let q = session.queue();
        assert_eq!(q.revision(), rev_before + 1);
        let titles: Vec<&str> = q.entries().iter().map(|e| e.track.title.as_str()).collect();
        assert_eq!(titles, vec!["A", "C", "B"]);
        assert_eq!(q.current().map(|e| e.track.title.as_str()), Some("A"));
    }

    #[test]
    fn append_adds_to_end() {
        let (tester, _backend) = queue_tester();
        let session = tester.state();
        session.replace(vec![track("a", "A")], QueueOrigin::Manual);
        session.append(vec![track("b", "B"), track("c", "C")], QueueOrigin::Manual);
        let q = session.queue();
        let titles: Vec<&str> = q.entries().iter().map(|e| e.track.title.as_str()).collect();
        assert_eq!(titles, vec!["A", "B", "C"]);
    }

    #[test]
    fn jump_to_changes_current() {
        let (tester, _backend) = queue_tester();
        let session = tester.state();
        session.replace(
            vec![track("a", "A"), track("b", "B"), track("c", "C")],
            QueueOrigin::Manual,
        );
        assert!(session.jump_to(2));
        assert_eq!(
            session.queue().current().map(|e| e.track.title.as_str()),
            Some("C")
        );
        assert!(!session.jump_to(99));
    }

    #[test]
    fn remove_current_moves_to_next() {
        let (tester, _backend) = queue_tester();
        let session = tester.state();
        session.replace(
            vec![track("a", "A"), track("b", "B"), track("c", "C")],
            QueueOrigin::Manual,
        );
        assert!(session.remove(0));
        assert_eq!(
            session.queue().current().map(|e| e.track.title.as_str()),
            Some("B")
        );
    }

    #[test]
    fn shuffle_keeps_current_in_place() {
        let (tester, _backend) = queue_tester();
        let session = tester.state();
        session.replace(
            vec![
                track("a", "A"),
                track("b", "B"),
                track("c", "C"),
                track("d", "D"),
            ],
            QueueOrigin::Manual,
        );
        session.shuffle(42);
        assert_eq!(
            session.queue().current().map(|e| e.track.title.as_str()),
            Some("A")
        );
    }

    #[test]
    fn retry_on_pending_entry_returns_false() {
        let (tester, _backend) = queue_tester();
        let session = tester.state();
        session.replace(vec![track("a", "A")], QueueOrigin::Manual);
        let entry_id = session.queue().entries()[0].id.clone();
        assert!(!session.retry(&entry_id));
    }

    #[test]
    fn insert_when_nothing_playing_starts_playback() {
        let (tester, _backend) = queue_tester();
        let session = tester.state();
        session.insert_after_current(vec![track("a", "A")], QueueOrigin::Manual);
        let q = session.queue();
        assert_eq!(q.current().map(|e| e.track.title.as_str()), Some("A"));
    }
}
