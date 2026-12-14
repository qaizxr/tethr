use super::primitives::{View, col, hint_tooltip, row, text};
use crate::{
    app::{Action, Page},
    art::{BOLT, CLOSE, LAN, POWER, UPLOAD, WIFI, icon},
};
use gpui::{Animation, AnyElement, Div, ElementId, FontWeight, div, prelude::*, px, rgb};
use tethr::adapters::LinkKind;
use std::time::Duration;

impl View<'_, '_> {
    fn connection_card(
        &self,
        id: impl Into<ElementId>,
        idx: usize,
        debug_name: &'static str,
        glyph: &'static str,
        title: &'static str,
        subtitle: String,
        available: bool,
        icon_color: u32,
        tooltip: Option<&'static str>,
        action: Action,
    ) -> AnyElement {
        let hover = self.p.hover;
        let pressed = self.p.active;
        let card = self
            .click(id, action)
            .debug_selector(move || debug_name.into())
            .when_some(tooltip, |s, tip| s.tooltip(hint_tooltip(tip)))
            .flex_1()
            .min_w(px(156.))
            .flex_col()
            .items_start()
            .justify_between()
            .p(px(18.))
            .gap(px(18.))
            .rounded(px(12.))
            .bg(rgb(self.p.card()))
            .hover(move |s| s.bg(rgb(hover)))
            .active(move |s| s.bg(rgb(pressed)))
            .child(
                div()
                    .size(px(40.))
                    .rounded(px(10.))
                    .bg(rgb(if available {
                        self.p.layer_hi
                    } else {
                        self.p.bg
                    }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(
                        glyph,
                        20.,
                        if available {
                            icon_color
                        } else {
                            self.p.text_faint
                        },
                    )),
            )
            .child(
                col()
                    .gap(px(3.))
                    .w_full()
                    .min_w_0()
                    .child(
                        text(
                            title,
                            15.,
                            if available {
                                self.p.text
                            } else {
                                self.p.text_muted
                            },
                        )
                        .line_height(px(20.))
                        .font_weight(FontWeight(600.)),
                    )
                    .child(self.sub(subtitle).truncate()),
            );
        self.maybe_animate(
            card,
            ("home-card", idx),
            Animation::new(Duration::from_millis(220 + idx as u64 * 70))
                .with_easing(gpui::ease_out_quint()),
            |el, t| el.opacity(0.2 + 0.8 * t).mt(px((1. - t) * 10.)),
        )
    }

    fn connection_notice(&self, kind: LinkKind) -> Div {
        let (name, glyph, title, instructions) = match kind {
            LinkKind::Usb => (
                "USB",
                BOLT,
                "No USB network detected",
                "Both laptops need USB4 or Thunderbolt networking. Connect compatible ports with a USB4 or Thunderbolt cable. A regular charging cable won’t create a network.",
            ),
            LinkKind::Ethernet => (
                "Ethernet",
                LAN,
                "No Ethernet connection detected",
                "Plug the Ethernet cable into both laptops or connect both to the same router. If you use a USB Ethernet adapter, check that it’s firmly connected.",
            ),
            LinkKind::Wifi => (
                "Wi-Fi",
                WIFI,
                "No Wi-Fi connection detected",
                "Turn on Wi-Fi in Windows and join the same trusted network on both laptops. You can also connect both to a trusted phone hotspot.",
            ),
        };
        let adapter = kind.adapter(&self.d.adapters);
        let (heading, detail) = match adapter {
            Some(a) => (
                format!("{name} is ready"),
                format!(
                    "{} · {}. Open Tethr on the other laptop on this same connection.",
                    a.name,
                    a.speed_label()
                ),
            ),
            None => (title.to_owned(), instructions.to_owned()),
        };
        let mut info = col()
            .flex_1()
            .min_w_0()
            .gap(px(5.))
            .child(text(heading, 14., self.p.text).font_weight(FontWeight(530.)))
            .child(self.sub(detail));
        if let Some(a) = adapter {
            info = info.child(
                row().child(
                    self.button("start-detected", "Connect", POWER, Action::Start(a.clone()), true)
                        .debug_selector(|| "start-detected".into()),
                ),
            );
        } else {
            info = info.child(
                row().child(
                    self.link("check-again", "Check again", "", Action::CheckConnection(kind))
                        .debug_selector(|| "check-again".into()),
                ),
            );
        }
        row()
            .debug_selector(|| "connection-notice".into())
            .items_start()
            .p(px(14.))
            .gap(px(12.))
            .rounded(px(8.))
            .bg(rgb(self.p.card()))
            .child(icon(glyph, 20., self.p.icon))
            .child(info)
            .child(
                self.link("close-notice", "", CLOSE, Action::Dismiss)
                    .debug_selector(|| "close-notice".into())
                    .tooltip(hint_tooltip("Dismiss")),
            )
    }

    fn wifi_direct(&self) -> Div {
        let mut card = self.card();
        let mut actions = row().gap(px(8.));
        if self.d.direct.is_busy() {
            card = card.child(self.sub("Waiting for Windows…"));
        } else if let Some(devices) = self.d.direct.devices() {
            card = card.child(self.sub(if devices.is_empty() {
                "No paired devices found. Pair the PCs in Windows Settings, then refresh."
            } else {
                "Choose a trusted Windows-paired device. Confirm the Tethr pairing code on both PCs."
            }));
            for (i, device) in devices.iter().enumerate() {
                card = card.child(self.button(
                    ("direct-device", i),
                    &device.name,
                    WIFI,
                    Action::DirectConnect(device.id.clone()),
                    false,
                ));
            }
            actions = actions.child(self.link("refresh-direct", "Refresh", "", Action::DirectSearch));
        }
        actions = actions.child(
            self.link("cancel-direct", "Back", "", Action::CancelDirect)
                .debug_selector(|| "cancel-direct".into()),
        );
        col()
            .gap(px(14.))
            .child(self.title("Wi-Fi Direct"))
            .child(card.child(actions))
    }

    pub fn home(&self) -> Div {
        if self.d.direct.is_open() {
            return self.wifi_direct();
        }
        let mut cards = row().flex_wrap().items_stretch().gap(px(12.));
        let (usb_color, eth_color, direct_color) = if self.p.light {
            (0x0284c7, 0xd97706, 0x7c3aed)
        } else {
            (0x38bdf8, 0xfbbf24, 0xa78bfa)
        };
        for (idx, (kind, title, glyph, icon_color)) in [
            (LinkKind::Wifi, "Wi-Fi", WIFI, self.p.accent),
            (LinkKind::Usb, "USB", BOLT, usb_color),
            (LinkKind::Ethernet, "Ethernet", LAN, eth_color),
        ]
        .into_iter()
        .enumerate()
        {
            let adapter = kind.adapter(&self.d.adapters);
            let action =
                adapter.map_or(Action::CheckConnection(kind), |a| Action::Start(a.clone()));
            let available = adapter.is_some();
            let subtitle = adapter.map_or_else(
                || match kind {
                    LinkKind::Wifi => "Not connected".to_owned(),
                    LinkKind::Usb => "USB4 or Thunderbolt".to_owned(),
                    LinkKind::Ethernet => "Plug in a cable".to_owned(),
                },
                |a| {
                    if a.name == title {
                        a.speed_label()
                    } else {
                        format!("{} · {}", a.name, a.speed_label())
                    }
                },
            );
            let tip = (kind == LinkKind::Wifi && available)
                .then_some("Use Wi-Fi only on a trusted network.");
            cards = cards.child(self.connection_card(
                ("connection", idx),
                idx,
                title,
                glyph,
                title,
                subtitle,
                available,
                icon_color,
                tip,
                action,
            ));
        }
        cards = cards.child(self.connection_card(
            "wifi-direct",
            3,
            "wifi-direct",
            WIFI,
            "Wi-Fi Direct",
            "Direct peer-to-peer".into(),
            true,
            direct_color,
            None,
            Action::DirectSearch,
        ));
        col()
            .gap(px(16.))
            .child(self.title("Connect laptops"))
            .when_some(self.d.connection_help, |s, kind| {
                s.child(self.connection_notice(kind))
            })
            .child(cards)
            .when(!self.d.staged.is_empty(), |s| {
                s.child(
                    row()
                        .px(px(14.))
                        .py(px(10.))
                        .gap(px(10.))
                        .rounded(px(10.))
                        .bg(rgb(self.p.card()))
                        .child(icon(UPLOAD, 16., self.p.icon))
                        .child(
                            text(
                                format!("{} items ready to send", self.d.staged.paths.len()),
                                13.,
                                self.p.text,
                            )
                            .font_weight(FontWeight(530.)),
                        )
                        .child(text("once you connect", 13., self.p.text_muted))
                        .child(
                            self.link("home-review", "Review", "", Action::Page(Page::Send))
                                .debug_selector(|| "home-review".into()),
                        ),
                )
            })
    }
}
