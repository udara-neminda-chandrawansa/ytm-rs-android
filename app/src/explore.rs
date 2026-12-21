//! Reactive YouTube Music Explore and catalog session.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use frust::{AsyncValue, Get, UseTask, use_task};
use ytm_core::{CatalogPage, CoreError, ExplorePage, charts, explore, mood, new_releases};

use crate::api::ApiProvider;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogRoute {
    Mood { title: String, params: String },
    Charts,
    NewReleases,
}

impl CatalogRoute {
    pub fn title(&self) -> &str {
        match self {
            Self::Mood { title, .. } => title,
            Self::Charts => "Charts",
            Self::NewReleases => "New releases",
        }
    }
}

#[derive(Clone)]
enum CatalogRequest {
    Idle,
    Route(CatalogRoute),
}

/// Owns the off-thread Explore landing and catalog detail requests.
pub struct ExploreSession {
    provider: ApiProvider,
    landing_task: UseTask<ExplorePage>,
    catalog_request: Rc<RefCell<CatalogRequest>>,
    catalog_task: UseTask<CatalogPage>,
    epoch: Cell<u64>,
}

impl ExploreSession {
    pub(crate) fn start_with_provider(provider: ApiProvider) -> Self {
        let epoch = provider.get().map(|api| api.epoch()).unwrap_or_default();
        let provider_for_landing = provider.clone();
        let landing_task = use_task(move || {
            let provider = provider_for_landing.clone();
            async move {
                let api = provider.get()?;
                explore(&api).await
            }
        });
        let catalog_request = Rc::new(RefCell::new(CatalogRequest::Idle));
        let request = Rc::clone(&catalog_request);
        let provider_for_catalog = provider.clone();
        let catalog_task = use_task(move || {
            let route = request.borrow().clone();
            let provider = provider_for_catalog.clone();
            async move { execute_catalog(provider, route).await }
        });
        Self {
            provider,
            landing_task,
            catalog_request,
            catalog_task,
            epoch: Cell::new(epoch),
        }
    }

    pub fn state(&self) -> AsyncValue<ExplorePage> {
        self.landing_task.signal().get()
    }

    pub fn catalog_state(&self) -> AsyncValue<CatalogPage> {
        self.catalog_task.signal().get()
    }

    pub fn retry(&self) {
        self.landing_task.restart();
    }

    pub fn open_catalog(&self, route: CatalogRoute) {
        *self.catalog_request.borrow_mut() = CatalogRequest::Route(route);
        self.catalog_task.restart();
    }

    pub fn retry_catalog(&self) {
        self.catalog_task.restart();
    }

    /// Restart Explore and active catalog requests after account changes.
    pub fn sync(&self) {
        let epoch = self
            .provider
            .get()
            .map(|api| api.epoch())
            .unwrap_or_default();
        if self.epoch.replace(epoch) != epoch {
            self.landing_task.restart();
            if matches!(&*self.catalog_request.borrow(), CatalogRequest::Route(_)) {
                self.catalog_task.restart();
            }
        }
    }
}

async fn execute_catalog(
    provider: ApiProvider,
    request: CatalogRequest,
) -> Result<CatalogPage, CoreError> {
    match request {
        CatalogRequest::Idle => Ok(CatalogPage::default()),
        CatalogRequest::Route(route) => {
            let api = provider.get()?;
            match route {
                CatalogRoute::Mood { params, .. } => mood(&api, &params).await,
                CatalogRoute::Charts => charts(&api).await,
                CatalogRoute::NewReleases => new_releases(&api).await,
            }
        }
    }
}
