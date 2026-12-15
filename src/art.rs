//! Vector icons, brand lockups, and line-art illustrations for Tethr.
use gpui::{Div, Hsla, Svg, div, prelude::*, px, svg};
use std::sync::{Arc, LazyLock};
use tethr::theme::Palette;

pub type Icon = &'static [u8];

macro_rules! icon {
    ($name:ident, $d:literal) => {
        pub const $name: Icon = concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d=""#,
            $d,
            r#"" fill="none" stroke="black" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
        )
        .as_bytes();
    };
}

// Lucide / OpenCode 24x24 icon SVGs compiled directly into static byte slices.
icon!(
    HOME,
    "M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8 M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"
);
icon!(
    HISTORY,
    "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8 M3 3v5h5 M12 7v5l4 2"
);
icon!(GAUGE, "M12 14l4-4 M3.34 19a10 10 0 1 1 17.32 0");
icon!(
    SETTINGS,
    "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z"
);
icon!(POWER, "M12 2v10 M18.4 6.6a9 9 0 1 1-12.77.04");
icon!(
    PC,
    "M20 16V7a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v9m16 0H4m16 0 1.28 2.55a1 1 0 0 1-.9 1.45H3.62a1 1 0 0 1-.9-1.45L4 16"
);
icon!(
    WIFI,
    "M12 20h.01 M2 8.82a15 15 0 0 1 20 0 M5 12.859a10 10 0 0 1 14 0 M8.5 16.429a5 5 0 0 1 7 0"
);
icon!(
    LAN,
    "M6 6h12a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2Z M8 6v4.5 M11 6v4.5 M14 6v4.5 M17 6v4.5 M16 19v3h7"
);
icon!(
    PLUG,
    "M4.5 8H8v8H4.5a1.5 1.5 0 0 1-1.5-1.5v-5A1.5 1.5 0 0 1 4.5 8Z M8 10h5v4H8 M13 10h4v4h-4 M17 12h4"
);
icon!(
    WIFI_DIRECT,
    "M3 8a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z M7 21h5 M9.5 16v5 M16.5 3a5.5 5.5 0 0 1 5.5 5.5 M16.5 5.5a3 3 0 0 1 3 3"
);
icon!(
    INFO,
    "M12 16v-4 M12 8h.01 M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0z"
);
icon!(CHEVRON_RIGHT, "M9 6l6 6-6 6");
icon!(
    UPLOAD,
    "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4 M17 8l-5-5-5 5 M12 3v12"
);
icon!(
    DOWNLOAD,
    "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4 M7 10l5 5 5-5 M12 15V3"
);
icon!(PLUS, "M5 12h14 M12 5v14");
icon!(CLOSE, "M18 6 6 18 M6 6l12 12");
icon!(
    FOLDER,
    "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"
);
icon!(
    FILE,
    "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z M14 2v4a2 2 0 0 0 2 2h4 M10 13h4 M10 17h4"
);
icon!(CHECK, "M20 6 9 17l-5-5");
icon!(
    SHIELD,
    "M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z M9 12l2 2 4-4"
);
icon!(
    MAGNIFYING_GLASS,
    "M21 21l-4.35-4.35 M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16Z"
);
icon!(
    COPY,
    "M8 8m0 2a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2z M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"
);
icon!(LOADER, "M21 12a9 9 0 1 1-6.219-8.56");

/// Vector glyph tinted with `color`.
///
/// GPUI's `Svg` only paints when its *own* style carries a text color;
/// a parent div's `text_color` is not inherited by SVG children (unlike
/// text), so callers must always pass the tint explicitly here.
pub fn glyph(icon: Icon, size_px: f32, color: Hsla) -> Svg {
    svg()
        .data(icon)
        .size(px(size_px))
        .flex_shrink_0()
        .text_color(color)
}

pub fn brand_lockup(dark: bool) -> Div {
    static LIGHT: LazyLock<Arc<gpui::Image>> = LazyLock::new(|| {
        Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            include_bytes!("../assets/brand/lockup-light.png").to_vec(),
        ))
    });
    static DARK: LazyLock<Arc<gpui::Image>> = LazyLock::new(|| {
        Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            include_bytes!("../assets/brand/lockup-dark.png").to_vec(),
        ))
    });
    let img = if dark { DARK.clone() } else { LIGHT.clone() };
    div()
        .w(px(144.))
        .h(px(36.))
        .flex_shrink_0()
        .child(gpui::img(img).size_full())
}

/// The Tethr app mark (lime tile) at a given size.
pub fn logo_mark(size_px: f32) -> Div {
    static ICON: LazyLock<Arc<gpui::Image>> = LazyLock::new(|| {
        Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            include_bytes!("../assets/tethr.png").to_vec(),
        ))
    });
    div()
        .flex_shrink_0()
        .size(px(size_px))
        .child(gpui::img(ICON.clone()).size_full())
}

/// Two laptops joined by a link line, with the Tethr mark centered on it.
pub fn connection_art(p: Palette) -> Div {
    connection_art_sized(p, 280., 96.)
}

fn connection_art_sized(p: Palette, width: f32, height: f32) -> Div {
    let logo = 32. * width / 280.;
    static SCENE_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="280" height="96" viewBox="0 0 280 96">
        <g fill="none" stroke="black" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round">
            <path d="M30 20h76a4 4 0 0 1 4 4v40a4 4 0 0 1-4 4H30a4 4 0 0 1-4-4V24a4 4 0 0 1 4-4Z"/>
            <path d="M174 20h76a4 4 0 0 1 4 4v40a4 4 0 0 1-4 4h-76a4 4 0 0 1-4-4V24a4 4 0 0 1 4-4Z"/>
            <path d="M18 74h100l-5-6H23Z"/>
            <path d="M162 74h100l-5-6h-90Z"/>
            <path d="M50 38q0-2 2-2h8l4 4h14q2 0 2 2v12q0 2-2 2H52q-2 0-2-2Z M50 46h30"/>
            <path d="M202 38q0-2 2-2h8l4 4h14q2 0 2 2v12q0 2-2 2h-26q-2 0-2-2Z M202 46h30"/>
            <path d="M110 44h60"/>
            <path d="M118 38l-8 6 8 6"/>
            <path d="M162 38l8 6-8 6"/>
        </g>
    </svg>"#;

    div()
        .relative()
        .w(px(width))
        .h(px(height))
        .flex_shrink_0()
        .child(
            svg()
                .data(SCENE_SVG)
                .w(px(width))
                .h(px(height))
                .text_color(p.icon_base),
        )
        .child(
            div()
                .absolute()
                .left(px((width - logo) / 2.))
                .top(px(height * 44. / 96. - logo / 2.))
                .child(logo_mark(logo)),
        )
}

/// Discovery radar illustration (laptop + concentric rings).
pub fn discovery_art(size_px: f32, color: Hsla) -> Svg {
    static DISCOVERY_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144">
        <g fill="none" stroke="black">
            <circle cx="72" cy="72" r="67" opacity=".13"/>
            <circle cx="72" cy="72" r="50" opacity=".26"/>
            <circle cx="72" cy="72" r="33" opacity=".46"/>
            <g fill="black" stroke="none">
                <circle cx="72" cy="72" r="33" opacity=".08"/>
                <circle cx="32" cy="42" r="4"/><circle cx="32" cy="42" r="9" opacity=".13"/>
                <circle cx="132" cy="42" r="3"/><circle cx="132" cy="42" r="7" opacity=".15"/>
                <circle cx="112" cy="102" r="3.5"/><circle cx="112" cy="102" r="8" opacity=".12"/>
                <circle cx="16" cy="109" r="2.5"/>
            </g>
            <path d="M57 81V62q0-3 3-3h24q3 0 3 3v19M53 81h38q0 4-4 4H57q-4 0-4-4Z" stroke-width="2" stroke-linejoin="round"/>
            <path d="M66 68q6-5 12 0M69 71q3-2.5 6 0M72 74h.01" stroke-width="2" stroke-linecap="round"/>
        </g>
    </svg>"#;

    svg()
        .data(DISCOVERY_SVG)
        .size(px(size_px))
        .flex_shrink_0()
        .text_color(color)
}
