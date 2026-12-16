use super::{
    connection::mode_accent,
    primitives::{View, col, row, txt},
};
use crate::{
    app::Action,
    art::{CHECK, CLOSE, LAN, PC, PLUG, SETTINGS, UPLOAD, WIFI, discovery_art, glyph},
};
use gpui::{BoxShadow, Div, SharedString, div, hsla, prelude::*, px};
use gpui_kit::component::alert::Alert;
use tethr::{adapters::LinkKind, network::Peer};

impl View<'_, '_> {
    /// Offline file review, hosted by whichever connection screen is open.
    pub(super) fn staged_review(&self) -> Div {
        col()
            .debug_selector(|| "staged-review-page".into())
            .w_full()
            .gap(px(18.))
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        col()
                            .gap(px(6.))
                            .child(self.page_title("Ready to send"))
                            .child(
                                self.sub(
                                    "Check the files below, then connect a laptop to send them.",
                                ),
                            ),
                    )
                    .child(self.button(
                        "back-to-connect",
                        "Back",
                        Some(PC),
                        Action::ToggleStagedReview,
                        false,
                    )),
            )
            .child(self.send_panel(""))
    }

    /// Floating toast shown when a connection check needs attention.
    pub(super) fn connection_notice(&self, kind: LinkKind) -> Div {
        let th = self.th;
        let (name, title, hint, icon, mode) = match kind {
            LinkKind::Usb => (
                "Thunderbolt",
                "No Thunderbolt detected",
                "Connect both laptops with a Thunderbolt cable.",
                PLUG,
                mode_accent(kind, th),
            ),
            LinkKind::Ethernet => (
                "Ethernet",
                "No Ethernet cable detected",
                "Connect both laptops with an Ethernet cable, or plug both into the same router.",
                LAN,
                mode_accent(kind, th),
            ),
            LinkKind::Wifi => (
                "Wi-Fi",
                "Not connected to Wi-Fi",
                "Connect both laptops to the same trusted Wi-Fi network.",
                WIFI,
                mode_accent(kind, th),
            ),
        };
        let close = self
            .icon_button("close-notice", CLOSE, Action::Dismiss, "Close")
            .debug_selector(|| "close".into());

        let (badge_bg, badge_fg, badge_icon, title_text, detail, action) =
            if let Some(adapter) = kind.adapter(&self.d.adapters) {
                (
                    th.success.opacity(0.16),
                    th.success,
                    CHECK,
                    format!("{name} is ready"),
                    adapter.summary(),
                    self.button(
                        "start-detected",
                        "Use",
                        None,
                        Action::Start(adapter.clone()),
                        true,
                    )
                    .debug_selector(|| "start-detected".into()),
                )
            } else {
                (
                    mode.0,
                    mode.1,
                    icon,
                    title.to_owned(),
                    hint.to_owned(),
                    self.button(
                        "check-again",
                        "Check again",
                        None,
                        Action::CheckConnection(kind),
                        false,
                    )
                    .debug_selector(|| "check-again".into()),
                )
            };

        let action = action.h(px(30.)).px(px(11.)).text_size(px(12.));

        row()
            .debug_selector(|| "connection-notice".into())
            .occlude()
            // Wide enough for the title on one line beside the action
            // buttons; at 392px the title and hint both wrapped awkwardly.
            .w(px(440.))
            .gap(px(12.))
            .p(px(14.))
            .rounded(px(14.))
            .border_1()
            .border_color(th.border)
            .bg(th.popover)
            .shadow(vec![
                BoxShadow::new(px(0.), px(10.), hsla(0., 0., 0., 0.45))
                    .blur_radius(px(26.))
                    .spread_radius(px(-4.)),
                BoxShadow::new(px(0.), px(1.), hsla(0., 0., 0., 0.35)).blur_radius(px(2.)),
            ])
            .child(
                div()
                    .size(px(34.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(badge_bg)
                    .child(glyph(badge_icon, 17., badge_fg)),
            )
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(txt(title_text, 13.5, 600., 19., th.foreground))
                    .child(txt(detail, 12.5, 440., 18., th.muted_foreground)),
            )
            .child(row().gap(px(4.)).child(action).child(close))
    }

    pub(super) fn connected_workspace(&self, peer: &Peer) -> Div {
        let adapter_summary = self
            .d
            .link
            .active_adapter()
            .map(|a| a.summary())
            .unwrap_or_default();
        let status_detail = if adapter_summary.is_empty() {
            "Encrypted directly between laptops".to_owned()
        } else {
            format!("via {adapter_summary}")
        };

        let peers = self.d.link.peers();
        let selected_idx = self.d.link.running().map_or(0, |s| s.selected_peer);

        let header = row()
            .w_full()
            .gap(px(12.))
            .child(
                div()
                    .size(px(40.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(12.))
                    .bg(self.th.primary.opacity(0.14))
                    .child(glyph(PC, 20., self.th.primary)),
            )
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(txt(peer.name.clone(), 20., 650., 26., self.th.foreground).truncate())
                    .child(
                        row()
                            .min_w_0()
                            .gap(px(6.))
                            .child(
                                div()
                                    .size(px(6.))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(self.th.success),
                            )
                            .child(txt("Connected", 12.5, 600., 18., self.th.success))
                            .child(
                                self.xsmall(status_detail, self.th.muted_foreground)
                                    .truncate(),
                            ),
                    ),
            )
            .child(
                self.button(
                    "device-list",
                    "Switch laptop",
                    Some(PC),
                    Action::ToggleDevices,
                    false,
                )
                .debug_selector(|| "device-list".into()),
            );

        let mut page = col()
            .debug_selector(|| "connected-workspace".into())
            .w_full()
            .gap(px(16.))
            .child(header);

        if peers.len() > 1 {
            let options = peers
                .iter()
                .enumerate()
                .map(|(i, p)| (p.name.clone(), i == selected_idx, Action::Choose(i)))
                .collect();
            page = page.child(self.segmented("connected-peers", options, false));
        }

        if let Some(banner) = self.faster_cable_banner() {
            page = page.child(banner);
        }

        page = page.child(self.send_panel(&peer.name));

        let receive_note = if self.d.prefs.auto {
            "Saved automatically"
        } else {
            "Ask before saving"
        };
        let footer = self
            .panel()
            .p(px(16.))
            .gap(px(10.))
            .child(
                row()
                    .justify_between()
                    .gap(px(8.))
                    .child(self.section("Save incoming files"))
                    .child(self.xsmall(receive_note, self.th.muted_foreground)),
            )
            .child(self.destination());

        page.child(footer)
    }

    pub(super) fn staged_offline_callout(&self) -> Option<Div> {
        if self.d.staged.is_empty() {
            return None;
        }
        let count = self.d.staged.paths.len();
        Some(
            row()
                .w_full()
                .gap(px(12.))
                .items_center()
                .child(
                    div().flex_1().child(
                        Alert::new(
                            "staged-offline-alert",
                            format!(
                                "{count} {} ready to send once you connect",
                                if count == 1 { "item" } else { "items" }
                            ),
                        )
                        .icon(UPLOAD)
                        .w_full(),
                    ),
                )
                .child(
                    self.link(
                        "staged-review-link",
                        "Review",
                        None,
                        Action::ToggleStagedReview,
                    )
                    .debug_selector(|| "staged-review-link".into()),
                ),
        )
    }

    pub(super) fn wifi_direct(&self) -> Div {
        let mut page = col().w_full().max_w(px(600.)).gap(px(16.));
        let back = self
            .button("direct-back", "Back", None, Action::CancelDirect, false)
            .debug_selector(|| "direct-back".into());

        if self.d.direct.is_busy() {
            let connecting = matches!(
                self.d.direct,
                crate::direct::DirectPicker::Connecting { .. }
            );
            return page
                .child(
                    row()
                        .justify_between()
                        .child(self.page_title("Wi-Fi Direct"))
                        .child(back),
                )
                .child(self.discovery(
                    if connecting {
                        "Connecting with Wi-Fi Direct…"
                    } else {
                        "Looking for Windows-paired laptops…"
                    },
                    "Keep Wi-Fi turned on and both laptops close together.",
                ))
                .child(
                    row().w_full().justify_center().child(
                        self.button(
                            "wifi-settings",
                            "Open Windows settings",
                            Some(SETTINGS),
                            Action::WifiSettings,
                            false,
                        )
                        .debug_selector(|| "wifi-settings".into()),
                    ),
                );
        }
        let devices = self.d.direct.devices().unwrap_or_default();
        if devices.is_empty() {
            return page
                .child(
                    row()
                        .justify_between()
                        .child(self.page_title("Wi-Fi Direct"))
                        .child(back),
                )
                .child(self.discovery_empty());
        }
        page = page.child(
            row()
                .justify_between()
                .child(self.page_title("Wi-Fi Direct"))
                .child(
                    row()
                        .gap(px(8.))
                        .child(
                            self.button(
                                "wifi-settings",
                                "Windows settings",
                                Some(SETTINGS),
                                Action::WifiSettings,
                                false,
                            )
                            .debug_selector(|| "wifi-settings".into()),
                        )
                        .child(self.button(
                            "refresh-direct",
                            "Refresh",
                            None,
                            Action::DirectSearch,
                            false,
                        ))
                        .child(back),
                ),
        );
        for (i, device) in devices.iter().enumerate() {
            let key = format!("direct-device-{i}");
            let selector = key.clone();
            page = page.child(
                self.card().child(
                    self.media_row(
                        self.symbol(PC),
                        device.name.clone(),
                        "Ready for direct connection",
                        self.button(
                            SharedString::from(key),
                            "Connect",
                            None,
                            Action::DirectConnect(device.id.clone()),
                            true,
                        )
                        .debug_selector(move || selector.clone()),
                    ),
                ),
            );
        }
        page.child(
            self.sub("Pick a laptop you trust, then confirm the 6-digit code on both screens."),
        )
    }

    fn discovery_empty(&self) -> Div {
        col()
            .items_center()
            .gap(px(10.))
            .child(discovery_art(116., self.th.muted_foreground))
            .child(self.title("No laptops found for Wi-Fi Direct").text_center())
            .child(
                self.sub(
                    "First add the other laptop in Windows Settings, then come back and search again.",
                )
                .max_w(px(440.))
                .text_center(),
            )
            .child(
                row()
                    .gap(px(8.))
                    .pt(px(4.))
                    .child(self.button(
                        "direct-retry",
                        "Search again",
                        None,
                        Action::DirectSearch,
                        true,
                    ))
                    .child(
                        self.button(
                            "wifi-settings",
                            "Open Windows settings",
                            Some(SETTINGS),
                            Action::WifiSettings,
                            false,
                        )
                        .debug_selector(|| "wifi-settings".into()),
                    ),
            )
    }
}
