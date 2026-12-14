use super::{
    format::bytes,
    primitives::{Ui, txt},
};
use crate::{
    app::{Action, Desktop, Page, SIDEBAR_COLLAPSED_WIDTH, SIDEBAR_EXPANDED_WIDTH},
    art::{DOWNLOAD, GAUGE, HISTORY, HOME, PANEL_LEFT, SETTINGS, glyph},
    link::Offer,
};
use rune::{ChromeInsets, El, Icon, Tx, col, el, row};

impl Ui<'_> {
    /// Custom title bar band built with `rune_kit::WindowTitlebar`: sidebar toggle + app name.
    /// Rune draws the Windows caption buttons over the trailing inset.
    pub fn titlebar(&self, expanded: bool, insets: ChromeInsets, width: f32) -> El {
        let mut bar = rune_kit::shell::WindowTitlebar::from_insets(insets)
            .key("titlebar")
            .height(insets.height.max(40.0))
            .fill(self.k.c.bg_deep)
            .gap(8.0);
        if width >= crate::app::SIDEBAR_AUTO_COLLAPSE_WIDTH {
            // Regular IconButton is 24px wide with a 16px icon (4px inset), so 16px leading
            // padding places the toggle glyph at x = 20px — matching sidebar icons below
            // (8px rail padding + 10px row padding + 2px inside the 20px icon box).
            bar = bar.leading_padding(16.0).leading(
                rune_kit::IconButton::new(PANEL_LEFT)
                    .variant(rune_kit::IconButtonVariant::Ghost)
                    .help(if expanded {
                        "Collapse sidebar (Ctrl+B)"
                    } else {
                        "Expand sidebar (Ctrl+B)"
                    })
                    .on_press(|s: &mut Desktop, tx: &mut Tx| s.act(Action::ToggleSidebar, tx))
                    .build(self.k)
                    .key("toggle-sidebar"),
            );
        } else {
            bar = bar.leading_padding(18.0);
        }
        bar.leading(txt("Tethr", self.k.ty.ui_medium, self.k.c.text_base))
            .build(self.k)
    }

    #[allow(clippy::too_many_arguments)]
    fn nav_row(
        &self,
        id: &'static str,
        label: &'static str,
        icon: &'static Icon,
        page: Page,
        expanded: bool,
        badge: Option<usize>,
        attention: bool,
        shortcut: &'static str,
    ) -> El {
        let selected = if self.s.setup_speed && matches!(self.s.page, Page::Adapter | Page::Devices)
        {
            id == "benchmark"
        } else {
            self.s.page == page
                || (id == "home"
                    && matches!(
                        self.s.page,
                        Page::Home
                            | Page::Adapter
                            | Page::Devices
                            | Page::Ready
                            | Page::Send
                            | Page::Receive
                    ))
        };
        let k = self.k;
        let mut help = format!("{label} (Ctrl+{shortcut})");
        if let Some(count) = badge.filter(|c| *c > 0) {
            help.push_str(&format!(" · {count} active or queued"));
        } else if attention {
            help.push_str(" · Incoming transfer waiting");
        }

        let icon_el = if selected {
            glyph(icon, 16.0, k.c.icon_base)
        } else {
            glyph(icon, 16.0, k.c.icon_muted).group_color(k.c.icon_base)
        };
        let mut icon_box = el()
            .size(20.0, 20.0)
            .center()
            .a11y_hidden()
            .child(icon_el);
        if !expanded {
            if badge.is_some_and(|c| c > 0) {
                icon_box = icon_box.child(
                    el().key("transfers-badge")
                        .size(6.0, 6.0)
                        .radius(3.0)
                        .fill(k.c.icon_accent)
                        .pin(None, Some(0.0), Some(0.0), None),
                );
            } else if attention {
                icon_box = icon_box.child(
                    el().key("offer-badge")
                        .size(6.0, 6.0)
                        .radius(3.0)
                        .fill(k.c.icon_accent)
                        .pin(None, Some(0.0), Some(0.0), None),
                );
            }
        }

        let mut item = row()
            .key(id)
            .role("button")
            .label(label)
            .w_full()
            .h(32.0)
            .center_y()
            .radius(k.radius.md)
            .motion(k.motion.control)
            .hover_group()
            .focusable(true)
            .focus_selected(selected)
            .press_on_return()
            .help(help)
            .on_press(move |s: &mut Desktop, tx: &mut Tx| s.act(Action::Page(page), tx));

        if expanded {
            item = item.pl(10.0).pr(8.0).gap(8.0).child(icon_box).child(
                if selected {
                    txt(label, k.ty.ui_medium.lh(16.0), k.c.text_base)
                } else {
                    txt(label, k.ty.ui_compact, k.c.text_muted).group_color(k.c.text_base)
                }
                .key(format!("{id}-label"))
                .grow(1.0)
                .shrink()
                .truncate()
                .a11y_hidden(),
            );
            if let Some(count) = badge.filter(|c| *c > 0) {
                item = item.child(
                    rune_kit::Badge::new(if count > 9 {
                        "9+".into()
                    } else {
                        count.to_string()
                    })
                    .variant(rune_kit::BadgeVariant::Neutral)
                    .build(k)
                    .key("transfers-badge"),
                );
            } else if attention {
                item = item.child(
                    rune_kit::Badge::new("Incoming")
                        .variant(rune_kit::BadgeVariant::Accent)
                        .build(k)
                        .key("offer-badge"),
                );
            } else {
                item = item.child(
                    rune_kit::Keybind::new(&["Ctrl", shortcut])
                        .keep_case()
                        .build(k)
                        .a11y_hidden()
                        .group_opacity(0.0, 1.0),
                );
            }
        } else {
            item = item.justify_center().child(icon_box);
        }

        item = k.interactive(item);
        if selected {
            item = item.fill(k.c.pressed);
        }
        k.focus_ring(item, 2.0, 0.0)
    }

    pub fn navigation(&self, expanded: bool, has_offer: bool) -> El {
        let width = if expanded {
            SIDEBAR_EXPANDED_WIDTH
        } else {
            SIDEBAR_COLLAPSED_WIDTH
        };
        let home_target = if has_offer {
            Page::Receive
        } else if !self.s.link.peers().is_empty() {
            Page::Ready
        } else {
            Page::Home
        };
        let badge_count = self.s.transfers.badge_count();
        let mut pane = col()
            .key("navigation")
            .clip_soft(0.0)
            .w(width)
            .h_full()
            .gap(4.0)
            .px(8.0)
            .pt(4.0)
            .pb(10.0);
        for (id, label, icon, page, shortcut) in [
            ("home", "Home", &HOME, home_target, "1"),
            ("transfers", "Transfers", &DOWNLOAD, Page::Transfers, "T"),
            ("benchmark", "Speed test", GAUGE, Page::Speed, "3"),
            ("history", "History", HISTORY, Page::History, "H"),
        ] {
            let badge = (page == Page::Transfers).then_some(badge_count);
            let attention = id == "home" && has_offer;
            pane = pane.child(self.nav_row(
                id, label, icon, page, expanded, badge, attention, shortcut,
            ));
        }
        pane = pane.child(el().grow(1.0));
        pane.child(self.nav_row(
            "settings",
            "Settings",
            SETTINGS,
            Page::Settings,
            expanded,
            None,
            false,
            ",",
        ))
    }

    pub fn offer_banner(&self, offer: &Offer) -> El {
        let count = offer.manifest.items.len();
        rune_kit::Callout::info()
            .banner()
            .description(format!(
                "Incoming transfer from {} · {} {} · {}",
                offer.peer.name,
                count,
                if count == 1 { "item" } else { "items" },
                bytes(offer.manifest.total()),
            ))
            .trailing(
                self.button("Review", Some(&DOWNLOAD), Action::Page(Page::Receive), true)
                    .key("review-offer"),
            )
            .build(self.k)
            .key("offer-banner")
    }

    pub fn message_banner(&self) -> El {
        rune_kit::Callout::info()
            .description(self.s.message.clone())
            .on_close_tx(|s: &mut Desktop, tx| s.act(Action::Dismiss, tx))
            .build(self.k)
            .key("message-banner")
            .mx(24.0)
            .mt(12.0)
    }
}
