//! UI-facing data. Field names follow ytm-rs `src/model.rs` so a real backend maps across directly.

pub type TrackId = &'static str;

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Seconds.
    pub duration: u32,
    pub plays: String,
    /// Real core track retained for stream resolution; demo rows leave this empty.
    pub core_track: Option<ytm_core::Track>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKind {
    Album,
    Playlist,
    Artist,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: CardKind,
}

#[derive(Clone, Debug)]
pub enum ShelfKind {
    Cards(Vec<Card>),
    /// Song rows laid out in swipeable columns (Quick picks).
    Songs(Vec<Track>),
}

#[derive(Clone, Debug)]
pub struct Shelf {
    pub title: String,
    pub strapline: Option<String>,
    pub kind: ShelfKind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LyricLine {
    /// Seconds from the start of the song.
    pub at: f64,
    pub text: String,
}

/// `m:ss`, or `h:mm:ss` from an hour up.
pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
