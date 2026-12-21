//! Shared lazily-created anonymous catalog client.
//!
//! Search and stream resolution use one [`Api`] instance so the cached public
//! visitor data/client version is reused instead of fetched twice. The core is
//! built on first network use, once the Android shell has installed the
//! app-private data directory.

use std::sync::{Arc, Mutex, PoisonError};

use ytm_core::{Api, CoreError, FileStore, MemoryStore, StateStore};

pub(crate) type ApiFactory = Arc<dyn Fn() -> Result<Api, CoreError> + Send + Sync>;

#[derive(Clone)]
pub(crate) struct ApiProvider {
    factory: ApiFactory,
    slot: Arc<Mutex<Option<Arc<Api>>>>,
}

impl ApiProvider {
    /// Production provider over the app-private cache file (or memory when the
    /// platform data directory is unavailable).
    pub(crate) fn production() -> Self {
        Self::with_factory(Arc::new(open_api))
    }

    /// Provider with an injected factory (fixture-backed tests).
    pub(crate) fn with_factory(factory: ApiFactory) -> Self {
        Self {
            factory,
            slot: Arc::new(Mutex::new(None)),
        }
    }

    /// Return the shared client, creating it on first use.
    pub(crate) fn get(&self) -> Result<Arc<Api>, CoreError> {
        let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(api) = guard.as_ref() {
            return Ok(Arc::clone(api));
        }
        let api = Arc::new((self.factory)()?);
        *guard = Some(Arc::clone(&api));
        Ok(api)
    }
}

fn open_api() -> Result<Api, CoreError> {
    let web_store: Arc<dyn StateStore> = match frust::paths::data_dir() {
        Some(base) => {
            let dir = base.join("ytm-android");
            if std::fs::create_dir_all(&dir).is_ok() {
                Arc::new(FileStore::new(dir.join("web-state.json")))
            } else {
                Arc::new(MemoryStore::new())
            }
        }
        None => Arc::new(MemoryStore::new()),
    };
    let session_store = open_session_store();
    Api::with_stores(web_store, session_store)
}

fn open_session_store() -> Arc<dyn StateStore> {
    #[cfg(target_os = "android")]
    {
        Arc::new(crate::auth::android::AndroidSessionStore)
    }
    #[cfg(not(target_os = "android"))]
    {
        match frust::paths::data_dir() {
            Some(base) => {
                let dir = base.join("ytm-android");
                if std::fs::create_dir_all(&dir).is_ok() {
                    Arc::new(FileStore::new(dir.join("account-session.json")))
                } else {
                    Arc::new(MemoryStore::new())
                }
            }
            None => Arc::new(MemoryStore::new()),
        }
    }
}
