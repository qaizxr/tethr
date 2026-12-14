//! Icons: the OpenCode theme catalog where it has a match, Rune `Icon`
//! statics (Lucide paths) where it does not. No hand-rolled SVG rendering.
use rune::{El, Icon, Pixels, el, icon};
use std::sync::OnceLock;

pub use rune_theme_opencode::icons::{
    ARROW_LEFT, CHECK, CHEVRON_RIGHT, CLOSE, DOWNLOAD, FILE_DOCUMENT, FOLDER, INFO,
    MAGNIFYING_GLASS, MONITOR, PLUS, SETTINGS_GEAR, SHIELD, SIDEBAR,
};

pub static HOME: Icon = Icon {
    name: "home",
    view: 24.0,
    body: r#"<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8 M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static POWER: Icon = Icon {
    name: "power",
    view: 24.0,
    body: r#"<path d="M12 2v10 M18.4 6.6a9 9 0 1 1-12.77.04" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static WIFI: Icon = Icon {
    name: "wifi",
    view: 24.0,
    body: r#"<path d="M12 20h.01 M2 8.82a15 15 0 0 1 20 0 M5 12.859a10 10 0 0 1 14 0 M8.5 16.429a5 5 0 0 1 7 0" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static LAN: Icon = Icon {
    name: "lan",
    view: 24.0,
    body: r#"<path d="M16 16h6v6h-6z M2 16h6v6H2z M9 2h6v6H9z M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3 M12 12V8" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static BOLT: Icon = Icon {
    name: "bolt",
    view: 24.0,
    body: r#"<path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub static UPLOAD: Icon = Icon {
    name: "upload",
    view: 24.0,
    body: r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4 M17 8l-5-5-5 5 M12 3v12" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub const HISTORY: &Icon = &Icon {
    name: "history",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 6.5V12l3.5 2"/></g>"#,
};
pub const GAUGE: &Icon = &Icon {
    name: "gauge",
    view: 24.0,
    body: r#"<path d="M4 19a10 10 0 1 1 16 0H4Zm8-5 5-6" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub const SETTINGS: &Icon = &SETTINGS_GEAR;
pub const PANEL_LEFT: &Icon = &SIDEBAR;
pub const PC: &Icon = &MONITOR;
pub const FILE: &Icon = &FILE_DOCUMENT;
pub const BACK: &Icon = &ARROW_LEFT;

/// Decode PNG bytes to RGBA (expanded, with alpha).
pub fn decode_png_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    Some((info.width, info.height, buf))
}

fn brand_pixels(cache: &'static OnceLock<Pixels>, bytes: &'static [u8]) -> &'static Pixels {
    cache.get_or_init(|| {
        let (w, h, rgba) = decode_png_rgba(bytes).expect("embedded Tethr brand artwork");
        Pixels::from_rgba(w, h, rgba)
    })
}

pub fn brand_lockup(dark: bool) -> El {
    static LIGHT: OnceLock<Pixels> = OnceLock::new();
    static DARK: OnceLock<Pixels> = OnceLock::new();
    let pixels = if dark {
        brand_pixels(&DARK, include_bytes!("../assets/brand/lockup-dark.png"))
    } else {
        brand_pixels(&LIGHT, include_bytes!("../assets/brand/lockup-light.png"))
    };
    el().size(144.0, 36.0)
        .pixels(pixels)
        .role("img")
        .label("Tethr")
}

/// A tiny icon element in one ink colour.
pub fn glyph(g: &'static Icon, size: f32, color: rune::Color) -> El {
    icon(g, size).color(color)
}

// Both layers share a square icon viewport. Only the middle band holds artwork.
static LAPTOPS: Icon = Icon {
    name: "tethr-laptops",
    view: 256.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-linejoin="round" stroke-linecap="round">
        <g stroke-width="1.6">
            <path d="M25 151v-46q0-5 5-5h62q5 0 5 5v46M159 151v-46q0-5 5-5h62q5 0 5 5v46"/>
            <path d="M17 151h36l2 2h12l2-2h36q-1 6-8 6H25q-7 0-8-6ZM151 151h36l2 2h12l2-2h36q-1 6-8 6h-72q-7 0-8-6Z"/>
        </g>
        <path opacity=".32" d="M30 146v-41h62v41ZM164 146v-41h62v41Z"/>
        <path opacity=".22" d="M4 157h8m232 0h8M34 162h54m80 0h54M45 167h30m105 0h30"/>
    </g>"#,
};

static TETHER: Icon = Icon {
    name: "tethr-link",
    view: 256.0,
    body: r#"<g fill="currentColor">
        <path opacity=".16" d="M48 116h10l4 4h12v15H48ZM182 116h10l4 4h12v15h-26Z"/>
        <path d="M15 110q0 6 6 6-6 0-6 6 0-6-6-6 6 0 6-6M240 130q0 6 6 6-6 0-6 6 0-6-6-6 6 0 6-6"/>
        <g fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round">
            <path d="M48 118q0-2 2-2h8l4 4h10q2 0 2 2v11q0 2-2 2H50q-2 0-2-2ZM48 123h26"/>
            <path d="M182 118q0-2 2-2h8l4 4h10q2 0 2 2v11q0 2-2 2h-22q-2 0-2-2ZM182 123h26"/>
        </g>
    </g>"#,
};

pub fn connection_art(kit: &rune_kit::Kit) -> El {
    static ICON: OnceLock<Pixels> = OnceLock::new();
    el().size(256.0, 88.0)
        .clip_soft(0.0)
        .child(glyph(&LAPTOPS, 256.0, kit.c.icon_base).absolute(0.0, -84.0))
        .child(glyph(&TETHER, 256.0, kit.c.icon_base).absolute(0.0, -84.0))
        .child(
            el().size(36.0, 36.0)
                .absolute(110.0, 24.0)
                .pixels(brand_pixels(&ICON, include_bytes!("../assets/tethr.png"))),
        )
}

/// A laptop and discovery rings, drawn using the current theme's accent ink.
pub static DISCOVERY: Icon = Icon {
    name: "tethr-discovery",
    view: 144.0,
    body: r#"<g fill="none" stroke="currentColor">
        <circle cx="72" cy="72" r="67" opacity=".13"/>
        <circle cx="72" cy="72" r="50" opacity=".26"/>
        <circle cx="72" cy="72" r="33" opacity=".46"/>
        <g fill="currentColor" stroke="none">
            <circle cx="72" cy="72" r="33" opacity=".08"/>
            <circle cx="32" cy="42" r="4"/><circle cx="32" cy="42" r="9" opacity=".13"/>
            <circle cx="132" cy="42" r="3"/><circle cx="132" cy="42" r="7" opacity=".15"/>
            <circle cx="112" cy="102" r="3.5"/><circle cx="112" cy="102" r="8" opacity=".12"/>
            <circle cx="16" cy="109" r="2.5"/>
        </g>
        <path d="M57 81V62q0-3 3-3h24q3 0 3 3v19M53 81h38q0 4-4 4H57q-4 0-4-4Z" stroke-width="2" stroke-linejoin="round"/>
        <path d="M66 68q6-5 12 0M69 71q3-2.5 6 0M72 74h.01" stroke-width="2" stroke-linecap="round"/>
    </g>"#,
};
