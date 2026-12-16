use super::{
    format::bytes,
    primitives::{BadgeTone, View, col, row, txt},
};
use crate::{
    app::{Action, Page},
    art::{
        DOWNLOAD, GAUGE, HISTORY, Icon, LAN, PLUG, SETTINGS, WIFI, glyph, glyph_inherited,
        logo_mark,
    },
    link::Offer,
};
use gpui::{Div, FontWeight, WindowControlArea, div, prelude::*, px, rgb};
use gpui_kit::component::alert::Alert;

impl View<'_, '_> {
    /// 40px title bar with logo, app name, drag strip, and Windows caption buttons.
    /// Painted with the Kit title-bar theme tokens; the caption glyphs are the
    /// native Windows controls and stay hand-laid-out.
    pub fn titlebar(&self, maximized: bool) -> Div {
        let th = self.th;
        let brand = div()
            .flex()
            .items_center()
            .h_full()
            .gap(px(8.))
            .pr(px(12.))
            .window_control_area(WindowControlArea::Drag)
            .child(txt("Tethr", 13., 650., 20., th.foreground).whitespace_nowrap());
        let left = row()
            .h_full()
            .items_center()
            .gap(px(8.))
            .pl(px(14.))
            .child(logo_mark(18.))
            .child(brand);

        let mut bar = div()
            .flex()
            .items_center()
            .h(px(40.))
            .flex_shrink_0()
            // Kit's `title_bar` token (#171717) is lighter than the
            // `sidebar` surface (#0a0a0a) below it, which showed as a
            // mismatched band across the top of the nav pane. Paint the
            // bar with the sidebar color so the left column is continuous.
            .bg(th.sidebar)
            .text_color(th.foreground)
            .child(left)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            );
        #[cfg(windows)]
        {
            use gpui::WindowControlArea as Area;
            let caption_fg = th.foreground;
            let max_glyph = if maximized { "\u{E923}" } else { "\u{E922}" };
            for (i, (selector, glyph_text, area)) in [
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
                                .child(glyph_text),
                        ),
                );
            }
        }
        bar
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
    ) -> Div {
        let d = self.d;
        let th = self.th;
        let connection = page.kind();
        let link_active = connection.is_some_and(|kind| {
            d.link
                .active_adapter()
                .is_some_and(|active| active.kind == kind)
        });
        // The inbox review sits on top of the active connection, so keep that
        // sidebar entry highlighted while reviewing an incoming offer.
        let selected = d.page == page || (d.page == Page::Inbox && link_active);
        // No hover tooltip on nav rows: the label is always visible, and
        // the tooltip box covered neighbouring rows' labels on hover.
        // Active/ready/offer state is already shown by the pill, the
        // accent bar and the badge.

        let icon_box = div()
            .size(px(20.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .text_color(if selected {
                th.foreground
            } else {
                th.muted_foreground
            })
            .group_hover(id, move |s| s.text_color(th.foreground))
            .child(glyph_inherited(icon, 18.));

        let item = self
            .click(id, Action::Page(page))
            .debug_selector(move || id.into())
            .group(id)
            .w_full()
            .h(px(36.))
            .rounded(px(10.))
            .overflow_hidden()
            .text_color(if selected {
                th.foreground
            } else {
                th.muted_foreground
            });

        // Windows-style selection: neutral pill plus a small accent bar.
        // The bar is an in-flow child (always present, transparent when
        // unselected) rather than absolutely positioned: at the pill's
        // very edge its 10px corner radius curves away above and below
        // the bar, leaving it looking detached from the pill. In flow,
        // after the row's left padding, it always sits on the pill.
        let indicator = div()
            .w(px(3.))
            .h(px(16.))
            .flex_shrink_0()
            .rounded_full()
            .bg(th.primary)
            .opacity(if selected { 1. } else { 0. });

        let mut item = item
            .justify_start()
            .pl(px(6.))
            .pr(px(8.))
            .gap(px(10.))
            .when(selected, |s| s.bg(th.muted.opacity(0.55)))
            .child(indicator)
            .child(icon_box)
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    // Constant weight for every row: the active row is marked by
                    // the pill and accent bar, not by heavier text.
                    .font_weight(FontWeight(460.))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(label),
            );
        if let Some(count) = badge.filter(|c| *c > 0) {
            let count_label: gpui::SharedString = if count > 9 {
                "9+".into()
            } else {
                count.to_string().into()
            };
            item = item.child(
                div()
                    .debug_selector(|| "transfers-badge".into())
                    .child(self.badge(count_label, BadgeTone::Neutral)),
            );
        } else if attention {
            item = item.child(self.badge("Incoming", BadgeTone::Accent));
        }

        if !selected {
            item = item
                .hover(move |s| s.bg(th.accent.opacity(0.55)).text_color(th.foreground))
                .active(move |s| s.bg(th.accent.opacity(0.8)).text_color(th.foreground));
        }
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
            .pt(px(8.))
            .pb(px(10.))
            .bg(self.th.sidebar);
        let offer_on = |page: Page| {
            has_offer
                && self
                    .d
                    .link
                    .active_adapter()
                    .is_some_and(|a| Page::for_kind(a.kind) == page)
        };
        pane = pane
            .child(self.nav_row(
                "connection-wifi",
                "Wi-Fi",
                WIFI,
                Page::Wifi,
                None,
                offer_on(Page::Wifi),
            ))
            .child(self.nav_row(
                "connection-ethernet",
                "Ethernet",
                LAN,
                Page::Ethernet,
                None,
                offer_on(Page::Ethernet),
            ))
            .child(self.nav_row(
                "connection-usb",
                "Thunderbolt",
                PLUG,
                Page::Usb,
                None,
                offer_on(Page::Usb),
            ))
            .child(self.nav_row(
                "transfers",
                "Transfers",
                DOWNLOAD,
                Page::Transfers,
                Some(badge_count),
                false,
            ))
            .child(self.nav_row("history", "History", HISTORY, Page::History, None, false));
        pane = pane.child(self.nav_row("benchmark", "Speed test", GAUGE, Page::Speed, None, false));
        pane.child(div().flex_1()).child(self.nav_row(
            "settings",
            "Settings",
            SETTINGS,
            Page::Settings,
            None,
            false,
        ))
    }

    pub fn offer_banner(&self, offer: &Offer) -> Div {
        let count = offer.manifest.items.len();
        let th = self.th;
        div()
            .px(px(28.))
            .pt(px(16.))
            .child(
                self.panel().p(px(14.)).child(
                    row()
                        .w_full()
                        .gap(px(12.))
                        .child(
                            div()
                                .size(px(38.))
                                .rounded(px(10.))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(th.primary.opacity(0.14))
                                .child(glyph(DOWNLOAD, 19., th.primary)),
                        )
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.))
                                .child(txt(
                                    format!(
                                        "{} wants to send {} {} ({})",
                                        offer.peer.name,
                                        count,
                                        if count == 1 { "item" } else { "items" },
                                        bytes(offer.manifest.total()),
                                    ),
                                    13.5,
                                    560.,
                                    20.,
                                    th.foreground,
                                ))
                                .child(txt(
                                    "Incoming files are waiting for your review.",
                                    12.,
                                    440.,
                                    18.,
                                    th.muted_foreground,
                                )),
                        )
                        .child(
                            self.button(
                                "review-offer",
                                "Review",
                                Some(DOWNLOAD),
                                Action::Page(Page::Inbox),
                                true,
                            )
                            .debug_selector(|| "review-offer".into()),
                        ),
                ),
            )
            .debug_selector(|| "offer-banner".into())
    }

    pub fn message_banner(&self) -> Div {
        let alert = if self.d.message_is_error {
            Alert::error("message-banner-alert", self.d.message.clone())
        } else {
            Alert::info("message-banner-alert", self.d.message.clone())
        };
        div().px(px(28.)).pt(px(16.)).child(
            div().debug_selector(|| "message-banner".into()).child(
                alert.on_close(
                    self.cx
                        .listener(|this, _, w, cx| this.act(Action::Dismiss, w, cx)),
                ),
            ),
        )
    }
}
