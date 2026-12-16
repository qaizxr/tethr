use super::primitives::{BadgeTone, View, col, row, txt};
use crate::{
    app::Action,
    art::{Icon, LAN, PLUG, WIFI, WIFI_DIRECT, glyph},
};
use gpui::{Div, Hsla, div, prelude::*, px};
use tethr::adapters::{Adapter, LinkKind};

/// Per-connection-mode accent as (wash, ink) from the Kit base palette:
/// deliberately decoupled from the semantic success/warning colors so an
/// unavailable mode never renders in a state tint.
pub(super) fn mode_accent(kind: LinkKind, th: gpui_kit::component::ThemeColor) -> (Hsla, Hsla) {
    match kind {
        LinkKind::Wifi => (th.blue.opacity(0.18), th.blue_light),
        LinkKind::Ethernet => (th.green.opacity(0.18), th.green_light),
        LinkKind::Usb => (th.yellow.opacity(0.18), th.yellow_light),
    }
}

fn kind_slug(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::Wifi => "wifi",
        LinkKind::Ethernet => "ethernet",
        LinkKind::Usb => "usb",
    }
}

fn kind_name(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::Wifi => "Wi-Fi",
        LinkKind::Ethernet => "Ethernet",
        LinkKind::Usb => "Thunderbolt",
    }
}

impl View<'_, '_> {
    fn mode_tile(&self, icon: Icon, accent: (Hsla, Hsla)) -> Div {
        div()
            .size(px(38.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .bg(accent.0)
            .child(glyph(icon, 18., accent.1))
    }

    pub(super) fn connection_page(&self, kind: LinkKind) -> Div {
        let th = self.th;
        let icon = match kind {
            LinkKind::Wifi => WIFI,
            LinkKind::Ethernet => LAN,
            LinkKind::Usb => PLUG,
        };
        let accent = mode_accent(kind, th);
        let name = kind_name(kind);
        let adapter = kind.adapter(&self.d.adapters);
        let is_active = adapter.is_some_and(|a| {
            self.d
                .link
                .active_adapter()
                .is_some_and(|live| live.matches_endpoint(a))
        });
        let selector = format!("connection-page-{}", kind_slug(kind));

        // Once a peer is connected, this screen becomes the send workspace.
        if is_active
            && !self.d.browsing_devices
            && let Some(peer) = self.d.link.current_peer()
        {
            let sel = selector.clone();
            return col()
                .debug_selector(move || sel.clone())
                .w_full()
                .child(self.connected_workspace(peer));
        }
        if self.d.review_staged_offline && !self.d.staged.is_empty() {
            return self.staged_review();
        }

        let badge = if is_active {
            self.badge("Active", BadgeTone::Success)
        } else if adapter.is_some() {
            self.badge("Ready", BadgeTone::Accent)
        } else {
            self.badge(
                match kind {
                    LinkKind::Wifi => "Not connected",
                    LinkKind::Ethernet | LinkKind::Usb => "No cable",
                },
                BadgeTone::Neutral,
            )
        };

        let header = row()
            .w_full()
            .justify_between()
            .gap(px(12.))
            .child(txt(name, 24., 620., 32., th.foreground))
            .child(badge);

        // The Wi-Fi screen is the search screen: it starts searching as
        // soon as it opens (see `ensure_wifi_searching`), so there is no
        // start button. This applies while nothing is running or while
        // Wi-Fi itself is the active connection; with another transport
        // active, fall through to the ready panel's switch notice.
        let wifi_search = kind == LinkKind::Wifi
            && adapter.is_some()
            && !self
                .d
                .link
                .running()
                .is_some_and(|a| a.adapter.kind != LinkKind::Wifi);
        let body = if wifi_search {
            self.wifi_search_page()
        } else if is_active {
            self.active_connection_panel(kind)
        } else if let Some(adapter) = adapter {
            self.ready_connection_panel(kind, adapter, icon, accent)
        } else {
            self.unavailable_connection_panel(kind, icon, accent)
        };

        let mut page = col()
            .debug_selector(move || selector.clone())
            .w_full()
            .h_full()
            .gap(px(14.))
            .child(header)
            .child(body);
        if let Some(staged) = self.staged_offline_callout() {
            page = page.child(staged);
        }
        page
    }

    fn active_connection_panel(&self, kind: LinkKind) -> Div {
        let selector = format!("connection-active-{}", kind_slug(kind));
        let mut panel = col()
            .debug_selector(move || selector.clone())
            .w_full()
            .gap(px(10.));
        if self.d.browsing_devices && !self.d.link.peers().is_empty() {
            panel = panel.child(
                row()
                    .w_full()
                    .justify_between()
                    .gap(px(12.))
                    .child(self.sub("Pick a laptop below to send files to it."))
                    .child(
                        self.button("done-browsing", "Done", None, Action::ToggleDevices, false)
                            .debug_selector(|| "done-browsing".into()),
                    ),
            );
        }
        panel.child(self.nearby_laptops_section())
    }

    fn ready_connection_panel(
        &self,
        kind: LinkKind,
        adapter: &Adapter,
        icon: Icon,
        accent: (Hsla, Hsla),
    ) -> Div {
        let th = self.th;
        let name = kind_name(kind);
        let speed = adapter.speed_label();
        let sub = if speed.is_empty() {
            adapter.ip.to_string()
        } else {
            format!("{} · {speed}", adapter.ip)
        };

        let mut actions = row().flex_shrink_0().gap(px(8.)).items_center();
        if kind == LinkKind::Wifi {
            actions = actions.child(
                self.link(
                    "wifi-direct",
                    "Wi-Fi Direct",
                    Some(WIFI_DIRECT),
                    Action::DirectSearch,
                )
                .debug_selector(|| "wifi-direct".into()),
            );
        }
        actions = actions.child(
            self.button(
                "start-connection",
                "Find the other laptop",
                None,
                Action::Start(adapter.clone()),
                true,
            )
            .debug_selector(|| "start-connection".into()),
        );

        let main_row = row()
            .w_full()
            .gap(px(12.))
            .child(self.mode_tile(icon, accent))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(self.label(adapter.name.clone()).truncate())
                    .child(
                        self.xsmall(sub, th.muted_foreground)
                            .truncate(),
                    ),
            )
            .child(actions);

        let mut panel = self.panel().w_full().p(px(16.)).gap(px(10.));
        if let Some(active) = self.d.link.running()
            && !active.adapter.matches_endpoint(adapter)
        {
            let from = kind_name(active.adapter.kind);
            panel = panel.child(
                row()
                    .w_full()
                    .gap(px(8.))
                    .child(
                        div()
                            .size(px(6.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(th.info),
                    )
                    .child(txt(
                        format!("Connected over {from} — starting {name} switches."),
                        12.5,
                        500.,
                        18.,
                        th.info,
                    )),
            );
        }
        panel = panel.child(main_row);

        let selector = format!("connection-ready-{}", kind_slug(kind));
        panel.debug_selector(move || selector.clone())
    }

    fn unavailable_connection_panel(
        &self,
        kind: LinkKind,
        icon: Icon,
        accent: (Hsla, Hsla),
    ) -> Div {
        let hint = match kind {
            LinkKind::Wifi => "Join the same network on both laptops.",
            LinkKind::Ethernet => "Same router, or one cable between laptops.",
            LinkKind::Usb => "Connect both laptops with a Thunderbolt cable.",
        };

        let mut actions = row().flex_shrink_0().gap(px(8.)).items_center();
        if kind == LinkKind::Wifi {
            actions = actions.child(
                self.link(
                    "wifi-direct",
                    "Wi-Fi Direct",
                    Some(WIFI_DIRECT),
                    Action::DirectSearch,
                )
                .debug_selector(|| "wifi-direct".into()),
            );
        }
        actions = actions.child(
            self.button(
                "refresh-network",
                "Check again",
                None,
                Action::CheckConnection(kind),
                true,
            )
            .debug_selector(|| "refresh-network".into()),
        );

        let selector = format!("connection-empty-{}", kind_slug(kind));
        self.panel()
            .debug_selector(move || selector.clone())
            .w_full()
            .p(px(16.))
            .child(
                row()
                    .w_full()
                    .gap(px(12.))
                    .child(self.mode_tile(icon, accent))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(self.label("Not detected").truncate())
                            .child(self.sub(hint).truncate()),
                    )
                    .child(actions),
            )
    }
}
