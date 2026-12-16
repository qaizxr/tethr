use crate::{
    app::{Action, Desktop},
    art::{CHECK, DOWNLOAD, FILE, FOLDER, GAUGE, Icon, LOADER, UPLOAD, glyph, glyph_inherited},
};
use gpui::{
    Animation, AnimationExt as _, AnyElement, AnyView, App, Context, Div, ElementId, FontWeight,
    Hsla, SharedString, Stateful, Window, div, linear_color_stop, linear_gradient, prelude::*, px,
};
use gpui_kit::component::{
    ActiveTheme, Sizable, Size, ThemeColor,
    alert::Alert,
    button::{Button, ButtonVariants, Toggle, ToggleGroup},
    spinner::Spinner,
    tag::Tag,
};
use tethr::network::Peer;

pub struct View<'a, 'b> {
    pub d: &'a Desktop,
    pub cx: &'a mut Context<'b, Desktop>,
    pub th: ThemeColor,
    pub inert: bool,
}

pub fn col() -> Div {
    div().flex().flex_col()
}

pub fn row() -> Div {
    div().flex().items_center()
}

pub fn hint_tooltip(label: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let label = label.into();
    move |_, cx| {
        let label = label.clone();
        cx.new(move |_| TooltipView(label)).into()
    }
}

struct TooltipView(SharedString);

impl gpui::Render for TooltipView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = cx.theme().colors;
        div()
            .px(px(10.))
            .py(px(5.))
            .rounded(px(7.))
            .bg(th.popover)
            .border_1()
            .border_color(th.border)
            .text_size(px(11.))
            .line_height(px(14.))
            .text_color(th.popover_foreground)
            .child(self.0.clone())
    }
}

pub fn txt(s: impl Into<SharedString>, size_px: f32, weight: f32, line: f32, color: Hsla) -> Div {
    div()
        .text_size(px(size_px))
        .line_height(px(line))
        .font_weight(FontWeight(weight))
        .text_color(color)
        .child(s.into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BadgeTone {
    Neutral,
    Accent,
    Success,
    Warning,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonKind {
    Primary,
    Neutral,
    Danger,
    Ghost,
}

impl View<'_, '_> {
    pub fn maybe_animate<E: IntoElement + 'static>(
        &self,
        el: E,
        id: impl Into<ElementId>,
        animation: Animation,
        apply: impl Fn(E, f32) -> E + 'static,
    ) -> AnyElement {
        if self.d.prefs.reduce_motion {
            el.into_any_element()
        } else {
            el.with_animation(id, animation, apply).into_any_element()
        }
    }

    pub fn click(&self, id: impl Into<ElementId>, action: Action) -> Stateful<Div> {
        let ring = self.th.ring;
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .focusable()
            .tab_stop(!self.inert)
            .focus_visible(move |s| s.border_1().border_color(ring))
            .on_click(self.cx.listener(move |this, _, w, cx| {
                this.act(action.clone(), w, cx);
            }))
    }

    pub fn page_title(&self, s: impl Into<SharedString>) -> Div {
        txt(s, 24., 620., 32., self.th.foreground)
    }

    pub fn title(&self, s: impl Into<SharedString>) -> Div {
        txt(s, 15., 580., 22., self.th.foreground)
    }

    pub fn label(&self, s: impl Into<SharedString>) -> Div {
        txt(s, 13.5, 550., 20., self.th.foreground)
    }

    pub fn sub(&self, s: impl Into<SharedString>) -> Div {
        txt(s, 13., 440., 20., self.th.muted_foreground)
    }

    pub fn xsmall(&self, s: impl Into<SharedString>, color: Hsla) -> Div {
        txt(s, 12., 450., 18., color)
    }

    pub fn metric(&self, s: impl Into<SharedString>) -> Div {
        txt(s, 18., 620., 24., self.th.foreground)
    }

    pub fn num_sub(&self, s: impl Into<SharedString>) -> Div {
        txt(s, 13., 450., 20., self.th.muted_foreground)
    }

    pub fn mono_addr(&self, s: impl Into<SharedString>) -> Div {
        div()
            .font_family(self.cx.theme().mono_font_family.clone())
            .text_size(px(13.))
            .line_height(px(18.))
            .font_weight(FontWeight(500.))
            .text_color(self.th.foreground)
            .whitespace_nowrap()
            .flex_shrink_0()
            .child(s.into())
    }

    pub fn truncated_path(
        &self,
        id: impl Into<ElementId>,
        path: impl Into<SharedString>,
        subtle: bool,
    ) -> Stateful<Div> {
        let path = path.into();
        let tip = path.clone();
        let el = if subtle {
            self.xsmall(path, self.th.muted_foreground)
        } else {
            self.label(path)
        };
        el.id(id).min_w_0().truncate().tooltip(hint_tooltip(tip))
    }

    pub fn panel(&self) -> Div {
        // `muted` is neutral-800; at low alpha over the near-black content
        // gradient the card fill and border nearly vanished into the
        // background. Keep enough alpha for cards to read as a layer.
        col()
            .bg(self.th.muted.opacity(0.55))
            .border_1()
            .border_color(self.th.border)
            .rounded(px(12.))
    }

    pub fn card(&self) -> Div {
        self.panel().p(px(18.)).gap(px(14.))
    }

    pub fn prompt_card(&self, icon: Icon, title: &'static str) -> Div {
        self.card()
            .items_center()
            .py(px(44.))
            .bg(linear_gradient(
                180.,
                linear_color_stop(self.th.muted.opacity(0.35), 0.),
                linear_color_stop(self.th.background, 1.),
            ))
            .child(self.symbol(icon))
            .child(self.label(title).text_center())
    }

    pub fn symbol(&self, icon: Icon) -> Div {
        div()
            .size(px(38.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(self.th.muted.opacity(0.55))
            .rounded(px(10.))
            .child(glyph(icon, 18., self.th.foreground))
    }

    pub fn divider(&self) -> Div {
        div()
            .w_full()
            .h(px(1.))
            .flex_shrink_0()
            .bg(self.th.border.opacity(0.55))
    }

    /// Divider inset by `inset` on both sides, for rows that carry their
    /// own horizontal padding: a full-bleed divider in an unpadded card
    /// runs into the card border at a hard right angle.
    pub fn inset_divider(&self, inset: f32) -> Div {
        div().px(px(inset)).child(self.divider())
    }

    pub fn warning(&self, id: impl Into<ElementId>, message: impl Into<SharedString>) -> Div {
        div().child(Alert::warning(id, message.into()))
    }

    pub fn loader(&self, _id: impl Into<ElementId>, size_px: f32) -> AnyElement {
        if self.d.prefs.reduce_motion {
            glyph(LOADER, size_px, self.th.muted_foreground).into_any_element()
        } else {
            Spinner::new()
                .with_size(Size::Size(px(size_px)))
                .color(self.th.muted_foreground)
                .into_any_element()
        }
    }

    pub fn busy(&self, id: impl Into<ElementId>, status: impl Into<SharedString>) -> Div {
        row()
            .gap(px(8.))
            .child(self.loader(id, 16.))
            .child(self.label(status))
    }

    pub fn section(&self, name: impl Into<SharedString>) -> Div {
        txt(name, 12., 580., 18., self.th.muted_foreground)
    }

    pub fn button(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        icon: Option<Icon>,
        action: Action,
        primary: bool,
    ) -> Stateful<Div> {
        self.button_styled(
            id,
            label,
            icon,
            action,
            if primary {
                ButtonKind::Primary
            } else {
                ButtonKind::Neutral
            },
        )
    }

    pub fn danger_button(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        icon: Option<Icon>,
        action: Action,
    ) -> Stateful<Div> {
        self.button_styled(id, label, icon, action, ButtonKind::Danger)
    }

    pub fn link(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        icon: Option<Icon>,
        action: Action,
    ) -> Stateful<Div> {
        self.button_styled(id, label, icon, action, ButtonKind::Ghost)
    }

    /// Kit Button mounted in a transparent layout wrapper. The wrapper owns
    /// no paint, hitbox or focus of its own: all interaction is the Kit
    /// Button's, and the wrapper only preserves the ids/selectors callers
    /// attach for layout and tests.
    fn button_styled(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        icon: Option<Icon>,
        action: Action,
        kind: ButtonKind,
    ) -> Stateful<Div> {
        let id: ElementId = id.into();
        let label = label.into();
        let mut btn = Button::new(id.clone());
        btn = match kind {
            ButtonKind::Primary => btn.primary(),
            ButtonKind::Neutral => btn.secondary(),
            ButtonKind::Danger => btn.danger(),
            // Ghost, not Kit's `link()` variant: underlined text links
            // read as web links and clash with the app chrome.
            ButtonKind::Ghost => btn.ghost(),
        };
        if let Some(icon) = icon {
            btn = btn.icon(icon);
        }
        if !label.is_empty() {
            btn = btn.label(label);
        }
        let btn = btn
            .tab_index(if self.inert { -1 } else { 0 })
            .on_click(self.cx.listener(move |this, _, w, cx| {
                this.act(action.clone(), w, cx);
            }));
        div()
            .id(id)
            .flex()
            .items_center()
            .flex_shrink_0()
            .child(btn)
    }

    pub fn icon_button(
        &self,
        id: impl Into<ElementId>,
        icon: Icon,
        action: Action,
        help: impl Into<SharedString>,
    ) -> Stateful<Div> {
        let id: ElementId = id.into();
        let btn = Button::new(id.clone())
            .ghost()
            .icon(icon)
            .tooltip(help.into())
            .with_size(Size::Small)
            .tab_index(if self.inert { -1 } else { 0 })
            .on_click(self.cx.listener(move |this, _, w, cx| {
                this.act(action.clone(), w, cx);
            }));
        div()
            .id(id)
            .flex()
            .items_center()
            .flex_shrink_0()
            .child(btn)
    }

    pub fn badge(&self, label: impl Into<SharedString>, tone: BadgeTone) -> Tag {
        let tag = match tone {
            BadgeTone::Neutral => Tag::secondary(),
            BadgeTone::Accent => Tag::primary(),
            BadgeTone::Success => Tag::success(),
            BadgeTone::Warning => Tag::warning(),
        };
        tag.with_size(Size::Small).child(label.into())
    }

    /// Page tabs sitting directly on the page; only the active tab gets a
    /// surface. Painted from Kit theme tokens.
    pub fn page_tabs(
        &self,
        key: &'static str,
        options: impl IntoIterator<Item = (&'static str, Option<Icon>, bool, Action)>,
    ) -> Div {
        let th = self.th;
        let mut bar = row().flex_wrap().gap(px(6.));
        for (title, icon, active, action) in options {
            let tab_id = format!("{key}-{title}");
            let selector = tab_id.clone();
            let ink = if active {
                th.foreground
            } else {
                th.muted_foreground
            };
            let mut tab = div()
                .id(gpui::SharedString::from(tab_id.clone()))
                .group(tab_id.clone())
                .debug_selector(move || selector.clone())
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .h(px(if icon.is_some() { 30. } else { 28. }))
                .px(px(12.))
                .gap(px(6.))
                .rounded(px(8.))
                .cursor_pointer()
                .focusable()
                .tab_stop(!self.inert)
                .focus_visible(move |s| s.border_1().border_color(th.ring))
                .text_size(px(13.))
                .line_height(px(16.))
                // Constant weight: bolding the active tab shifts layout.
                .font_weight(FontWeight(460.))
                .text_color(ink)
                .whitespace_nowrap()
                .on_click(self.cx.listener(move |this, _, w, cx| {
                    this.act(action.clone(), w, cx);
                }));
            if let Some(icon) = icon {
                tab = tab.child(
                    div()
                        .text_color(ink)
                        .group_hover(tab_id.clone(), move |s| s.text_color(th.foreground))
                        .child(glyph_inherited(icon, 15.)),
                );
            }
            tab = tab.child(title);
            tab = if active {
                tab.bg(th.muted.opacity(0.55))
            } else {
                tab.hover(move |s| s.bg(th.accent.opacity(0.55)).text_color(th.foreground))
                    .active(move |s| s.bg(th.accent.opacity(0.8)))
            };
            bar = bar.child(tab);
        }
        bar
    }

    pub fn segmented(
        &self,
        key: impl Into<SharedString>,
        options: Vec<(String, bool, Action)>,
        _fit: bool,
    ) -> Div {
        let key: SharedString = key.into();
        let actions: Vec<Action> = options.iter().map(|o| o.2.clone()).collect();
        let toggles = options
            .into_iter()
            .enumerate()
            .map(|(i, (label, selected, _))| {
                Toggle::new((key.clone(), i)).label(label).checked(selected)
            });
        let group = ToggleGroup::new(key.clone())
            .segmented()
            .single()
            .children(toggles)
            .on_click(self.cx.listener(move |this, states: &Vec<bool>, w, cx| {
                if let Some(i) = states.iter().position(|s| *s) {
                    this.act(actions[i].clone(), w, cx);
                }
            }));
        div().child(group)
    }

    pub fn policy_picker(
        &self,
        key: impl Into<SharedString>,
        choice: tethr::transfer::Conflict,
        make_action: impl Fn(tethr::transfer::Conflict) -> Action,
    ) -> Div {
        use tethr::transfer::Conflict;
        let policies = [Conflict::KeepBoth, Conflict::Skip, Conflict::Replace];
        let options = policies
            .into_iter()
            .map(|pol| {
                (
                    super::format::policy(pol).to_owned(),
                    pol == choice,
                    make_action(pol),
                )
            })
            .collect();
        self.segmented(key, options, true)
    }

    pub fn media_row(
        &self,
        leading: impl IntoElement,
        title: impl Into<SharedString>,
        subtitle: impl Into<SharedString>,
        trailing: impl IntoElement,
    ) -> Div {
        let title = title.into();
        let subtitle = subtitle.into();
        row()
            .w_full()
            .gap(px(12.))
            .child(leading)
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(self.label(title).truncate())
                    .child(self.sub(subtitle).truncate()),
            )
            .child(div().flex_shrink_0().child(trailing))
    }

    pub fn status_pill(&self, complete: bool) -> Div {
        div().child(if complete {
            self.badge("Complete", BadgeTone::Success)
        } else {
            self.badge("Interrupted", BadgeTone::Warning)
        })
    }

    pub fn empty_state(&self, icon: Icon, title: &str, description: &str) -> Div {
        col()
            .w_full()
            .py(px(72.))
            .items_center()
            .justify_center()
            .gap(px(10.))
            .child(
                div()
                    .size(px(56.))
                    .rounded(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(self.th.primary.opacity(0.14))
                    .child(glyph(icon, 24., self.th.primary)),
            )
            .child(self.title(title.to_owned()).text_center())
            .child(self.sub(description.to_owned()).text_center())
    }

    pub fn destination(&self) -> Div {
        let dir_str = self.d.prefs.dir.display().to_string();
        row()
            .w_full()
            .gap(px(14.))
            .child(self.symbol(FOLDER))
            .child(
                col()
                    .gap(px(2.))
                    .flex_1()
                    .min_w_0()
                    .child(self.truncated_path("dest-path", dir_str, false))
                    .child(self.sub(match self.d.free {
                        Some(free) => format!("{} available", super::format::bytes(free)),
                        None => "Checking storage…".into(),
                    })),
            )
            .child(self.button("browse-dest", "Change", None, Action::Destination, false))
    }

    fn dialog_frame(
        &self,
        id: &'static str,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
        body: Option<AnyElement>,
        footer: Div,
    ) -> Div {
        let mut card = col()
            .debug_selector(move || id.into())
            .w(px(420.))
            .max_w(px(460.))
            .p(px(24.))
            .gap(px(16.))
            .bg(self.th.popover)
            .border_1()
            .border_color(self.th.border)
            .rounded(px(16.))
            .child(
                col()
                    .gap(px(6.))
                    .child(txt(title, 17., 620., 24., self.th.foreground))
                    .child(self.sub(description)),
            );
        if let Some(body) = body {
            card = card.child(body);
        }
        card.child(footer)
    }

    pub fn pairing_dialog(&self, peer: &Peer, code: &str) -> Div {
        let mut digits = row().justify_center().gap(px(6.)).py(px(8.));
        for (i, digit) in code.chars().enumerate() {
            if i == 3 {
                digits = digits.child(div().w(px(8.)));
            }
            digits = digits.child(
                div()
                    .w(px(42.))
                    .h(px(52.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(self.th.muted.opacity(0.55))
                    .rounded(px(10.))
                    .font_family(self.cx.theme().mono_font_family.clone())
                    .text_size(px(24.))
                    .line_height(px(28.))
                    .font_weight(FontWeight(620.))
                    .text_color(self.th.foreground)
                    .child(digit.to_string()),
            );
        }
        let footer = row()
            .justify_end()
            .gap(px(8.))
            .child(
                self.button("pair-decline", "Cancel", None, Action::Pair(false), false)
                    .debug_selector(|| "pair-decline".into()),
            )
            .child(
                self.button(
                    "pair-accept",
                    "Codes match",
                    Some(CHECK),
                    Action::Pair(true),
                    true,
                )
                .debug_selector(|| "pair-accept".into()),
            );
        self.dialog_frame(
            "pairing-dialog",
            format!("Connect to {}?", peer.name),
            "Check that these six digits match the code on the other laptop.",
            Some(digits.into_any_element()),
            footer,
        )
    }

    pub fn confirm_discard_dialog(&self) -> Div {
        let footer = row()
            .justify_end()
            .gap(px(8.))
            .child(
                self.button(
                    "cancel-discard",
                    "Cancel",
                    None,
                    Action::CancelDiscard,
                    false,
                )
                .debug_selector(|| "cancel-discard".into()),
            )
            .child(self.danger_button("confirm-discard", "Clear", None, Action::ConfirmDiscard));
        self.dialog_frame(
            "discard-dialog",
            "Clear leftover files?",
            format!(
                "Remove unfinished Tethr files in {}? Cancelled transfers will start over if retried.",
                self.d.prefs.dir.display()
            ),
            None,
            footer,
        )
    }

    pub fn clear_history_dialog(&self) -> Div {
        let footer = row()
            .debug_selector(|| "clear-confirmation".into())
            .justify_end()
            .gap(px(8.))
            .child(
                self.button("cancel-clear", "Cancel", None, Action::Dismiss, false)
                    .debug_selector(|| "cancel-clear".into()),
            )
            .child(
                self.danger_button("confirm-clear", "Clear history", None, Action::ClearHistory)
                    .debug_selector(|| "confirm-clear".into()),
            );
        self.dialog_frame(
            "clear-history-dialog",
            "Clear past transfers?",
            "This removes all past transfer records. Your saved files and active transfers stay in place.",
            None,
            footer,
        )
    }

    pub fn graph(&self, history: &[f64]) -> Div {
        let window = &history[history.len().saturating_sub(64)..];
        let peak = window
            .iter()
            .copied()
            .filter(|v| v.is_finite() && *v > 0.)
            .fold(1f64, f64::max);
        let bar_h = 76f32;
        let mut row_el = div()
            .flex()
            .items_end()
            .h(px(84.))
            .gap(px(3.))
            .w_full()
            .px(px(4.))
            .py(px(4.))
            .rounded(px(8.))
            .bg(self.th.muted.opacity(0.4));
        for n in (0..window.len().max(24)).rev() {
            let sample = window.iter().rev().nth(n).copied().unwrap_or(0.);
            let ratio = if sample.is_finite() && sample > 0. {
                (sample / peak).clamp(0., 1.)
            } else {
                0.
            };
            row_el = row_el.child(
                div()
                    .flex_1()
                    .h(px((2. + bar_h * ratio as f32).min(bar_h)))
                    .rounded(px(2.))
                    .bg(self.th.chart_1)
                    .opacity(if ratio > 0. { 0.9 } else { 0.18 }),
            );
        }
        row_el
    }
}

pub fn transfer_icon(kind: crate::prefs::JobKind) -> Icon {
    match kind {
        crate::prefs::JobKind::SpeedTest => GAUGE,
        crate::prefs::JobKind::Receive => DOWNLOAD,
        crate::prefs::JobKind::Send => UPLOAD,
    }
}

pub fn item_icon(dir: bool) -> Icon {
    if dir { FOLDER } else { FILE }
}
