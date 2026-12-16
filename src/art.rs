//! Vector icons, brand lockups, and line-art illustrations for Tethr.
//!
//! Icons are GPUI Kit's bundled Lucide set (`gpui_kit::assets::IconName`);
//! only the Tethr brand mark and the discovery illustration are drawn here.
use gpui::{Div, Hsla, Svg, div, prelude::*, px, rgb, svg};
use gpui_kit::component::{Icon as KitIcon, Sizable, Size};
use std::sync::{Arc, LazyLock};

pub type Icon = gpui_kit::assets::IconName;

pub const HISTORY: Icon = Icon::Clock;
pub const GAUGE: Icon = Icon::Gauge;
pub const SETTINGS: Icon = Icon::Settings;
pub const PC: Icon = Icon::Monitor;
pub const WIFI: Icon = Icon::Wifi;
pub const LAN: Icon = Icon::Network;
pub const PLUG: Icon = Icon::Plug;
pub const WIFI_DIRECT: Icon = Icon::MonitorSmartphone;
pub const UPLOAD: Icon = Icon::Upload;
pub const DOWNLOAD: Icon = Icon::Download;
pub const PLUS: Icon = Icon::Plus;
pub const CLOSE: Icon = Icon::X;
pub const FOLDER: Icon = Icon::Folder;
pub const FILE: Icon = Icon::File;
pub const CHECK: Icon = Icon::Check;
pub const SHIELD: Icon = Icon::ShieldCheck;
pub const MAGNIFYING_GLASS: Icon = Icon::Search;
pub const COPY: Icon = Icon::Copy;
pub const LOADER: Icon = Icon::LoaderCircle;

/// Kit icon tinted with `color` at an explicit size.
pub fn glyph(icon: Icon, size_px: f32, color: Hsla) -> KitIcon {
    KitIcon::new(icon)
        .with_size(Size::Size(px(size_px)))
        .text_color(color)
}

/// Kit icon with no explicit tint: it inherits the surrounding text color,
/// so a parent's hover/group-hover color reaches it.
pub fn glyph_inherited(icon: Icon, size_px: f32) -> KitIcon {
    KitIcon::new(icon).with_size(Size::Size(px(size_px)))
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

/// Ink symbol of the primary icon on the 512×512 master canvas, without the
/// lime tile (painted as the div background in [`logo_mark`]). GPUI SVGs are
/// monochrome alpha masks, so the two-colour mark is layered: tile + symbol.
/// The mark is a bold tether-arrow rising from lower left to upper right.
const LOGO_SYMBOL: &[u8] =
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
    <path d="M146 366L358 154M204 154H358V308" fill="none" stroke="black" stroke-width="56" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"#;

/// Optically enlarged small-size variant: at 16px the master's 56-unit stroke
/// thins to ~2px, so the symbol is scaled up slightly and given a 64-unit
/// stroke to stay crisp and legible (mirrors `build_brand.rs`).
const LOGO_SYMBOL_SMALL: &[u8] =
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
    <path d="M128 384L368 144M192 144H368V320" fill="none" stroke="black" stroke-width="64" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"#;

/// The Tethr app mark (lime tile) at a given size.
///
/// Drawn as a vector tile + vector symbol rather than the 256px
/// `assets/tethr.png` scaled down by the GPU: downscaling a raster 16×
/// aliases the diagonal and ring (the "jagged" title-bar icon), while the
/// layered vectors rasterize at the exact display size and stay crisp at
/// any Windows scaling factor.
pub fn logo_mark(size_px: f32) -> Div {
    let symbol = if size_px < 28. {
        LOGO_SYMBOL_SMALL
    } else {
        LOGO_SYMBOL
    };
    div()
        .flex_shrink_0()
        .relative()
        .size(px(size_px))
        .rounded(px(size_px * 114. / 512.))
        .bg(rgb(0xb8f23a))
        .overflow_hidden()
        .child(
            svg()
                .data(symbol)
                .absolute()
                .top_0()
                .left_0()
                .size(px(size_px))
                .flex_shrink_0()
                .text_color(rgb(0x0d0d0b)),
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
