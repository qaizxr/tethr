//! Shared transport core, networking, OpenCode theme, and GPUI components for Tethr.
pub mod adapters;
pub mod components;
pub mod identity;
mod lanes;
pub mod network;
pub mod theme;
pub mod transfer;

use components::{
    InputBackspace, InputCopy, InputCut, InputDelete, InputEnd, InputHome, InputLeft, InputPaste,
    InputRight, InputSelectAll, InputSelectEnd, InputSelectHome, InputSelectLeft, InputSelectRight,
    InputSelectWordLeft, InputSelectWordRight, InputSubmit, InputWordLeft, InputWordRight,
};
use gpui::{App, KeyBinding};

const BUNDLED_FONTS: &[&[u8]] = &[include_bytes!("../assets/Inter.ttf")];

/// Register bundled fonts and text-input keybindings once at startup.
pub fn init(cx: &mut App) {
    if let Err(error) = cx
        .text_system()
        .add_fonts(BUNDLED_FONTS.iter().map(|b| (*b).into()).collect())
    {
        eprintln!("Unable to register bundled fonts: {error}");
    }
    let text = Some("TextInput");
    cx.bind_keys([
        KeyBinding::new("backspace", InputBackspace, text),
        KeyBinding::new("delete", InputDelete, text),
        KeyBinding::new("left", InputLeft, text),
        KeyBinding::new("right", InputRight, text),
        KeyBinding::new("ctrl-left", InputWordLeft, text),
        KeyBinding::new("ctrl-right", InputWordRight, text),
        KeyBinding::new("alt-left", InputWordLeft, text),
        KeyBinding::new("alt-right", InputWordRight, text),
        KeyBinding::new("shift-left", InputSelectLeft, text),
        KeyBinding::new("shift-right", InputSelectRight, text),
        KeyBinding::new("ctrl-shift-left", InputSelectWordLeft, text),
        KeyBinding::new("ctrl-shift-right", InputSelectWordRight, text),
        KeyBinding::new("alt-shift-left", InputSelectWordLeft, text),
        KeyBinding::new("alt-shift-right", InputSelectWordRight, text),
        KeyBinding::new("home", InputHome, text),
        KeyBinding::new("end", InputEnd, text),
        KeyBinding::new("shift-home", InputSelectHome, text),
        KeyBinding::new("shift-end", InputSelectEnd, text),
        KeyBinding::new("cmd-a", InputSelectAll, text),
        KeyBinding::new("ctrl-a", InputSelectAll, text),
        KeyBinding::new("cmd-v", InputPaste, text),
        KeyBinding::new("ctrl-v", InputPaste, text),
        KeyBinding::new("cmd-c", InputCopy, text),
        KeyBinding::new("ctrl-c", InputCopy, text),
        KeyBinding::new("cmd-x", InputCut, text),
        KeyBinding::new("ctrl-x", InputCut, text),
        KeyBinding::new("enter", InputSubmit, text),
    ]);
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
