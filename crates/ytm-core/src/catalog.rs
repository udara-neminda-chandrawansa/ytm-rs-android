//! Anonymous catalog pages extracted from upstream `ytm-rs/src/ytm.rs`.
//!
//! Scope adaptations:
//! - Anonymous only: no signed-in library pages, subscription actions, podcasts,
//!   or account-specific home feeds.
//! - Home, Explore, Charts, Moods & genres, New releases, and album/playlist/
//!   artist collections return typed UI-free models. No test calls a live endpoint.
//! - Playlist continuation is exposed separately so a UI can append pages without
//!   blocking the first render.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::CoreError;
use crate::library;
use crate::model::{Card, Chip, Link, Shelf, ShelfKind, Target, Thumb, Track};
use crate::search::{
    arr, artist_links, browse_id, continuation, episode, explicit, has_video, item_token,
    joins_names, list_card, list_item, menu_album, music_video, page_type, runs, target, text,
    thumbs,
};
use crate::transport::Api;

/// The anonymous Home feed: mood chips, shelves, and the token for the next page.
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HomePage {
    pub chips: Vec<Chip>,
    pub shelves: Vec<Shelf>,
    pub continuation: Option<String>,
}

/// One navigation tile from Explore's top grid ("New releases", "Charts", ...).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowseButton {
    pub title: String,
    pub browse_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<String>,
}

/// A group of moods or genres on the Moods & genres page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoodGroup {
    pub title: String,
    pub moods: Vec<Mood>,
}

/// One mood/genre category: its browse params and ARGB stripe colour.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mood {
    pub title: String,
    pub params: String,
    pub color: u32,
}

/// A generic catalog page: a title and horizontal shelves / song columns.
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CatalogPage {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub thumbs: Vec<Thumb>,
    pub shelves: Vec<Shelf>,
}

/// Explore's landing page: navigation tiles, shelves, and grouped moods/genres.
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExplorePage {
    pub navigation: Vec<BrowseButton>,
    pub shelves: Vec<Shelf>,
    pub moods: Vec<MoodGroup>,
}

/// A collection page's kind.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectionKind {
    #[default]
    Album,
    Playlist,
    Artist,
}

/// An album, playlist, or artist page with its tracks and related shelves.
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollectionPage {
    pub id: String,
    pub kind: CollectionKind,
    pub title: String,
    pub subtitle: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub thumbs: Vec<Thumb>,
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub shelves: Vec<Shelf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continuation: Option<String>,
}

/// One continuation page of a playlist.
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaylistPage {
    pub tracks: Vec<Track>,
    pub continuation: Option<String>,
}

// ------------------------------------------------------------------- home

/// Anonymous Home feed, optionally filtered by a mood chip's params.
pub async fn home(api: &Api, params: Option<&str>) -> Result<HomePage, CoreError> {
    let mut body = json!({ "browseId": "FEmusic_home" });
    if let Some(params) = params {
        body["params"] = json!(params);
    }
    let v = if api.is_signed_in() {
        api.call_signed_in("browse", body).await?
    } else {
        api.call("browse", body).await?
    };
    Ok(parse_home(&v, false))
}

/// The next page of Home, with the token from the previous page.
pub async fn home_more(api: &Api, token: &str) -> Result<HomePage, CoreError> {
    let body = json!({ "continuation": token });
    let v = if api.is_signed_in() {
        api.call_signed_in("browse", body).await?
    } else {
        api.call("browse", body).await?
    };
    let sec = &v["continuationContents"]["sectionListContinuation"];
    Ok(HomePage {
        chips: Vec::new(),
        shelves: parse_shelves(arr(&sec["contents"]), false),
        continuation: continuation(sec),
    })
}

fn parse_home(v: &Value, include_videos: bool) -> HomePage {
    let sec = &v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
        ["sectionListRenderer"];
    let chips = arr(&sec["header"]["chipCloudRenderer"]["chips"])
        .iter()
        .map(|c| &c["chipCloudChipRenderer"])
        .filter_map(|c| {
            let selected = c["isSelected"].as_bool().unwrap_or(false);
            // A selected chip's own endpoint re-selects it; deselecting returns to the default feed.
            let ep = if selected {
                &c["onDeselectedCommand"]
            } else {
                &c["navigationEndpoint"]
            };
            Some(Chip {
                title: text(&c["text"])?,
                params: ep["browseEndpoint"]["params"].as_str().map(str::to_owned),
                selected,
            })
        })
        .collect();
    HomePage {
        chips,
        shelves: parse_shelves(arr(&sec["contents"]), include_videos),
        continuation: continuation(sec),
    }
}

// ---------------------------------------------------------------- explore

/// Anonymous Explore: landing navigation/shelves plus grouped moods and genres.
pub async fn explore(api: &Api) -> Result<ExplorePage, CoreError> {
    let body = json!({ "browseId": "FEmusic_explore" });
    let landing = if api.is_signed_in() {
        api.call_signed_in("browse", body).await?
    } else {
        api.call("browse", body).await?
    };
    let moods = moods(api).await?;
    Ok(parse_explore(&landing, moods))
}

fn parse_explore(v: &Value, moods: Vec<MoodGroup>) -> ExplorePage {
    let sec = &v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
        ["sectionListRenderer"];
    let mut navigation = Vec::new();
    for s in arr(&sec["contents"]) {
        for item in arr(&s["gridRenderer"]["items"]) {
            let b = &item["musicNavigationButtonRenderer"];
            let ep = &b["clickCommand"]["browseEndpoint"];
            let Some(browse_id) = ep["browseId"].as_str() else {
                continue;
            };
            let Some(title) = text(&b["buttonText"]) else {
                continue;
            };
            navigation.push(BrowseButton {
                title,
                browse_id: browse_id.to_owned(),
                params: ep["params"].as_str().map(str::to_owned),
            });
        }
    }
    // The landing's own Moods & genres carousel holds navigation buttons, not cards;
    // the grouped moods endpoint above carries those categories instead.
    let shelves = arr(&sec["contents"])
        .iter()
        .filter_map(|s| {
            let r = &s["musicCarouselShelfRenderer"];
            if r.is_null()
                || arr(&r["contents"])
                    .iter()
                    .any(|i| !i["musicNavigationButtonRenderer"].is_null())
            {
                None
            } else {
                shelf_with(s, true)
            }
        })
        .collect();
    ExplorePage {
        navigation,
        shelves,
        moods,
    }
}

// ------------------------------------------------------- moods & genres

/// The grouped mood and genre categories (Moods & moments, Genres, ...).
pub async fn moods(api: &Api) -> Result<Vec<MoodGroup>, CoreError> {
    let body = json!({ "browseId": "FEmusic_moods_and_genres" });
    let v = if api.is_signed_in() {
        api.call_signed_in("browse", body).await?
    } else {
        api.call("browse", body).await?
    };
    Ok(parse_moods(&v))
}

fn parse_moods(v: &Value) -> Vec<MoodGroup> {
    let sec = &v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
        ["sectionListRenderer"];
    arr(&sec["contents"])
        .iter()
        .filter_map(|s| {
            let g = &s["gridRenderer"];
            let title = text(&g["header"]["gridHeaderRenderer"]["title"])?;
            let moods: Vec<Mood> = arr(&g["items"])
                .iter()
                .filter_map(|i| {
                    let b = &i["musicNavigationButtonRenderer"];
                    let params = b["clickCommand"]["browseEndpoint"]["params"]
                        .as_str()?
                        .to_owned();
                    Some(Mood {
                        title: text(&b["buttonText"])?,
                        params,
                        color: b["solid"]["leftStripeColor"].as_u64().unwrap_or(0) as u32,
                    })
                })
                .collect();
            (!moods.is_empty()).then_some(MoodGroup { title, moods })
        })
        .collect()
}

/// One mood/genre category page: shelves of real playlists.
pub async fn mood(api: &Api, params: &str) -> Result<CatalogPage, CoreError> {
    let body = json!({
        "browseId": "FEmusic_moods_and_genres_category",
        "params": params,
    });
    let v = if api.is_signed_in() {
        api.call_signed_in("browse", body).await?
    } else {
        api.call("browse", body).await?
    };
    Ok(parse_mood(&v))
}

fn parse_mood(v: &Value) -> CatalogPage {
    let sec = &v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
        ["sectionListRenderer"];
    CatalogPage {
        title: text(&v["header"]["musicHeaderRenderer"]["title"])
            .unwrap_or_else(|| "Moods & genres".into()),
        subtitle: None,
        description: None,
        thumbs: Vec::new(),
        shelves: parse_shelves(arr(&sec["contents"]), false),
    }
}

// ---------------------------------------------------------------- charts

/// Charts for the configured country/global locale, as shelves of playlists, artists,
/// and top songs when the response includes them.
pub async fn charts(api: &Api) -> Result<CatalogPage, CoreError> {
    let locale = api.locale();
    let body = json!({
        "browseId": "FEmusic_charts",
        "params": "sgYPRkVtdXNpY19leHBsb3Jl",
        "formData": { "selectedValues": [locale.gl] },
    });
    let v = if api.is_signed_in() {
        api.call_signed_in("browse", body).await?
    } else {
        api.call("browse", body).await?
    };
    Ok(parse_charts(&v))
}

fn parse_charts(v: &Value) -> CatalogPage {
    let sections = &v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
        ["sectionListRenderer"]["contents"];
    let title =
        text(&v["header"]["musicHeaderRenderer"]["title"]).unwrap_or_else(|| "Charts".into());
    let subtitle = arr(sections).iter().find_map(|s| {
        text(
            &s["musicShelfRenderer"]["subheaders"][0]["musicSideAlignedItemRenderer"]["startItems"]
                [0]["musicSortFilterButtonRenderer"]["title"],
        )
    });
    let mut shelves = Vec::new();
    for s in arr(sections) {
        let shelf = &s["musicShelfRenderer"];
        if !shelf.is_null() {
            let tracks: Vec<Track> = arr(&shelf["contents"])
                .iter()
                .filter_map(|i| {
                    let r = &i["musicResponsiveListItemRenderer"];
                    (!r.is_null() && !greyed_out(r))
                        .then(|| list_item(r))
                        .flatten()
                })
                .collect();
            if !tracks.is_empty() {
                shelves.push(Shelf {
                    title: text(&shelf["title"]).unwrap_or_else(|| "Top songs".into()),
                    strapline: None,
                    strap_thumb: None,
                    own: false,
                    speed_dial: false,
                    kind: ShelfKind::Songs {
                        tracks,
                        rows: 4,
                        episodes: false,
                    },
                });
            }
            continue;
        }
        let carousel = &s["musicCarouselShelfRenderer"];
        if carousel.is_null() {
            continue;
        }
        if let Some(shelf) = chart_shelf(carousel) {
            shelves.push(shelf);
        }
    }
    CatalogPage {
        title,
        subtitle,
        description: None,
        thumbs: Vec::new(),
        shelves,
    }
}

/// A chart carousel can hold playlist cards, artist rows, or song rows.
fn chart_shelf(carousel: &Value) -> Option<Shelf> {
    let h = &carousel["header"]["musicCarouselShelfBasicHeaderRenderer"];
    let title = text(&h["title"])?;
    let mut cards = Vec::new();
    let mut tracks = Vec::new();
    for i in arr(&carousel["contents"]) {
        let two = &i["musicTwoRowItemRenderer"];
        if !two.is_null() {
            if !is_video(i)
                && let Some(card) = two_row(two)
            {
                cards.push(card);
            }
            continue;
        }
        let r = &i["musicResponsiveListItemRenderer"];
        if r.is_null() || greyed_out(r) {
            continue;
        }
        if let Some(card) = list_card(r) {
            cards.push(card);
        } else if let Some(track) = list_item(r) {
            tracks.push(track);
        }
    }
    let kind = if !cards.is_empty() {
        ShelfKind::Cards(cards)
    } else if !tracks.is_empty() {
        ShelfKind::Songs {
            tracks,
            rows: 4,
            episodes: false,
        }
    } else {
        return None;
    };
    Some(Shelf {
        title,
        strapline: text(&h["strapline"]),
        strap_thumb: thumbs(&h["thumbnail"]["musicThumbnailRenderer"])
            .into_iter()
            .next()
            .map(|t| t.url),
        own: false,
        speed_dial: false,
        kind,
    })
}

// --------------------------------------------------------- new releases

/// Anonymous New releases endpoint content. As of the live anonymous check this
/// returns a Music videos shelf (the albums endpoint was HTTP 404 anonymously), so the
/// UI shows whatever real shelves arrive instead of inventing album tiles.
pub async fn new_releases(api: &Api) -> Result<CatalogPage, CoreError> {
    let body = json!({ "browseId": "FEmusic_new_releases" });
    let v = if api.is_signed_in() {
        api.call_signed_in("browse", body).await?
    } else {
        api.call("browse", body).await?
    };
    Ok(parse_new_releases(&v))
}

fn parse_new_releases(v: &Value) -> CatalogPage {
    let sections = &v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
        ["sectionListRenderer"]["contents"];
    let title =
        text(&v["header"]["musicHeaderRenderer"]["title"]).unwrap_or_else(|| "New releases".into());
    let mut shelves = parse_shelves(arr(sections), true);
    for s in arr(sections) {
        let grid = &s["gridRenderer"];
        if grid.is_null() {
            continue;
        }
        let cards: Vec<Card> = arr(&grid["items"])
            .iter()
            .filter_map(|i| two_row(&i["musicTwoRowItemRenderer"]))
            .collect();
        if !cards.is_empty() {
            shelves.push(Shelf {
                title: text(&grid["header"]["gridHeaderRenderer"]["title"])
                    .unwrap_or_else(|| "Albums & singles".into()),
                strapline: None,
                strap_thumb: None,
                own: false,
                speed_dial: false,
                kind: ShelfKind::Cards(cards),
            });
        }
    }
    CatalogPage {
        title,
        subtitle: None,
        description: None,
        thumbs: Vec::new(),
        shelves,
    }
}

// ----------------------------------------------------------- collections

/// An album page with its tracks and related shelves.
pub async fn album(api: &Api, id: &str) -> Result<CollectionPage, CoreError> {
    if library::is_uploaded(id) {
        return library::upload_album(api, id).await;
    }
    let body = json!({ "browseId": id });
    let v = if api.is_signed_in() {
        api.call_signed_in("browse", body).await?
    } else {
        api.call("browse", body).await?
    };
    parse_album(&v, id)
        .ok_or_else(|| CoreError::Parse("YouTube Music returned an empty album page".into()))
}

/// A playlist page with its first page of tracks and continuation token.
pub async fn playlist(api: &Api, id: &str) -> Result<CollectionPage, CoreError> {
    if id == library::LIBRARY_SONGS {
        return library::library_songs(api).await;
    }
    if id == library::LIKED_MUSIC {
        return library::liked_music(api).await;
    }
    if library::is_library_artist(id) {
        return library::library_artist(api, id).await;
    }
    // A podcast show's own page lists its episodes; a playlist's is "VL" and its id.
    let browse = if id.starts_with("MPSP") || id.starts_with("VL") {
        id.to_owned()
    } else {
        format!("VL{id}")
    };
    let body = json!({ "browseId": browse });
    let v = if api.is_signed_in() {
        api.call_signed_in("browse", body).await?
    } else {
        api.call("browse", body).await?
    };
    parse_playlist(&v, id)
        .ok_or_else(|| CoreError::Parse("YouTube Music returned an empty playlist page".into()))
}

/// The next page of a playlist, using the token from the previous page.
pub async fn playlist_more(api: &Api, token: &str) -> Result<PlaylistPage, CoreError> {
    let body = json!({ "continuation": token });
    let v = if api.is_signed_in() {
        api.call_signed_in("browse", body).await?
    } else {
        api.call("browse", body).await?
    };
    let (tracks, _ids, continuation) = playlist_continuation(&v).ok_or_else(|| {
        CoreError::Parse("YouTube Music returned an unexpected playlist page".into())
    })?;
    Ok(PlaylistPage {
        tracks,
        continuation,
    })
}

/// An artist page: top songs as tracks plus release/playlist/similar shelves.
pub async fn artist(api: &Api, id: &str) -> Result<CollectionPage, CoreError> {
    if library::is_uploaded(id) {
        return library::upload_artist(api, id).await;
    }
    let body = json!({ "browseId": id });
    let v = if api.is_signed_in() {
        api.call_signed_in("browse", body).await?
    } else {
        api.call("browse", body).await?
    };
    parse_artist(&v, id)
        .ok_or_else(|| CoreError::Parse("YouTube Music returned an empty artist page".into()))
}

pub(crate) fn collection_header(two: &Value) -> Option<&Value> {
    let c = &two["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]["contents"][0];
    [
        &c["musicResponsiveHeaderRenderer"],
        &c["musicEditablePlaylistDetailHeaderRenderer"]["header"]["musicResponsiveHeaderRenderer"],
    ]
    .into_iter()
    .find(|h| !h.is_null())
}

fn parse_album(v: &Value, id: &str) -> Option<CollectionPage> {
    let two = &v["contents"]["twoColumnBrowseResultsRenderer"];
    let h = collection_header(two)?;
    let title = text(&h["title"])?;
    let words: Vec<String> = runs(&h["subtitle"])
        .filter_map(|r| r["text"].as_str())
        .filter(|t| t.trim() != "•")
        .map(|t| t.trim().to_owned())
        .collect();
    let kind = words.first().cloned().unwrap_or_else(|| "Album".into());
    let year = words.iter().rev().find(|w| is_year(w)).cloned();
    let artists = links(&h["straplineTextOne"]);
    let names = artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let subtitle = [Some(kind), (!names.is_empty()).then_some(names), year]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" • ");
    let thumbs = thumbs(&h["thumbnail"]["musicThumbnailRenderer"]);
    let album = Link {
        name: title.clone(),
        id: Some(id.to_owned()),
    };
    let sections = arr(&two["secondaryContents"]["sectionListRenderer"]["contents"]);
    let tracks: Vec<Track> = sections
        .iter()
        .flat_map(|s| arr(&s["musicShelfRenderer"]["contents"]))
        .filter_map(|i| {
            let r = &i["musicResponsiveListItemRenderer"];
            (!r.is_null() && !greyed_out(r))
                .then(|| list_item(r))
                .flatten()
        })
        .map(|t| album_song(t, &thumbs, &artists, &album))
        .collect();
    Some(CollectionPage {
        id: id.to_owned(),
        kind: CollectionKind::Album,
        title,
        subtitle,
        description: text(&h["description"]["musicDescriptionShelfRenderer"]["description"]),
        thumbs,
        tracks,
        shelves: parse_shelves(sections, false),
        continuation: None,
    })
}

/// An album's row, filling in metadata the header already says.
pub(crate) fn album_song(mut t: Track, thumbs: &[Thumb], artists: &[Link], album: &Link) -> Track {
    if t.thumbs.is_empty() {
        t.thumbs = thumbs.to_vec();
    }
    if t.artists.is_empty() {
        t.artists = artists.to_vec();
    } else {
        fill_artist_profiles(&mut t.artists, artists);
    }
    t.album.get_or_insert_with(|| album.clone());
    t
}

fn fill_artist_profiles(artists: &mut [Link], profiles: &[Link]) {
    let linked: Vec<String> = artists
        .iter()
        .filter(|a| a.id.is_some())
        .map(|a| credit_name(&a.name))
        .collect();
    for artist in artists.iter_mut().filter(|artist| artist.id.is_none()) {
        if !linked.contains(&credit_name(&artist.name)) {
            artist.id = artist_profile(&artist.name, profiles).map(str::to_owned);
        }
    }
}

fn artist_profile<'a>(name: &str, profiles: &'a [Link]) -> Option<&'a str> {
    let name = credit_name(name);
    let mut ids = profiles
        .iter()
        .filter(|profile| credit_name(&profile.name) == name)
        .map(|profile| profile.id.as_deref());
    let first = ids.next()??;
    ids.all(|id| id == Some(first)).then_some(first)
}

fn credit_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(crate) fn parse_playlist(v: &Value, id: &str) -> Option<CollectionPage> {
    let two = &v["contents"]["twoColumnBrowseResultsRenderer"];
    let h = collection_header(two)?;
    let sections = arr(&two["secondaryContents"]["sectionListRenderer"]["contents"]);
    let shelf = sections
        .iter()
        .map(|s| {
            if s["musicPlaylistShelfRenderer"].is_null() {
                &s["musicShelfRenderer"]
            } else {
                &s["musicPlaylistShelfRenderer"]
            }
        })
        .find(|s| !s.is_null())?;
    let (tracks, _set_ids, token) = list_page(arr(&shelf["contents"]));
    let continuation = token.or_else(|| continuation(shelf));
    let words: Vec<String> = runs(&h["subtitle"])
        .filter_map(|r| r["text"].as_str())
        .filter(|t| t.trim() != "•")
        .map(|t| t.trim().to_owned())
        .collect();
    let kind = words.first().cloned().unwrap_or_else(|| "Playlist".into());
    let year = words.iter().rev().find(|w| is_year(w)).cloned();
    let face = &h["facepile"]["avatarStackViewModel"];
    let owner = face["text"]["content"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| {
            links(&h["straplineTextOne"])
                .first()
                .map(|l| l.name.clone())
        });
    let subtitle = [Some(kind), owner, year]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" • ");
    let thumb = &h["thumbnail"];
    let thumb = if thumb["musicThumbnailRenderer"].is_null() {
        &thumb["croppedSquareThumbnailRenderer"]
    } else {
        &thumb["musicThumbnailRenderer"]
    };
    Some(CollectionPage {
        id: id.to_owned(),
        kind: CollectionKind::Playlist,
        title: text(&h["title"])?,
        subtitle,
        description: text(&h["description"]["musicDescriptionShelfRenderer"]["description"]),
        thumbs: thumbs(thumb),
        tracks,
        shelves: parse_shelves(sections, false),
        continuation,
    })
}

fn parse_artist(v: &Value, id: &str) -> Option<CollectionPage> {
    let h = ["musicImmersiveHeaderRenderer", "musicVisualHeaderRenderer"]
        .iter()
        .map(|k| &v["header"][*k])
        .find(|h| !h.is_null())?;
    let title = text(&h["title"])?;
    let sub = &h["subscriptionButton"]["subscribeButtonRenderer"];
    let subscribers =
        text(&sub["subscriberCountText"]).or_else(|| text(&sub["shortSubscriberCountText"]));
    let monthly = text(&h["monthlyListenerCount"]);
    let mut details = Vec::new();
    if let Some(subscribers) = subscribers {
        let has_word = subscribers.contains("subscriber");
        details.push(if has_word {
            subscribers
        } else {
            format!("{subscribers} subscribers")
        });
    }
    if let Some(monthly) = monthly {
        details.push(monthly);
    }
    let sections = arr(
        &v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]
            ["contents"],
    );
    let mut tracks = Vec::new();
    let mut shelves = Vec::new();
    let mut description = text(&h["description"]);
    let mut top_loaded = false;
    for s in sections {
        let shelf = &s["musicShelfRenderer"];
        if !shelf.is_null() && !top_loaded {
            top_loaded = true;
            tracks = arr(&shelf["contents"])
                .iter()
                .filter_map(|i| {
                    let r = &i["musicResponsiveListItemRenderer"];
                    (!r.is_null() && !greyed_out(r))
                        .then(|| list_item(r))
                        .flatten()
                })
                .collect();
            continue;
        }
        if description.is_none() {
            description = text(&s["musicDescriptionShelfRenderer"]["description"]);
        }
        let carousel = &s["musicCarouselShelfRenderer"];
        if carousel.is_null() {
            continue;
        }
        if let Some(shelf) = shelf_with(s, false) {
            shelves.push(shelf);
        }
    }
    Some(CollectionPage {
        id: id.to_owned(),
        kind: CollectionKind::Artist,
        title,
        subtitle: details.join(" • "),
        description,
        thumbs: thumbs(&h["thumbnail"]["musicThumbnailRenderer"]),
        tracks,
        shelves,
        continuation: None,
    })
}

/// A page of a playlist's songs: tracks, set ids, and the next page's token.
type ListPage = (Vec<Track>, Vec<Option<String>>, Option<String>);

pub(crate) fn playlist_continuation(v: &Value) -> Option<ListPage> {
    let items =
        &v["onResponseReceivedActions"][0]["appendContinuationItemsAction"]["continuationItems"];
    if !items.is_null() {
        return Some(list_page(arr(items)));
    }
    let cont = &v["continuationContents"];
    let shelf = if cont["musicPlaylistShelfContinuation"].is_null() {
        &cont["musicShelfContinuation"]
    } else {
        &cont["musicPlaylistShelfContinuation"]
    };
    if shelf.is_null() {
        return None;
    }
    let (tracks, ids, token) = list_page(arr(&shelf["contents"]));
    Some((tracks, ids, token.or_else(|| continuation(shelf))))
}

fn greyed_out(row: &Value) -> bool {
    row["musicItemRendererDisplayPolicy"].as_str()
        == Some("MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT")
}

pub(crate) fn list_page(items: &[Value]) -> ListPage {
    let (tracks, ids) = items
        .iter()
        .filter_map(|i| {
            let r = &i["musicResponsiveListItemRenderer"];
            if r.is_null() {
                // A podcast show's page lists its episodes this way.
                return Some((episode(&i["musicMultiRowListItemRenderer"])?, None));
            }
            if greyed_out(r) {
                return None;
            }
            Some((
                list_item(r)?,
                r["playlistItemData"]["playlistSetVideoId"]
                    .as_str()
                    .map(str::to_owned),
            ))
        })
        .unzip();
    (tracks, ids, item_token(items))
}

// --------------------------------------------------------------- parsing

fn parse_shelves(contents: &[Value], include_videos: bool) -> Vec<Shelf> {
    contents
        .iter()
        .filter_map(|s| shelf_with(s, include_videos))
        .collect()
}

fn shelf_with(s: &Value, include_videos: bool) -> Option<Shelf> {
    let r = &s["musicCarouselShelfRenderer"];
    if r.is_null() {
        return None;
    }
    let h = &r["header"]["musicCarouselShelfBasicHeaderRenderer"];
    let title = text(&h["title"])?;
    let strapline = text(&h["strapline"]);
    let strap_thumb = thumbs(&h["thumbnail"]["musicThumbnailRenderer"])
        .into_iter()
        .next()
        .map(|t| t.url);
    let own = page_type(&h["thumbnail"]["musicThumbnailRenderer"]["onTap"])
        == Some("MUSIC_PAGE_TYPE_USER_CHANNEL");
    // The speed dial opens Listen again from its More button, and sometimes from its title.
    let listen_again =
        |ep: &Value| ep["browseEndpoint"]["browseId"].as_str() == Some("FEmusic_listen_again");
    let speed_dial = own
        || listen_again(&h["moreContentButton"]["buttonRenderer"]["navigationEndpoint"])
        || listen_again(&h["title"]["runs"][0]["navigationEndpoint"]);
    // Music videos stay out of feeds when they are off, which empties a shelf of nothing
    // but videos. Listen again still hides its videos when songs remain, and keeps them
    // only when filtering would leave it empty. Song rows are kept (a row's video type
    // may be an official music video) and only video cards are dropped.
    let raw = arr(&r["contents"]);
    let mut items: Vec<&Value> = raw
        .iter()
        .filter(|i| {
            include_videos || !is_video(i) || !i["musicResponsiveListItemRenderer"].is_null()
        })
        .collect();
    if items.is_empty() && speed_dial {
        items = raw.iter().collect();
    }
    let kind = if items
        .iter()
        .any(|i| !i["musicResponsiveListItemRenderer"].is_null())
    {
        let tracks: Vec<Track> = items
            .iter()
            .filter_map(|i| list_item(&i["musicResponsiveListItemRenderer"]))
            .collect();
        let rows = r["numItemsPerColumn"]
            .as_str()
            .and_then(|n| n.parse().ok())
            .or_else(|| r["numItemsPerColumn"].as_u64().map(|n| n as usize))
            .unwrap_or(4);
        ShelfKind::Songs {
            tracks,
            rows,
            episodes: false,
        }
    } else {
        ShelfKind::Cards(
            items
                .iter()
                .filter_map(|i| two_row(&i["musicTwoRowItemRenderer"]))
                .collect(),
        )
    };
    let empty = match &kind {
        ShelfKind::Cards(cards) => cards.is_empty(),
        ShelfKind::Songs { tracks, .. } => tracks.is_empty(),
    };
    let speed_dial = speed_dial && matches!(&kind, ShelfKind::Cards(_));
    (!empty).then_some(Shelf {
        title,
        strapline,
        strap_thumb,
        own,
        speed_dial,
        kind,
    })
}

/// A square/round card (album, playlist, artist, or a song shown as a card).
pub(crate) fn two_row(r: &Value) -> Option<Card> {
    let title = text(&r["title"])?;
    let subtitle = text(&r["subtitle"]).unwrap_or_default();
    let thumbs = thumbs(&r["thumbnailRenderer"]["musicThumbnailRenderer"]);
    let nav = &r["navigationEndpoint"];
    let target = if let Some(video_id) = nav["watchEndpoint"]["videoId"].as_str() {
        Target::Song(Track {
            id: video_id.to_owned(),
            title: title.clone(),
            artists: artist_links(&r["subtitle"]),
            album: None,
            duration: None,
            thumbs: thumbs.clone(),
            track_nr: None,
            plays: None,
            music_video: music_video(&[nav]),
            video: has_video(&[nav]),
            explicit: explicit(&r["subtitleBadges"]),
            stands_for: None,
        })
    } else if let Some(playlist) = nav["watchPlaylistEndpoint"]["playlistId"].as_str() {
        Target::Playlist(playlist.to_owned())
    } else {
        target(nav)?
    };
    let round = matches!(target, Target::Artist(_));
    let album = matches!(target, Target::Song(_))
        .then(|| menu_album(&r["menu"]))
        .flatten();
    Some(Card {
        title,
        subtitle,
        thumbs,
        target,
        round,
        links: artist_links(&r["subtitle"]),
        album,
    })
}

fn is_video(item: &Value) -> bool {
    let (two, row) = (
        &item["musicTwoRowItemRenderer"],
        &item["musicResponsiveListItemRenderer"],
    );
    let own = [
        &two["navigationEndpoint"],
        &row["overlay"],
        &row["flexColumns"][0],
        &item["navigationEndpoint"],
    ];
    has_video(&own)
}

/// Names in a header strapline, linked when they are.
pub(crate) fn links(v: &Value) -> Vec<Link> {
    let all = arr(&v["runs"]);
    (0..all.len())
        .filter(|&i| !joins_names(all, i))
        .filter_map(|i| {
            let name = all[i]["text"].as_str()?.trim();
            (!name.is_empty()).then(|| Link {
                name: name.to_owned(),
                id: browse_id(&all[i]),
            })
        })
        .collect()
}

pub(crate) fn is_year(s: &str) -> bool {
    s.get(..4)
        .is_some_and(|y| y.bytes().all(|b| b.is_ascii_digit()))
        && matches!(&s[4..], "" | "年" | "년")
}
