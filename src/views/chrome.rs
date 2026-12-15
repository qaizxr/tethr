use super::{
    format::bytes,
    primitives::{View, col, hint_tooltip, row, txt},
};
use crate::{
    app::{Action, Page},
    art::{CLOSE, DOWNLOAD, GAUGE, HISTORY, HOME, Icon, SETTINGS, glyph, logo_mark},
    link::Offer,
};
use gpui::{Div, FontWeight, WindowControlArea, div, prelude::*, px};
use tethr::components::controls::{self, BadgeVariant, CalloutTone};

impl View<'_, '_> {
    /// Custom 40px OpenCode titlebar with logo, app name, drag strip, and Windows caption buttons.
    pub fn titlebar(&self, maximized: bool) -> Div {
        let p = self.p;
        let brand = div()
            .flex()
            .items_center()
            .h_full()
            .pr(px(12.))
            .window_control_area(WindowControlArea::Drag)
            .child(txt("Tethr", 13., 530., 20., p.text_base).whitespace_nowrap());
        let left = row()
            .h_full()
            .items_center()
            .gap(px(8.))
            .pl(px(12.))
            .child(logo_mark(20.))
            .child(brand);

        controls::title_bar(left, div(), 40., maximized, p)
    }

    #[allow(clippy::too_many_arguments)]
    fn nav_row(
        &self,
        id: &'static str,
        label: &'static str,
        icon: Icon,
        page: Page,
        badge: Option<usize>,
        attention: bool,
        shortcut: &'static str,
    ) -> Div {
        let d = self.d;
        let p = self.p;
        let selected = if d.setup_speed && matches!(d.page, Page::Adapter | Page::Devices) {
            id == "benchmark"
        } else {
            d.page == page
                || (id == "home"
                    && matches!(
                        d.page,
                        Page::Home
                            | Page::Adapter
                            | Page::Devices
                            | Page::Ready
                            | Page::Send
                            | Page::Receive
                    ))
        };
        let mut help = format!("{label} (Ctrl+{shortcut})");
        if let Some(count) = badge.filter(|c| *c > 0) {
            help.push_str(&format!(" · {count} active or queued"));
        } else if attention {
            help.push_str(" · Incoming transfer waiting");
        }

        let icon_box = div()
            .size(px(20.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                glyph(icon, 16., if selected { p.text_base } else { p.text_muted })
                    .group_hover(id, move |s| s.text_color(p.text_base)),
            );

        let item = self
            .click(id, Action::Page(page))
            .debug_selector(move || id.into())
            .group(id)
            .w_full()
            .h(px(32.))
            .rounded(px(6.))
            .overflow_hidden()
            .text_color(if selected { p.text_base } else { p.text_muted })
            .tooltip(hint_tooltip(help));

        let mut item = item
            .justify_start()
            .pl(px(10.))
            .pr(px(8.))
            .gap(px(8.))
            .child(icon_box)
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    // Constant weight in both states: bolder-on-selected
                    // would shift the label (and everything after it).
                    .font_weight(FontWeight(440.))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(label),
            );
        if let Some(count) = badge.filter(|c| *c > 0) {
            item = item.child(
                controls::badge(
                    if count > 9 {
                        "9+".into()
                    } else {
                        count.to_string()
                    },
                    BadgeVariant::Neutral,
                    p,
                )
                .debug_selector(|| "transfers-badge".into()),
            );
        } else if attention {
            item = item.child(
                controls::badge("Incoming", BadgeVariant::Accent, p)
                    .debug_selector(|| "offer-badge".into()),
            );
        } else {
            item = item.child(
                div()
                    .flex_shrink_0()
                    .opacity(0.)
                    .group_hover(id, |s| s.opacity(1.))
                    .child(controls::keybind(&["Ctrl", shortcut], p)),
            );
        }

        item = if selected {
            item.bg(p.pressed)
        } else {
            item.hover(move |s| s.bg(p.hover).text_color(p.text_base))
                .active(move |s| s.bg(p.pressed).text_color(p.text_base))
        };
        div().w_full().child(item)
    }

    pub fn navigation(&self, has_offer: bool) -> Div {
        let badge_count = self.d.transfers.badge_count();
        let mut pane = col()
            .w_full()
            .h_full()
            .overflow_hidden()
            .gap(px(4.))
            .px(px(8.))
            .pt(px(4.))
            .pb(px(10.))
            .bg(self.p.bg_deep);
        for (id, label, icon, page, shortcut) in [
            ("home", "Home", HOME, Page::Home, "1"),
            ("transfers", "Transfers", DOWNLOAD, Page::Transfers, "T"),
            ("benchmark", "Speed test", GAUGE, Page::Speed, "3"),
            ("history", "History", HISTORY, Page::History, "H"),
        ] {
            let badge = (page == Page::Transfers).then_some(badge_count);
            let attention = id == "home" && has_offer;
            pane = pane.child(self.nav_row(id, label, icon, page, badge, attention, shortcut));
        }
        pane.child(div().flex_1()).child(self.nav_row(
            "settings",
            "Settings",
            SETTINGS,
            Page::Settings,
            None,
            false,
            ",",
        ))
    }

    pub fn offer_banner(&self, offer: &Offer) -> Div {
        let count = offer.manifest.items.len();
        controls::callout(
            CalloutTone::Info,
            true,
            None,
            None,
            Some(
                format!(
                    "Incoming transfer from {} · {} {} · {}",
                    offer.peer.name,
                    count,
                    if count == 1 { "item" } else { "items" },
                    bytes(offer.manifest.total()),
                )
                .into(),
            ),
            None,
            Some(
                self.button(
                    "review-offer",
                    "Review",
                    Some(DOWNLOAD),
                    Action::Page(Page::Receive),
                    true,
                )
                .debug_selector(|| "review-offer".into())
                .into_any_element(),
            ),
            self.p,
        )
        .debug_selector(|| "offer-banner".into())
    }

    pub fn message_banner(&self) -> Div {
        let tone = if self.d.message_is_error {
            CalloutTone::Danger
        } else {
            CalloutTone::Info
        };
        div().px(px(24.)).pt(px(12.)).child(
            controls::callout(
                tone,
                false,
                None,
                None,
                Some(self.d.message.clone().into()),
                None,
                Some(
                    self.icon_button("dismiss-banner", CLOSE, Action::Dismiss, "Dismiss")
                        .into_any_element(),
                ),
                self.p,
            )
            .debug_selector(|| "message-banner".into()),
        )
    }
}
