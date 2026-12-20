//! Anonymous audio stream resolution extracted from upstream `ytm-rs/src/innertube.rs`.
//!
//! The visionOS InnerTube client returns plain (unciphered) stream URLs that
//! need neither signature deobfuscation nor a PO token. For Made-for-Kids songs
//! that client refuses playback, so the iOS Producer client is tried as a
//! fallback with AAC-only formats.
//!
//! Adaptations for the Android boundary:
//! - HTTP goes through [`Api`]'s injectable transport instead of a desktop client.
//! - URLs are carried in [`AudioStream`] and never appear in errors or `Debug`.
//! - When the visionOS file URLs are cut off past their first megabyte (an
//!   anonymous YouTube experiment on some networks), the same player response's
//!   HLS AAC audio rendition is used instead.
//! - Video streams, downloads, loudness normalization and signed-in Premium
//!   paths are not part of this anonymous playback slice.

use std::fmt;

use serde_json::{Value, json};

use crate::error::CoreError;
use crate::locale::ENGLISH;
use crate::transport::Api;

/// Browser user agent used by upstream's visionOS client and by stream fetches.
pub const VISIONOS_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
/// Client user agent for the iOS Producer fallback (Made-for-Kids songs).
pub const IOS_PRODUCER_UA: &str =
    "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";
/// MIME type the Android media service recognizes as an HLS media playlist.
pub const HLS_MIME_TYPE: &str = "application/x-mpegURL";

const PLAYER_URL: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
/// HLS audio group for itag 234 (AAC-LC, the same audio as itag 140).
const HLS_AUDIO_GROUP: &str = "234";

/// One resolved audio stream ready for the Android media service.
///
/// The URL is sensitive session material: it is never logged or included in
/// errors, and `Debug` redacts it.
#[derive(Clone, PartialEq, Eq)]
pub struct AudioStream {
    pub url: String,
    pub itag: u32,
    /// Base MIME type without codec parameters (`audio/webm` or `audio/mp4`).
    pub mime_type: String,
    pub duration_ms: Option<u64>,
    pub bitrate: Option<u64>,
    pub content_length: Option<u64>,
    /// User agent that must fetch this stream (matches the client that
    /// resolved it: visionOS normally, iOS Producer for the fallback).
    pub user_agent: String,
}

impl fmt::Debug for AudioStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AudioStream")
            .field("url", &"<redacted>")
            .field("itag", &self.itag)
            .field("mime_type", &self.mime_type)
            .field("duration_ms", &self.duration_ms)
            .field("bitrate", &self.bitrate)
            .field("content_length", &self.content_length)
            .field("user_agent", &self.user_agent)
            .finish()
    }
}

#[derive(Clone, Copy)]
enum Want {
    /// Playback: Opus first, then AAC-LC, then HE-AAC.
    Play,
    /// iOS Producer fallback: AAC only.
    Aac,
}

struct Client {
    name: &'static str,
    /// `X-YouTube-Client-Name`.
    id: &'static str,
    version: &'static str,
    ua: &'static str,
    model: &'static str,
    os: &'static str,
    os_version: &'static str,
}

const VISIONOS: Client = Client {
    name: "VISIONOS",
    id: "101",
    version: "1.02",
    ua: VISIONOS_UA,
    model: "RealityDevice17,1",
    os: "visionOS",
    os_version: "26.5.23O471",
};

const IOS_PRODUCER: Client = Client {
    name: "IOS_PRODUCER",
    id: "92",
    version: "0.147.945",
    ua: IOS_PRODUCER_UA,
    model: "iPhone16,2",
    os: "iPhone",
    os_version: "18.3.2.22D82",
};

enum AttemptError {
    Transport(CoreError),
    Refused { status: String, reason: String },
    NoAudio,
}

struct ResolvedAudio {
    stream: AudioStream,
    response: Value,
}

/// Resolve an anonymous audio stream for a YouTube Music track.
///
/// The public client version/visitor data comes from [`Api`]'s cached page
/// state. Stream URLs are returned only inside [`AudioStream`].
pub async fn resolve_audio_stream(api: &Api, video_id: &str) -> Result<AudioStream, CoreError> {
    let video_id = video_id.trim();
    if video_id.is_empty() {
        return Err(CoreError::Unplayable("No track was selected".into()));
    }
    let visitor = api.visitor_data(false).await?;

    let first = attempt_audio(api, video_id, &visitor, &VISIONOS, Want::Play).await;
    match first {
        Ok(resolved) => {
            if visionos_stream_is_cut_off(api, &resolved.stream).await {
                match hls_audio_stream(api, &resolved.response).await {
                    Ok(stream) => Ok(stream),
                    Err(hls_err) => {
                        // The progressive URL cannot deliver the whole song here;
                        // iOS Producer is the last anonymous player that may.
                        match attempt_audio(api, video_id, &visitor, &IOS_PRODUCER, Want::Aac).await
                        {
                            Ok(fallback) => Ok(fallback.stream),
                            Err(ios_err) => Err(final_error(hls_err, ios_err)),
                        }
                    }
                }
            } else {
                Ok(resolved.stream)
            }
        }
        Err(first_err @ AttemptError::Transport(_)) => Err(first_err.into_core()),
        Err(first_err) => {
            match attempt_audio(api, video_id, &visitor, &IOS_PRODUCER, Want::Aac).await {
                Ok(resolved) => Ok(resolved.stream),
                Err(second_err) => Err(final_error(first_err, second_err)),
            }
        }
    }
}

async fn attempt_audio(
    api: &Api,
    video_id: &str,
    visitor: &str,
    client: &Client,
    want: Want,
) -> Result<ResolvedAudio, AttemptError> {
    let response = player_request(api, video_id, visitor, client).await?;
    let mut stream = pick_audio(&response, want).ok_or(AttemptError::NoAudio)?;
    stream.user_agent = client.ua.to_owned();
    Ok(ResolvedAudio { stream, response })
}

/// Whether the visionOS progressive URL is refused near its end (YouTube cuts
/// anonymous visionOS file URLs off around 1 MiB on some networks).
async fn visionos_stream_is_cut_off(api: &Api, stream: &AudioStream) -> bool {
    let probe = match stream.content_length.filter(|len| *len > 0) {
        Some(total) => total - 1,
        // Unknown length: ask past the usual cutoff. A shorter file answers 416
        // rather than 403, so only a long cut-off file is flagged.
        None => 1_500_000,
    };
    let headers = vec![("User-Agent".into(), stream.user_agent.clone())];
    matches!(
        api.probe_range(&stream.url, headers, probe, probe).await,
        Ok(403)
    )
}

/// The same song as its HLS AAC audio rendition, for networks where the
/// visionOS progressive URLs stop at 1 MiB.
async fn hls_audio_stream(api: &Api, resp: &Value) -> Result<AudioStream, AttemptError> {
    let master_url = resp["streamingData"]["hlsManifestUrl"]
        .as_str()
        .filter(|url| !url.is_empty())
        .ok_or(AttemptError::NoAudio)?;
    let headers = vec![("User-Agent".into(), VISIONOS_UA.into())];
    let master = api
        .get_text(master_url, headers)
        .await
        .map_err(AttemptError::Transport)?;
    if !(200..300).contains(&master.status) {
        return Err(AttemptError::NoAudio);
    }
    let formats = resp["streamingData"]["adaptiveFormats"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let aac = audio_format(formats, 140);
    let track = aac.and_then(|format| format["audioTrack"]["id"].as_str());
    let media_uri =
        hls_audio_playlist(&master.body, HLS_AUDIO_GROUP, track).ok_or(AttemptError::NoAudio)?;
    let media_url = resolve_uri(master_url, &media_uri);
    let duration_ms = aac
        .and_then(|format| u64_field(format, "approxDurationMs"))
        .filter(|ms| *ms > 0);
    let bitrate = aac
        .and_then(|format| {
            format["averageBitrate"]
                .as_u64()
                .or_else(|| format["bitrate"].as_u64())
        })
        .filter(|bps| *bps > 0);
    Ok(AudioStream {
        url: media_url,
        itag: 234,
        mime_type: HLS_MIME_TYPE.into(),
        duration_ms,
        bitrate,
        content_length: None,
        user_agent: VISIONOS_UA.into(),
    })
}

/// The URI of an HLS master playlist's audio rendition in `group`: the one of
/// `track` (an `audioTrack` id) when the video has dubs, else the first.
fn hls_audio_playlist(master: &str, group: &str, track: Option<&str>) -> Option<String> {
    let group = format!("GROUP-ID=\"{group}\"");
    let renditions = || {
        master.lines().filter(|line| {
            line.starts_with("#EXT-X-MEDIA:")
                && line.contains("TYPE=AUDIO")
                && line.contains(&group)
                && line.contains("URI=\"")
        })
    };
    let wanted = track.map(|track| format!("YT-EXT-AUDIO-CONTENT-ID=\"{track}\""));
    let line = wanted
        .and_then(|wanted| renditions().find(|line| line.contains(&wanted)))
        .or_else(|| renditions().next())?;
    let start = line.find("URI=\"")? + 5;
    let rest = &line[start..];
    Some(rest[..rest.find('"')?].to_owned())
}

fn resolve_uri(base: &str, uri: &str) -> String {
    reqwest::Url::parse(base)
        .and_then(|base| base.join(uri))
        .map(|url| url.to_string())
        .unwrap_or_else(|_| uri.to_owned())
}

async fn player_request(
    api: &Api,
    video_id: &str,
    visitor: &str,
    client: &Client,
) -> Result<Value, AttemptError> {
    let body = json!({
        "context": {"client": {
            "clientName": client.name,
            "clientVersion": client.version,
            "deviceMake": "Apple",
            "deviceModel": client.model,
            "userAgent": client.ua,
            "osName": client.os,
            "osVersion": client.os_version,
            // English so playability reasons stay in the language mapped below.
            "hl": ENGLISH.hl,
            "gl": ENGLISH.gl,
            "visitorData": visitor,
        }},
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true,
    });
    let headers = vec![
        ("User-Agent".into(), client.ua.into()),
        ("X-YouTube-Client-Name".into(), client.id.into()),
        ("X-YouTube-Client-Version".into(), client.version.into()),
        ("X-Goog-Visitor-Id".into(), visitor.into()),
        ("Origin".into(), "https://www.youtube.com".into()),
    ];
    let resp = api
        .post_inner(PLAYER_URL, headers, body)
        .await
        .map_err(AttemptError::Transport)?;
    let status = &resp["playabilityStatus"];
    let state = status["status"].as_str().unwrap_or("UNPLAYABLE");
    if state != "OK" {
        return Err(AttemptError::Refused {
            status: state.to_owned(),
            reason: status["reason"].as_str().unwrap_or("").to_owned(),
        });
    }
    Ok(resp)
}

fn pick_audio(resp: &Value, want: Want) -> Option<AudioStream> {
    let formats = resp["streamingData"]["adaptiveFormats"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let itags: &[u64] = match want {
        Want::Play => &[251, 140, 139],
        Want::Aac => &[140, 139],
    };
    itags.iter().find_map(|itag| {
        let format = audio_format(formats, *itag)?;
        let url = format["url"].as_str().filter(|url| !url.is_empty())?;
        let mime_type = format["mimeType"]
            .as_str()
            .and_then(|mime| mime.split(';').next())
            .map(str::trim)
            .filter(|mime| !mime.is_empty())
            .unwrap_or(if *itag == 251 {
                "audio/webm"
            } else {
                "audio/mp4"
            })
            .to_owned();
        Some(AudioStream {
            url: url.to_owned(),
            itag: *itag as u32,
            mime_type,
            duration_ms: u64_field(format, "approxDurationMs").filter(|ms| *ms > 0),
            bitrate: format["averageBitrate"]
                .as_u64()
                .or_else(|| format["bitrate"].as_u64())
                .filter(|bps| *bps > 0),
            content_length: u64_field(format, "contentLength"),
            user_agent: String::new(),
        })
    })
}

fn u64_field(value: &Value, key: &str) -> Option<u64> {
    value[key]
        .as_u64()
        .or_else(|| value[key].as_str().and_then(|text| text.parse().ok()))
}

/// The audio format with `itag`, in the video's own language. A video with
/// dubbed audio lists each itag once per language, the dubs first. The
/// original track says so in its `xtags`; failing that, the default one.
fn audio_format(formats: &[Value], itag: u64) -> Option<&Value> {
    let same = || {
        formats.iter().filter(move |format| {
            format["itag"].as_u64() == Some(itag)
                && format["url"].as_str().is_some_and(|url| !url.is_empty())
                && format["mimeType"]
                    .as_str()
                    .is_none_or(|mime| mime.starts_with("audio/"))
        })
    };
    same()
        .find(|format| format["xtags"].as_str().is_some_and(is_original))
        .or_else(|| same().find(|format| format["audioTrack"]["audioIsDefault"] == true))
        .or_else(|| same().next())
}

/// `xtags` (URL-safe base64 of a protobuf of key/value pairs) holds
/// `acont=original` for a video's original audio track; dubs have
/// `acont=dubbed` or `acont=dubbed-auto`.
fn is_original(xtags: &str) -> bool {
    use base64::Engine;
    const PAIR: &[u8] = b"\x05acont\x12\x08original";
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(xtags.trim_end_matches('='))
        .is_ok_and(|bytes| bytes.windows(PAIR.len()).any(|window| window == PAIR))
}

fn final_error(first: AttemptError, second: AttemptError) -> CoreError {
    match (&first, &second) {
        (AttemptError::Refused { .. }, _) => first.into_core(),
        (_, AttemptError::Refused { .. }) => second.into_core(),
        (_, AttemptError::Transport(err)) => err.clone(),
        _ => CoreError::Unplayable("No audio stream was found for this track".into()),
    }
}

impl AttemptError {
    fn into_core(self) -> CoreError {
        match self {
            AttemptError::Transport(err) => err,
            AttemptError::NoAudio => {
                CoreError::Unplayable("No audio stream was found for this track".into())
            }
            AttemptError::Refused { status, reason } => playability_error(&status, &reason),
        }
    }
}

fn playability_error(status: &str, reason: &str) -> CoreError {
    let lower = reason.to_ascii_lowercase();
    if status.eq_ignore_ascii_case("LOGIN_REQUIRED")
        || lower.contains("sign in")
        || lower.contains("age")
        || lower.contains("private")
    {
        CoreError::Unplayable(
            "This track requires signing in and can't be played anonymously".into(),
        )
    } else if lower.contains("country") || lower.contains("region") || lower.contains("location") {
        CoreError::Unplayable("This track is not available in this region".into())
    } else if status.eq_ignore_ascii_case("UNPLAYABLE") {
        CoreError::Unplayable("This track is not available to play".into())
    } else if status.eq_ignore_ascii_case("ERROR") {
        CoreError::Unplayable("YouTube refused to play this track".into())
    } else {
        CoreError::Unplayable("This track could not be played".into())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        AttemptError, Want, audio_format, hls_audio_playlist, is_original, pick_audio,
        playability_error, resolve_uri,
    };

    #[test]
    fn original_track_is_preferred_over_dubs() {
        let (dub, original) = (
            "Cg8KBWFjb250EgZkdWJiZWQKCgoEbGFuZxICYXI",
            "ChEKBWFjb250EghvcmlnaW5hbAoNCgRsYW5nEgVlbi1VUw",
        );
        assert!(is_original(original));
        assert!(!is_original(dub));
        assert!(!is_original("not base64!"));
        let format = |itag: u64, xtags: Option<&str>, id: &str, default: bool| {
            let mut value = json!({
                "itag": itag,
                "url": format!("https://stream.example/{itag}/{id}"),
                "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                "audioTrack": {"id": id, "audioIsDefault": default},
            });
            if let Some(xtags) = xtags {
                value["xtags"] = json!(xtags);
            }
            value
        };
        let dubbed = [
            format(140, Some(dub), "ar.3", true),
            format(140, Some(original), "en-US.4", false),
            format(251, Some(dub), "ar.3", true),
            format(251, Some(original), "en-US.4", false),
        ];
        assert_eq!(
            audio_format(&dubbed, 140).unwrap()["url"],
            "https://stream.example/140/en-US.4"
        );
        assert_eq!(
            audio_format(&dubbed, 251).unwrap()["url"],
            "https://stream.example/251/en-US.4"
        );
        let untagged = [
            format(140, None, "ar.3", false),
            format(140, None, "en.4", true),
        ];
        assert_eq!(
            audio_format(&untagged, 140).unwrap()["url"],
            "https://stream.example/140/en.4"
        );
        let song = [json!({
            "itag": 140,
            "url": "https://stream.example/140",
            "mimeType": "audio/mp4",
        })];
        assert_eq!(
            audio_format(&song, 140).unwrap()["url"],
            "https://stream.example/140"
        );
        assert_eq!(audio_format(&song, 251), None);
    }

    #[test]
    fn pick_audio_prefers_opus_then_aac_and_skips_missing_urls() {
        let resp = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "itag": 251,
                        "signatureCipher": "s=secret",
                        "mimeType": "audio/webm; codecs=\"opus\"",
                    },
                    {
                        "itag": 140,
                        "url": "https://stream.example/aac-140",
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "approxDurationMs": "182000",
                        "averageBitrate": 128000,
                        "contentLength": "2912000",
                    },
                    {
                        "itag": 251,
                        "url": "https://stream.example/opus-251",
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "approxDurationMs": "182000",
                        "averageBitrate": 150000,
                        "contentLength": "3412500",
                    }
                ]
            }
        });
        let opus = pick_audio(&resp, Want::Play).unwrap();
        assert_eq!(opus.url, "https://stream.example/opus-251");
        assert_eq!(opus.itag, 251);
        assert_eq!(opus.mime_type, "audio/webm");
        assert_eq!(opus.duration_ms, Some(182_000));
        assert_eq!(opus.bitrate, Some(150_000));
        assert_eq!(opus.content_length, Some(3_412_500));
        assert!(
            opus.user_agent.is_empty(),
            "the caller stamps the client UA"
        );
        assert!(!format!("{opus:?}").contains("stream.example"));

        let aac = pick_audio(&resp, Want::Aac).unwrap();
        assert_eq!(aac.url, "https://stream.example/aac-140");
        assert_eq!(aac.itag, 140);
        assert_eq!(aac.mime_type, "audio/mp4");
    }

    #[test]
    fn pick_audio_returns_none_without_usable_formats() {
        let resp = json!({"streamingData": {"adaptiveFormats": [
            {"itag": 251, "signatureCipher": "s=secret"},
            {"itag": 140, "url": ""}
        ]}});
        assert!(pick_audio(&resp, Want::Play).is_none());
    }

    #[test]
    fn hls_audio_playlist_prefers_the_original_track_and_resolves_relative_uris() {
        let master = concat!(
            "#EXTM3U\n",
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"234\",YT-EXT-AUDIO-CONTENT-ID=\"ar.3\",URI=\"dub.m3u8\"\n",
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"234\",YT-EXT-AUDIO-CONTENT-ID=\"en-US.4\",URI=\"media-234.m3u8\"\n",
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"233\",YT-EXT-AUDIO-CONTENT-ID=\"en-US.4\",URI=\"he-aac.m3u8\"\n",
        );
        let uri = hls_audio_playlist(master, "234", Some("en-US.4")).unwrap();
        assert_eq!(uri, "media-234.m3u8");
        assert_eq!(
            resolve_uri("https://manifest.example/master/index.m3u8", &uri),
            "https://manifest.example/master/media-234.m3u8"
        );
        assert_eq!(
            hls_audio_playlist(master, "234", Some("missing")).unwrap(),
            "dub.m3u8"
        );
        assert_eq!(hls_audio_playlist("#EXTM3U\n", "234", None), None);
    }

    #[test]
    fn playability_failures_map_to_safe_messages() {
        assert_eq!(
            playability_error("LOGIN_REQUIRED", "Sign in to confirm your age").to_string(),
            "This track requires signing in and can't be played anonymously"
        );
        assert_eq!(
            playability_error(
                "UNPLAYABLE",
                "The uploader has not made this video available in your country"
            )
            .to_string(),
            "This track is not available in this region"
        );
        assert_eq!(
            playability_error("UNPLAYABLE", "Video unavailable").to_string(),
            "This track is not available to play"
        );
        assert_eq!(
            AttemptError::NoAudio.into_core().to_string(),
            "No audio stream was found for this track"
        );
    }
}
