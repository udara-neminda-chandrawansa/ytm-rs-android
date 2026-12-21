//! Where the screens get their data. Implement [`MusicSource`] over the ytm-rs client
//! (`ytm.rs` / `innertube.rs`) and swap it in at `AppState::new`; no screen changes.

use crate::model::{Card, CardKind, LyricLine, Shelf, ShelfKind, Track};

/// Synchronous on purpose for the demo. A network-backed source should cache results in
/// signals and return what it has, so `build` never blocks.
pub trait MusicSource {
    fn chips(&self) -> Vec<String>;
    fn home(&self, chip: Option<usize>) -> Vec<Shelf>;
    fn explore(&self) -> Vec<Shelf>;
    fn moods(&self) -> Vec<String>;
    fn songs(&self) -> Vec<Track>;
    fn cards(&self, kind: CardKind) -> Vec<Card>;
    /// Songs of an album, playlist or artist.
    fn tracks_of(&self, card: &Card) -> Vec<Track>;
    fn lyrics(&self, track: &Track) -> Vec<LyricLine>;
}

/// Offline sample data. Every name here is invented.
pub struct DemoSource;

const SONGS: [(&str, &str, &str, u32, &str); 16] = [
    ("Paper Lanterns", "Mira Vale", "Night Market", 214, "48M"),
    ("Low Tide", "The Harbour Kids", "Salt & Static", 187, "12M"),
    ("Monsoon Drive", "Ruwan Sol", "Coast Road", 241, "7.1M"),
    ("Glass Orchard", "Mira Vale", "Night Market", 198, "33M"),
    ("Satellite Heart", "Neon Atlas", "Orbit", 226, "91M"),
    ("Cinnamon Skies", "Ruwan Sol", "Coast Road", 205, "5.4M"),
    ("Half Past Blue", "June Calloway", "Quiet Hours", 232, "18M"),
    ("Afterglow Avenue", "Neon Atlas", "Orbit", 179, "64M"),
    (
        "Driftwood",
        "The Harbour Kids",
        "Salt & Static",
        253,
        "3.2M",
    ),
    (
        "Slow Lightning",
        "June Calloway",
        "Quiet Hours",
        221,
        "9.8M",
    ),
    ("Velvet Static", "Kite Theory", "Signals", 194, "27M"),
    ("Northern Line", "Kite Theory", "Signals", 208, "15M"),
    ("Mango Season", "Ruwan Sol", "Coast Road", 183, "4.6M"),
    ("Ghost Frequency", "Neon Atlas", "Orbit", 245, "52M"),
    ("Open Windows", "June Calloway", "Quiet Hours", 201, "6.3M"),
    ("Last Train Home", "Mira Vale", "Night Market", 267, "22M"),
];

/// Demo lyrics, written for this app.
const LINES: [&str; 12] = [
    "City lights are folding into morning",
    "I kept the radio on for you",
    "Every station sounds a little closer",
    "Every corner turns a shade of blue",
    "Hold on, hold on to the evening",
    "We don't have to say goodbye",
    "Paper boats along the river",
    "Carry what we left behind",
    "If the signal fades to nothing",
    "I will hum it till you hear",
    "Hold on, hold on to the evening",
    "Till the morning makes it clear",
];

fn track(i: usize) -> Track {
    let (title, artist, album, duration, plays) = SONGS[i % SONGS.len()];
    Track {
        id: format!("demo-{}", i % SONGS.len()),
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        duration,
        plays: plays.into(),
        core_track: None,
    }
}

fn card(kind: CardKind, title: &str, subtitle: &str) -> Card {
    Card {
        id: format!("{kind:?}:{title}"),
        title: title.into(),
        subtitle: subtitle.into(),
        kind,
    }
}

impl MusicSource for DemoSource {
    fn chips(&self) -> Vec<String> {
        [
            "Podcasts", "Sleep", "Relax", "Energize", "Workout", "Romance", "Sad", "Commute",
            "Focus",
        ]
        .map(String::from)
        .to_vec()
    }

    fn home(&self, chip: Option<usize>) -> Vec<Shelf> {
        let shift = chip.map_or(0, |c| c + 1);
        let mut mixes = self.cards(CardKind::Playlist);
        let n = mixes.len();
        mixes.rotate_left(shift % n);
        let mut albums = self.cards(CardKind::Album);
        let n = albums.len();
        albums.rotate_left(shift % n);
        vec![
            Shelf {
                title: "Quick picks".into(),
                strapline: None,
                kind: ShelfKind::Songs((0..12).map(|i| track(i + shift)).collect()),
            },
            Shelf {
                title: "Mixed for you".into(),
                strapline: Some("YOUR MUSIC FEED".into()),
                kind: ShelfKind::Cards(mixes),
            },
            Shelf {
                title: "Listen again".into(),
                strapline: None,
                kind: ShelfKind::Cards(albums),
            },
            Shelf {
                title: "Artists you follow".into(),
                strapline: None,
                kind: ShelfKind::Cards(self.cards(CardKind::Artist)),
            },
        ]
    }

    fn explore(&self) -> Vec<Shelf> {
        vec![
            Shelf {
                title: "New releases".into(),
                strapline: None,
                kind: ShelfKind::Cards(self.cards(CardKind::Album)),
            },
            Shelf {
                title: "Charts".into(),
                strapline: Some("TOP SONGS".into()),
                kind: ShelfKind::Songs((0..12).map(|i| track(i * 5 + 4)).collect()),
            },
        ]
    }

    fn moods(&self) -> Vec<String> {
        [
            "Chill",
            "Party",
            "Focus",
            "Feel good",
            "Romance",
            "Workout",
            "Sleep",
            "Commute",
        ]
        .map(String::from)
        .to_vec()
    }

    fn songs(&self) -> Vec<Track> {
        (0..SONGS.len()).map(track).collect()
    }

    fn cards(&self, kind: CardKind) -> Vec<Card> {
        match kind {
            CardKind::Album => vec![
                card(kind, "Night Market", "Album • Mira Vale"),
                card(kind, "Orbit", "Album • Neon Atlas"),
                card(kind, "Coast Road", "Album • Ruwan Sol"),
                card(kind, "Quiet Hours", "Album • June Calloway"),
                card(kind, "Signals", "EP • Kite Theory"),
                card(kind, "Salt & Static", "Album • The Harbour Kids"),
            ],
            CardKind::Playlist => vec![
                card(kind, "My Supermix", "Mira Vale, Neon Atlas and more"),
                card(kind, "Discover Mix", "New music picked for you"),
                card(kind, "Late Night Drive", "Playlist • 42 songs"),
                card(kind, "Rainy Day", "Playlist • 31 songs"),
                card(kind, "Focus Flow", "Playlist • 58 songs"),
            ],
            CardKind::Artist => vec![
                card(kind, "Mira Vale", "1.2M subscribers"),
                card(kind, "Neon Atlas", "3.4M subscribers"),
                card(kind, "Ruwan Sol", "410K subscribers"),
                card(kind, "June Calloway", "880K subscribers"),
                card(kind, "Kite Theory", "265K subscribers"),
            ],
        }
    }

    fn tracks_of(&self, card: &Card) -> Vec<Track> {
        let all = self.songs();
        match card.kind {
            CardKind::Album => all.into_iter().filter(|t| t.album == card.title).collect(),
            CardKind::Artist => all.into_iter().filter(|t| t.artist == card.title).collect(),
            CardKind::Playlist => {
                let start = card.title.len();
                (0..10).map(|i| track(start + i)).collect()
            }
        }
    }

    fn lyrics(&self, track: &Track) -> Vec<LyricLine> {
        let step = f64::from(track.duration.saturating_sub(16)) / LINES.len() as f64;
        LINES
            .iter()
            .enumerate()
            .map(|(i, l)| LyricLine {
                at: 8.0 + step * i as f64,
                text: (*l).into(),
            })
            .collect()
    }
}
