//! Colours lifted from ytm-rs `src/theme.rs` (its default dark look).

use frust::{Brightness, Color, Theme};

pub const BG: Color = Color::from_rgb8(12, 10, 14);
pub const SURFACE: Color = Color::from_rgb8(28, 24, 32);
pub const BAR: Color = Color::from_rgb8(8, 7, 10);
pub const CHIP: Color = Color::from_rgb8(44, 39, 50);
pub const TEXT: Color = Color::from_rgb8(242, 240, 245);
pub const TEXT_DIM: Color = Color::from_rgb8(178, 172, 186);
pub const TEXT_FAINT: Color = Color::from_rgb8(130, 124, 140);
pub const RED: Color = Color::from_rgb8(255, 48, 72);
pub const CLEAR: Color = Color::from_rgba8(0, 0, 0, 0);

pub fn theme() -> Theme {
    let mut theme = frust_material::theme_from_seed(RED, Brightness::Dark);
    let c = &mut theme.dark;
    c.primary = TEXT;
    c.on_primary = BG;
    c.surface = BG;
    c.on_surface = TEXT;
    c.on_surface_variant = TEXT_DIM;
    theme
}
