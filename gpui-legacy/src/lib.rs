//! Shared transport core, networking, and GPUI component library for Tethr.
pub mod adapters;
pub mod components;
pub mod identity;
mod lanes;
pub mod network;
pub mod theme;
pub mod transfer;

use components::select::{SelectCancel, SelectConfirm, SelectNext, SelectPrevious};
use components::text_input::{
    InputBackspace, InputCopy, InputCut, InputDelete, InputEnd, InputHome, InputLeft, InputPaste,
    InputRight, InputSelectAll, InputSelectLeft, InputSelectRight, InputSubmit,
};
use gpui::{App, KeyBinding};

/// DirectWrite family name for the bundled `BitcountSingle.ttf` display face.
pub const DISPLAY_FONT: &str = "Bitcount Single Open Default";

const BUNDLED_FONTS: &[&[u8]] = &[
    include_bytes!("../assets/BitcountSingle.ttf"),
    include_bytes!("../assets/Inter.ttf"),
];

/// Register bundled fonts and component keybindings once at startup.
pub fn init(cx: &mut App) {
    cx.set_global(theme::AppLight(false));
    if let Err(error) = cx
        .text_system()
        .add_fonts(BUNDLED_FONTS.iter().map(|b| (*b).into()).collect())
    {
        eprintln!("Unable to register bundled fonts: {error}");
    }
    let text = Some("TextInput");
    cx.bind_keys([
        // Text input editing — scoped to focused TextInput controls.
        KeyBinding::new("backspace", InputBackspace, text),
        KeyBinding::new("delete", InputDelete, text),
        KeyBinding::new("left", InputLeft, text),
        KeyBinding::new("right", InputRight, text),
        KeyBinding::new("shift-left", InputSelectLeft, text),
        KeyBinding::new("shift-right", InputSelectRight, text),
        KeyBinding::new("home", InputHome, text),
        KeyBinding::new("end", InputEnd, text),
        KeyBinding::new("cmd-a", InputSelectAll, text),
        KeyBinding::new("ctrl-a", InputSelectAll, text),
        KeyBinding::new("cmd-v", InputPaste, text),
        KeyBinding::new("ctrl-v", InputPaste, text),
        KeyBinding::new("cmd-c", InputCopy, text),
        KeyBinding::new("ctrl-c", InputCopy, text),
        KeyBinding::new("cmd-x", InputCut, text),
        KeyBinding::new("ctrl-x", InputCut, text),
        KeyBinding::new("enter", InputSubmit, text),
        // Dropdown keyboard navigation — only while a select is focused.
        KeyBinding::new("down", SelectNext, Some("Select")),
        KeyBinding::new("up", SelectPrevious, Some("Select")),
        KeyBinding::new("enter", SelectConfirm, Some("Select")),
        KeyBinding::new("escape", SelectCancel, Some("Select")),
    ]);
}

#[cfg(test)]
mod tests {
    use super::{BUNDLED_FONTS, DISPLAY_FONT};
    use gpui::{Font, FontFeatures, FontStyle, FontWeight, SharedString};

    #[test]
    fn bundled_fonts_resolve() {
        let platform = gpui_platform::current_platform(false);
        let text_system = platform.text_system();
        text_system
            .add_fonts(BUNDLED_FONTS.iter().map(|b| (*b).into()).collect())
            .expect("add_fonts should succeed");

        for (family, weight) in [
            (DISPLAY_FONT, FontWeight::NORMAL),
            (DISPLAY_FONT, FontWeight(640.)),
            ("Inter", FontWeight::NORMAL),
        ] {
            let font = Font {
                family: SharedString::from(family),
                features: FontFeatures::default(),
                fallbacks: None,
                weight,
                style: FontStyle::Normal,
            };
            text_system
                .font_id(&font)
                .unwrap_or_else(|e| panic!("failed to resolve {family} ({weight:?}): {e}"));
        }
    }
}
