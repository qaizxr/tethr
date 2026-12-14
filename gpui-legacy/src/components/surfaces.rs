use crate::theme::Palette;
use gpui::{Div, ElementId, FontWeight, SharedString, Stateful, div, prelude::*, px, rgb};

/// Common typography and colors. Layout belongs to the caller.
pub fn root(p: Palette) -> Div {
    div()
        .size_full()
        .font_family("Inter")
        .text_size(px(13.))
        .text_color(rgb(p.text))
        .bg(rgb(p.bg))
}

pub fn panel(p: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(8.))
        .bg(rgb(p.card()))
}

pub fn toolbar() -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px(px(20.))
        .h(px(44.))
        .flex_shrink_0()
}

pub fn raised(p: Palette) -> Div {
    div().rounded_lg().bg(rgb(p.layer_hi)).p_3()
}

pub fn badge(text: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(18.))
        .px(px(6.))
        .text_size(px(11.))
        .line_height(px(11.))
        .font_weight(FontWeight(530.))
        .rounded(px(4.))
        .text_color(rgb(p.text_muted))
        .bg(rgb(p.layer_hi))
        .child(text.into())
}

pub fn tab(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    p: Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .rounded(px(6.))
        .h(px(28.))
        .px(px(12.))
        .text_size(px(13.))
        .line_height(px(16.))
        .font_weight(FontWeight(440.))
        .cursor_pointer()
        .when(active, |s| {
            s.bg(rgb(p.seg_active())).text_color(rgb(p.text))
        })
        .when(!active, |s| {
            s.text_color(rgb(p.text_muted))
                .hover(move |s| s.bg(rgb(p.hover)).text_color(rgb(p.text)))
        })
        .child(label.into())
}

/// Draggable title bar with left/right slots and native Windows caption controls.
/// Always renders `left` and `right` on every platform (not just Windows).
pub fn title_bar(
    left: impl IntoElement,
    right: impl IntoElement,
    height: f32,
    p: Palette,
) -> Div {
    let mut bar = div()
        .flex()
        .items_center()
        .h(px(height))
        .flex_shrink_0()
        .bg(rgb(p.deep))
        .text_color(rgb(p.text))
        .child(left);
    #[cfg(windows)]
    {
        use gpui::WindowControlArea as Area;
        bar = bar
            .child(div().flex_1().h_full().window_control_area(Area::Drag))
            .child(right);
        let hover = p.hover_fill();
        let pressed = p.pressed_fill();
        for (i, (glyph, area)) in [
            ("\u{e921}", Area::Min),
            ("\u{e922}", Area::Max),
            ("\u{e8bb}", Area::Close),
        ]
        .into_iter()
        .enumerate()
        {
            bar = bar.child(
                div()
                    .id(("win-caption", i))
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(46.))
                    .h_full()
                    .font_family("Segoe Fluent Icons")
                    .text_size(px(10.))
                    .text_color(rgb(p.text_muted))
                    .window_control_area(area)
                    .hover(move |s| {
                        if i == 2 {
                            s.bg(rgb(0xc42b1c)).text_color(rgb(0xffffff))
                        } else {
                            s.bg(hover)
                        }
                    })
                    .active(move |s| {
                        if i == 2 {
                            s.bg(rgb(0xa11d13)).text_color(rgb(0xffffff))
                        } else {
                            s.bg(pressed)
                        }
                    })
                    .child(glyph)
                    .on_click(move |_, w, _| match i {
                        0 => w.minimize_window(),
                        1 => w.zoom_window(),
                        _ => w.remove_window(),
                    }),
            );
        }
        bar
    }
    #[cfg(not(windows))]
    {
        bar.child(div().flex_1().h_full()).child(right)
    }
}
