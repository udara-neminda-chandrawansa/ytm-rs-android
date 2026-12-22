//! Signed-in Library fetchers and parsers extracted from upstream `ytm-rs/src/ytm.rs`.
//!
//! All requests here are account-scoped and call `Api::call_signed_in`, so a
//! signed-out client fails with `CoreError::Unauthorized` without touching the
//! network. Later-page failures keep the pages already loaded, matching the
//! upstream library behavior.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::catalog::{
    CollectionKind, CollectionPage, PlaylistPage, album_song, collection_header, is_year, links,
    list_page, parse_playlist, playlist_continuation, two_row,
};
use crate::error::CoreError;
use crate::model::{Card, Link, Track};
use crate::search::{
    UPLOADS, arr, continuation, item_token, list_card, list_item, text, thumbs, upload_kind,
};
use crate::transport::Api;

/// The songs saved to the library, as Library › Songs lists them on the website.
pub const LIBRARY_SONGS: &str = "FEmusic_liked_videos";

/// The account's Liked Music playlist.
pub const LIKED_MUSIC: &str = "LM";

/// Whether `id` is an artist's songs in the account's library ("MPLA").
pub fn is_library_artist(id: &str) -> bool {
    id.starts_with("MPLA")
}

/// Whether `id` is one of the account's uploaded album or artist pages.
pub fn is_uploaded(id: &str) -> bool {
    upload_kind(id).is_some()
}

/// Liked Music, kept as the account's playlist.
pub async fn liked_music(api: &Api) -> Result<CollectionPage, CoreError> {
    let v = api
        .call_signed_in("browse", json!({ "browseId": format!("VL{LIKED_MUSIC}") }))
        .await?;
    parse_playlist(&v, LIKED_MUSIC)
        .ok_or_else(|| CoreError::Parse("YouTube Music returned an empty playlist page".into()))
}

/// The next page of Liked Music.
pub async fn liked_music_more(api: &Api, token: &str) -> Result<PlaylistPage, CoreError> {
    let v = api
        .call_signed_in("browse", json!({ "continuation": token }))
        .await?;
    let (tracks, _ids, continuation) = playlist_continuation(&v).ok_or_else(|| {
        CoreError::Parse("YouTube Music returned an unexpected playlist page".into())
    })?;
    Ok(PlaylistPage {
        tracks,
        continuation,
    })
}

// ------------------------------------------------------------- saved lists

/// Saved playlists, newest activity first, every page.
pub async fn saved_playlists(api: &Api) -> Result<Vec<Card>, CoreError> {
    saved(
        api,
        "4qmFsgIrEhdGRW11c2ljX2xpa2VkX3BsYXlsaXN0cxoQZ2dNR0tnUUlBQkFCb0FZQg%3D%3D",
    )
    .await
}

/// Saved albums and singles, every page.
pub async fn saved_albums(api: &Api) -> Result<Vec<Card>, CoreError> {
    saved(
        api,
        "4qmFsgIoEhRGRW11c2ljX2xpa2VkX2FsYnVtcxoQZ2dNR0tnUUlBQkFCb0FZQg%3D%3D",
    )
    .await
}

async fn saved(api: &Api, token: &str) -> Result<Vec<Card>, CoreError> {
    let v = api
        .call_signed_in("browse", json!({ "continuation": token }))
        .await?;
    let sections = arr(&v["continuationContents"]["sectionListContinuation"]["contents"]);
    let mut cards = grid_cards(sections);
    let mut token = sections.iter().find_map(|s| grid_next(&s["gridRenderer"]));
    for _ in 0..100 {
        let Some(t) = token.take() else {
            break;
        };
        // A later page failing keeps the pages already loaded.
        let Ok(v) = api
            .call_signed_in("browse", json!({ "continuation": t }))
            .await
        else {
            break;
        };
        let (more, next) = grid_continuation(&v);
        if more.is_empty() {
            break;
        }
        cards.extend(more);
        token = next;
    }
    Ok(cards)
}

fn grid_cards(sections: &[Value]) -> Vec<Card> {
    sections
        .iter()
        .flat_map(|s| arr(&s["gridRenderer"]["items"]))
        .filter_map(|i| two_row(&i["musicTwoRowItemRenderer"]))
        .collect()
}

fn grid_continuation(v: &Value) -> (Vec<Card>, Option<String>) {
    grid_continuation_items(v)
        .map(|(items, next)| (two_rows(items), next))
        .unwrap_or_default()
}

fn grid_continuation_items(v: &Value) -> Option<(&[Value], Option<String>)> {
    let items =
        &v["onResponseReceivedActions"][0]["appendContinuationItemsAction"]["continuationItems"];
    if let Some(items) = items.as_array() {
        return Some((items.as_slice(), item_token(items)));
    }
    let grid = &v["continuationContents"]["gridContinuation"];
    Some((grid["items"].as_array()?.as_slice(), grid_next(grid)))
}

fn grid_next(grid: &Value) -> Option<String> {
    continuation(grid).or_else(|| item_token(arr(&grid["items"])))
}

fn two_rows(items: &[Value]) -> Vec<Card> {
    items
        .iter()
        .filter_map(|i| two_row(&i["musicTwoRowItemRenderer"]))
        .collect()
}

/// The podcast shows saved to the library, with its own lists first.
pub async fn saved_podcasts(api: &Api) -> Result<Vec<Card>, CoreError> {
    let v = api
        .call_signed_in(
            "browse",
            json!({ "browseId": "FEmusic_library_non_music_audio_list" }),
        )
        .await?;
    let sections = arr(
        &v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]
            ["contents"],
    );
    let mut cards = grid_cards(sections);
    let mut token = sections.iter().find_map(|s| grid_next(&s["gridRenderer"]));
    for _ in 0..100 {
        let Some(t) = token.take() else {
            break;
        };
        let Ok(v) = api
            .call_signed_in("browse", json!({ "continuation": t }))
            .await
        else {
            break;
        };
        let (more, next) = grid_continuation(&v);
        if more.is_empty() {
            break;
        }
        cards.extend(more);
        token = next;
    }
    Ok(cards)
}

/// The artists the account subscribes to, as Library › Artists lists them.
pub async fn subscribed_artists(api: &Api) -> Result<Vec<Card>, CoreError> {
    let v = api
        .call_signed_in(
            "browse",
            json!({ "browseId": "FEmusic_library_corpus_artists" }),
        )
        .await?;
    let sections = arr(
        &v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]
            ["contents"],
    );
    let Some(shelf) = sections
        .iter()
        .map(|s| &s["musicShelfRenderer"])
        .find(|s| !s.is_null())
    else {
        return Ok(Vec::new());
    };
    let mut cards = list_cards(arr(&shelf["contents"]));
    let mut token = continuation(shelf).or_else(|| item_token(arr(&shelf["contents"])));
    for _ in 0..100 {
        let Some(t) = token.take() else {
            break;
        };
        let Ok(v) = api
            .call_signed_in("browse", json!({ "continuation": t }))
            .await
        else {
            break;
        };
        let (more, next) = shelf_continuation(&v);
        if more.is_empty() {
            break;
        }
        cards.extend(more);
        token = next;
    }
    Ok(cards)
}

fn shelf_continuation(v: &Value) -> (Vec<Card>, Option<String>) {
    let appended = arr(
        &v["onResponseReceivedActions"][0]["appendContinuationItemsAction"]["continuationItems"],
    );
    if !appended.is_empty() {
        return (list_cards(appended), item_token(appended));
    }
    let more = &v["continuationContents"]["musicShelfContinuation"];
    (list_cards(arr(&more["contents"])), continuation(more))
}

fn list_cards(items: &[Value]) -> Vec<Card> {
    items
        .iter()
        .filter_map(|i| list_card(&i["musicResponsiveListItemRenderer"]))
        .collect()
}

// ------------------------------------------------------- history & uploads

/// Recently played, newest first, each song once.
pub async fn history(api: &Api) -> Result<Vec<Track>, CoreError> {
    let v = api
        .call_signed_in(
            "browse",
            json!({ "browseId": "FEmusic_history", "params": "oggECgIIAQ%3D%3D" }),
        )
        .await?;
    let sections = arr(
        &v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]
            ["contents"],
    );
    let mut seen = HashSet::new();
    Ok(sections
        .iter()
        .flat_map(|s| arr(&s["musicShelfRenderer"]["contents"]))
        .filter_map(|i| list_item(&i["musicResponsiveListItemRenderer"]))
        .filter(|t| seen.insert(t.id.clone()))
        .collect())
}

/// Songs the account uploaded (Library › Uploads).
pub async fn uploads(api: &Api) -> Result<Vec<Track>, CoreError> {
    let v = api
        .call_signed_in("browse", json!({ "browseId": format!("{UPLOADS}tracks") }))
        .await?;
    let Some(shelf) = upload_shelf(&v) else {
        return Ok(Vec::new());
    };
    let mut tracks = upload_rows(shelf);
    tracks.extend(more_uploads(api, continuation(shelf)).await?);
    Ok(tracks)
}

/// One of the account's uploaded albums.
pub async fn upload_album(api: &Api, id: &str) -> Result<CollectionPage, CoreError> {
    let v = api
        .call_signed_in("browse", json!({ "browseId": id }))
        .await?;
    let (mut a, token, artists) = parse_upload_album(&v, id)
        .ok_or_else(|| CoreError::Parse("YouTube Music returned an empty album".into()))?;
    let link = Link {
        name: a.title.clone(),
        id: Some(id.to_owned()),
    };
    for t in more_uploads(api, token).await? {
        let t = album_song(t, &a.thumbs, &artists, &link);
        a.tracks.push(t);
    }
    Ok(a)
}

/// One of the account's uploaded artists: the page lists the account's songs by them.
pub async fn upload_artist(api: &Api, id: &str) -> Result<CollectionPage, CoreError> {
    let v = api
        .call_signed_in("browse", json!({ "browseId": id }))
        .await?;
    let (mut page, token) = parse_upload_artist(&v, id)
        .ok_or_else(|| CoreError::Parse("YouTube Music returned an empty artist page".into()))?;
    page.tracks.extend(more_uploads(api, token).await?);
    Ok(page)
}

async fn more_uploads(api: &Api, mut token: Option<String>) -> Result<Vec<Track>, CoreError> {
    let mut tracks = Vec::new();
    while let Some(t) = token.take() {
        let v = api
            .call_signed_in("browse", json!({ "continuation": t }))
            .await?;
        let more = &v["continuationContents"]["musicShelfContinuation"];
        let rows = upload_rows(more);
        // An empty page ends the list, so a token leading nowhere can't loop.
        if rows.is_empty() {
            break;
        }
        tracks.extend(rows);
        token = continuation(more);
    }
    Ok(tracks)
}

fn upload_shelf(v: &Value) -> Option<&Value> {
    for tab in arr(&v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"]) {
        for s in arr(&tab["tabRenderer"]["content"]["sectionListRenderer"]["contents"]) {
            if !s["musicShelfRenderer"].is_null() {
                return Some(&s["musicShelfRenderer"]);
            }
        }
    }
    for s in arr(
        &v["contents"]["twoColumnBrowseResultsRenderer"]["secondaryContents"]["sectionListRenderer"]
            ["contents"],
    ) {
        if !s["musicShelfRenderer"].is_null() {
            return Some(&s["musicShelfRenderer"]);
        }
    }
    None
}

fn upload_rows(shelf: &Value) -> Vec<Track> {
    arr(&shelf["contents"])
        .iter()
        .filter_map(|i| upload_row(&i["musicResponsiveListItemRenderer"]))
        .collect()
}

/// An uploaded song's row; some name the song only in their menu.
fn upload_row(r: &Value) -> Option<Track> {
    list_item(r).or_else(|| {
        let id = arr(&r["menu"]["menuRenderer"]["items"])
            .iter()
            .find_map(|i| {
                let queued = &i["menuServiceItemRenderer"]["serviceEndpoint"]["queueAddEndpoint"]
                    ["queueTarget"]["videoId"];
                queued.as_str().or_else(|| {
                    i["menuNavigationItemRenderer"]["navigationEndpoint"]["watchEndpoint"]
                        ["videoId"]
                        .as_str()
                })
            })?;
        let mut r = r.clone();
        r["playlistItemData"] = json!({ "videoId": id });
        list_item(&r)
    })
}

fn parse_upload_album(v: &Value, id: &str) -> Option<(CollectionPage, Option<String>, Vec<Link>)> {
    let h = std::iter::once(&v["header"]["musicDetailHeaderRenderer"])
        .chain(collection_header(
            &v["contents"]["twoColumnBrowseResultsRenderer"],
        ))
        .find(|h| !h.is_null())?;
    let title = text(&h["title"])?;
    let mut parts = links(&h["subtitle"]);
    let kind = match parts.first() {
        Some(p) if p.id.is_none() && !is_year(&p.name) => parts.remove(0).name,
        _ => "Album".to_owned(),
    };
    let year = parts
        .iter()
        .position(|p| is_year(&p.name))
        .map(|i| parts.remove(i).name);
    let strapline = links(&h["straplineTextOne"]);
    let artists = if strapline.is_empty() {
        parts
    } else {
        strapline
    };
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
    let thumb = &h["thumbnail"];
    let thumbs = thumbs(if thumb["croppedSquareThumbnailRenderer"].is_null() {
        &thumb["musicThumbnailRenderer"]
    } else {
        &thumb["croppedSquareThumbnailRenderer"]
    });
    let link = Link {
        name: title.clone(),
        id: Some(id.to_owned()),
    };
    let shelf = upload_shelf(v);
    let tracks = shelf
        .map(upload_rows)
        .unwrap_or_default()
        .into_iter()
        .map(|t| album_song(t, &thumbs, &artists, &link))
        .collect();
    Some((
        CollectionPage {
            id: id.to_owned(),
            kind: CollectionKind::Album,
            title,
            subtitle,
            description: text(&h["description"]).or_else(|| {
                text(&h["description"]["musicDescriptionShelfRenderer"]["description"])
            }),
            thumbs,
            tracks,
            shelves: Vec::new(),
            continuation: None,
        },
        shelf.and_then(continuation),
        artists,
    ))
}

fn parse_upload_artist(v: &Value, id: &str) -> Option<(CollectionPage, Option<String>)> {
    let shelf = upload_shelf(v);
    let tracks = shelf.map(upload_rows).unwrap_or_default();
    let name = v["header"]
        .as_object()
        .and_then(|h| h.values().find_map(|h| text(&h["title"])))
        .or_else(|| {
            tracks
                .iter()
                .flat_map(|t| &t.artists)
                .find(|a| a.id.as_deref() == Some(id))
                .map(|a| a.name.clone())
        })
        .or_else(|| tracks.first()?.artists.first().map(|a| a.name.clone()))?;
    Some((
        CollectionPage {
            id: id.to_owned(),
            kind: CollectionKind::Artist,
            title: name,
            subtitle: String::new(),
            description: None,
            thumbs: Vec::new(),
            tracks,
            shelves: Vec::new(),
            continuation: None,
        },
        shelf.and_then(continuation),
    ))
}

// ------------------------------------------------------- library songs

/// Library › Songs' first page and the token for its next page.
pub async fn library_songs(api: &Api) -> Result<CollectionPage, CoreError> {
    let v = api
        .call_signed_in("browse", json!({ "browseId": LIBRARY_SONGS }))
        .await?;
    let (tracks, token) = parse_library_songs(&v);
    Ok(CollectionPage {
        id: LIBRARY_SONGS.to_owned(),
        kind: CollectionKind::Playlist,
        title: String::new(),
        subtitle: String::new(),
        description: None,
        thumbs: Vec::new(),
        tracks,
        shelves: Vec::new(),
        continuation: token,
    })
}

/// An artist's songs in the library, laid out as Library › Songs is, under their name.
pub async fn library_artist(api: &Api, id: &str) -> Result<CollectionPage, CoreError> {
    let v = api
        .call_signed_in("browse", json!({ "browseId": id }))
        .await?;
    let (tracks, token) = parse_library_songs(&v);
    let title = text(&v["header"]["musicHeaderRenderer"]["title"]).unwrap_or_default();
    let thumbs = tracks.first().map(|t| t.thumbs.clone()).unwrap_or_default();
    Ok(CollectionPage {
        id: id.to_owned(),
        kind: CollectionKind::Playlist,
        title,
        subtitle: "From your library".into(),
        description: None,
        thumbs,
        tracks,
        shelves: Vec::new(),
        continuation: token,
    })
}

fn parse_library_songs(v: &Value) -> (Vec<Track>, Option<String>) {
    let sections = arr(
        &v["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]
            ["contents"],
    );
    let shelf = sections
        .iter()
        .map(|s| &s["musicShelfRenderer"])
        .find(|s| !s.is_null());
    let Some(shelf) = shelf else {
        return (Vec::new(), None);
    };
    let (tracks, _ids, token) = list_page(arr(&shelf["contents"]));
    (tracks, token.or_else(|| continuation(shelf)))
}

/// The next page of Library › Songs, or another library artist's songs.
pub async fn library_songs_more(api: &Api, token: &str) -> Result<PlaylistPage, CoreError> {
    let v = api
        .call_signed_in("browse", json!({ "continuation": token }))
        .await?;
    let items =
        &v["onResponseReceivedActions"][0]["appendContinuationItemsAction"]["continuationItems"];
    if !items.is_null() {
        let (tracks, _ids, next) = list_page(arr(items));
        return Ok(PlaylistPage {
            tracks,
            continuation: next,
        });
    }
    let cont = &v["continuationContents"];
    let shelf = if cont["musicPlaylistShelfContinuation"].is_null() {
        &cont["musicShelfContinuation"]
    } else {
        &cont["musicPlaylistShelfContinuation"]
    };
    if shelf.is_null() {
        return Err(CoreError::Parse(
            "YouTube Music returned an unexpected library page".into(),
        ));
    }
    let (tracks, _ids, token) = list_page(arr(&shelf["contents"]));
    Ok(PlaylistPage {
        tracks,
        continuation: token.or_else(|| continuation(shelf)),
    })
}
