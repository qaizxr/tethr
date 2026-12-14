use super::primitives::Ui;
use crate::{
    app::{Action, Desktop, Page},
    art::{BOLT, DISCOVERY, DOWNLOAD, LAN, PC, SHIELD, UPLOAD, WIFI, glyph},
};
use rune::{El, Icon, col, el, row};
use tethr::adapters::LinkKind;

fn network_icon(kind: LinkKind) -> &'static Icon {
    match kind {
        LinkKind::Wifi => &WIFI,
        LinkKind::Usb => &BOLT,
        LinkKind::Ethernet => &LAN,
    }
}

pub(super) struct Discovery<'a> {
    pub adapter: &'a tethr::adapters::Adapter,
    pub port: u16,
    pub ready: bool,
    pub attempting: bool,
    pub slow: bool,
    pub peers: &'a [tethr::network::Peer],
    pub found: &'a [crate::link::DiscoveredPeer],
}

impl Ui<'_> {
    pub fn discovery(&self, status: &str, hint: &str) -> El {
        col()
            .items_center()
            .gap(10.0)
            .py(6.0)
            .child(glyph(&DISCOVERY, 132.0, self.k.c.icon_muted))
            .child(self.busy(status))
            .child(self.sub(hint))
    }

    pub(super) fn devices(&self, discovery: Option<Discovery<'_>>) -> El {
        let mut page = col().w_full().max_w(660.0).gap(16.0);
        let Some(active) = discovery else {
            return page.child(self.empty_state(
                PC,
                "No active connection",
                "Choose a connection to find nearby laptops.",
            ));
        };
        let attempting = active.attempting;
        let searching = active.peers.is_empty() && active.found.is_empty();
        let address = format!("{}:{}", active.adapter.ip, active.port);
        let adapter = active.adapter;
        let mut local = row()
            .gap(12.0)
            .center_y()
            .child(self.symbol(network_icon(adapter.kind)))
            .child(
                col()
                    .min_w(0.0)
                    .grow(1.0)
                    .shrink()
                    .gap(3.0)
                    .child(self.label(self.s.prefs.name.clone()).truncate())
                    .child(
                        self.sub(format!("{} · {}", adapter.name, adapter.speed_label()))
                            .truncate(),
                    ),
            );
        if active.ready {
            local = local
                .child(self.mono_addr(address.clone()).key("local-address"))
                .child(
                    rune_kit::CopyButton::new(address)
                        .show_label(true)
                        .label("Copy address")
                        .copied_label("Copied")
                        .help("Copy local IP address and port")
                        .bind(&self.s.copy_addr, |s: &mut Desktop| &mut s.copy_addr)
                        .build(self.k)
                        .key("copy-address"),
                );
        }
        if searching && !self.s.network_details {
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
            page = page.child(self.discovery(status, hint).key("search-status"));
        } else if attempting || searching {
            page = page.child(self.busy(if attempting {
                "Connecting to laptop…"
            } else if active.ready {
                "Searching for laptops…"
            } else {
                "Starting server…"
            }));
        }
        if !searching {
            let mut devices = col().gap(10.0).child(self.title("Nearby laptops"));
            for (i, peer) in active.peers.iter().enumerate() {
                let trailing = row()
                    .gap(10.0)
                    .center_y()
                    .child(
                        rune_kit::Badge::new("Connected")
                            .variant(rune_kit::BadgeVariant::Success)
                            .build(self.k),
                    )
                    .child(
                        self.button("Select", None, Action::Choose(i), false)
                            .key(format!("choose-{i}")),
                    );
                devices = devices.child(
                    self.card()
                        .key(format!("peer-{}", peer.id))
                        .child(self.media_row(
                            self.symbol(PC),
                            peer.name.clone(),
                            peer.addr.ip().to_string(),
                            trailing,
                        )),
                );
            }
            for (i, peer) in active.found.iter().enumerate() {
                if active.peers.iter().any(|p| p.addr == peer.addr) {
                    continue;
                }
                let trailing = if attempting {
                    el()
                } else {
                    self.button("Connect", None, Action::Connect(peer.addr), true)
                        .key(format!("connect-{i}"))
                };
                devices = devices.child(
                    self.card()
                        .key(format!("found-{}", peer.addr))
                        .child(self.media_row(
                            self.symbol(PC),
                            peer.name.clone(),
                            peer.addr.ip().to_string(),
                            trailing,
                        )),
                );
            }
            page = page.child(devices);
        }
        let mut network = self.card().child(local);
        if active.ready && !attempting {
            let mut options = row()
                .center_y()
                .justify_between()
                .gap(10.0)
                .child(self.label(if self.s.network_details {
                    "Other laptop’s address"
                } else if searching {
                    "Can’t find the other laptop?"
                } else {
                    "Connect another laptop"
                }));
            options = options.child(
                self.button(
                    if self.s.network_details {
                        "Hide IP entry"
                    } else {
                        "Connect using IP"
                    },
                    Some(&LAN),
                    Action::ToggleNetwork,
                    false,
                )
                .key("toggle-network"),
            );
            network = network.child(self.divider()).child(options);
            if self.s.network_details {
                network =
                    network
                        .child(self.sub(
                            "Enter the IP address and port shown in Tethr on the other laptop.",
                        ))
                        .child(
                            row()
                                .gap(8.0)
                                .center_y()
                                .child(
                                    el().grow(1.0)
                                        .min_w(0.0)
                                        .shrink()
                                        .child(self.manual_field()),
                                )
                                .child(
                                    self.button("Connect", None, Action::Manual, true)
                                        .key("manual-connect"),
                                ),
                        );
            } else if searching && active.slow {
                network = network.child(self.sub("Check the cable or Wi-Fi network. On a trusted network, allow Tethr through Windows Firewall.").w_full().wrap_anywhere());
            }
        }
        page.child(network)
    }

    pub fn adapters(&self) -> El {
        let mut page = col().gap(14.0).child(
            row()
                .center_y()
                .justify_between()
                .child(self.page_title("Choose a connection").key("adapter-heading"))
                .child(self.button("Refresh adapters", None, Action::Refresh, false)),
        );
        if self.s.adapters.is_empty() {
            return page.child(self.empty_state(
                &LAN,
                "No connections found",
                "Plug in Ethernet or join a trusted Wi-Fi network, then refresh.",
            ));
        }
        let fastest = self
            .s
            .adapters
            .iter()
            .filter(|a| !a.is_wifi() && a.speed != u64::MAX)
            .map(|a| a.speed)
            .max()
            .unwrap_or(0);
        for (i, a) in self.s.adapters.iter().enumerate() {
            let best = !a.is_wifi() && fastest > 0 && a.speed == fastest;
            let mut trailing = row().gap(10.0).center_y();
            if best {
                trailing = trailing.child(
                    rune_kit::Badge::new("Fastest")
                        .variant(rune_kit::BadgeVariant::Accent)
                        .build(self.k),
                );
            }
            trailing = trailing.child(
                self.button("Start server", None, Action::Start(a.clone()), best)
                    .key(format!("use-{i}")),
            );
            page = page.child(
                self.card()
                    .key(format!("adapter-{}", a.ip))
                    .child(self.media_row(
                        self.symbol(network_icon(a.kind)),
                        a.name.clone(),
                        format!("{} · {}", a.ip, a.speed_label()),
                        trailing,
                    )),
            );
        }
        page.child(self.sub("Use Wi-Fi only on a trusted network. USB-C requires USB4 or Thunderbolt networking on both laptops.").w_full().wrap_anywhere())
    }

    pub fn ready(&self, peer: &str, detail: &str) -> El {
        col()
            .w_full()
            .max_w(660.0)
            .gap(18.0)
            .child(
                col()
                    .items_center()
                    .gap(8.0)
                    .child(crate::art::connection_art(self.k))
                    .child(
                        self.page_title(peer)
                            .truncate()
                            .max_w(520.0)
                            .help(peer.to_owned()),
                    )
                    .child(
                        row()
                            .center_y()
                            .gap(6.0)
                            .child(glyph(&SHIELD, 16.0, self.k.c.success.fg))
                            .child(self.sub(format!("Encrypted connection · {detail}"))),
                    ),
            )
            .child(
                row()
                    .gap(12.0)
                    .items_stretch()
                    .child(self.action_card(
                        "Send",
                        &UPLOAD,
                        "Send files",
                        "Choose files or folders to send",
                        None,
                        Action::Page(Page::Send),
                    ))
                    .child(self.action_card(
                        "Receive",
                        &DOWNLOAD,
                        "Receive files",
                        "Check where files will be saved",
                        None,
                        Action::Page(Page::Receive),
                    )),
            )
            .child(
                row().justify_center().child(
                    self.link("Nearby laptops", Some(PC), Action::Page(Page::Devices))
                        .key("device-list"),
                ),
            )
    }

    pub fn receive(&self, peer: &str) -> El {
        col()
            .w_full()
            .max_w(660.0)
            .gap(18.0)
            .child(
                col()
                    .items_center()
                    .gap(10.0)
                    .py(16.0)
                    .child(glyph(&DOWNLOAD, 32.0, self.k.c.icon_muted))
                    .child(self.busy("Waiting for files…"))
                    .child(
                        self.sub(format!("Choose Send files on {peer} to start a transfer."))
                            .max_w(540.0)
                            .truncate()
                            .help(peer.to_owned()),
                    ),
            )
            .child(
                self.card()
                    .child(self.section("Save location"))
                    .child(self.destination())
                    .child(self.divider())
                    .child(
                        row()
                            .gap(8.0)
                            .center_y()
                            .child(glyph(&SHIELD, 16.0, self.k.c.icon_muted))
                            .child(
                                self.sub(if self.s.prefs.auto {
                                    "Transfers from trusted devices are accepted automatically."
                                } else {
                                    "You’ll review each transfer before saving files."
                                })
                                .grow(1.0),
                            ),
                    ),
            )
    }
}
