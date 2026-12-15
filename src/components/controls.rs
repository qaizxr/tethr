//! OpenCode-styled reusable GPUI controls for Tethr.
use crate::theme::{Palette, StateColors};
use gpui::{
    AnyElement, Div, ElementId, FontWeight, Hsla, PathBuilder, SharedString, Stateful, canvas, div,
    point, prelude::*, px, relative, rgb,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Contrast,
    Neutral,
    Danger,
    Ghost,
}

/// Foreground ink for a button variant. SVG icons inside a button need
/// this color explicitly: GPUI does not inherit a parent's `text_color`
/// into `Svg` children, so an untinted icon paints nothing at all.
pub fn button_foreground(variant: ButtonVariant, p: Palette) -> Hsla {
    match variant {
        ButtonVariant::Contrast => p.text_contrast,
        ButtonVariant::Neutral => p.text_base,
        ButtonVariant::Danger => p.danger.fg,
        ButtonVariant::Ghost => p.text_muted,
    }
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    p: Palette,
) -> Stateful<Div> {
    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .gap(px(6.))
        .h(px(28.))
        .px(px(10.))
        .rounded(px(6.))
        .font_weight(FontWeight(530.))
        .text_size(px(13.))
        .line_height(px(16.))
        .whitespace_nowrap()
        .cursor_pointer()
        .focusable()
        .tab_stop(true)
        .focus_visible(move |s| s.border_1().border_color(p.border_focus));

    el = match variant {
        ButtonVariant::Contrast => el
            .bg(p.bg_contrast)
            .text_color(button_foreground(variant, p))
            .hover(move |s| s.bg(p.contrast_hover))
            .active(move |s| s.bg(p.contrast_pressed)),
        ButtonVariant::Neutral => el
            .bg(p.bg_button_neutral)
            .text_color(button_foreground(variant, p))
            .hover(move |s| s.bg(p.layer_02))
            .active(move |s| s.bg(p.layer_03)),
        ButtonVariant::Danger => el
            .bg(p.danger.bg)
            .text_color(button_foreground(variant, p))
            .hover(move |s| s.opacity(0.9))
            .active(move |s| s.opacity(0.8)),
        ButtonVariant::Ghost => el
            .text_color(button_foreground(variant, p))
            .hover(move |s| s.bg(p.hover).text_color(p.text_base))
            .active(move |s| s.bg(p.pressed).text_color(p.text_base)),
    };

    let label = label.into();
    if !label.is_empty() {
        el = el.child(label);
    }
    el
}

pub fn icon_button(id: impl Into<ElementId>, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(px(24.))
        .rounded(px(6.))
        .cursor_pointer()
        .focusable()
        .tab_stop(true)
        .focus_visible(move |s| s.border_1().border_color(p.border_focus))
        .text_color(p.icon_muted)
        .hover(move |s| s.bg(p.hover).text_color(p.icon_base))
        .active(move |s| s.bg(p.pressed).text_color(p.icon_base))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BadgeVariant {
    Neutral,
    Accent,
    Success,
    Warning,
}

pub fn badge(label: impl Into<SharedString>, variant: BadgeVariant, p: Palette) -> Div {
    let (bg, fg) = match variant {
        BadgeVariant::Neutral => (p.layer_02, p.text_muted),
        BadgeVariant::Accent => (p.info.bg, p.info.fg),
        BadgeVariant::Success => (p.success.bg, p.success.fg),
        BadgeVariant::Warning => (p.warning.bg, p.warning.fg),
    };
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(px(20.))
        .px(px(6.))
        .rounded(px(4.))
        .bg(bg)
        .text_size(px(11.))
        .line_height(px(12.))
        .font_weight(FontWeight(530.))
        .text_color(fg)
        .whitespace_nowrap()
        .child(label.into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CalloutTone {
    Neutral,
    Info,
    Success,
    Warning,
    Danger,
}

pub fn callout_colors(tone: CalloutTone, p: Palette) -> StateColors {
    match tone {
        CalloutTone::Neutral => StateColors {
            bg: p.layer_01,
            fg: p.text_muted,
            border: p.border_muted,
        },
        CalloutTone::Info => p.info,
        CalloutTone::Success => p.success,
        CalloutTone::Warning => p.warning,
        CalloutTone::Danger => p.danger,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn callout(
    tone: CalloutTone,
    banner: bool,
    leading: Option<AnyElement>,
    title: Option<SharedString>,
    description: Option<SharedString>,
    extra: Option<AnyElement>,
    trailing: Option<AnyElement>,
    p: Palette,
) -> Div {
    let sc = callout_colors(tone, p);
    let mut copy = div().flex().flex_col().flex_1().min_w_0().gap(px(2.));
    if let Some(title) = title {
        copy = copy.child(
            div()
                .text_size(px(13.))
                .line_height(px(18.))
                .font_weight(FontWeight(530.))
                .text_color(p.text_base)
                .child(title),
        );
    }
    if let Some(desc) = description {
        let desc_color = if banner {
            p.text_base
        } else if tone == CalloutTone::Danger {
            sc.fg
        } else {
            p.text_muted
        };
        copy = copy.child(
            div()
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(desc_color)
                .child(desc),
        );
    }
    if let Some(extra) = extra {
        copy = copy.child(extra);
    }

    let mut box_el = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .w_full()
        .bg(sc.bg)
        .px(px(14.))
        .py(px(10.));
    if !banner {
        box_el = box_el.rounded(px(8.));
    }
    if let Some(leading) = leading {
        box_el = box_el.child(leading);
    }
    box_el = box_el.child(copy);
    if let Some(trailing) = trailing {
        box_el = box_el.child(trailing);
    }
    box_el
}

pub fn keybind(keys: &[&str], p: Palette) -> Div {
    let mut row = div().flex().items_center().gap(px(3.)).flex_shrink_0();
    for k in keys {
        row = row.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .h(px(18.))
                .min_w(px(18.))
                .px(px(5.))
                .rounded(px(4.))
                .bg(p.layer_02)
                .text_size(px(11.))
                .line_height(px(12.))
                .font_weight(FontWeight(500.))
                .text_color(p.text_muted)
                .whitespace_nowrap()
                .child((*k).to_owned()),
        );
    }
    row
}

pub fn switch_control(id: impl Into<ElementId>, on: bool, p: Palette) -> Stateful<Div> {
    let track_bg = if on { p.bg_accent } else { p.layer_03 };
    let knob = if on { p.knob_on } else { p.knob };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .min_w(px(40.))
        .min_h(px(28.))
        .rounded(px(6.))
        .cursor_pointer()
        .focusable()
        .tab_stop(true)
        .focus_visible(move |s| s.border_1().border_color(p.border_focus))
        .child(
            div()
                .flex()
                .items_center()
                .w(px(32.))
                .h(px(18.))
                .px(px(2.))
                .rounded_full()
                .bg(track_bg)
                .when(on, |s| s.justify_end())
                .child(div().size(px(12.)).rounded_full().bg(knob)),
        )
}

pub fn segmented_track(fit: bool, p: Palette) -> Div {
    let d = div()
        .flex()
        .items_center()
        .gap(px(2.))
        .p(px(2.))
        .rounded(px(7.))
        .bg(p.bg_deep);
    if fit {
        d.flex_shrink_0()
    } else {
        d.w_full().min_w_0()
    }
}

pub fn segment_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    fit: bool,
    p: Palette,
) -> Stateful<Div> {
    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(24.))
        .px(px(10.))
        .rounded(px(5.))
        .cursor_pointer()
        .focusable()
        .tab_stop(true)
        .focus_visible(move |s| s.border_1().border_color(p.border_focus))
        .text_size(px(12.))
        .line_height(px(14.))
        // Constant weight: bolding the selected segment shifts layout.
        .font_weight(FontWeight(440.))
        .whitespace_nowrap();
    if fit {
        el = el.flex_shrink_0();
    } else {
        el = el.flex_1().min_w_0();
    }
    el = if selected {
        el.bg(p.layer_02).text_color(p.text_base)
    } else {
        el.text_color(p.text_muted)
            .hover(move |s| s.bg(p.hover).text_color(p.text_base))
    };
    el.child(div().truncate().child(label.into()))
}

/// Borderless separator: rows in a group are separated by their own
/// padding and tonal surfaces, not a hairline.
pub fn divider(_p: Palette) -> Div {
    div().w_full().h(px(0.)).flex_shrink_0()
}

pub fn progress_bar(fraction: Option<f32>, p: Palette) -> Div {
    let fill_el = match fraction {
        Some(f) => div()
            .h_full()
            .rounded_full()
            .w(relative(f.clamp(0., 1.)))
            .bg(p.icon_accent),
        None => div()
            .h_full()
            .rounded_full()
            .w(relative(0.35))
            .ml(relative(0.32))
            .bg(p.icon_accent)
            .opacity(0.85),
    };
    div()
        .w_full()
        .h(px(6.))
        .rounded_full()
        .overflow_hidden()
        .bg(p.layer_03)
        .child(fill_el)
}

/// Circular progress ring matching `rune_kit::ProgressCircle`.
pub fn progress_circle(fraction: f32, size_px: f32, thickness: f32, fg: Hsla, track: Hsla) -> Div {
    let frac = if fraction.is_finite() {
        fraction.clamp(0., 1.)
    } else {
        0.
    };
    let paint = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let radius =
                (f32::from(bounds.size.width).min(f32::from(bounds.size.height)) - thickness) * 0.5;
            if radius <= 1. {
                return;
            }
            let mut draw_arc =
                |start_deg: f32, sweep_deg: f32, steps: usize, closed: bool, color: Hsla| {
                    let mut path = PathBuilder::stroke(px(thickness));
                    let count = if closed { steps } else { steps + 1 };
                    for i in 0..count {
                        let a = (start_deg + sweep_deg * (i as f32 / steps as f32)).to_radians();
                        let pt = point(px(cx + radius * a.cos()), px(cy + radius * a.sin()));
                        if i == 0 {
                            path.move_to(pt);
                        } else {
                            path.line_to(pt);
                        }
                    }
                    if closed {
                        path.close();
                    }
                    if let Ok(built) = path.build() {
                        window.paint_path(built, color);
                    }
                };
            draw_arc(-90., 360., 72, true, track);
            if frac > 0.002 {
                let full = frac >= 0.999;
                let steps = ((72. * frac).ceil() as usize).max(3);
                draw_arc(-90., 360. * frac, steps, full, fg);
            }
        },
    )
    .size_full();

    div()
        .relative()
        .size(px(size_px))
        .flex_shrink_0()
        .child(paint)
}

pub fn bar_chart(samples: &[f64], height: f32, p: Palette) -> Div {
    let window = &samples[samples.len().saturating_sub(64)..];
    let peak = window
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.)
        .fold(1f64, f64::max);
    let bar_h = (height - 4.).max(8.);
    let mut row = div()
        .flex()
        .items_end()
        .h(px(height))
        .gap(px(2.))
        .w_full()
        .px(px(2.))
        .py(px(2.))
        .rounded(px(6.))
        .bg(p.layer_02);
    for n in (0..window.len().max(24)).rev() {
        let sample = window.iter().rev().nth(n).copied().unwrap_or(0.);
        let ratio = if sample.is_finite() && sample > 0. {
            (sample / peak).clamp(0., 1.)
        } else {
            0.
        };
        row = row.child(
            div()
                .flex_1()
                .h(px((2. + bar_h * ratio as f32).min(bar_h)))
                .rounded(px(2.))
                .bg(p.icon_accent)
                .opacity(if ratio > 0. { 0.85 } else { 0.14 }),
        );
    }
    row
}

pub fn tooltip_bubble(text: SharedString, p: Palette) -> Div {
    div()
        .px(px(8.))
        .py(px(4.))
        .rounded(px(6.))
        .bg(p.layer_03)
        .text_size(px(11.))
        .line_height(px(14.))
        .text_color(p.text_base)
        .child(text)
}

/// Draggable custom title bar matching Rune's 40px OpenCode bar with Windows caption controls.
pub fn title_bar(
    left: impl IntoElement,
    right: impl IntoElement,
    height: f32,
    maximized: bool,
    p: Palette,
) -> Div {
    let mut bar = div()
        .flex()
        .items_center()
        .h(px(height))
        .flex_shrink_0()
        .bg(p.bg_deep)
        .text_color(p.text_base)
        .child(left);
    #[cfg(windows)]
    {
        use gpui::WindowControlArea as Area;

        bar = bar
            .child(div().flex_1().h_full().window_control_area(Area::Drag))
            .child(right);
        // Native Windows 11 caption buttons: Segoe Fluent Icons glyphs at
        // 10px in 46px-wide buttons, a translucent wash of the glyph color
        // on hover/press, and Fluent's close red (#C42B1C hover, 90%-alpha
        // pressed with a 70%-alpha white glyph). DirectWrite falls back to
        // Segoe MDL2 Assets for the same codepoints on Windows 10.
        let caption_fg = p.text_base;
        let max_glyph = if maximized { "\u{E923}" } else { "\u{E922}" };
        for (i, (selector, glyph, area)) in [
            ("win-caption-min", "\u{E921}", Area::Min),
            ("win-caption-max", max_glyph, Area::Max),
            ("win-caption-close", "\u{E8BB}", Area::Close),
        ]
        .into_iter()
        .enumerate()
        {
            bar = bar.child(
                div()
                    .id(("win-caption", i))
                    .debug_selector(move || selector.into())
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .w(px(46.))
                    .h_full()
                    .text_color(caption_fg)
                    .window_control_area(area)
                    .hover(move |s| {
                        if i == 2 {
                            s.bg(rgb(0xc42b1c)).text_color(rgb(0xffffff))
                        } else {
                            s.bg(caption_fg.opacity(0.09))
                        }
                    })
                    .active(move |s| {
                        if i == 2 {
                            s.bg(rgb(0xc42b1c).opacity(0.9))
                                .text_color(rgb(0xffffff).opacity(0.7))
                        } else {
                            s.bg(caption_fg.opacity(0.14))
                        }
                    })
                    .child(
                        div()
                            .font_family("Segoe Fluent Icons")
                            .text_size(px(10.))
                            .line_height(px(10.))
                            .flex_shrink_0()
                            .child(glyph),
                    ),
            );
        }
        bar
    }
    #[cfg(not(windows))]
    {
        let _ = maximized;
        bar.child(div().flex_1().h_full()).child(right)
    }
}
