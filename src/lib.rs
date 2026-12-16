//! Shared transport core and networking for Tethr.
//!
//! All presentation design comes from GPUI Kit (`gpui-kit`): its component
//! library and built-in dark theme. This crate holds no custom theme or
//! widget code.
pub mod adapters;
pub mod identity;
mod lanes;
pub mod network;
pub mod transfer;

use gpui::{App, rgb};
use gpui_kit::component::theme::{Theme, ThemeMode};

const BUNDLED_FONTS: &[&[u8]] = &[include_bytes!("../assets/Inter.ttf")];

/// Initialize GPUI Kit (dark mode, Inter UI font) once at startup.
pub fn init(cx: &mut App) {
    // Register Inter before any theme is applied, so no text run ever
    // resolves through a fallback for a font that is not installed yet.
    if let Err(error) = cx
        .text_system()
        .add_fonts(BUNDLED_FONTS.iter().map(|b| (*b).into()).collect())
    {
        eprintln!("Unable to register bundled fonts: {error}");
    }
    gpui_kit::init(cx);
    Theme::change(ThemeMode::Dark, None, cx);
    // Set the UI font last, through `Theme::update`: applying the dark
    // theme above (and Kit's deferred system-font probe) must not be able
    // to overwrite it back to the virtual system font.
    Theme::update(cx, |theme| {
        theme.font_family = "Inter".into();
        // Kit's dark switch thumb falls back to the background color
        // (#0a0a0a) on the #404040 track, so the knob rendered as a
        // near-black hole. Use the foreground color for the thumb.
        theme.colors.switch_thumb = theme.colors.foreground;
        // Kit's dark semantic badge pairings (e.g. green-600 text on a
        // green-400 pill) sit at ~2:1 contrast, so Tag text rendered
        // dull. Use the matching 950 stops as the foregrounds instead
        // (5.8–9.5:1). These fields are only ever drawn paired with
        // their own background color (Tag, semantic buttons).
        theme.colors.success_foreground = rgb(0x052e16).into();
        theme.colors.warning_foreground = rgb(0x422006).into();
        theme.colors.danger_foreground = rgb(0x450a0a).into();
        theme.colors.info_foreground = rgb(0x083344).into();
    });
}

#[cfg(test)]
mod tests {
    use super::BUNDLED_FONTS;
    use gpui::{Font, FontFeatures, FontStyle, FontWeight, SharedString};

    #[test]
    fn bundled_fonts_resolve() {
        let platform = gpui_platform::current_platform(false);
        let text_system = platform.text_system();
        text_system
            .add_fonts(BUNDLED_FONTS.iter().map(|b| (*b).into()).collect())
            .expect("add_fonts should succeed");

        for weight in [FontWeight::NORMAL, FontWeight(530.), FontWeight(560.)] {
            let font = Font {
                family: SharedString::from("Inter"),
                features: FontFeatures::default(),
                fallbacks: None,
                weight,
                style: FontStyle::Normal,
            };
            text_system
                .font_id(&font)
                .unwrap_or_else(|e| panic!("failed to resolve Inter ({weight:?}): {e}"));
        }
    }
}
