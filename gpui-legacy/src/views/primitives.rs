use super::format::{bytes, speed};
use crate::{
    app::{Action, Desktop},
    art::{CHECK, FOLDER, SHIELD, icon},
};
use gpui::{
    Animation, AnimationExt as _, AnyElement, AnyView, App, Context, Div, ElementId, FontWeight,
    IntoElement, Render, SharedString, Stateful, Window, div, prelude::*, px, rgb,
};
use tethr::{
    network::Peer,
    theme::{self, Palette},
};

pub fn row() -> Div {
    div().flex().items_center().gap(px(10.))
}

pub fn col() -> Div {
    div().flex().flex_col().gap(px(12.))
}

pub fn text(s: impl Into<SharedString>, n: f32, c: u32) -> Div {
    div()
        .min_w_0()
        .text_size(px(n))
        .line_height(px(n * 1.45))
        .text_color(rgb(c))
        .child(s.into())
}

pub fn dot(color: u32) -> Div {
    div().size(px(7.)).rounded_full().bg(rgb(color))
}

pub struct Hint(pub SharedString);

impl Render for Hint {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::current(cx);
        text(self.0.clone(), 13., p.text)
            .font_family("Inter")
            .line_height(px(20.))
            .bg(rgb(p.layer_hi))
            .rounded(px(6.))
            .px(px(12.))
            .py(px(8.))
    }
}

pub fn hint_tooltip(
    tip: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let tip = tip.into();
    move |_, cx| cx.new(|_| Hint(tip.clone())).into()
}

pub struct View<'a, 'b> {
    pub d: &'a Desktop,
    pub cx: &'a Context<'b, Desktop>,
    pub p: Palette,
}

impl View<'_, '_> {
    pub fn maybe_animate<E: IntoElement + 'static>(
        &self,
        el: E,
        id: impl Into<ElementId>,
        animation: Animation,
        transform: impl Fn(E, f32) -> E + 'static,
    ) -> AnyElement {
        if self.d.prefs.reduce_motion || cfg!(test) {
            el.into_any_element()
        } else {
            el.with_animation(id, animation, transform).into_any_element()
        }
    }

    pub fn card(&self) -> Div {
        col()
            .rounded(px(8.))
            .bg(rgb(self.p.card()))
            .p(px(14.))
    }

    pub fn symbol(&self, glyph: &'static str, color: u32, size: f32) -> Div {
        let side = (size * 0.55).clamp(18., 28.);
        div()
            .size(px(side))
            .flex_shrink_0()
            .child(icon(glyph, side, color))
    }

    pub fn sub(&self, s: impl Into<SharedString>) -> Div {
        text(s, 13., self.p.text_muted)
            .line_height(px(20.))
            .font_weight(FontWeight(440.))
    }

    pub fn label(&self, s: impl Into<SharedString>) -> Div {
        text(s, 14., self.p.text).font_weight(FontWeight(530.))
    }

    pub fn title(&self, s: impl Into<SharedString>) -> Div {
        text(s.into().to_uppercase(), 24., self.p.text)
            .font_family(tethr::DISPLAY_FONT)
            .line_height(px(30.))
            .font_weight(FontWeight::NORMAL)
    }

    pub fn rates(&self, rate: f64) -> Div {
        let bits = self.d.prefs.gbits;
        row()
            .gap(px(16.))
            .child(
                text(speed(rate, bits), 32., self.p.text)
                    .font_family(tethr::DISPLAY_FONT)
                    .font_weight(FontWeight(640.)),
            )
            .child(text(speed(rate, !bits), 16., self.p.text_muted))
    }

    pub fn click(&self, id: impl Into<ElementId>, a: Action) -> Stateful<Div> {
        let keyboard = a.clone();
        let focus = self.p.focus;
        div()
            .id(id)
            .focusable()
            .tab_stop(true)
            .focus_visible(move |s| {
                s.shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(0.), rgb(focus).into()).spread_radius(px(2.)),
                ])
            })
            .on_key_down(
                self.cx
                    .listener(move |this, e: &gpui::KeyDownEvent, w, cx| {
                        if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                            cx.stop_propagation();
                            this.act(keyboard.clone(), w, cx);
                        }
                    }),
            )
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .gap(px(8.))
            .flex_shrink_0()
            .on_click(
                self.cx
                    .listener(move |this, _, w, cx| this.act(a.clone(), w, cx)),
            )
    }

    pub fn button(
        &self,
        id: impl Into<ElementId>,
        name: &str,
        ic: &'static str,
        a: Action,
        primary: bool,
    ) -> Stateful<Div> {
        self.button_styled(id, name, ic, a, primary, false)
    }

    pub fn danger_button(
        &self,
        id: impl Into<ElementId>,
        name: &str,
        ic: &'static str,
        a: Action,
    ) -> Stateful<Div> {
        self.button_styled(id, name, ic, a, false, true)
    }

    fn button_styled(
        &self,
        id: impl Into<ElementId>,
        name: &str,
        ic: &'static str,
        a: Action,
        primary: bool,
        danger: bool,
    ) -> Stateful<Div> {
        let p = self.p;
        let label_color = if primary {
            p.on_contrast
        } else if danger {
            p.danger
        } else {
            p.text
        };
        let icon_color = if primary {
            p.on_contrast
        } else if danger {
            p.danger
        } else {
            p.icon
        };
        let el = self
            .click(id, a)
            .h(px(28.))
            .px(px(12.))
            .gap(px(6.))
            .rounded(px(6.))
            .text_size(px(13.))
            .line_height(px(20.))
            .font_weight(FontWeight(530.))
            .whitespace_nowrap()
            .text_color(rgb(label_color));
        let el = if primary {
            el.bg(rgb(p.contrast))
                .hover(move |s| s.bg(rgb(p.contrast_hover)))
                .active(move |s| s.bg(rgb(p.contrast_active)))
        } else {
            el.bg(rgb(p.layer_hi))
                .hover(move |s| s.bg(rgb(p.hover)))
                .active(move |s| s.bg(rgb(p.active)))
        };
        el.when(!ic.is_empty(), |s| s.child(icon(ic, 16., icon_color)))
            .when(!name.is_empty(), |s| s.child(name.to_owned()))
    }

    pub fn segment_track(&self, items: Div) -> Div {
        let track_bg = self.p.seg_track();
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .p(px(3.))
            .rounded(px(9.))
            .bg(rgb(track_bg))
            .child(items)
    }

    pub fn choice(
        &self,
        id: impl Into<ElementId>,
        label: &str,
        glyph: &'static str,
        action: Action,
        selected: bool,
    ) -> Stateful<Div> {
        let active_bg = self.p.seg_active();
        let color = if selected {
            self.p.text
        } else {
            self.p.text_muted
        };
        let fg = self.p.text;
        let hover = self.p.hover_fill();
        let icon_color = if selected {
            self.p.accent
        } else {
            self.p.text_faint
        };
        self.click(id, action)
            .h(px(28.))
            .px(px(12.))
            .gap(px(6.))
            .rounded(px(6.))
            .when(selected, move |s| s.bg(rgb(active_bg)))
            .when(!selected, move |s| {
                s.hover(move |s| s.bg(hover).text_color(rgb(fg)))
            })
            .active(|s| s.opacity(0.85))
            .when(!glyph.is_empty(), |s| s.child(icon(glyph, 15., icon_color)))
            .child(
                text(label.to_owned(), 13., color)
                    .line_height(px(18.))
                    .font_weight(if selected {
                        FontWeight(560.)
                    } else {
                        FontWeight(450.)
                    }),
            )
    }

    pub fn link(
        &self,
        id: impl Into<ElementId>,
        name: &str,
        ic: &'static str,
        a: Action,
    ) -> Stateful<Div> {
        self.link_inner(id, name, ic, a, self.p.text_muted)
    }

    pub fn danger_link(
        &self,
        id: impl Into<ElementId>,
        name: &str,
        ic: &'static str,
        a: Action,
    ) -> Stateful<Div> {
        self.link_inner(id, name, ic, a, self.p.danger)
    }

    fn link_inner(
        &self,
        id: impl Into<ElementId>,
        name: &str,
        ic: &'static str,
        a: Action,
        color: u32,
    ) -> Stateful<Div> {
        let hover = self.p.hover_fill();
        let pressed = self.p.pressed_fill();
        self.click(id, a)
            .h(px(28.))
            .px(px(if name.is_empty() { 6. } else { 10. }))
            .gap(px(6.))
            .rounded(px(6.))
            .text_size(px(13.))
            .line_height(px(20.))
            .font_weight(FontWeight(530.))
            .whitespace_nowrap()
            .text_color(rgb(color))
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(pressed))
            .when(!ic.is_empty(), |s| s.child(icon(ic, 16., color)))
            .when(!name.is_empty(), |s| s.child(name.to_owned()))
    }

    pub fn status_pill(&self, complete: bool) -> Div {
        let color = if complete {
            self.p.success
        } else {
            self.p.warning
        };
        row()
            .gap(px(6.))
            .flex_shrink_0()
            .child(dot(color))
            .child(
                text(
                    if complete { "Complete" } else { "Interrupted" },
                    12.,
                    color,
                )
                .font_weight(FontWeight(530.)),
            )
    }

    pub fn media_row(
        &self,
        leading: impl IntoElement,
        title: impl Into<SharedString>,
        subtitle: impl Into<SharedString>,
        trailing: impl IntoElement,
    ) -> Div {
        let subtitle = subtitle.into();
        row()
            .gap(px(12.))
            .items_center()
            .child(leading)
            .child(
                col()
                    .gap(px(2.))
                    .flex_1()
                    .min_w_0()
                    .child(self.label(title).truncate())
                    .when(!subtitle.is_empty(), |s| s.child(self.sub(subtitle).truncate())),
            )
            .child(trailing)
    }

    pub fn empty_state(&self, glyph: &'static str, title: &str, description: &str) -> Div {
        row()
            .gap(px(14.))
            .py(px(14.))
            .child(icon(glyph, 20., self.p.text_faint))
            .child(
                col()
                    .gap(px(2.))
                    .flex_1()
                    .child(self.label(title.to_owned()))
                    .child(self.sub(description.to_owned())),
            )
    }

    pub fn destination(&self) -> Div {
        row()
            .child(icon(FOLDER, 18., self.p.icon))
            .child(
                col()
                    .gap(px(3.))
                    .flex_1()
                    .min_w_0()
                    .child(self.label(self.d.prefs.dir.display().to_string()).truncate())
                    .child(
                        self.sub(
                            self.d
                                .free
                                .map(|n| format!("{} available", bytes(n)))
                                .unwrap_or_else(|| "Checking storage…".into()),
                        ),
                    ),
            )
            .child(self.button("browse", "Browse", "", Action::Destination, false))
    }

    pub fn dialog_title(&self, s: impl Into<SharedString>) -> Div {
        text(s, 20., self.p.text)
            .font_family(tethr::DISPLAY_FONT)
            .line_height(px(26.))
            .font_weight(FontWeight::NORMAL)
    }

    pub fn pairing_dialog(&self, p: &Peer, code: &str) -> Div {
        col()
            .w(px(480.))
            .max_w_full()
            .rounded(px(12.))
            .bg(rgb(self.p.card()))
            .p(px(18.))
            .gap(px(16.))
            .child(
                row()
                    .items_start()
                    .gap(px(12.))
                    .child(self.symbol(SHIELD, self.p.icon, 36.))
                    .child(
                        col()
                            .gap(px(4.))
                            .child(self.dialog_title(format!("Pair with {}?", p.name)))
                            .child(self.sub(format!(
                                "Check that {} shows the same six digits.",
                                p.addr.ip()
                            ))),
                    ),
            )
            .child(
                row().justify_center().child(
                    div()
                        .rounded(px(8.))
                        .bg(rgb(self.p.deep))
                        .px(px(32.))
                        .py(px(16.))
                        .child(
                            text(
                                format!("{}   {}", &code[..3], &code[3..]),
                                40.,
                                self.p.text,
                            )
                            .font_family(tethr::DISPLAY_FONT)
                            .line_height(px(48.))
                            .font_weight(FontWeight(640.)),
                        ),
                ),
            )
            .child(
                row()
                    .justify_end()
                    .gap(px(8.))
                    .child(self.button("reject", "Decline", "", Action::Pair(false), false))
                    .child(self.button("pair", "Codes match", CHECK, Action::Pair(true), true)),
            )
    }
}
