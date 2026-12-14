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

use self::primitives::{View, col, row};
use crate::{
    app::{Action, Desktop, Page, SIDEBAR_COLLAPSED_WIDTH, SIDEBAR_EXPANDED_WIDTH},
    art::BACK,
    scroll,
};
use gpui::{
    Animation, AnimationExt as _, Context, Div, IntoElement, Render, SpringAnimation, SpringConfig,
    Window, div, prelude::*, px, rgb,
};
use tethr::theme;
use std::time::Duration;

impl View<'_, '_> {
    fn page(&self) -> Div {
        let d = self.d;
        let peer = d
            .link
            .current_peer()
            .map(|p| p.name.clone())
            .unwrap_or_default();
        if let Some(offer) = d.link.running().and_then(|s| s.offers.front()) {
            return self.inbox(offer);
        }
        match d.page {
            Page::Home => self.home(),
            Page::Devices => self.devices(),
            Page::Settings => self.settings(),
            Page::History => self.history(),
            Page::Transfers => self.transfers(),
            Page::Adapter => self.adapters(),
            Page::Ready => self.ready(&peer),
            Page::Receive => self.receive(&peer),
            Page::Send => self.send_review(&peer),
            Page::Speed => self.speed_test(peer),
        }
    }
}

impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let light = self.prefs.appearance.is_light(w.appearance());
        if cx.try_global::<theme::AppLight>().is_none_or(|g| g.0 != light) {
            cx.set_global(theme::AppLight(light));
        }
        let p = theme::palette(light);
        let offer_open = self.link.running().is_some_and(|s| !s.offers.is_empty());
        let modal = self.link.has_modal();
        if self.rendered_route != Some((self.page, modal)) {
            w.focus(&self.page_focus, cx);
            self.content_scroll.set_offset(Default::default());
            self.rendered_route = Some((self.page, modal));
        }
        let v = View { d: self, cx, p };

        let body = if self.page == Page::Settings && !offer_open {
            v.settings().into_any_element()
        } else {
            let show_shell_back = !offer_open
                && matches!(self.page, Page::Send | Page::Receive | Page::Adapter)
                && (self.page != self.home() || self.setup_speed);
            let inner = col()
                .w_full()
                .max_w(px(1040.))
                .gap(px(18.))
                .pb(px(24.))
                .when(show_shell_back, |s| {
                    s.child(
                        row().child(
                            v.link(
                                "back",
                                if self.setup_speed {
                                    "Back to speed test"
                                } else {
                                    "Back"
                                },
                                BACK,
                                Action::Back,
                            )
                            .ml(px(-10.)),
                        ),
                    )
                })
                .child(v.page());

            scroll::viewport(
                div()
                    .id(format!("scroll-{:?}-{offer_open}", self.page))
                    .px(px(24.))
                    .py(px(18.))
                    .child(inner),
                &self.content_scroll,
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
            format!("fade-{:?}-{offer_open}", self.page),
            Animation::new(Duration::from_millis(150)).with_easing(gpui::ease_out_quint()),
            |el, t| el.opacity(0.35 + 0.65 * t),
        );

        let foreground = div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .min_h_0()
            .when(!self.message.is_empty(), |s| s.child(v.message_banner()))
            .child(animated_body);
        let content = div()
            .relative()
            .min_h_0()
            .min_w_0()
            .flex_1()
            .mr(px(8.))
            .mb(px(8.))
            .rounded(px(12.))
            .overflow_hidden()
            .bg(rgb(p.bg))
            .child(foreground);

        // Sidebar rail: a spring (not a oneshot animation) so it mounts at its
        // final width instead of sliding in from the collapsed width on every
        // launch, and retargets preserve velocity when toggled mid-flight.
        // Labels follow the last laid-out width so settled-collapsed never
        // shows clipped label fragments at the rail edge.
        let viewport_width: f32 = w.viewport_size().width.into();
        let expanded = self.sidebar_expanded_for_width(viewport_width);
        let target_width = if expanded {
            SIDEBAR_EXPANDED_WIDTH
        } else {
            SIDEBAR_COLLAPSED_WIDTH
        };
        let animate_sidebar = !self.prefs.reduce_motion && !cfg!(test);
        if !animate_sidebar || self.sidebar_width.get() <= 0. {
            self.sidebar_width.set(target_width);
        }
        let show_labels = self.sidebar_width.get() > 104.;
        let rail = div()
            .flex_shrink_0()
            .h_full()
            .w(px(target_width))
            .overflow_hidden()
            .child(v.navigation(show_labels));
        let nav_rail = if animate_sidebar {
            let cell = self.sidebar_width.clone();
            rail.with_spring(
                "nav-rail",
                // Critically damped (damping = 2*sqrt(stiffness*mass)): settles
                // without overshooting the rail width.
                SpringAnimation::new(SpringConfig::new(180., 26.83, 1.))
                    .to(target_width)
                    .with_epsilon(0.5),
                move |el, width| {
                    cell.set(width);
                    el.w(px(width))
                },
            )
            .into_any_element()
        } else {
            rail.into_any_element()
        };

        let overlay = self
            .link
            .running()
            .and_then(|s| s.pairing.front())
            .map(|req| v.pairing_dialog(&req.peer, &req.code));

        let titlebar = v.titlebar(expanded);

        let on_submit = v.cx.listener(input::handle_submit);
        let on_key_down = v.cx.listener(input::handle_key_down);
        let on_drop = v.cx.listener(input::handle_drop);

        let mut root = div()
            .id("desktop")
            .relative()
            .track_focus(&self.page_focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(p.deep))
            .text_color(rgb(p.text))
            .font_family("Inter")
            .text_size(px(13.))
            .on_action(on_submit)
            .on_key_down(on_key_down)
            .on_drop(on_drop)
            .child(titlebar)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(nav_rail)
                    .child(content),
            );

        if let Some(dlg) = overlay {
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(gpui::black().opacity(if light { 0.40 } else { 0.60 }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(dlg),
            );
        }
        root
    }
}
