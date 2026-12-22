//! Anonymous search requests and parsing extracted from upstream `ytm-rs/src/ytm.rs`.
//!
//! Scope adaptations:
//! - Anonymous only: no signed-in search history, library scopes, or per-account
//!   toggles. The global library-toggle bookkeeping calls were removed.
//! - Pure search-row parsing and card/shape helpers are kept with upstream tests.
//! - The podcast-show toggle and signed-in upload/library browsing helpers are
//!   not part of this slice; `target` still maps the pages it can recognize.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::CoreError;
use crate::model::{Card, Link, Target, Thumb, Track};
use crate::transport::Api;

// ----------------------------------------------------------------------- search

/// `search` filters, as the chips on music.youtube.com's results set them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Songs,
    Albums,
    Artists,
    /// Playlists made by YouTube Music (not the community ones).
    Playlists,
    /// Playlists made by YouTube Music's listeners, which the site keeps on their own
    /// shelf.
    Community,
    Videos,
    /// Podcast shows.
    Podcasts,
    /// Podcast episodes.
    Episodes,
}

impl Filter {
    pub fn params(&self) -> &'static str {
        match self {
            Filter::Songs => "EgWKAQIIAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D",
            Filter::Albums => "EgWKAQIYAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D",
            Filter::Artists => "EgWKAQIgAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D",
            Filter::Playlists => "EgeKAQQoADgBahIQAxAEEAkQDhAKEAUQERAQEBU%3D",
            Filter::Community => "EgeKAQQoAEABahIQAxAEEAkQDhAKEAUQERAQEBU%3D",
            Filter::Videos => "EgWKAQIQAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D",
            Filter::Podcasts => "EgWKAQJQAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D",
            Filter::Episodes => "EgWKAQJIAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D",
        }
    }
}

/// One page of a filtered search: its rows and the token for the page after it.
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SearchPage {
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub cards: Vec<Card>,
    pub continuation: Option<String>,
}

/// A search answer's rows and next-page token. Filtered searches put their rows in one
/// shelf; a continuation comes back either as that shelf (`continuationContents`) or as
/// items to append to it, with the next token on its last item.
fn search_page_rows(v: &Value) -> (Vec<Value>, Option<String>) {
    let mut rows = Vec::new();
    let mut token = None;
    let sections = arr(
        &v["contents"]["tabbedSearchResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]
            ["contents"],
    );
    if !sections.is_empty() {
        for s in sections {
            let shelf = &s["musicShelfRenderer"];
            if shelf.is_null() {
                continue;
            }
            let items = arr(&shelf["contents"]);
            rows.extend(items.iter().cloned());
            token = token
                .or_else(|| continuation(shelf))
                .or_else(|| item_token(items));
        }
        return (rows, token);
    }
    let appended = arr(
        &v["onResponseReceivedActions"][0]["appendContinuationItemsAction"]["continuationItems"],
    );
    if !appended.is_empty() {
        rows.extend(appended.iter().cloned());
        return (rows, item_token(appended));
    }
    let shelf = &v["continuationContents"]["musicShelfContinuation"];
    if !shelf.is_null() {
        let items = arr(&shelf["contents"]);
        rows.extend(items.iter().cloned());
        return (rows, continuation(shelf).or_else(|| item_token(items)));
    }
    // A continuation of a whole section, as the library's searches come back.
    let sec = &v["continuationContents"]["sectionListContinuation"];
    for s in arr(&sec["contents"]) {
        let shelf = &s["musicShelfRenderer"];
        let items = arr(&shelf["contents"]);
        rows.extend(items.iter().cloned());
        token = token
            .or_else(|| continuation(shelf))
            .or_else(|| item_token(items));
    }
    (rows, token.or_else(|| continuation(sec)))
}

fn track_page(v: &Value) -> SearchPage {
    let (rows, continuation) = search_page_rows(v);
    SearchPage {
        tracks: rows
            .iter()
            .filter_map(|i| list_item(&i["musicResponsiveListItemRenderer"]))
            .collect(),
        cards: Vec::new(),
        continuation,
    }
}

fn filtered_page(v: &Value) -> SearchPage {
    let (rows, continuation) = search_page_rows(v);
    SearchPage {
        tracks: rows
            .iter()
            .filter_map(|i| list_item(&i["musicResponsiveListItemRenderer"]))
            .collect(),
        cards: rows
            .iter()
            .filter_map(|i| list_card(&i["musicResponsiveListItemRenderer"]))
            .collect(),
        continuation,
    }
}

fn mixed_page(v: &Value) -> SearchPage {
    let mut page = filtered_page(v);
    let sections = arr(
        &v["contents"]["tabbedSearchResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]["sectionListRenderer"]
            ["contents"],
    );
    for section in sections {
        if let Some(card) = top_card(&section["musicCardShelfRenderer"]) {
            page.cards.push(card);
        }
        for item in arr(&section["itemSectionRenderer"]["contents"]) {
            let row = &item["musicResponsiveListItemRenderer"];
            if let Some(track) = list_item(row) {
                page.tracks.push(track);
            } else if let Some(card) = list_card(row) {
                page.cards.push(card);
            }
        }
    }
    page
}

/// The unfiltered search: ranked song rows plus album, artist and playlist cards.
pub async fn search_page(api: &Api, query: &str) -> Result<SearchPage, CoreError> {
    let body = json!({ "query": query });
    let v = if api.is_signed_in() {
        api.call_signed_in("search", body).await?
    } else {
        api.call("search", body).await?
    };
    Ok(mixed_page(&v))
}

/// The songs for an anonymous search, with the token for its next page.
pub async fn search_songs_page(api: &Api, query: &str) -> Result<SearchPage, CoreError> {
    let body = json!({ "query": query, "params": Filter::Songs.params() });
    let v = if api.is_signed_in() {
        api.call_signed_in("search", body).await?
    } else {
        api.call("search", body).await?
    };
    Ok(track_page(&v))
}

/// A filtered search page for albums, artists or playlists.
pub async fn search_filtered_page(
    api: &Api,
    query: &str,
    filter: Filter,
) -> Result<SearchPage, CoreError> {
    let body = json!({ "query": query, "params": filter.params() });
    let v = if api.is_signed_in() {
        api.call_signed_in("search", body).await?
    } else {
        api.call("search", body).await?
    };
    Ok(filtered_page(&v))
}

/// The page after `token`: the next rows and cards in an unfiltered search.
pub async fn search_more(api: &Api, token: &str) -> Result<SearchPage, CoreError> {
    let body = json!({ "continuation": token });
    let v = if api.is_signed_in() {
        api.call_signed_in("search", body).await?
    } else {
        api.call("search", body).await?
    };
    Ok(filtered_page(&v))
}

/// The next page of an album, artist or playlist filtered search.
pub async fn search_filtered_more(api: &Api, token: &str) -> Result<SearchPage, CoreError> {
    let body = json!({ "continuation": token });
    let v = if api.is_signed_in() {
        api.call_signed_in("search", body).await?
    } else {
        api.call("search", body).await?
    };
    Ok(filtered_page(&v))
}

/// What a search answers about the words typed, when it took them for a misspelling.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Spelling {
    /// The results are for these words instead.
    ShowingFor(String),
    /// The results are for the words typed; these may have been meant.
    DidYouMean(String),
}

/// A search's own answer, before the searches of each kind: its Top result (what the words
/// most likely mean), the spelling it went by, and the artists, albums and playlists it
/// ranked for them, which a search of one kind alone only matches by name.
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SearchLead {
    pub top: Option<Card>,
    pub spelling: Option<Spelling>,
    pub artists: Vec<Card>,
    pub albums: Vec<Card>,
    pub playlists: Vec<Card>,
}

/// The unfiltered anonymous search for `query`, for what leads it.
pub async fn search_lead(api: &Api, query: &str) -> Result<SearchLead, CoreError> {
    let body = json!({ "query": query });
    let v = if api.is_signed_in() {
        api.call_signed_in("search", body).await?
    } else {
        api.call("search", body).await?
    };
    Ok(parse_lead(&v))
}

fn parse_lead(v: &Value) -> SearchLead {
    let mut out = SearchLead::default();
    let tabs = arr(&v["contents"]["tabbedSearchResultsRenderer"]["tabs"]);
    let picked = tabs
        .iter()
        .map(|t| &t["tabRenderer"])
        .find(|t| t["selected"] == true);
    let Some(tab) = picked.or_else(|| tabs.first().map(|t| &t["tabRenderer"])) else {
        return out;
    };
    for s in arr(&tab["content"]["sectionListRenderer"]["contents"]) {
        if out.top.is_none() {
            out.top = top_card(&s["musicCardShelfRenderer"]);
        }
        for i in arr(&s["itemSectionRenderer"]["contents"]) {
            if let Some(q) = text(&i["showingResultsForRenderer"]["correctedQuery"]) {
                out.spelling = Some(Spelling::ShowingFor(q));
            } else if let Some(q) = text(&i["didYouMeanRenderer"]["correctedQuery"]) {
                out.spelling = Some(Spelling::DidYouMean(q));
            }
            // Its rows are of every kind, in the order it ranks them. The ones that open a
            // page go to their shelves; a listener's profile and a podcast show have none.
            let row = &i["musicResponsiveListItemRenderer"];
            let shelf = match page_type(row) {
                Some("MUSIC_PAGE_TYPE_ARTIST") => &mut out.artists,
                Some("MUSIC_PAGE_TYPE_ALBUM" | "MUSIC_PAGE_TYPE_AUDIOBOOK") => &mut out.albums,
                Some("MUSIC_PAGE_TYPE_PLAYLIST") => &mut out.playlists,
                _ => continue,
            };
            shelf.extend(list_card(row));
        }
    }
    out
}

/// The Top result card: its title says where it goes (a song or video plays, anything
/// else opens), its subtitle what it is ("Album • Pink Floyd • 1973").
fn top_card(r: &Value) -> Option<Card> {
    let title = text(&r["title"])?;
    let nav = match &r["title"]["runs"][0]["navigationEndpoint"] {
        Value::Null => &r["onTap"],
        nav => nav,
    };
    let sub = &r["subtitle"];
    let thumbs = thumbs(&r["thumbnail"]["musicThumbnailRenderer"]);
    let target = match nav["watchEndpoint"]["videoId"].as_str() {
        Some(id) => Target::Song(Track {
            id: id.to_owned(),
            title: title.clone(),
            artists: artist_links(sub),
            duration: runs(sub)
                .filter_map(|run| run["text"].as_str())
                .filter(|s| looks_like_duration(s))
                .find_map(parse_duration),
            thumbs: thumbs.clone(),
            music_video: music_video(&[nav]),
            video: has_video(&[nav]),
            explicit: explicit(&r["subtitleBadges"]),
            ..Default::default()
        }),
        None => target(nav)?,
    };
    let album = matches!(target, Target::Song(_))
        .then(|| menu_album(&r["menu"]))
        .flatten();
    let round = matches!(target, Target::Artist(_));
    Some(Card {
        title,
        subtitle: text(sub).unwrap_or_default(),
        thumbs,
        target,
        round,
        links: artist_links(sub),
        album,
    })
}

/// The album a menu's Go to album opens: a song card's only mention of its album.
pub(crate) fn menu_album(menu: &Value) -> Option<String> {
    // Read as a row's album link is: the item carries its navigation as a text run does.
    // The first album item with an id wins, so a broken one ahead of it doesn't hide it.
    arr(&menu["menuRenderer"]["items"])
        .iter()
        .map(|i| &i["menuNavigationItemRenderer"])
        .filter(|i| page_type(i) == Some("MUSIC_PAGE_TYPE_ALBUM"))
        .find_map(|i| browse_id(i).filter(|id| !id.is_empty()))
}

/// The target of a browse navigation endpoint, if the app knows that page kind.
pub(crate) fn target(nav: &Value) -> Option<Target> {
    let id = nav["browseEndpoint"]["browseId"].as_str()?.to_owned();
    // Your uploads' own artist and album pages, whatever page type their links carry; Library
    // › Uploads' own tabs open another way.
    if id.starts_with(UPLOADS) {
        return match upload_kind(&id)? {
            "MUSIC_PAGE_TYPE_ALBUM" => Some(Target::Album(id)),
            _ => Some(Target::Artist(id)),
        };
    }
    Some(match page_type(nav)? {
        "MUSIC_PAGE_TYPE_ALBUM" | "MUSIC_PAGE_TYPE_AUDIOBOOK" => Target::Album(id),
        "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL" => Target::Artist(id),
        // An artist's songs in your library ("MPLA" and their channel): their own page opens.
        "MUSIC_PAGE_TYPE_LIBRARY_ARTIST" => {
            Target::Artist(id.strip_prefix("MPLA").unwrap_or(&id).to_owned())
        }
        "MUSIC_PAGE_TYPE_PLAYLIST" => {
            Target::Playlist(id.strip_prefix("VL").unwrap_or(&id).to_owned())
        }
        "MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE" => Target::Playlist(id),
        _ => return None,
    })
}

/// A list row that opens a page rather than playing (search results, chart artists).
pub(crate) fn list_card(r: &Value) -> Option<Card> {
    let target = target(&r["navigationEndpoint"])?;
    let col = |i: usize| &r["flexColumns"][i]["musicResponsiveListItemFlexColumnRenderer"]["text"];
    let title = text(col(0))?;
    let detail = col(1);
    let line: String = runs(detail).filter_map(|r| r["text"].as_str()).collect();
    let mut parts: Vec<&str> = line.split(" • ").filter(|p| !p.is_empty()).collect();
    // Search rows lead with the kind ("Artist • 239M monthly audience", "アーティスト • …"),
    // unlinked and in the language asked for; a card shows it already.
    let unlinked_first = runs(detail)
        .next()
        .is_some_and(|r| r["navigationEndpoint"].is_null());
    if matches!(target, Target::Artist(_)) && parts.len() >= 2 && unlinked_first {
        parts.remove(0);
    }
    let subtitle = match &target {
        Target::Playlist(_) => std::iter::once("Playlist")
            .chain(parts.iter().copied().filter(|p| *p != "Playlist"))
            .collect::<Vec<_>>()
            .join(" • "),
        Target::Artist(_) if parts.is_empty() => "Artist".into(),
        _ => parts.join(" • "),
    };
    let round = matches!(target, Target::Artist(_));
    Some(Card {
        title,
        subtitle,
        thumbs: thumbs(&r["thumbnail"]["musicThumbnailRenderer"]),
        target,
        round,
        links: artist_links(detail),
        album: None,
    })
}

/// A song row (playlists, search, album tracks, Quick picks).
pub(crate) fn list_item(r: &Value) -> Option<Track> {
    let cols = arr(&r["flexColumns"]);
    let col = |i: usize| {
        cols.get(i)
            .map(|c| &c["musicResponsiveListItemFlexColumnRenderer"]["text"])
    };
    let title = text(col(0)?)?;
    let id = r["playlistItemData"]["videoId"]
        .as_str()
        .or_else(|| {
            runs(col(0)?)
                .find_map(|run| run["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str())
        })?
        .to_owned();
    // The second column starts with the artists ("A & B", linked or not), then on
    // search rows " • Album • 3:22"; the rest hold plays, album and so on.
    let mut artists = Vec::new();
    let mut album = None;
    let mut duration = None;
    let mut plays = None;
    let mut in_artists = true;
    let parts = [&r["overlay"], &r["flexColumns"][0]];
    let (music_video, video) = (music_video(&parts), has_video(&parts));
    for c in 1..cols.len() {
        let column = arr(&col(c)?["runs"]);
        for (i, run) in column.iter().enumerate() {
            let name = run["text"].as_str().unwrap_or_default();
            // Uploads link their artist and album to the account's own pages of them.
            let (kind, id) = (upload_page(run).or_else(|| page_type(run)), browse_id(run));
            if c == 1 && in_artists {
                match name.trim() {
                    "•" => in_artists = false,
                    _ if joins_names(column, i) => {}
                    "Song" | "Video" | "Episode" if i == 0 => {}
                    n if kind.is_none_or(|k| {
                        k == "MUSIC_PAGE_TYPE_ARTIST" || k == "MUSIC_PAGE_TYPE_USER_CHANNEL"
                    }) && !looks_like_duration(n)
                        && !ends_with_plays(n) =>
                    {
                        artists.push(Link {
                            name: n.to_owned(),
                            id: id.clone(),
                        })
                    }
                    _ => {}
                }
                if in_artists {
                    continue;
                }
            }
            match kind {
                Some("MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL") => {
                    if let Some(known) = artists
                        .iter_mut()
                        .find(|artist| artist.name == name && artist.id.is_none())
                    {
                        known.id = id;
                    } else if !artists
                        .iter()
                        .any(|artist| artist.name == name && artist.id == id)
                    {
                        artists.push(Link {
                            name: name.to_owned(),
                            id,
                        });
                    }
                }
                Some("MUSIC_PAGE_TYPE_ALBUM") => {
                    album = Some(Link {
                        name: name.to_owned(),
                        id,
                    })
                }
                // Search rows put the length in the text ("Artist • Album • 3:22").
                _ if duration.is_none() && looks_like_duration(name) => {
                    duration = parse_duration(name)
                }
                _ if ends_with_plays(name) => plays = count(name),
                // In another language ("再生回数 966万 回"): an unlinked count in a column
                // of its own, or after the artists on a song's row (a video's is its views).
                // Not a date ("Dec 28, 2025", "2025/12/28"), which holds more than one number.
                None if plays.is_none() && id.is_none() && (c >= 2 || !video) => {
                    plays = lone_count(name)
                }
                _ => {}
            }
        }
        in_artists = false;
    }
    // Playlist rows carry the length ("3:45") in a fixed column.
    if let Some(d) = r["fixedColumns"][0]["musicResponsiveListItemFixedColumnRenderer"]["text"]["runs"][0]["text"].as_str().and_then(parse_duration) {
        duration = Some(d);
    }
    let track_nr = text(&r["index"]).and_then(|n| n.parse().ok());
    let stands_for = like_target(&r["menu"]).filter(|v| *v != id);
    Some(Track {
        id,
        title,
        artists,
        album,
        duration,
        thumbs: thumbs(&r["thumbnail"]["musicThumbnailRenderer"]),
        track_nr,
        plays,
        music_video,
        video,
        explicit: explicit(&r["badges"]),
        stands_for,
    })
}

/// The video a row's menu likes or unlikes. In Liked Music, a video liked on YouTube is
/// listed as the song YouTube Music matched it to, and its menu still points at the video.
fn like_target(menu: &Value) -> Option<String> {
    fn find(v: &Value) -> Option<&str> {
        match v {
            Value::Object(m) => m
                .get("likeEndpoint")
                .and_then(|e| e["target"]["videoId"].as_str())
                .or_else(|| m.values().find_map(find)),
            Value::Array(a) => a.iter().find_map(find),
            _ => None,
        }
    }
    find(menu).map(str::to_owned)
}

pub(crate) fn artist_links(v: &Value) -> Vec<Link> {
    runs(v)
        .filter(|run| {
            matches!(
                upload_page(run).or_else(|| page_type(run)),
                Some("MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL")
            )
        })
        .map(|run| Link {
            name: run["text"].as_str().unwrap_or_default().to_owned(),
            id: browse_id(run),
        })
        .collect()
}

/// The run at `i` goes between names rather than being one, in any language: unlinked, and
/// no letters or digits (",", "&", "•", "、"), or a word between two linked names ("und", "et", "및").
pub(crate) fn joins_names(all: &[Value], i: usize) -> bool {
    let linked = |j: usize| {
        all.get(j)
            .is_some_and(|r| !r["navigationEndpoint"].is_null())
    };
    let text = all[i]["text"].as_str().unwrap_or_default();
    // Italian album credits can send the final name as plain text, after a padded "e".
    let italian = text.trim() == "e"
        && text.starts_with(char::is_whitespace)
        && text.ends_with(char::is_whitespace);
    !linked(i)
        && (!text.chars().any(char::is_alphanumeric)
            || i > 0 && (linked(i - 1) && linked(i + 1) || italian && i + 1 < all.len()))
}

pub(crate) fn ends_with_plays(s: &str) -> bool {
    s.strip_suffix("plays")
        .is_some_and(|head| head.ends_with(char::is_whitespace))
}

fn is_bidi(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub(crate) fn looks_like_duration(s: &str) -> bool {
    s.contains(':')
        && s.split(':')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) fn parse_duration(s: &str) -> Option<u32> {
    s.split(':').try_fold(0u32, |acc, p| {
        Some(acc * 60 + p.trim().parse::<u32>().ok()?)
    })
}

/// "3.6B plays", "40.1M", "12K subscribers", and as other languages write them ("再生回数
/// 966万 回", "1,2 Mio. Aufrufe") → the number. A comma or dot before three digits groups
/// thousands, before fewer it's the decimal point. A fraction without a unit after it isn't
/// a count: `None`, rather than one off by the unit.
pub(crate) fn count(s: &str) -> Option<u64> {
    count_and_rest(s).map(|(n, _)| n)
}

/// [`count`], when `s` holds no other number: "2025年12月28日" and "28.12.2025" are dates.
pub(crate) fn lone_count(s: &str) -> Option<u64> {
    count_and_rest(s)
        .filter(|(_, rest)| !rest.contains(|c: char| c.is_ascii_digit()))
        .map(|(n, _)| n)
}

/// [`count`], and the text after its number.
fn count_and_rest(orig: &str) -> Option<(u64, &str)> {
    let start = orig.find(|c: char| c.is_ascii_digit())?;
    let (prefix, s) = orig.split_at(start);
    let (mut num, mut fraction, mut i) = (String::new(), false, 0);
    while let Some(c) = s[i..].chars().next() {
        let next = i + c.len_utf8();
        let digits_after = s[next..].bytes().take_while(|d| d.is_ascii_digit()).count();
        match c {
            '0'..='9' => num.push(c),
            ',' | '.' | '\u{a0}' | '\u{202f}' if !fraction && digits_after == 3 => {}
            ',' | '.' if !fraction && digits_after > 0 => {
                fraction = true;
                num.push('.');
            }
            _ => break,
        }
        i = next;
    }
    let unit = s[i..].trim_start_matches(|c: char| c.is_whitespace() || is_bidi(c));
    // Split on whitespace and bidi marks only so "mil." (1e6) stays distinct from "mil" (1e3).
    let mut words = unit
        .split(|c: char| c.is_whitespace() || is_bidi(c))
        .filter(|w| !w.is_empty());
    let raw_word = words.next().unwrap_or_default();
    let next_word = words.next();
    let word = raw_word.trim_end_matches(['.', '॰']);
    let mult = match unit.chars().next() {
        Some('万' | '萬' | '만') => 1e4,
        Some('億' | '亿' | '억') => 1e8,
        _ if raw_word == "mil." => 1e6,
        _ if raw_word == "t." => 1e3,
        _ => match word {
            // Spanish billions: "3,4 mil M".
            "mil" if next_word == Some("M") => 1e9,
            // Assamese billions: "3.7 শঃ কোঃ".
            "শঃ" if next_word == Some("কোঃ") => 1e9,
            // Indonesian billions: "1,2 M pemutaran" / "1,2 M x ditonton" (M = miliar).
            "M" if matches!(
                next_word,
                Some(
                    "pemutaran"
                        | "ditonton"
                        | "kali"
                        | "x"
                        | "pendengar"
                        | "subscriber"
                        | "audiens"
                )
            ) =>
            {
                1e9
            }
            // Turkish thousands: "221 B dinlenme", "3,89 B", "Aylık kitle: 254 B" (B = bin).
            "B" if matches!(
                next_word,
                Some("dinlenme" | "görüntüleme" | "abone" | "izleyici")
            ) || prefix.contains("kitle")
                || s[..i].contains(',') =>
            {
                1e3
            }
            "K" | "k" | "Tsd" | "mil" | "mila" | "tys" | "тыс" | "тис" | "rb" | "Rb" | "tis"
            | "hilj" | "хил" | "хиљ" | "илј" | "tuh" | "χιλ" | "E" | "հզր" | "þ" | "ათ" | "м"
            | "миң" | "tūkst" | "мян" | "mijë" | "ming" | "N" | "ሺ" | "ألف" | "هزار" | "ہزار"
            | "हज़ार" | "हजार" | "ह" | "হাজাৰ" | "হা" | "હજાર" | "ਹਜ਼ਾਰ" | "ពាន់" | "ພັນ" | "พัน" | "ହ" => {
                1e3
            }
            "หมื่น" | "သောင်း" => 1e4,
            "lakh" | "लाख" | "লাখ" | "লা" | "લાખ" | "ಲಕ್ಷ" | "ലക്ഷം" | "ਲੱਖ" | "லட்சம்" | "లక్షలు"
            | "لاکھ" | "แสน" | "သိန်း" => 1e5,
            "M" | "m" | "Mio" | "mio" | "mi" | "Mln" | "mln" | "млн" | "jt" | "Jt" | "milj"
            | "mill" | "mn" | "Mn" | "мил" | "εκ" | "մլն" | "მლნ" | "сая" | "J" | "Tr" | "ሚ"
            | "مليون" | "میلیون" | "নিযুত" | "លាន" | "ລ້ານ" | "ล้าน" | "ନି" => {
                1e6
            }
            "crore" | "क" | "करोड" | "कोटी" | "কো" | "કરોડ" | "ಕೋಟಿ" | "കോടി" | "ਕਰੋੜ" | "கோடி"
            | "కోట్లు" | "کروڑ" | "ကုဋေ" | "ဋေ" => 1e7,
            "B"
            | "bn"
            | "Mrd"
            | "mrd"
            | "Md"
            | "md"
            | "bi"
            | "Mld"
            | "mld"
            | "млрд"
            | "mlr"
            | "Mlr"
            | "mjd"
            | "mlrd"
            | "mia"
            | "δισ"
            | "G"
            | "մլրդ"
            | "ma"
            | "მლრდ"
            | "млд"
            | "mljrd"
            | "милј"
            | "тэрбум"
            | "mM"
            | "Mr"
            | "T"
            | "ቢ"
            | "مليار"
            | "میلیارد"
            | "अ"
            | "અબજ"
            | "अब्ज"
            | "अरब"
            | "ਅਰਬ"
            | "ارب"
            | "ប៊ីលាន"
            | "ຕື້"
            | "พันล้าน"
            | "ବି" => 1e9,
            _ => {
                // Prefix units (Swahili "elfu 221", Sinhala "ද221ක්" / "මි55ක්" / "බි3.7ක්").
                let pre = prefix.trim_end_matches(|c: char| c.is_whitespace() || is_bidi(c));
                if pre.ends_with("elfu") || pre.ends_with('ද') {
                    1e3
                } else if pre.ends_with("මි") {
                    1e6
                } else if pre.ends_with("බි") {
                    1e9
                } else if fraction {
                    return None;
                } else {
                    1.0
                }
            }
        },
    };
    Some(((num.parse::<f64>().ok()? * mult).round() as u64, &s[i..]))
}

pub(crate) fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub(crate) fn runs(v: &Value) -> impl Iterator<Item = &Value> {
    arr(&v["runs"]).iter()
}

pub(crate) fn text(v: &Value) -> Option<String> {
    let s: String = runs(v).filter_map(|r| r["text"].as_str()).collect();
    (!s.is_empty()).then_some(s)
}

pub(crate) fn thumbs(r: &Value) -> Vec<Thumb> {
    arr(&r["thumbnail"]["thumbnails"])
        .iter()
        .filter_map(|t| {
            Some(Thumb {
                url: t["url"].as_str()?.to_owned(),
                width: t["width"].as_u64().unwrap_or(0) as u32,
                height: t["height"].as_u64().unwrap_or(0) as u32,
            })
        })
        .collect()
}

/// A podcast episode as Home's Podcasts feed and a show's page list it: its show stands
/// where a song's artist does, linked to the show's page.
pub(crate) fn episode(r: &Value) -> Option<Track> {
    let id = r["onTap"]["watchEndpoint"]["videoId"].as_str()?.to_owned();
    let length = runs(&r["playbackProgress"]["musicPlaybackProgressRenderer"]["durationText"])
        .filter_map(|run| run["text"].as_str())
        .find_map(spoken_duration);
    Some(Track {
        id,
        title: text(&r["title"])?,
        artists: show_links(&r["secondTitle"]),
        duration: length,
        thumbs: thumbs(&r["thumbnail"]["musicThumbnailRenderer"]),
        ..Default::default()
    })
}

/// The podcast shows named in a line of text, each linked to its page.
fn show_links(v: &Value) -> Vec<Link> {
    runs(v)
        .filter(|run| page_type(run) == Some("MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE"))
        .map(|run| Link {
            name: run["text"].as_str().unwrap_or_default().to_owned(),
            id: browse_id(run),
        })
        .collect()
}

/// "3 hr 36 min", "49 min", "1 hr", "45 sec", and as some other languages write them
/// ("7 分 49 秒", "1 Std. 5 Min.") → seconds.
fn spoken_duration(s: &str) -> Option<u32> {
    let mut words = s.split_whitespace();
    let (mut total, mut any) = (0u32, false);
    while let (Some(n), Some(unit)) = (words.next(), words.next()) {
        let n: u32 = n.parse().ok()?;
        total += n * match unit.trim_end_matches('.') {
            "hr" | "hrs" | "hour" | "hours" | "h" | "Std" | "時間" | "시간" | "ч" => 3600,
            "min" | "mins" | "Min" | "分" | "분" | "мин" => 60,
            "sec" | "secs" | "s" | "Sek" | "秒" | "초" | "сек" => 1,
            _ => return None,
        };
        any = true;
    }
    any.then_some(total)
}

pub(crate) fn page_type(v: &Value) -> Option<&str> {
    let nav = if v["navigationEndpoint"].is_null() {
        v
    } else {
        &v["navigationEndpoint"]
    };
    nav["browseEndpoint"]["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]["pageType"].as_str()
}

pub(crate) fn browse_id(run: &Value) -> Option<String> {
    run["navigationEndpoint"]["browseEndpoint"]["browseId"]
        .as_str()
        .map(str::to_owned)
}

/// The account's uploads pages: Library › Uploads and its tabs, and an uploaded artist's
/// or album's own page.
pub(crate) const UPLOADS: &str = "FEmusic_library_privately_owned_";

/// Which of your uploads' pages a browse id opens: an uploaded artist's
/// ("FEmusic_library_privately_owned_artist_detail…") or album's ("…_release_detail…"),
/// as the page type their links should carry. They don't always (an artist's is often
/// UNKNOWN).
pub(crate) fn upload_kind(id: &str) -> Option<&'static str> {
    let rest = id.strip_prefix(UPLOADS)?;
    if rest.starts_with("artist_detail") {
        Some("MUSIC_PAGE_TYPE_ARTIST")
    } else if rest.starts_with("release_detail") {
        Some("MUSIC_PAGE_TYPE_ALBUM")
    } else {
        None
    }
}

/// An uploaded song's artist or album run, read as the artist or album it names.
pub(crate) fn upload_page(run: &Value) -> Option<&'static str> {
    upload_kind(run["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str()?)
}

/// A video of any kind (an official music video, a channel's upload), not a song.
pub(crate) fn has_video(parts: &[&Value]) -> bool {
    matches!(
        video_type(parts),
        Some(
            "MUSIC_VIDEO_TYPE_OMV"
                | "MUSIC_VIDEO_TYPE_UGC"
                | "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC"
        )
    )
}

/// The first `musicVideoType` under these parts of an item.
pub(crate) fn video_type<'a>(parts: &[&'a Value]) -> Option<&'a str> {
    fn find(v: &Value) -> Option<&str> {
        match v {
            Value::Object(m) => m
                .get("musicVideoType")
                .and_then(Value::as_str)
                .or_else(|| m.values().find_map(find)),
            Value::Array(a) => a.iter().find_map(find),
            _ => None,
        }
    }
    parts.iter().find_map(|p| find(p))
}

/// An official music video (the label's upload of a song with its video), not the song
/// itself, a user upload or a cover.
pub(crate) fn music_video(parts: &[&Value]) -> bool {
    video_type(parts) == Some("MUSIC_VIDEO_TYPE_OMV")
}

/// Marked explicit: an "E" among the item's badges (rows' `badges`, cards' `subtitleBadges`).
pub(crate) fn explicit(badges: &Value) -> bool {
    arr(badges)
        .iter()
        .any(|b| b["musicInlineBadgeRenderer"]["icon"]["iconType"] == "MUSIC_EXPLICIT_BADGE")
}

pub(crate) fn continuation(sec: &Value) -> Option<String> {
    sec["continuations"][0]["nextContinuationData"]["continuation"]
        .as_str()
        .map(str::to_owned)
}

/// The token of a trailing "load more" item: its command, or one of several. A playlist
/// sorted by votes also refreshes a popup there for someone who can vote.
pub(crate) fn item_token(items: &[Value]) -> Option<String> {
    items.iter().find_map(|i| {
        let more = &i["continuationItemRenderer"]["continuationEndpoint"];
        let commands = arr(&more["commandExecutorCommand"]["commands"]);
        std::iter::once(more)
            .chain(commands)
            .find_map(|c| c["continuationCommand"]["token"].as_str())
            .map(str::to_owned)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH_ROW: &str = r#"{"musicResponsiveListItemRenderer":{"thumbnail":{"musicThumbnailRenderer":{"thumbnail":{"thumbnails":[{"url":"https://yt3.googleusercontent.com/JzRduI","width":60,"height":60}]}}},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Blinding Lights","navigationEndpoint":{"watchEndpoint":{"videoId":"_l3v7ZyJZUI"}}}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Emily Dawn","navigationEndpoint":{"browseEndpoint":{"browseId":"UCpTBon3nXs5Y4OuFVr2q6Ug","browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":"MUSIC_PAGE_TYPE_ARTIST"}}}}},{"text":", "},{"text":"Vive","navigationEndpoint":{"browseEndpoint":{"browseId":"UCZOyQvwe70uoAMFSoUyWJWw","browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":"MUSIC_PAGE_TYPE_ARTIST"}}}}},{"text":" & "},{"text":"Sandy Beach","navigationEndpoint":{"browseEndpoint":{"browseId":"UCgWx_rcbegYfQuvrkwqKdEw","browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":"MUSIC_PAGE_TYPE_ARTIST"}}}}},{"text":" • "},{"text":"Blinding Lights","navigationEndpoint":{"browseEndpoint":{"browseId":"MPREb_91LK9pVGLhy","browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":"MUSIC_PAGE_TYPE_ALBUM"}}}}},{"text":" • "},{"text":"2:52"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"2.8K plays"}]}}}],"playlistItemData":{"videoId":"_l3v7ZyJZUI"}}}"#;
    const PLAYLIST_ROW: &str = r#"{"musicResponsiveListItemRenderer":{"thumbnail":{"musicThumbnailRenderer":{"thumbnail":{"thumbnails":[{"url":"https://yt3.googleusercontent.com/Xl4q7A","width":60,"height":60}]}}},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Universe...","navigationEndpoint":{"watchEndpoint":{"videoId":"F9apex1lPEw","playlistId":"RDCLAK5uy_mPolD_J22gS1SKxufARWcTZd1UrAH_0ZI"}}}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"R3HAB","navigationEndpoint":{"browseEndpoint":{"browseId":"UCjpBcfMn2g8afa3XIZmS3mw","browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":"MUSIC_PAGE_TYPE_ARTIST"}}}}},{"text":" & "},{"text":"Jason Stephenson"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"259K plays"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Dream inside a dream…","navigationEndpoint":{"browseEndpoint":{"browseId":"MPREb_t6uDCi8Ljsr","browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":"MUSIC_PAGE_TYPE_ALBUM"}}}}}]}}}],"fixedColumns":[{"musicResponsiveListItemFixedColumnRenderer":{"text":{"runs":[{"text":"1:52"}]}}}],"playlistItemData":{"videoId":"F9apex1lPEw"}}}"#;
    const ALBUM_ROW: &str = r#"{"musicResponsiveListItemRenderer":{"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Alone Again","navigationEndpoint":{"watchEndpoint":{"videoId":"JH398xAYpZA","playlistId":"OLAK5uy_l4UqNJCpAF3kNaV37LHdRc_A07MmVdiSU"}}}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"54M plays"}]}}}],"fixedColumns":[{"musicResponsiveListItemFixedColumnRenderer":{"text":{"runs":[{"text":"4:11"}]}}}],"playlistItemData":{"videoId":"JH398xAYpZA"},"index":{"runs":[{"text":"1"}]}}}"#;
    const QUICK_PICK: &str = r#"{"musicResponsiveListItemRenderer":{"thumbnail":{"musicThumbnailRenderer":{"thumbnail":{"thumbnails":[{"url":"https://yt3.googleusercontent.com/r6AM19","width":60,"height":60}]}}},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"地味な色 - Sober Color","navigationEndpoint":{"watchEndpoint":{"videoId":"ccOWvt_7Xig","playlistId":"RDAMVMccOWvt_7Xig"}}}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"mei ehara","navigationEndpoint":{"browseEndpoint":{"browseId":"UC6E1po8d95GkLmZD2azY9Ig","browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":"MUSIC_PAGE_TYPE_ARTIST"}}}}},{"text":" • "},{"text":"37K plays"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Sway","navigationEndpoint":{"browseEndpoint":{"browseId":"MPREb_ZVsoTQ0vbS4","browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":"MUSIC_PAGE_TYPE_ALBUM"}}}}}]}}}],"playlistItemData":{"videoId":"ccOWvt_7Xig"}}}"#;
    const ARTIST_ROW: &str = r#"{"musicResponsiveListItemRenderer":{"thumbnail":{"musicThumbnailRenderer":{"thumbnail":{"thumbnails":[{"url":"https://lh3.googleusercontent.com/U-SAmN","width":60,"height":60}]}}},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"The Weeknd"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Artist"},{"text":" • "},{"text":"239M monthly audience"}]}}}],"navigationEndpoint":{"browseEndpoint":{"browseId":"UClYV6hHlupm_S_ObS1W-DYw","browseEndpointContextSupportedConfigs":{"browseEndpointContextMusicConfig":{"pageType":"MUSIC_PAGE_TYPE_ARTIST"}}}}}}"#;

    fn row(s: &str) -> Value {
        serde_json::from_str::<Value>(s).unwrap()["musicResponsiveListItemRenderer"].clone()
    }

    fn names(t: &Track) -> Vec<&str> {
        t.artists.iter().map(|a| a.name.as_str()).collect()
    }

    #[test]
    fn filter_params_are_stable_and_distinct() {
        let filters = [
            Filter::Songs,
            Filter::Albums,
            Filter::Artists,
            Filter::Playlists,
            Filter::Community,
            Filter::Videos,
            Filter::Podcasts,
            Filter::Episodes,
        ];
        assert_eq!(
            Filter::Songs.params(),
            "EgWKAQIIAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D"
        );
        let mut params: Vec<&str> = filters.iter().map(Filter::params).collect();
        assert!(params.iter().all(|p| !p.is_empty()));
        params.sort_unstable();
        params.dedup();
        assert_eq!(params.len(), filters.len());
    }

    #[test]
    fn search_row_has_artists_album_length_and_plays() {
        let t = list_item(&row(SEARCH_ROW)).unwrap();
        assert_eq!(names(&t), ["Emily Dawn", "Vive", "Sandy Beach"]);
        assert!(t.artists.iter().all(|a| a.id.is_some()));
        assert_eq!(
            t.album.as_ref().map(|a| a.name.as_str()),
            Some("Blinding Lights")
        );
        assert_eq!(t.duration, Some(172));
        assert_eq!(t.plays, Some(2_800));
    }

    /// The unfiltered answer leads with the spelling it went by and its Top result; the
    /// rows of every kind after them are left to the searches of each kind.
    #[test]
    fn a_search_leads_with_its_spelling_and_top_result() {
        let browse = |id: &str, page: &str| json!({"browseEndpoint": {"browseId": id, "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": page}}}});
        let artist = json!({"text": "Pink Floyd", "navigationEndpoint": browse("UCfloyd", "MUSIC_PAGE_TYPE_ARTIST")});
        let answer = |card: Value| {
            json!({"contents": {"tabbedSearchResultsRenderer": {"tabs": [{"tabRenderer": {"selected": true, "content": {"sectionListRenderer": {"contents": [
                {"itemSectionRenderer": {"contents": [{"showingResultsForRenderer": {"correctedQuery": {"runs": [{"text": "dark side of the "}, {"text": "moon", "italics": true}]}}}]}},
                {"musicCardShelfRenderer": card},
                {"itemSectionRenderer": {"contents": [{"musicResponsiveListItemRenderer": {}}]}},
            ]}}}}]}}})
        };
        // An album opens.
        let lead = parse_lead(&answer(json!({
            "title": {"runs": [{"text": "The Dark Side of the Moon", "navigationEndpoint": browse("MPREb_dsotm", "MUSIC_PAGE_TYPE_ALBUM")}]},
            "subtitle": {"runs": [{"text": "Album"}, {"text": " • "}, artist, {"text": " • "}, {"text": "1973"}]},
        })));
        assert_eq!(
            lead.spelling,
            Some(Spelling::ShowingFor("dark side of the moon".into()))
        );
        let top = lead.top.unwrap();
        assert_eq!(
            (
                top.title.as_str(),
                top.subtitle.as_str(),
                &top.target,
                top.round
            ),
            (
                "The Dark Side of the Moon",
                "Album • Pink Floyd • 1973",
                &Target::Album("MPREb_dsotm".into()),
                false
            )
        );
        assert_eq!(
            top.links,
            [Link {
                name: "Pink Floyd".into(),
                id: Some("UCfloyd".into())
            }]
        );
        // A song plays; its artists and length are in its subtitle.
        let lead = parse_lead(&answer(json!({
            "title": {"runs": [{"text": "Money", "navigationEndpoint": {"watchEndpoint": {"videoId": "vid"}}}]},
            "subtitle": {"runs": [{"text": "Song"}, {"text": " • "}, artist, {"text": " • "}, {"text": "6:23"}]},
        })));
        assert!(
            matches!(&lead.top.unwrap().target, Target::Song(t) if t.id == "vid" && t.duration == Some(383) && names(t) == ["Pink Floyd"] && !t.video)
        );
        // An artist is round.
        let lead = parse_lead(&answer(json!({
            "title": {"runs": [{"text": "Pink Floyd"}]},
            "subtitle": {"runs": [{"text": "Artist"}, {"text": " • "}, {"text": "40M monthly audience"}]},
            "onTap": browse("UCfloyd", "MUSIC_PAGE_TYPE_ARTIST"),
        })));
        let top = lead.top.unwrap();
        assert!(top.round && top.target == Target::Artist("UCfloyd".into()));
        // An answer with neither says nothing.
        let none = parse_lead(
            &json!({"contents": {"tabbedSearchResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": [{"musicShelfRenderer": {"contents": []}}]}}}}]}}}),
        );
        assert!(none.top.is_none() && none.spelling.is_none());
    }

    /// The answer's rows that open a page go to their shelves in the order it ranks them:
    /// a single with the albums, and neither a listener's profile nor a song anywhere.
    #[test]
    fn a_search_answer_shelves_its_artists_albums_and_playlists() {
        let row = |title: &str, kind: &str, id: &str, page: &str| {
            let col = |runs: Value| json!({"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": runs}}});
            json!({"itemSectionRenderer": {"contents": [{"musicResponsiveListItemRenderer": {
                "navigationEndpoint": {"browseEndpoint": {"browseId": id, "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": page}}}},
                "flexColumns": [col(json!([{"text": title}])), col(json!([{"text": kind}, {"text": " • "}, {"text": "more"}]))],
            }}]}})
        };
        let song = json!({"itemSectionRenderer": {"contents": [{"musicResponsiveListItemRenderer": {"flexColumns": [], "playlistItemData": {"videoId": "vid"}}}]}});
        let lead = parse_lead(
            &json!({"contents": {"tabbedSearchResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": [
                song,
                row("GNX", "Album", "MPREb_gnx", "MUSIC_PAGE_TYPE_ALBUM"),
                row("SZA", "Artist", "UCsza", "MUSIC_PAGE_TYPE_ARTIST"),
                row("Fan", "Profile", "UCfan", "MUSIC_PAGE_TYPE_USER_CHANNEL"),
                row("luther", "Single", "MPREb_luther", "MUSIC_PAGE_TYPE_ALBUM"),
                row("Presenting", "Playlist", "VLRDCLAK", "MUSIC_PAGE_TYPE_PLAYLIST"),
                row("J. Cole", "Artist", "UCcole", "MUSIC_PAGE_TYPE_ARTIST"),
            ]}}}}]}}}),
        );
        let titles = |cards: &[Card]| cards.iter().map(|c| c.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&lead.artists), ["SZA", "J. Cole"]);
        assert_eq!(titles(&lead.albums), ["GNX", "luther"]);
        assert_eq!(titles(&lead.playlists), ["Presenting"]);
        assert_eq!(lead.playlists[0].target, Target::Playlist("RDCLAK".into()));
        assert!(lead.top.is_none());
    }

    #[test]
    fn search_pages_carry_their_rows_and_the_next_token() {
        let item = || json!({"musicResponsiveListItemRenderer": row(SEARCH_ROW)});
        // Filtered searches put their rows in one shelf, with the next token on it.
        let first = json!({"contents": {"tabbedSearchResultsRenderer": {"tabs": [{"tabRenderer": {"content": {"sectionListRenderer": {"contents": [{"musicShelfRenderer": {
            "contents": [item(), item()],
            "continuations": [{"nextContinuationData": {"continuation": "P2"}}],
        }}]}}}}]}}});
        let page = track_page(&first);
        assert_eq!(page.tracks.len(), 2);
        assert_eq!(page.continuation.as_deref(), Some("P2"));
        // The website answers with the shelf continued...
        let more = json!({"continuationContents": {"musicShelfContinuation": {
            "contents": [item()],
            "continuations": [{"nextContinuationData": {"continuation": "P3"}}],
        }}});
        let page = track_page(&more);
        assert_eq!(page.tracks.len(), 1);
        assert_eq!(page.continuation.as_deref(), Some("P3"));
        // ...and sometimes with items to append, the token on the last one.
        let appended = json!({"onResponseReceivedActions": [{"appendContinuationItemsAction": {"continuationItems": [
            item(),
            {"continuationItemRenderer": {"continuationEndpoint": {"continuationCommand": {"token": "P4"}}}},
        ]}}]});
        let page = track_page(&appended);
        assert_eq!(page.tracks.len(), 1);
        assert_eq!(page.continuation.as_deref(), Some("P4"));
        // The last page has no token.
        let last =
            json!({"continuationContents": {"musicShelfContinuation": {"contents": [item()]}}});
        let page = track_page(&last);
        assert_eq!(page.tracks.len(), 1);
        assert_eq!(page.continuation, None);
    }

    #[test]
    fn malformed_or_empty_answers_are_empty_results_not_panics() {
        for answer in [
            json!({}),
            json!(null),
            json!({"contents": {"tabbedSearchResultsRenderer": {"tabs": []}}}),
        ] {
            let page = track_page(&answer);
            assert!(page.tracks.is_empty() && page.continuation.is_none());
            let lead = parse_lead(&answer);
            assert!(
                lead.top.is_none()
                    && lead.artists.is_empty()
                    && lead.albums.is_empty()
                    && lead.playlists.is_empty()
            );
        }
    }

    #[test]
    fn playlist_row_keeps_unlinked_artists() {
        let t = list_item(&row(PLAYLIST_ROW)).unwrap();
        assert_eq!(names(&t), ["R3HAB", "Jason Stephenson"]);
        assert_eq!(t.artists[0].id.as_deref(), Some("UCjpBcfMn2g8afa3XIZmS3mw"));
        assert_eq!(t.artists[1].id, None);
        assert_eq!(
            t.album.as_ref().and_then(|a| a.id.as_deref()),
            Some("MPREb_t6uDCi8Ljsr")
        );
        assert_eq!((t.duration, t.plays), (Some(112), Some(259_000)));
    }

    #[test]
    fn album_row_has_number_and_no_artists() {
        let t = list_item(&row(ALBUM_ROW)).unwrap();
        assert_eq!(
            (t.title.as_str(), t.track_nr, t.duration),
            ("Alone Again", Some(1), Some(251))
        );
        assert!(t.artists.is_empty());
    }

    #[test]
    fn quick_pick_artist_is_not_its_play_count() {
        let t = list_item(&row(QUICK_PICK)).unwrap();
        assert_eq!(names(&t), ["mei ehara"]);
        assert_eq!(t.plays, Some(37_000));
        assert_eq!(t.album.as_ref().map(|a| a.name.as_str()), Some("Sway"));
    }

    #[test]
    fn artist_search_row_becomes_a_round_card() {
        let c = list_card(&row(ARTIST_ROW)).unwrap();
        assert_eq!(c.target, Target::Artist("UClYV6hHlupm_S_ObS1W-DYw".into()));
        assert_eq!(
            (c.title.as_str(), c.subtitle.as_str(), c.round),
            ("The Weeknd", "239M monthly audience", true)
        );
    }

    /// A Liked Music row as YouTube Music sends it (November 2026) for a video liked on
    /// YouTube: the song it matched the video to, whose menu likes the video itself.
    fn liked_row(id: &str, liked: &str) -> Value {
        let watch = json!({"watchEndpoint": {"videoId": id, "watchEndpointMusicSupportedConfigs": {"watchEndpointMusicConfig": {"musicVideoType": "MUSIC_VIDEO_TYPE_ATV"}}}});
        let unlike = json!({"menuServiceItemRenderer": {"text": {"runs": [{"text": "Remove from playlist"}]}, "serviceEndpoint": {"likeEndpoint": {"status": "INDIFFERENT", "target": {"videoId": liked}}}}});
        json!({
            "playlistItemData": {"videoId": id, "playlistSetVideoId": "56B44F6D10557CC6"},
            "flexColumns": [
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Теплая ночь", "navigationEndpoint": watch}]}}},
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Гиксекот"}]}}}
            ],
            "overlay": {"musicItemThumbnailOverlayRenderer": {"content": {"musicPlayButtonRenderer": {"playNavigationEndpoint": watch}}}},
            "menu": {"menuRenderer": {"items": [unlike]}}
        })
    }

    #[test]
    fn a_liked_video_listed_as_its_song_knows_its_video() {
        let t = list_item(&liked_row("R5Wv-eZD1l8", "u6Pr452s_2s")).unwrap();
        assert_eq!(
            (t.id.as_str(), t.stands_for.as_deref()),
            ("R5Wv-eZD1l8", Some("u6Pr452s_2s"))
        );
        // Still the song: it plays as one, with the video a switch away.
        assert!(!t.has_video());
    }

    #[test]
    fn a_liked_song_stands_for_nothing_else() {
        assert_eq!(
            list_item(&liked_row("R5Wv-eZD1l8", "R5Wv-eZD1l8"))
                .unwrap()
                .stands_for,
            None
        );
    }
}
