//! Injectable storage seam for cached anonymous transport state.
//!
//! The core never picks a desktop path. The Android app supplies an app-private
//! path through [`FileStore::new`] or implements [`StateStore`] over its own
//! storage plugin. Sessions and credentials are not part of this slice.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Best-effort byte storage for transport cache state.
pub trait StateStore: Send + Sync {
    fn load(&self) -> Option<Vec<u8>>;
    fn save(&self, data: &[u8]);
}

/// In-memory store for tests and previews.
#[derive(Debug, Default)]
pub struct MemoryStore {
    data: Mutex<Option<Vec<u8>>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl StateStore for MemoryStore {
    fn load(&self) -> Option<Vec<u8>> {
        self.data
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn save(&self, data: &[u8]) {
        *self
            .data
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(data.to_vec());
    }
}

/// A single cache file at an explicit path. Writes are best-effort, matching
/// upstream behavior: a failed cache save never fails a request.
#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl StateStore for FileStore {
    fn load(&self) -> Option<Vec<u8>> {
        std::fs::read(&self.path).ok()
    }

    fn save(&self, data: &[u8]) {
        let _ = std::fs::write(&self.path, data);
    }
}

#[cfg(test)]
mod tests {
    use super::{FileStore, MemoryStore, StateStore};

    #[test]
    fn memory_store_round_trips_and_starts_empty() {
        let store = MemoryStore::new();
        assert_eq!(store.load(), None);
        store.save(b"first");
        assert_eq!(store.load().as_deref(), Some(&b"first"[..]));
        store.save(b"second");
        assert_eq!(store.load().as_deref(), Some(&b"second"[..]));
    }

    #[test]
    fn file_store_uses_the_explicit_path_only() {
        let path =
            std::env::temp_dir().join(format!("ytm-core-store-test-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let store = FileStore::new(&path);
        assert_eq!(store.path(), path.as_path());
        assert_eq!(store.load(), None);
        store.save(b"cached");
        assert_eq!(store.load().as_deref(), Some(&b"cached"[..]));
        let _ = std::fs::remove_file(&path);
    }
}
