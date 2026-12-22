//! Song radio queues extracted and adapted from upstream `ytm-rs/src/ytm.rs`.
//!
//! The queue is fetched in batches: the first page starts playback and its
//! continuation token can fetch more when the queue is extended. No stream
//! URLs are resolved here; those remain just-in-time playback inputs.

use serde_json::{Value, json};

use crate::error::CoreError;
use crate::model::{Link, Track};
use crate::search::{
    arr, artist_links, browse_id, explicit, has_video, music_video, page_type, parse_duration,
    runs, text, thumbs,
};
use crate::transport::Api;

/// One batch of a song's radio queue.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct RadioPage {
    pub tracks: Vec<Track>,
    /// Token for the next batch, when the station continues.
    pub continuation: Option<String>,
}

/// A radio seeded by a song. Signed-in sessions ask as the account, matching
/// the signed-in UI; anonymous sessions use the public playlist-panel call.
pub async fn radio(api: &Api, video_id: &str) -> Result<RadioPage, CoreError> {
    let body = json!({
        "playlistId": format!("RDAMVM{video_id}"),
        "params": "wAEB8gECeAE%3D",
        "enablePersistentPlaylistPanel": true,
        "isAudioOnly": true,
        "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
    });
    let v = call_next(api, body).await?;
    let panel = &v["contents"]["singleColumnMusicWatchNextResultsRenderer"]["tabbedRenderer"]["watchNextTabbedResultsRenderer"]
        ["tabs"][0]["tabRenderer"]["content"]["musicQueueRenderer"]["content"]["playlistPanelRenderer"];
    if panel.is_null() {
        return Err(CoreError::Parse("radio queue missing".to_string()));
    }
    Ok(parse_panel(panel))
}

/// The next batch of a radio queue from the continuation returned previously.
pub async fn radio_more(api: &Api, token: &str) -> Result<RadioPage, CoreError> {
    let body = json!({
        "continuation": token,
        "enablePersistentPlaylistPanel": true,
        "isAudioOnly": true,
    });
    let v = call_next(api, body).await?;
    let panel = &v["continuationContents"]["playlistPanelContinuation"];
    if panel.is_null() {
        return Err(CoreError::Parse("radio continuation missing".to_string()));
    }
    Ok(parse_panel(panel))
}

async fn call_next(api: &Api, body: Value) -> Result<Value, CoreError> {
    if api.is_signed_in() {
        api.call_signed_in("next", body).await
    } else {
        api.call("next", body).await
    }
}

fn parse_panel(panel: &Value) -> RadioPage {
    let items: Vec<Track> = arr(&panel["contents"])
        .iter()
        .filter_map(|item| {
            let wrapped = &item["playlistPanelVideoWrapperRenderer"]["primaryRenderer"]
                ["playlistPanelVideoRenderer"];
            let r = if wrapped.is_null() {
                &item["playlistPanelVideoRenderer"]
            } else {
                wrapped
            };
            panel_item(r)
        })
        .collect();
    // Upstream prefers the station's songs when a station mixes videos and
    // songs, and keeps everything when it is videos only.
    let has_song = items.iter().any(|track| !track.has_video());
    let tracks = if has_song {
        items
            .into_iter()
            .filter(|track| !track.has_video())
            .collect()
    } else {
        items
    };
    let continuation = panel["continuations"][0]["nextRadioContinuationData"]["continuation"]
        .as_str()
        .filter(|token| !token.is_empty())
        .map(str::to_owned);
    RadioPage {
        tracks,
        continuation,
    }
}

fn panel_item(r: &Value) -> Option<Track> {
    let id = r["videoId"].as_str()?.to_owned();
    let title = text(&r["title"])?;
    let byline = &r["longBylineText"];
    let mut artists = artist_links(byline);
    if artists.is_empty()
        && let Some(name) = runs(byline).next().and_then(|run| run["text"].as_str())
    {
        artists.push(Link {
            name: name.to_owned(),
            id: None,
        });
    }
    let album = runs(byline)
        .find(|run| page_type(run) == Some("MUSIC_PAGE_TYPE_ALBUM"))
        .map(|run| Link {
            name: run["text"].as_str().unwrap_or_default().to_owned(),
            id: browse_id(run),
        });
    Some(Track {
        id,
        title,
        artists,
        album,
        duration: text(&r["lengthText"]).as_deref().and_then(parse_duration),
        thumbs: thumbs(r),
        music_video: music_video(&[&r["navigationEndpoint"]]),
        video: has_video(&[&r["navigationEndpoint"]]),
        explicit: explicit(&r["badges"]),
        ..Track::default()
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::parse_panel;

    #[test]
    fn parses_radio_rows_continuation_and_filters_videos_when_songs_exist() {
        let panel = json!({
            "contents": [
                {"playlistPanelVideoRenderer": {
                    "videoId": "song-a",
                    "title": {"runs": [{"text": "Song A"}]},
                    "longBylineText": {"runs": [
                        {"text": "Artist A", "navigationEndpoint": {"browseEndpoint": {
                            "browseId": "UCa", "browseEndpointContextSupportedConfigs": {
                                "browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_ARTIST"}
                            }
                        }}}
                    ]},
                    "lengthText": {"runs": [{"text": "3:21"}]},
                    "navigationEndpoint": {"watchEndpoint": {"videoId": "song-a"}}
                }},
                {"playlistPanelVideoRenderer": {
                    "videoId": "video-b",
                    "title": {"runs": [{"text": "Video B"}]},
                    "longBylineText": {"runs": [{"text": "Artist B"}]},
                    "lengthText": {"runs": [{"text": "4:00"}]},
                    "navigationEndpoint": {"watchEndpoint": {"videoId": "video-b"}}
                }}
            ],
            "continuations": [{"nextRadioContinuationData": {"continuation": "next-batch"}}]
        });
        let page = parse_panel(&panel);
        assert_eq!(page.continuation.as_deref(), Some("next-batch"));
        assert_eq!(page.tracks.len(), 1);
        assert_eq!(page.tracks[0].id, "song-a");
        assert_eq!(page.tracks[0].title, "Song A");
        assert_eq!(page.tracks[0].artists[0].name, "Artist A");
        assert_eq!(page.tracks[0].duration, Some(201));
    }

    #[test]
    fn keeps_video_only_stations() {
        let panel = json!({"contents": [{"playlistPanelVideoRenderer": {
            "videoId": "video-only",
            "title": {"runs": [{"text": "Live Video"}]},
            "longBylineText": {"runs": [{"text": "Band"}]},
            "navigationEndpoint": {"watchEndpoint": {"videoId": "video-only"}}
        }}]});
        let page = parse_panel(&panel);
        assert_eq!(page.tracks.len(), 1);
        assert_eq!(page.tracks[0].id, "video-only");
    }
}
