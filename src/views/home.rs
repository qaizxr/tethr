use super::primitives::Ui;
use crate::{
    app::{Action, Page},
    art::{BOLT, LAN, PC, POWER, UPLOAD, WIFI, glyph},
};
use rune::{El, Icon, col, row};
use tethr::adapters::LinkKind;

impl Ui<'_> {
    fn connection_card(
        &self,
        id: &'static str,
        icon: &'static Icon,
        title: &'static str,
        subtitle: String,
        help: Option<&'static str>,
        action: Action,
    ) -> El {
        let status = match &action {
            Action::Start(a)
                if self
                    .s
                    .link
                    .active_adapter()
                    .is_some_and(|live| live.matches_endpoint(a))
                    && self.s.link.running().is_some_and(|s| s.ready) =>
            {
                rune_kit::Badge::new(if self.s.link.peers().is_empty() {
                    "Listening"
                } else {
                    "Connected"
                })
                .variant(rune_kit::BadgeVariant::Success)
                .build(self.k)
            }
            Action::Start(_) => rune_kit::Badge::new("Ready")
                .variant(rune_kit::BadgeVariant::Success)
                .build(self.k),
            Action::DirectSearch => self.sub("Search"),
            _ => self.sub("Set up"),
        };
        let mut card = self.action_card(id, icon, title, subtitle, Some(status), action);
        if let Some(help) = help {
            card = card.help(help);
        }
        card
    }

    pub(super) fn connection_notice(&self, kind: LinkKind) -> El {
        let (name, title, hint) = match kind {
            LinkKind::Usb => (
                "USB",
                "No USB network detected",
                "Use a USB4 or Thunderbolt cable and compatible ports on both laptops.",
            ),
            LinkKind::Ethernet => (
                "Ethernet",
                "No Ethernet connection detected",
                "Connect both laptops with an Ethernet cable or plug them into the same router.",
            ),
            LinkKind::Wifi => (
                "Wi-Fi",
                "No Wi-Fi connection detected",
                "Connect both laptops to the same trusted Wi-Fi network.",
            ),
        };
        let callout = if let Some(adapter) = kind.adapter(&self.s.adapters) {
            rune_kit::Callout::success()
                .title(format!("{name} is ready"))
                .description(format!("{} · {}", adapter.name, adapter.speed_label()))
                .trailing(
                    self.button(
                        "Connect",
                        Some(&POWER),
                        Action::Start(adapter.clone()),
                        true,
                    )
                    .key("start-detected"),
                )
        } else {
            rune_kit::Callout::neutral()
                .title(title)
                .description(hint)
                .trailing(
                    self.button("Check again", None, Action::CheckConnection(kind), false)
                        .key("check-again"),
                )
        };
        callout
            .on_close(|s: &mut crate::app::Desktop| s.connection_help = None)
            .build(self.k)
            .key("connection-notice")
    }
    fn wifi_direct(&self) -> El {
        let mut page = col().w_full().max_w(600.0).gap(16.0);
        if self.s.direct.is_busy() {
            let connecting = matches!(
                self.s.direct,
                crate::direct::DirectPicker::Connecting { .. }
            );
            return page.child(self.discovery(
                if connecting {
                    "Connecting with Wi-Fi Direct…"
                } else {
                    "Searching for paired laptops…"
                },
                "Keep Wi-Fi on and both laptops close together.",
            ));
        }
        let devices = self.s.direct.devices().unwrap_or_default();
        if devices.is_empty() {
            return page.child(self.discovery_empty());
        }
        page = page.child(
            row()
                .center_y()
                .justify_between()
                .child(self.page_title("Wi-Fi Direct"))
                .child(self.button("Refresh", None, Action::DirectSearch, false)),
        );
        for (i, device) in devices.iter().enumerate() {
            page = page.child(
                self.card()
                    .key(format!("direct-card-{}", device.id))
                    .child(self.media_row(
                        self.symbol(PC),
                        device.name.clone(),
                        "Paired in Windows".into(),
                        self.button(
                            "Connect",
                            None,
                            Action::DirectConnect(device.id.clone()),
                            true,
                        )
                        .key(format!("direct-device-{i}")),
                    )),
            );
        }
        page.child(
            self.sub("Choose a laptop you trust, then compare the pairing code on both screens."),
        )
    }

    fn discovery_empty(&self) -> El {
        col()
            .items_center()
            .gap(10.0)
            .child(glyph(&crate::art::DISCOVERY, 116.0, self.k.c.icon_muted))
            .child(self.title("No paired laptops found"))
            .child(self.sub("Pair the laptops in Windows Settings, then search again."))
            .child(self.button("Search again", None, Action::DirectSearch, true))
    }

    pub fn home(&self) -> El {
        if self.s.direct.is_open() {
            return self.wifi_direct();
        }
        let network = |id, kind: LinkKind, title: &'static str, icon| {
            let adapter = kind.adapter(&self.s.adapters);
            let action =
                adapter.map_or(Action::CheckConnection(kind), |a| Action::Start(a.clone()));
            let available = adapter.is_some();
            let subtitle = adapter.map_or_else(
                || match kind {
                    LinkKind::Wifi => "Join the same trusted network".to_owned(),
                    LinkKind::Usb => "Connect with USB4 or Thunderbolt".to_owned(),
                    LinkKind::Ethernet => "Connect both laptops by cable".to_owned(),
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
            self.connection_card(id, icon, title, subtitle, tip, action)
        };
        let direct = self.connection_card(
            "wifi-direct",
            PC,
            "Wi-Fi Direct",
            "Find a Windows-paired laptop".into(),
            None,
            Action::DirectSearch,
        );
        let pair = || row().w_full().items_stretch().gap(12.0);
        let cards = col()
            .key("connection-cards")
            .gap(12.0)
            .child(
                pair()
                    .child(network("connection-wifi", LinkKind::Wifi, "Wi-Fi", &WIFI))
                    .child(network("connection-usb", LinkKind::Usb, "USB", &BOLT)),
            )
            .child(
                pair()
                    .child(network(
                        "connection-ethernet",
                        LinkKind::Ethernet,
                        "Ethernet",
                        &LAN,
                    ))
                    .child(direct),
            );
        let mut heading = col().center().gap(8.0);
        if self.s.staged.is_empty() {
            heading = heading.child(crate::art::connection_art(self.k));
        }
        let mut page = col()
            .key("home-page")
            .w_full()
            .max_w(660.0)
            .gap(24.0)
            .child(
                heading
                    .child(self.page_title("Connect laptops"))
                    .child(self.sub("Open Tethr on both laptops and choose the same connection.")),
            );

        page = page.child(cards);
        if let Some(kind) = self.s.connection_help {
            page = page.child(self.connection_notice(kind));
        }
        if !self.s.staged.is_empty() {
            page = page.child(
                rune_kit::Callout::neutral()
                    .icon(&UPLOAD)
                    .description(format!(
                        "{} items ready to send once you connect",
                        self.s.staged.paths.len()
                    ))
                    .action(
                        self.link("Review", None, Action::Page(Page::Send))
                            .key("home-review"),
                    )
                    .build(self.k),
            );
        }
        page
    }
}
