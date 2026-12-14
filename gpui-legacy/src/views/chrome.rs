use super::primitives::{View, col, hint_tooltip, row, text};
use crate::{
    app::{Action, Page},
    art::{CLOSE, DOWNLOAD, GAUGE, HISTORY, HOME, INFO, PANEL_LEFT, SETTINGS, icon},
};
use gpui::{Div, FontWeight, div, prelude::*, px, rgb};
use tethr::components::surfaces;

impl View<'_, '_> {
    pub fn titlebar(&self, expanded: bool) -> Div {
        let hover = self.p.hover_fill();
        let pressed = self.p.pressed_fill();
        let tip = if expanded {
            "Collapse sidebar"
        } else {
            "Expand sidebar"
        };
        let toggle = self
            .click("toggle-sidebar", Action::ToggleSidebar)
            .debug_selector(|| "toggle-sidebar".into())
            .ml(px(10.))
            .size(px(28.))
            .rounded(px(6.))
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(pressed))
            .child(icon(PANEL_LEFT, 16., self.p.text_muted))
            .tooltip(hint_tooltip(tip));

        // App name, not the logo.
        let brand = div()
            .flex()
            .items_center()
            .h_full()
            .pl(px(10.))
            .pr(px(12.))
            .child(
                text("Tethr", 13., self.p.text)
                    .font_weight(FontWeight(600.))
                    .whitespace_nowrap(),
            );
        #[cfg(windows)]
        let brand = brand.window_control_area(gpui::WindowControlArea::Drag);

        let left = row().gap_0().h_full().child(toggle).child(brand);

        surfaces::title_bar(left, div(), 38., self.p)
    }

    pub fn navigation(&self, show_labels: bool) -> Div {
        let d = self.d;
        let mut pane = col()
            .w_full()
            .h_full()
            .overflow_hidden()
            .gap(px(4.))
            .px(px(8.))
            .pb(px(10.))
            .bg(rgb(self.p.deep));
        let home_target = if !d.link.peers().is_empty() {
            Page::Ready
        } else {
            Page::Home
        };
        let badge_count = d.transfers.badge_count();
        for (id, label, glyph, page) in [
            ("home", "Home", HOME, home_target),
            ("transfers", "Transfers", DOWNLOAD, Page::Transfers),
            ("benchmark", "Speed test", GAUGE, Page::Speed),
            ("history", "History", HISTORY, Page::History),
        ] {
            let selected = d.page == page
                || (id == "home"
                    && matches!(
                        d.page,
                        Page::Home
                            | Page::Adapter
                            | Page::Devices
                            | Page::Ready
                            | Page::Send
                            | Page::Receive
                    ));
            let count = if page == Page::Transfers {
                badge_count
            } else {
                0
            };
            let tip = match page {
                Page::Transfers => format!("Transfers (Ctrl+T) · {count} active or queued"),
                Page::History => "History (Ctrl+H)".to_owned(),
                Page::Speed => "Speed test (Ctrl+3)".to_owned(),
                _ => "Home (Ctrl+1)".to_owned(),
            };
            let hover = self.p.hover_fill();
            let pressed = self.p.pressed_fill();
            let fg = self.p.text;
            pane = pane.child(
                self.click(id, Action::Page(page))
                    .debug_selector(move || id.into())
                    .relative()
                    .w_full()
                    .h(px(36.))
                    .overflow_hidden()
                    .items_center()
                    .justify_start()
                    .pl(px(11.))
                    .pr(px(10.))
                    .gap(px(10.))
                    .rounded(px(8.))
                    .when(selected, move |s| s.bg(rgb(self.p.seg_active())))
                    .when(!selected, move |s| {
                        s.hover(move |s| s.bg(hover).text_color(rgb(fg)))
                    })
                    .active(move |s| s.bg(pressed))
                    .child(
                        div()
                            .size(px(18.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .child(icon(
                                glyph,
                                16.,
                                if selected {
                                    self.p.text
                                } else {
                                    self.p.text_muted
                                },
                            )),
                    )
                    .when(show_labels, |s| {
                        s.child(
                            text(
                                label,
                                13.,
                                if selected {
                                    self.p.text
                                } else {
                                    self.p.text_muted
                                },
                            )
                            .whitespace_nowrap()
                            .line_height(px(18.))
                            .font_weight(if selected {
                                FontWeight(530.)
                            } else {
                                FontWeight(440.)
                            })
                            .flex_1(),
                        )
                    })
                    .when(count > 0, |s| {
                        s.child(
                            div()
                                .debug_selector(|| "transfers-badge".into())
                                .when(!show_labels, |s| s.absolute().top(px(2.)).right(px(2.)))
                                .h(px(18.))
                                .min_w(px(18.))
                                .px(px(5.))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(rgb(self.p.accent))
                                .child(text(
                                    if count > 9 {
                                        "9+".to_owned()
                                    } else {
                                        count.to_string()
                                    },
                                    11.,
                                    if self.p.light { 0xffffff } else { 0x0a0a0a },
                                ))
                                .font_weight(FontWeight(600.)),
                        )
                    })
                    .tooltip(hint_tooltip(tip)),
            );
        }
        let settings_selected = d.page == Page::Settings;
        let hover = self.p.hover_fill();
        let pressed = self.p.pressed_fill();
        let fg = self.p.text;
        let settings_item = self
            .click("settings", Action::Page(Page::Settings))
            .debug_selector(|| "settings".into())
            .w_full()
            .h(px(36.))
            .overflow_hidden()
            .items_center()
            .justify_start()
            .pl(px(11.))
            .pr(px(10.))
            .gap(px(10.))
            .rounded(px(8.))
            .when(settings_selected, move |s| s.bg(rgb(self.p.seg_active())))
            .when(!settings_selected, move |s| {
                s.hover(move |s| s.bg(hover).text_color(rgb(fg)))
            })
            .active(move |s| s.bg(pressed))
            .child(
                div()
                    .size(px(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .child(icon(
                        SETTINGS,
                        16.,
                        if settings_selected {
                            self.p.text
                        } else {
                            self.p.text_muted
                        },
                    )),
            )
            .when(show_labels, |s| {
                s.child(
                    text(
                        "Settings",
                        13.,
                        if settings_selected {
                            self.p.text
                        } else {
                            self.p.text_muted
                        },
                    )
                    .whitespace_nowrap()
                    .line_height(px(18.))
                    .font_weight(if settings_selected {
                        FontWeight(530.)
                    } else {
                        FontWeight(440.)
                    })
                    .flex_1(),
                )
            })
            .tooltip(hint_tooltip("Settings (Ctrl+,)"));

        pane.child(div().flex_1()).child(settings_item)
    }

    pub fn message_banner(&self) -> Div {
        row()
            .mx(px(20.))
            .mt(px(10.))
            .px(px(12.))
            .py(px(6.))
            .gap(px(6.))
            .bg(rgb(self.p.card()))
            .rounded(px(8.))
            .child(icon(INFO, 18., self.p.text_faint))
            .child(text(self.d.message.clone(), 13., self.p.text).flex_1())
            .child(self.link("dismiss", "", CLOSE, Action::Dismiss))
    }
}
