//! Theme helpers for the app shell.
//!
//! The Material 3 baseline is installed once by `frust_material::install()` in
//! the `app!` setup block. The only app-level theme choice for now is a
//! first-class light/dark toggle; seed colors wait for the approved design.

use frust::{Brightness, Theme, set_app_theme};

/// Apply the baseline Material 3 scheme in the requested brightness.
pub fn apply(dark: bool) {
    let brightness = if dark {
        Brightness::Dark
    } else {
        Brightness::Light
    };
    let theme: Theme = frust_material::baseline().with_brightness(brightness);
    set_app_theme(theme);
}
