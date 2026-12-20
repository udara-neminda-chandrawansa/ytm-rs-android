//! Screens of the app shell. Each screen is a plain view over [`AppState`].
//!
//! Search calls the anonymous catalog through [`crate::search::SearchSession`];
//! Home includes the playback proof-of-concept card backed by
//! [`crate::playback::PlaybackSession`]; Library remains an explicit empty state.

mod home;
mod library;
mod search;
mod settings;

pub use home::home_screen;
pub use library::library_screen;
pub use search::search_screen;
pub use settings::settings_screen;
