use crate::theme::Palette;
use gpui::{Div, ElementId, FontWeight, Stateful, div, prelude::*, px, relative, rgb};

fn control_label(label: &str, hint: &str, p: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .text_size(px(13.))
        .line_height(px(16.))
        .child(
            div()
                .font_weight(FontWeight(530.))
                .text_color(rgb(p.text))
                .child(label.to_owned()),
        )
        .when(!hint.is_empty(), |s| {
            s.child(
                div()
                    .text_color(rgb(p.text_muted))
                    .child(hint.to_owned()),
            )
        })
}

pub fn checkbox(
    id: impl Into<ElementId>,
    label: &str,
    hint: &str,
    checked: bool,
    p: Palette,
) -> Stateful<Div> {
    let hover = p.hover_fill();
    let pressed = p.pressed_fill();
    let box_el = div()
        .flex_shrink_0()
        .size(px(16.))
        .rounded(px(4.))
        .bg(rgb(if checked { p.accent } else { p.layer_hi }))
        .p(px(2.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(10.))
        .line_height(px(10.))
        .text_color(rgb(0xffffff))
        .when(checked, |s| s.child("✓"));
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_3()
        .rounded(px(6.))
        .px(px(4.))
        .py(px(2.))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
        .child(box_el)
        .child(control_label(label, hint, p))
}

pub fn switch(
    id: impl Into<ElementId>,
    label: &str,
    hint: &str,
    on: bool,
    p: Palette,
) -> Stateful<Div> {
    let hover = p.hover_fill();
    let pressed = p.pressed_fill();
    let track = div()
        .flex_shrink_0()
        .w(px(28.))
        .h(px(16.))
        .px(px(2.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .when(on, |s| s.justify_end().bg(rgb(p.accent)))
        .when(!on, |s| s.bg(rgb(p.switch_off)))
        .child(
            div()
                .size(px(12.))
                .rounded(px(2.))
                .bg(rgb(0xffffff)),
        );
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .rounded(px(6.))
        .px(px(4.))
        .py(px(2.))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
        .child(control_label(label, hint, p))
        .child(track)
}

/// Place individually clickable segments inside this track.
pub fn segmented(p: Palette) -> Div {
    div()
        .flex()
        .w(px(232.))
        .max_w_full()
        .h(px(28.))
        .items_center()
        .rounded(px(6.))
        .bg(rgb(p.seg_track()))
}

pub fn segment(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    selected: bool,
    p: Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(28.))
        .flex_1()
        .min_w_0()
        .justify_center()
        .px(px(12.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .cursor_pointer()
        .text_size(px(13.))
        .line_height(px(13.))
        .font_weight(FontWeight(440.))
        .when(selected, |s| {
            s.bg(rgb(p.seg_active())).text_color(rgb(p.text))
        })
        .when(!selected, |s| {
            let hover = p.hover_fill();
            s.text_color(rgb(p.text_muted))
                .hover(move |s| s.bg(hover).text_color(rgb(p.text)))
        })
        .child(div().truncate().child(label.into()))
}

/// Percentage is clamped at 100.
pub fn progress(percent: u8, p: Palette) -> Div {
    div()
        .w_full()
        .h(px(8.))
        .rounded_full()
        .bg(rgb(p.layer_hi))
        .child(
            div()
                .h_full()
                .rounded_full()
                .w(relative(f32::from(percent.min(100)) / 100.))
                .bg(rgb(p.accent)),
        )
}
