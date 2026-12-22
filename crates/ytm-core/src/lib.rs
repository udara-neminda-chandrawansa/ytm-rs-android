//! Portable application core for ytm-rs-android.
//!
//! This crate contains logic extracted from `ytm-rs` (GPL-3.0-only) behind a
//! UI-free, platform-free boundary: typed models, typed errors, an InnerTube
//! transport over an injectable HTTP seam, the anonymous search slice, and the
//! platform-neutral playback model.
//!
//! It has no `egui`, `rodio`, `wry`, `tao`, `keyring`, or desktop-integration
//! dependencies. Signed-in authentication, read-only library pages, and
//! playback transport are included; library editing, downloads, and desktop-only
//! integration remain outside this slice.

mod auth;
mod catalog;
mod error;
mod library;
mod locale;
mod model;
mod playback;
mod queue;
mod radio;
mod search;
mod store;
mod stream;
mod transport;

pub use auth::{
    AccountInfo, Session, logged_out, parse_account_info, parse_session_from_youtube_html, sha1_hex,
};

pub use catalog::{
    BrowseButton, CatalogPage, CollectionKind, CollectionPage, ExplorePage, HomePage, Mood,
    MoodGroup, PlaylistPage, album, artist, charts, explore, home, home_more, mood, moods,
    new_releases, playlist, playlist_more,
};
pub use error::CoreError;
pub use library::{
    LIBRARY_SONGS, LIKED_MUSIC, history, is_library_artist, is_uploaded, library_artist,
    library_songs, library_songs_more, liked_music, liked_music_more, saved_albums,
    saved_playlists, saved_podcasts, subscribed_artists, upload_album, upload_artist, uploads,
};
pub use locale::{COUNTRIES, ENGLISH, LANGUAGES, Locale, country, language};
pub use model::{
    Card, Chip, Link, Shelf, ShelfKind, Target, Thumb, Track, UvRect, pick, pick_thumb,
    quick_picks, sized, sized_for, square_crop_px, ytimg_max,
};
pub use playback::{
    PlaybackCommand, PlaybackError, PlaybackItem, PlaybackSnapshot, PlaybackSource, PlaybackStatus,
    RepeatMode, encode_play_queue,
};
pub use queue::{
    Queue, QueueEntry, QueueEntryId, QueueOrigin, ResolutionState,
};
pub use radio::{RadioPage, radio, radio_more};
pub use search::{
    Filter, SearchLead, SearchPage, Spelling, search_filtered_more, search_filtered_page,
    search_lead, search_more, search_page, search_songs_page,
};
pub use store::{FileStore, MemoryStore, StateStore};
pub use stream::{AudioStream, HLS_MIME_TYPE, IOS_PRODUCER_UA, VISIONOS_UA, resolve_audio_stream};
pub use transport::{Api, BoxFuture, HttpResponse, HttpTransport, ReqwestTransport};
