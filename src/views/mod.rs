mod chrome;
mod devices;
mod format;
mod history;
mod home;
mod inbox;
mod input;
mod primitives;
mod send;
mod settings;
mod speed;
mod transfers;

use self::primitives::{View, col};
use crate::{
    app::{Desktop, Page, SIDEBAR_EXPANDED_WIDTH},
    scroll,
};
use gpui::{Animation, Context, IntoElement, Render, Window, div, prelude::*, px};
use std::time::Duration;
use tethr::theme;

impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette();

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
        let viewport_h: f32 = w.viewport_size().height.into();
        let tall = viewport_h >= 850.;

        let has_offer = self.link.running().is_some_and(|a| !a.offers.is_empty());
        let current = self.link.current_peer().cloned();
        let peer = current.as_ref().map_or("", |p| p.name.as_str());
        let showing_offer = has_offer && self.page == Page::Receive;

        let (titlebar, nav_rail, content) = {
            let v = View {
                d: self,
                cx,
                p,
                inert: dialog_open,
                tall,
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
                        .px(px(24.))
                        .py(px(18.))
                        .child(v.inbox(offer).w_full().max_w(px(820.)).pb(px(24.))),
                    &v.d.content_scroll,
                    p.text_faint,
                )
                .flex_1()
                .into_any_element()
            } else if v.d.page == Page::Settings {
                v.settings().into_any_element()
            } else {
                let page_el = match v.d.page {
                    Page::Home => v.home(),
                    Page::Devices => v.devices(),
                    Page::Settings => unreachable!(),
                    Page::History => v.history(),
                    Page::Transfers => v.transfers(),
                    Page::Adapter => v.adapters(),
                    Page::Ready => v.ready(
                        peer,
                        &current
                            .as_ref()
                            .map(|p| p.addr.ip().to_string())
                            .unwrap_or_default(),
                    ),
                    Page::Receive => v.receive(peer),
                    Page::Send => v.send_review(peer),
                    Page::Speed => v.speed_test(current.as_ref()),
                };
                // Flow pages are vertically centered in the panel. Home
                // joins them at the spacious tier (and always for its
                // Wi-Fi Direct picker); at compact heights it anchors to
                // the top like Settings so nothing clips below the fold.
                // At the tall tier a notice reserves a slot inside the
                // centered block (see home.rs), so it never re-centers.
                let centered = matches!(v.d.page, Page::Devices | Page::Ready | Page::Receive)
                    || (v.d.page == Page::Home && (tall || v.d.direct.is_open()));
                let mut inner = col().w_full().max_w(px(820.)).gap(px(14.));
                if centered {
                    inner = inner.flex_1().child(
                        col()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .pb(px(18.))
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
                        .px(px(24.))
                        .py(px(18.))
                        .child(inner),
                    &v.d.content_scroll,
                    p.text_faint,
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

            let content = div()
                .debug_selector(|| "main-panel".into())
                .relative()
                .min_h_0()
                .min_w_0()
                .flex_1()
                .mt(px(1.))
                .mr(px(8.))
                .mb(px(8.))
                .rounded(px(10.))
                .overflow_hidden()
                .bg(p.bg_base)
                .child(foreground);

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
                p,
                inert: false,
                tall,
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

        let on_submit = cx.listener(input::handle_submit);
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
                    .bg(p.scrim)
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
            .bg(p.bg_deep)
            .text_color(p.text_base)
            .font_family("Inter")
            .text_size(px(13.))
            .on_action(on_submit)
            .on_key_down(on_key_down)
            .on_drop(on_drop)
            .child(titlebar)
            .child(body_row)
    }
}
