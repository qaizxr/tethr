use super::primitives::{View, col, hint_tooltip, row};
use crate::{
    app::{Action, Page},
    art::{
        CHECK, COPY, DOWNLOAD, Icon, LAN, PC, PLUG, SHIELD, UPLOAD, WIFI, connection_art,
        discovery_art, glyph,
    },
};
use gpui::{Div, SharedString, div, prelude::*, px};
use tethr::{
    adapters::LinkKind,
    components::controls::{self, BadgeVariant},
};

fn network_icon(kind: LinkKind) -> Icon {
    match kind {
        LinkKind::Wifi => WIFI,
        LinkKind::Usb => PLUG,
        LinkKind::Ethernet => LAN,
    }
}

impl View<'_, '_> {
    pub fn discovery(&self, status: &str, hint: &str) -> Div {
        col()
            .items_center()
            .gap(px(10.))
            .py(px(6.))
            .child(discovery_art(132., self.p.icon_muted))
            .child(self.busy("discovery-spinner", status.to_owned()))
            .child(self.sub(hint.to_owned()).text_center())
    }

    pub fn devices(&self) -> Div {
        let mut page = col().w_full().max_w(px(660.)).gap(px(16.));
        let Some(active) = self.d.link.running() else {
            return page.child(self.empty_state(
                PC,
                "No active connection",
                "Choose a connection to find nearby laptops.",
            ));
        };
        let attempting = active.pair_attempt.is_some();
        let searching = active.peers.is_empty() && active.found.is_empty();
        let slow = active.started_at.elapsed().as_secs() >= 7;
        let address = format!("{}:{}", active.adapter.ip, active.port);
        let adapter = &active.adapter;

        let mut local = row()
            .w_full()
            .gap(px(12.))
            .child(self.symbol(network_icon(adapter.kind)))
            .child(
                col()
                    .min_w_0()
                    .flex_1()
                    .gap(px(2.))
                    .child(self.label(self.d.prefs.name.clone()).truncate())
                    .child(
                        self.sub(format!("{} · {}", adapter.name, adapter.speed_label()))
                            .truncate(),
                    ),
            );
        if active.ready {
            let copied = self.d.is_address_copied();
            local = local
                .child(
                    self.mono_addr(address)
                        .debug_selector(|| "local-address".into()),
                )
                .child(
                    self.button(
                        "copy-address",
                        if copied { "Copied" } else { "Copy address" },
                        Some(if copied { CHECK } else { COPY }),
                        Action::CopyAddress,
                        false,
                    )
                    .debug_selector(|| "copy-address".into())
                    .tooltip(hint_tooltip("Copy local IP address and port")),
                );
        }

        if searching && !self.d.network_details {
            let (status, hint) = if attempting {
                (
                    "Connecting to laptop…",
                    "Keep Tethr open on both laptops to confirm the pairing code.",
                )
            } else if !active.ready {
                (
                    "Starting server…",
                    "Preparing this laptop for nearby connections.",
                )
            } else {
                (
                    "Searching for laptops…",
                    "Open Tethr on the other laptop and choose the same connection.",
                )
            };
            page = page.child(
                self.discovery(status, hint)
                    .debug_selector(|| "search-status".into()),
            );
        } else if attempting || searching {
            page = page.child(self.busy(
                "devices-busy",
                if attempting {
                    "Connecting to laptop…"
                } else if active.ready {
                    "Searching for laptops…"
                } else {
                    "Starting server…"
                },
            ));
        }

        if !searching {
            let mut devices = col().gap(px(10.)).child(self.title("Nearby laptops"));
            for (i, peer) in active.peers.iter().enumerate() {
                let key = format!("choose-{i}");
                let selector = key.clone();
                let trailing = row()
                    .gap(px(10.))
                    .child(controls::badge("Connected", BadgeVariant::Success, self.p))
                    .child(
                        self.button(
                            SharedString::from(key),
                            "Select",
                            None,
                            Action::Choose(i),
                            false,
                        )
                        .debug_selector(move || selector.clone()),
                    );
                devices = devices.child(self.card().child(self.media_row(
                    self.symbol(PC),
                    peer.name.clone(),
                    peer.addr.ip().to_string(),
                    trailing,
                )));
            }
            for (i, peer) in active.found.iter().enumerate() {
                if active.peers.iter().any(|p| p.addr == peer.addr) {
                    continue;
                }
                let key = format!("connect-{i}");
                let selector = key.clone();
                let trailing = if attempting {
                    div().into_any_element()
                } else {
                    self.button(
                        SharedString::from(key),
                        "Connect",
                        None,
                        Action::Connect(peer.addr),
                        true,
                    )
                    .debug_selector(move || selector.clone())
                    .into_any_element()
                };
                devices = devices.child(self.card().child(self.media_row(
                    self.symbol(PC),
                    peer.name.clone(),
                    peer.addr.ip().to_string(),
                    trailing,
                )));
            }
            page = page.child(devices);
        }

        let mut network = self.card().child(local);
        if active.ready && !attempting {
            let options = row()
                .justify_between()
                .gap(px(10.))
                .child(self.label(if self.d.network_details {
                    "Other laptop’s address"
                } else if searching {
                    "Can’t find the other laptop?"
                } else {
                    "Connect another laptop"
                }))
                .child(
                    self.button(
                        "toggle-network",
                        if self.d.network_details {
                            "Hide IP entry"
                        } else {
                            "Connect using IP"
                        },
                        Some(LAN),
                        Action::ToggleNetwork,
                        false,
                    )
                    .debug_selector(|| "toggle-network".into()),
                );
            network = network.child(self.divider()).child(options);
            if self.d.network_details {
                network =
                    network
                        .child(self.sub(
                            "Enter the IP address and port shown in Tethr on the other laptop.",
                        ))
                        .child(
                            row()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .debug_selector(|| "manual-address".into())
                                        .child(self.d.manual.clone()),
                                )
                                .child(
                                    self.button(
                                        "manual-connect",
                                        "Connect",
                                        None,
                                        Action::Manual,
                                        true,
                                    )
                                    .debug_selector(|| "manual-connect".into()),
                                ),
                        );
            } else if searching && slow {
                network = network.child(self.sub(
                    "Check the cable or Wi-Fi network. On a trusted network, allow Tethr through Windows Firewall.",
                ));
            }
        }
        page.child(network)
    }

    pub fn adapters(&self) -> Div {
        let mut page = col().w_full().gap(px(14.)).child(
            row()
                .justify_between()
                .child(
                    self.page_title("Choose a connection")
                        .debug_selector(|| "adapter-heading".into()),
                )
                .child(self.button(
                    "refresh-adapters",
                    "Refresh adapters",
                    None,
                    Action::Refresh,
                    false,
                )),
        );
        if self.d.adapters.is_empty() {
            return page.child(self.empty_state(
                LAN,
                "No connections found",
                "Plug in Ethernet or join a trusted Wi-Fi network, then refresh.",
            ));
        }
        let fastest = self
            .d
            .adapters
            .iter()
            .filter(|a| !a.is_wifi() && a.speed != u64::MAX)
            .map(|a| a.speed)
            .max()
            .unwrap_or(0);
        for (i, a) in self.d.adapters.iter().enumerate() {
            let best = !a.is_wifi() && fastest > 0 && a.speed == fastest;
            let key = format!("use-{i}");
            let selector = key.clone();
            let mut trailing = row().gap(px(10.));
            if best {
                trailing = trailing.child(controls::badge("Fastest", BadgeVariant::Accent, self.p));
            }
            trailing = trailing.child(
                self.button(
                    SharedString::from(key),
                    "Start server",
                    None,
                    Action::Start(a.clone()),
                    best,
                )
                .debug_selector(move || selector.clone()),
            );
            page = page.child(self.card().child(self.media_row(
                self.symbol(network_icon(a.kind)),
                a.name.clone(),
                format!("{} · {}", a.ip, a.speed_label()),
                trailing,
            )));
        }
        page.child(self.sub(
            "Use Wi-Fi only on a trusted network. USB-C requires USB4 or Thunderbolt networking on both laptops.",
        ))
    }

    pub fn ready(&self, peer: &str, detail: &str) -> Div {
        let peer_label = if peer.is_empty() {
            "No laptop connected"
        } else {
            peer
        };
        let status_line = if detail.is_empty() {
            "Encrypted connection".to_owned()
        } else {
            format!("Encrypted connection · {detail}")
        };
        col()
            .w_full()
            .max_w(px(660.))
            .gap(px(18.))
            .child(
                col()
                    .items_center()
                    .gap(px(8.))
                    .child(connection_art(self.p))
                    .child(
                        self.page_title(peer_label.to_owned())
                            .max_w(px(520.))
                            .truncate(),
                    )
                    .child(
                        row()
                            .gap(px(6.))
                            .child(glyph(SHIELD, 16., self.p.success.fg))
                            .child(self.sub(status_line)),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .gap(px(12.))
                    .items_stretch()
                    .child(self.action_card(
                        "Send",
                        UPLOAD,
                        "Send files",
                        "Choose files or folders to send",
                        None,
                        Action::Page(Page::Send),
                    ))
                    .child(self.action_card(
                        "Receive",
                        DOWNLOAD,
                        "Receive files",
                        "Check where files will be saved",
                        None,
                        Action::Page(Page::Receive),
                    )),
            )
            .child(
                row().justify_center().child(
                    self.link(
                        "device-list",
                        "Nearby laptops",
                        Some(PC),
                        Action::Page(Page::Devices),
                    )
                    .debug_selector(|| "device-list".into()),
                ),
            )
    }

    pub fn receive(&self, peer: &str) -> Div {
        let wait_hint = if peer.is_empty() {
            "Choose Send files on the other laptop to start a transfer.".to_owned()
        } else {
            format!("Choose Send files on {peer} to start a transfer.")
        };
        col()
            .w_full()
            .max_w(px(660.))
            .gap(px(18.))
            .child(
                col()
                    .items_center()
                    .gap(px(10.))
                    .py(px(16.))
                    .child(glyph(DOWNLOAD, 32., self.p.icon_muted))
                    .child(self.busy("receive-spinner", "Waiting for files…"))
                    .child(self.sub(wait_hint).max_w(px(540.)).text_center()),
            )
            .child(
                self.card()
                    .child(self.section("Save location"))
                    .child(self.destination())
                    .child(self.divider())
                    .child(
                        row()
                            .gap(px(8.))
                            .child(glyph(SHIELD, 16., self.p.icon_muted))
                            .child(
                                self.sub(if self.d.prefs.auto {
                                    "Transfers from trusted devices are accepted automatically."
                                } else {
                                    "You’ll review each transfer before saving files."
                                })
                                .flex_1(),
                            ),
                    ),
            )
    }
}
