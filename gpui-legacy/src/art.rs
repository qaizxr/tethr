use gpui::{Div, PathBuilder, Svg, canvas, div, fill, point, prelude::*, px, rgb, size, svg};
use tethr::theme::Palette;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

pub fn app_mark(size_px: f32) -> Div {
    static MARK: LazyLock<Arc<gpui::Image>> = LazyLock::new(|| {
        Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            include_bytes!("../assets/tethr.png").to_vec(),
        ))
    });
    div()
        .size(px(size_px))
        .flex_shrink_0()
        .child(gpui::img(MARK.clone()).size_full())
}

// Lucide icons (ISC), 24x24 grid at 1.85 stroke width for crisp 16px rendering.
pub const PANEL_LEFT: &str = "M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5z M9 3v18";
pub const HOME: &str = "M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8 M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z";
pub const HISTORY: &str = "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8 M3 3v5h5 M12 7v5l4 2";
pub const GAUGE: &str = "M12 14l4-4 M3.34 19a10 10 0 1 1 17.32 0";
pub const SETTINGS: &str = "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z";
pub const POWER: &str = "M12 2v10 M18.4 6.6a9 9 0 1 1-12.77.04";
pub const PC: &str = "M20 16V7a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v9m16 0H4m16 0 1.28 2.55a1 1 0 0 1-.9 1.45H3.62a1 1 0 0 1-.9-1.45L4 16";
pub const WIFI: &str = "M12 20h.01 M2 8.82a15 15 0 0 1 20 0 M5 12.859a10 10 0 0 1 14 0 M8.5 16.429a5 5 0 0 1 7 0";
pub const LAN: &str = "M16 16h6v6h-6z M2 16h6v6H2z M9 2h6v6H9z M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3 M12 12V8";
pub const BOLT: &str = "M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z";
pub const INFO: &str = "M12 16v-4 M12 8h.01 M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0z";
pub const CHEVRON_DOWN: &str = "M6 9l6 6 6-6";
pub const CHEVRON_RIGHT: &str = "M9 6l6 6-6 6";
pub const UPLOAD: &str = "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4 M17 8l-5-5-5 5 M12 3v12";
pub const DOWNLOAD: &str = "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4 M7 10l5 5 5-5 M12 15V3";
pub const BACK: &str = "M19 12H5 M12 19l-7-7 7-7";
pub const PLUS: &str = "M5 12h14 M12 5v14";
pub const CLOSE: &str = "M18 6 6 18 M6 6l12 12";
pub const FOLDER: &str = "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z";
pub const FILE: &str = "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z M14 2v4a2 2 0 0 0 2 2h4 M10 13h4 M10 17h4";
pub const CHECK: &str = "M20 6 9 17l-5-5";
pub const SHIELD: &str = "M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z M9 12l2 2 4-4";

fn svg_bytes(d: &'static str) -> &'static [u8] {
    static CACHE: LazyLock<Mutex<HashMap<&'static str, &'static [u8]>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut map = CACHE.lock().unwrap();
    map.entry(d).or_insert_with(|| {
        let xml = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{d}" fill="none" stroke="black" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
        );
        Box::leak(xml.into_bytes().into_boxed_slice())
    })
}

pub fn icon(d: &'static str, size_px: f32, color: u32) -> Svg {
    svg()
        .data(svg_bytes(d))
        .size(px(size_px))
        .flex_shrink_0()
        .text_color(rgb(color))
}

pub fn graph(history: &[f64], color: u32) -> Div {
    let peak = history.iter().copied().fold(1f64, f64::max);
    let mut row = div().flex().items_end().h(px(80.)).gap(px(2.)).w_full();
    for n in (0..64).rev() {
        let h = history.iter().rev().nth(n).copied().unwrap_or_default() / peak;
        row = row.child(
            div()
                .flex_1()
                .h(px(2. + 78. * h as f32))
                .rounded(px(2.))
                .bg(rgb(color))
                .opacity(if h > 0. { 0.8 } else { 0.14 }),
        );
    }
    row
}

fn build_arc(
    cx: f32,
    cy: f32,
    radius: f32,
    start_deg: f32,
    sweep_deg: f32,
    steps: usize,
) -> (Option<gpui::Path>, gpui::Point<gpui::Pixels>) {
    let mut path = PathBuilder::stroke(px(10.));
    let mut tip = point(px(cx), px(cy));
    for i in 0..=steps {
        let angle = (start_deg + sweep_deg * (i as f32 / steps as f32)).to_radians();
        let pt = point(px(cx + radius * angle.cos()), px(cy + radius * angle.sin()));
        tip = pt;
        if i == 0 {
            path.move_to(pt);
        } else {
            path.line_to(pt);
        }
    }
    (path.build().ok(), tip)
}

/// Semi-circular flat speedometer gauge (`fraction` in `0.0..=1.0`).
pub fn speedometer(
    fraction: f32,
    value: impl Into<gpui::SharedString>,
    sublabel: impl Into<gpui::SharedString>,
    p: &Palette,
) -> Div {
    let frac = fraction.clamp(0., 1.);
    let accent = p.accent;
    let track = p.layer_hi;
    let arc = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.66;
            let radius =
                (f32::from(bounds.size.width) * 0.42).min(f32::from(bounds.size.height) * 0.58);
            let start_deg = 155.0_f32;
            let sweep_deg = 230.0_f32;
            let steps = 56usize;

            if let (Some(path), _) = build_arc(cx, cy, radius, start_deg, sweep_deg, steps) {
                window.paint_path(path, rgb(track));
            }
            if frac > 0.002 {
                let active_steps = ((steps as f32 * frac).ceil() as usize).max(2);
                let (path, tip) =
                    build_arc(cx, cy, radius, start_deg, sweep_deg * frac, active_steps);
                if let Some(path) = path {
                    window.paint_path(path, rgb(accent));
                }
                let dot = gpui::Bounds::new(tip - point(px(5.), px(5.)), size(px(10.), px(10.)));
                window.paint_quad(fill(dot, rgb(accent)).corner_radii(px(5.)));
            }
        },
    )
    .size_full();

    div()
        .relative()
        .w(px(240.))
        .h(px(156.))
        .flex()
        .items_center()
        .justify_center()
        .child(arc)
        .child(
            div()
                .absolute()
                .bottom(px(18.))
                .left_0()
                .right_0()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.))
                .child(
                    div()
                        .font_family(tethr::DISPLAY_FONT)
                        .text_size(px(30.))
                        .line_height(px(34.))
                        .text_color(rgb(p.text))
                        .child(value.into()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(rgb(p.text_muted))
                        .child(sublabel.into()),
                ),
        )
}
