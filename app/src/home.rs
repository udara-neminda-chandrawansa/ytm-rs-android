//! Reactive YouTube Music Home feed session.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use frust::{AsyncValue, Get, GetUntracked, UseTask, use_task};
use ytm_core::{
    Card as CoreCard, CoreError, HomePage, Shelf as CoreShelf, ShelfKind as CoreShelfKind, Target,
    Track as CoreTrack, home, home_more,
};

use crate::api::ApiProvider;
use crate::model::{Card, CardKind, Shelf, ShelfKind, Track};

#[derive(Clone)]
enum HomeRequest {
    Initial(Option<String>),
    More { token: String, previous: HomePage },
}

/// Owns the off-thread request and continuation state for the Home panel.
pub struct HomeSession {
    provider: ApiProvider,
    request: Rc<RefCell<HomeRequest>>,
    task: UseTask<HomePage>,
    epoch: Cell<u64>,
}

impl HomeSession {
    pub(crate) fn start_with_provider(provider: ApiProvider) -> Self {
        let epoch = provider.get().map(|api| api.epoch()).unwrap_or_default();
        let request = Rc::new(RefCell::new(HomeRequest::Initial(None)));
        let cell = Rc::clone(&request);
        let provider_for_task = provider.clone();
        let task = use_task(move || {
            let request = cell.borrow().clone();
            let provider = provider_for_task.clone();
            async move { execute_request(provider, request).await }
        });
        Self {
            provider,
            request,
            task,
            epoch: Cell::new(epoch),
        }
    }

    pub fn state(&self) -> AsyncValue<HomePage> {
        self.task.signal().get()
    }

    pub fn set_chip(&self, params: Option<String>) {
        *self.request.borrow_mut() = HomeRequest::Initial(params);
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
        *self.request.borrow_mut() = HomeRequest::More {
            token,
            previous: page,
        };
        self.task.restart();
    }

    pub fn retry(&self) {
        self.task.restart();
    }

    /// Restart the feed when sign-in or sign-out changes the core account epoch.
    pub fn sync(&self) {
        let epoch = self
            .provider
            .get()
            .map(|api| api.epoch())
            .unwrap_or_default();
        if self.epoch.replace(epoch) != epoch {
            self.task.restart();
        }
    }
}

async fn execute_request(
    provider: ApiProvider,
    request: HomeRequest,
) -> Result<HomePage, CoreError> {
    let api = provider.get()?;
    match request {
        HomeRequest::Initial(params) => home(&api, params.as_deref()).await,
        HomeRequest::More { token, previous } => {
            let page = home_more(&api, &token).await?;
            Ok(merge_more(previous, page))
        }
    }
}

fn merge_more(previous: HomePage, page: HomePage) -> HomePage {
    let mut shelves = previous.shelves;
    shelves.extend(page.shelves);
    HomePage {
        chips: previous.chips,
        shelves,
        continuation: page.continuation,
    }
}

pub fn ui_track(track: &CoreTrack) -> Track {
    let artist = track.artist_line();
    let album = track
        .album
        .as_ref()
        .map(|album| album.name.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| track.title.clone());
    Track {
        id: track.id.clone(),
        title: track.title.clone(),
        artist,
        album,
        duration: track.duration.unwrap_or(0),
        plays: short_plays(track.plays),
        thumbs: track.thumbs.clone(),
        core_track: Some(track.clone()),
    }
}

pub fn ui_card(card: &CoreCard) -> Card {
    let (kind, id) = match &card.target {
        Target::Song(track) => (CardKind::Song, track.id.clone()),
        Target::Album(id) => (CardKind::Album, id.clone()),
        Target::Playlist(id) => (CardKind::Playlist, id.clone()),
        Target::Artist(id) => (CardKind::Artist, id.clone()),
    };
    Card {
        id,
        title: card.title.clone(),
        subtitle: card.subtitle.clone(),
        kind,
        thumbs: card.thumbs.clone(),
        target: card.target.clone(),
    }
}

pub fn ui_shelf(shelf: &CoreShelf) -> Option<Shelf> {
    let kind = match &shelf.kind {
        CoreShelfKind::Cards(cards) => ShelfKind::Cards(cards.iter().map(ui_card).collect()),
        CoreShelfKind::Songs { tracks, .. } => {
            ShelfKind::Songs(tracks.iter().map(ui_track).collect())
        }
    };
    match &kind {
        ShelfKind::Cards(cards) if cards.is_empty() => None,
        ShelfKind::Songs(tracks) if tracks.is_empty() => None,
        _ => Some(Shelf {
            title: shelf.title.clone(),
            strapline: shelf.strapline.clone(),
            kind,
        }),
    }
}

fn short_plays(plays: Option<u64>) -> String {
    let Some(plays) = plays.filter(|n| *n > 0) else {
        return String::new();
    };
    if plays >= 1_000_000_000 {
        format_compact(plays, 1_000_000_000, "B")
    } else if plays >= 1_000_000 {
        format_compact(plays, 1_000_000, "M")
    } else if plays >= 1_000 {
        format_compact(plays, 1_000, "K")
    } else {
        plays.to_string()
    }
}

fn format_compact(plays: u64, unit: u64, suffix: &str) -> String {
    let whole = plays / unit;
    let tenths = (plays % unit) * 10 / unit;
    if tenths == 0 {
        format!("{whole}{suffix}")
    } else {
        format!("{whole}.{tenths}{suffix}")
    }
}

#[cfg(test)]
mod tests {
    use ytm_core::{
        Card as CoreCard, Chip, HomePage, Shelf as CoreShelf, ShelfKind as CoreShelfKind, Target,
        Track as CoreTrack,
    };

    use super::{merge_more, ui_card};
    use crate::model::CardKind;

    fn shelf(title: &str) -> CoreShelf {
        CoreShelf {
            title: title.to_string(),
            strapline: None,
            strap_thumb: None,
            own: false,
            speed_dial: false,
            kind: CoreShelfKind::Songs {
                tracks: Vec::new(),
                rows: 4,
                episodes: false,
            },
        }
    }

    #[test]
    fn continuation_appends_shelves_without_losing_chips() {
        let previous = HomePage {
            chips: vec![Chip {
                title: "Relax".to_string(),
                params: Some("params".to_string()),
                selected: true,
            }],
            shelves: vec![shelf("First")],
            continuation: Some("next".to_string()),
        };
        let page = HomePage {
            chips: Vec::new(),
            shelves: vec![shelf("Second")],
            continuation: Some("last".to_string()),
        };

        let merged = merge_more(previous, page);
        assert_eq!(merged.chips.len(), 1);
        assert_eq!(merged.chips[0].title, "Relax");
        assert_eq!(
            merged
                .shelves
                .iter()
                .map(|shelf| shelf.title.as_str())
                .collect::<Vec<_>>(),
            ["First", "Second"]
        );
        assert_eq!(merged.continuation.as_deref(), Some("last"));
    }

    #[test]
    fn card_mapping_preserves_song_and_collection_targets() {
        let song = CoreTrack {
            id: "song-id".to_string(),
            title: "Song".to_string(),
            ..CoreTrack::default()
        };
        let song_card = ui_card(&CoreCard {
            title: "Song".to_string(),
            subtitle: "Artist".to_string(),
            thumbs: Vec::new(),
            target: Target::Song(song.clone()),
            round: false,
            links: Vec::new(),
            album: None,
        });
        assert_eq!(song_card.kind, CardKind::Song);
        assert_eq!(song_card.target, Target::Song(song));

        let album_card = ui_card(&CoreCard {
            title: "Album".to_string(),
            subtitle: "Artist".to_string(),
            thumbs: Vec::new(),
            target: Target::Album("album-id".to_string()),
            round: false,
            links: Vec::new(),
            album: None,
        });
        assert_eq!(album_card.kind, CardKind::Album);
        assert_eq!(
            album_card.target,
            Target::Album("album-id".to_string()),
            "the real browse id must survive UI mapping"
        );
    }
}
