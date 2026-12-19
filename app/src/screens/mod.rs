//! Screens of the app shell. Each screen is a plain view over [`AppState`].
//!
//! The first slice is deliberately data-free: Home and Library show explicit
//! empty/prompt states, and Search accepts input but does not yet call a
//! backend. Wiring real catalog data is the next milestone.

mod home;
mod library;
mod search;
mod settings;

pub use home::home_screen;
pub use library::library_screen;
pub use search::search_screen;
pub use settings::settings_screen;
