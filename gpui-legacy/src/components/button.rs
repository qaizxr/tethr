//! Flat borderless buttons themed via `theme::Palette`.
use gpui::{Div, ElementId, FontWeight, Stateful, div, prelude::*, px, rgb};

use crate::theme::Palette;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Sm,
    Md,
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    variant: Variant,
    size: Size,
    p: Palette,
) -> Stateful<Div> {
    button_inner(id, label, variant, size, false, p)
}

pub fn button_disabled(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    variant: Variant,
    size: Size,
    p: Palette,
) -> Stateful<Div> {
    button_inner(id, label, variant, size, true, p)
}

fn button_inner(
    id: impl Into<ElementId>,
    label: impl Into<gpui::SharedString>,
    variant: Variant,
    size: Size,
    disabled: bool,
    p: Palette,
) -> Stateful<Div> {
    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .font_weight(FontWeight(530.))
        .text_size(px(13.))
        .line_height(px(20.))
        .whitespace_nowrap();

    let (height, inset, radius) = match size {
        Size::Sm => (28., 10., 4.),
        Size::Md => (32., 12., 6.),
    };
    el = el.h(px(height)).px(px(inset)).rounded(px(radius));

    el = match variant {
        Variant::Primary => el
            .bg(rgb(p.contrast))
            .text_color(rgb(p.on_contrast)),
        Variant::Secondary => el.bg(rgb(p.layer_hi)).text_color(rgb(p.text)),
        Variant::Danger => el.bg(rgb(p.layer_hi)).text_color(rgb(p.danger)),
        Variant::Ghost => el.text_color(rgb(p.text)),
    };
    if disabled {
        el = el.opacity(0.5);
    } else {
        let hover_fill = p.hover_fill();
        let pressed_fill = p.pressed_fill();
        el = el.cursor_pointer();
        el = match variant {
            Variant::Primary => el
                .hover(move |s| s.bg(rgb(p.contrast_hover)))
                .active(move |s| s.bg(rgb(p.contrast_active))),
            Variant::Secondary | Variant::Danger => el
                .hover(move |s| s.bg(rgb(p.hover)))
                .active(move |s| s.bg(rgb(p.active))),
            Variant::Ghost => el
                .hover(move |s| s.bg(hover_fill))
                .active(move |s| s.bg(pressed_fill)),
        };
    }

    el.child(label.into())
}
