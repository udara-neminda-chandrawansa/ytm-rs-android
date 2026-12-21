//! Reactive album, playlist, and artist collection sessions.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use frust::{AsyncValue, Get, GetUntracked, UseTask, use_task};
use ytm_core::{CollectionPage, CoreError, album, artist, playlist, playlist_more};

use crate::api::ApiProvider;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CollectionRoute {
    Album(String),
    Playlist(String),
    Artist(String),
}

impl CollectionRoute {
    pub fn title(&self) -> &str {
        match self {
            Self::Album(_) => "Album",
            Self::Playlist(_) => "Playlist",
            Self::Artist(_) => "Artist",
        }
    }
}

#[derive(Clone)]
enum CollectionRequest {
    Idle,
    Route(CollectionRoute),
    More {
        route: CollectionRoute,
        token: String,
        previous: Box<CollectionPage>,
    },
}

pub struct CollectionSession {
    provider: ApiProvider,
    request: Rc<RefCell<CollectionRequest>>,
    task: UseTask<CollectionPage>,
    epoch: Cell<u64>,
}

impl CollectionSession {
    pub(crate) fn start_with_provider(provider: ApiProvider) -> Self {
        let epoch = provider.get().map(|api| api.epoch()).unwrap_or_default();
        let request = Rc::new(RefCell::new(CollectionRequest::Idle));
        let request_for_task = Rc::clone(&request);
        let provider_for_task = provider.clone();
        let task = use_task(move || {
            let request = request_for_task.borrow().clone();
            let provider = provider_for_task.clone();
            async move { execute(provider, request).await }
        });
        Self {
            provider,
            request,
            task,
            epoch: Cell::new(epoch),
        }
    }

    pub fn state(&self) -> AsyncValue<CollectionPage> {
        self.task.signal().get()
    }

    pub fn open(&self, route: CollectionRoute) {
        *self.request.borrow_mut() = CollectionRequest::Route(route);
        self.task.restart();
    }

    pub fn load_more(&self) {
        let page = match self.task.signal().get_untracked() {
            AsyncValue::Ready(page) => page,
            _ => return,
        };
        let Some(token) = page.continuation.clone() else {
            return;
        };
        let route = match &*self.request.borrow() {
            CollectionRequest::Route(route) => route.clone(),
            CollectionRequest::More { route, .. } => route.clone(),
            CollectionRequest::Idle => return,
        };
        *self.request.borrow_mut() = CollectionRequest::More {
            route,
            token,
            previous: Box::new(page),
        };
        self.task.restart();
    }

    pub fn retry(&self) {
        self.task.restart();
    }

    pub fn sync(&self) {
        let epoch = self
            .provider
            .get()
            .map(|api| api.epoch())
            .unwrap_or_default();
        if self.epoch.replace(epoch) != epoch
            && matches!(
                &*self.request.borrow(),
                CollectionRequest::Route(_) | CollectionRequest::More { .. }
            )
        {
            self.task.restart();
        }
    }
}

async fn execute(
    provider: ApiProvider,
    request: CollectionRequest,
) -> Result<CollectionPage, CoreError> {
    match request {
        CollectionRequest::Idle => Ok(CollectionPage::default()),
        CollectionRequest::Route(route) => {
            let api = provider.get()?;
            match route {
                CollectionRoute::Album(id) => album(&api, &id).await,
                CollectionRoute::Playlist(id) => playlist(&api, &id).await,
                CollectionRoute::Artist(id) => artist(&api, &id).await,
            }
        }
        CollectionRequest::More {
            route,
            token,
            previous,
        } => {
            let api = provider.get()?;
            if matches!(route, CollectionRoute::Playlist(_)) {
                let page = playlist_more(&api, &token).await?;
                let mut previous = *previous;
                previous.tracks.extend(page.tracks);
                previous.continuation = page.continuation;
                Ok(previous)
            } else {
                Ok(*previous)
            }
        }
    }
}
