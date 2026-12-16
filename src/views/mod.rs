mod chrome;
mod connection;
mod devices;
mod format;
mod history;
mod inbox;
mod input;
mod primitives;
mod send;
mod settings;
mod speed;
mod transfers;
mod workspace;

use self::primitives::{View, col};
use crate::{
    app::{Desktop, Page, SIDEBAR_EXPANDED_WIDTH},
    scroll,
};
use gpui::{
    Animation, Context, IntoElement, Render, Window, div, hsla, linear_color_stop, linear_gradient,
    prelude::*, px,
};
use gpui_kit::component::ActiveTheme;
use std::time::Duration;
use tethr::adapters::LinkKind;

impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = cx.theme().colors;

        let dialog_open = self.open_menu == Some(crate::prefs::MenuId::ClearHistory)
            || self.confirm_discard
            || self.link.has_modal();
        let route = (self.page, dialog_open);
        if self.rendered_route != Some(route) {
            let page_changed = self
                .rendered_route
                .is_some_and(|(prev, _)| prev != self.page);
            let modal_opened = dialog_open && self.rendered_route.is_none_or(|(_, m)| !m);
            let initial = self.rendered_route.is_none();
            self.rendered_route = Some(route);
            if page_changed {
                self.content_scroll.set_offset(Default::default());
            }
            if initial || page_changed || modal_opened {
                let focus = self.page_focus.clone();
                w.defer(cx, move |w, cx| {
                    w.focus(&focus, cx);
                });
            }
        }

        let maximized = w.is_maximized();

        let has_offer = self.link.running().is_some_and(|a| !a.offers.is_empty());
        let current = self.link.current_peer().cloned();
        let showing_offer = has_offer && self.page == Page::Inbox;

        let (titlebar, nav_rail, content) = {
            let v = View {
                d: self,
                cx,
                th,
                inert: dialog_open,
            };

            let offer_banner = (!showing_offer)
                .then(|| {
                    v.d.link
                        .running()
                        .and_then(|a| a.offers.front())
                        .map(|o| v.offer_banner(o))
                })
                .flatten();

            let body = if showing_offer
                && let Some(offer) = v.d.link.running().and_then(|a| a.offers.front())
            {
                scroll::viewport(
                    div()
                        .id(format!("inbox-{}", offer.peer.id))
                        .flex()
                        .flex_col()
                        .items_center()
                        .px(px(28.))
                        .py(px(24.))
                        .child(v.inbox(offer).w_full().max_w(px(820.)).pb(px(24.))),
                    &v.d.content_scroll,
                    th.muted_foreground.opacity(0.75),
                )
                .flex_1()
                .into_any_element()
            } else if v.d.page == Page::Settings {
                v.settings().into_any_element()
            } else {
                let centered = v.d.direct.is_open();
                let page_el = if centered {
                    v.wifi_direct()
                } else {
                    match v.d.page {
                        Page::Wifi => v.connection_page(LinkKind::Wifi),
                        Page::Ethernet => v.connection_page(LinkKind::Ethernet),
                        Page::Usb => v.connection_page(LinkKind::Usb),
                        // Inbox without a pending offer falls back to the
                        // recommended connection screen.
                        Page::Inbox => v.connection_page(
                            v.d.recommended_connection_page()
                                .kind()
                                .unwrap_or(LinkKind::Wifi),
                        ),
                        Page::Settings => unreachable!(),
                        Page::Transfers => v.transfers(),
                        Page::History => v.history(),
                        Page::Speed => v.speed_test(current.as_ref()),
                    }
                };
                let mut inner = col().w_full().h_full().max_w(px(820.)).gap(px(18.));
                if centered {
                    inner = inner.flex_1().child(
                        col()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .pb(px(24.))
                            .child(page_el),
                    );
                } else {
                    inner = inner.pb(px(24.)).child(page_el);
                }
                scroll::viewport(
                    div()
                        .id(format!("page-{:?}", v.d.page))
                        .flex()
                        .flex_col()
                        .items_center()
                        .px(px(28.))
                        .py(px(24.))
                        .child(inner),
                    &v.d.content_scroll,
                    th.muted_foreground.opacity(0.75),
                )
                .flex_1()
                .into_any_element()
            };

            let body_shell = div()
                .relative()
                .overflow_hidden()
                .flex()
                .flex_col()
                .min_h_0()
                .flex_1()
                .child(body);
            let animated_body = v.maybe_animate(
                body_shell,
                format!("fade-{:?}-{showing_offer}", v.d.page),
                Animation::new(Duration::from_millis(140)).with_easing(gpui::ease_out_quint()),
                |el, t| el.opacity(0.4 + 0.6 * t),
            );

            let foreground = div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .min_h_0()
                .children(offer_banner)
                .when(!v.d.message.is_empty(), |s| s.child(v.message_banner()))
                .child(animated_body);

            let mut content = div()
                .debug_selector(|| "main-panel".into())
                .relative()
                .min_h_0()
                .min_w_0()
                .flex_1()
                .mt(px(1.))
                .mr(px(8.))
                .mb(px(8.))
                .rounded(px(16.))
                .overflow_hidden()
                .border_1()
                .border_color(th.border)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(th.muted.opacity(0.32), 0.),
                    linear_color_stop(th.background, 0.42),
                ))
                .child(foreground);

            if let Some(kind) = v.d.connection_help
                && !v.d.direct.is_open()
            {
                content = content.child(
                    div()
                        .absolute()
                        .right(px(18.))
                        .bottom(px(18.))
                        .child(v.connection_notice(kind)),
                );
            }

            let nav_rail = div()
                .debug_selector(|| "nav-rail".into())
                .flex_shrink_0()
                .h_full()
                .w(px(SIDEBAR_EXPANDED_WIDTH))
                .overflow_hidden()
                .child(v.navigation(has_offer))
                .into_any_element();

            let titlebar = v.titlebar(maximized);
            (titlebar, nav_rail, content)
        };

        // Visual z-order matches Escape priority in `input.rs`:
        // open_menu -> confirm_discard -> pairing.
        let dialog = {
            let dv = View {
                d: self,
                cx,
                th,
                inert: false,
            };
            if dv.d.open_menu == Some(crate::prefs::MenuId::ClearHistory) {
                Some(dv.clear_history_dialog())
            } else if dv.d.confirm_discard {
                Some(dv.confirm_discard_dialog())
            } else {
                dv.d.link
                    .running()
                    .and_then(|a| a.pairing.front())
                    .map(|req| dv.pairing_dialog(&req.peer, &req.code))
            }
        };

        let on_key_down = cx.listener(input::handle_key_down);
        let on_drop = cx.listener(input::handle_drop);

        let mut body_row = div()
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .child(nav_rail)
            .child(content);

        if let Some(dlg) = dialog {
            body_row = body_row.child(
                div()
                    .debug_selector(|| "modal-scrim".into())
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(hsla(0., 0., 0., 0.65))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(dlg),
            );
        }

        div()
            .id("desktop")
            .relative()
            .track_focus(&self.page_focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(th.sidebar)
            .text_color(th.foreground)
            .font_family(cx.theme().font_family.clone())
            .text_size(px(13.))
            .on_key_down(on_key_down)
            .on_drop(on_drop)
            .child(titlebar)
            .child(body_row)
    }
}
