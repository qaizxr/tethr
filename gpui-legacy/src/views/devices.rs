use super::primitives::{View, col, row};
use crate::{
    app::{Action, Page},
    art::{BACK, BOLT, CHEVRON_RIGHT, DOWNLOAD, LAN, PC, SHIELD, UPLOAD, WIFI, icon},
};
use gpui::{Div, FontWeight, div, prelude::*, px, rgb};
use tethr::adapters::LinkKind;

impl View<'_, '_> {
    pub fn devices(&self) -> Div {
        let d = self.d;
        let active = d.link.running();
        let peers = active.map_or(&[][..], |s| s.peers.as_slice());
        let found = active.map_or(&[][..], |s| s.found.as_slice());
        let attempting = active.is_some_and(|s| s.pair_attempt.is_some());
        let ready = active.is_some_and(|s| s.ready);
        let back_button = if d.setup_speed {
            self.link("back-home", "Back to speed test", BACK, Action::Back)
        } else {
            self.link("back-home", "Back", BACK, Action::Page(Page::Home))
        };

        let mut list = col()
            .gap(px(16.))
            .child(
                row()
                    .justify_between()
                    .items_center()
                    .child(self.title("Nearby devices"))
                    .child(back_button),
            )
            .child(self.sub("Open Tethr on the other laptop and choose the same connection."));

        let searching = peers.is_empty() && found.is_empty();
        if searching || attempting {
            let status = if attempting {
                "Connecting…"
            } else if ready {
                "Searching for laptops…"
            } else {
                "Starting server…"
            };
            let slow_discovery = searching
                && active.is_some_and(|s| s.started_at.elapsed().as_secs() >= 7);
            list = list.child(
                self.card().child(
                    row()
                        .gap(px(12.))
                        .child(self.symbol(PC, self.p.icon, 40.))
                        .child(
                            col()
                                .gap(px(2.))
                                .flex_1()
                                .min_w_0()
                                .child(self.label(status))
                                .when(slow_discovery, |s| {
                                    s.child(self.sub(
                                        "Check the cable or Wi-Fi network and allow Tethr through Windows Firewall on your trusted network.",
                                    ))
                                }),
                        ),
                ),
            );
        }

        for (i, peer) in peers.iter().enumerate() {
            list = list.child(self.card().child(self.media_row(
                self.symbol(PC, self.p.icon, 40.),
                peer.name.clone(),
                format!("{} · Connected", peer.addr.ip()),
                self.button(("choose", i), "Select", "", Action::Choose(i), false),
            )));
        }

        for (i, peer) in found.iter().enumerate() {
            if peers.iter().any(|p| p.addr == peer.addr) {
                continue;
            }
            list = list.child(self.card().child(self.media_row(
                self.symbol(PC, self.p.icon, 40.),
                peer.name.clone(),
                peer.addr.ip().to_string(),
                div().when(!attempting, |s| {
                    s.child(self.button(
                        ("connect", i),
                        "Connect",
                        "",
                        Action::Connect(peer.addr),
                        true,
                    ))
                }),
            )));
        }

        list.child(self.link(
            "manual-toggle",
            if d.network_details {
                "Hide network details"
            } else {
                "Connect using IP"
            },
            LAN,
            Action::ToggleNetwork,
        ))
        .when(d.network_details, |s| {
            s.child(
                self.card()
                    .child(self.label("Connect using IP"))
                    .child(self.sub(
                        "Enter the address shown on the other laptop, including its port.",
                    ))
                    .when_some(active.filter(|a| a.ready), |s, a| {
                        s.child(
                            row()
                                .justify_between()
                                .child(self.label(format!(
                                    "This laptop   {}:{}",
                                    a.adapter.ip, a.port
                                )))
                                .child(self.button(
                                    "copy-address",
                                    "Copy address",
                                    "",
                                    Action::CopyAddress,
                                    false,
                                )),
                        )
                    })
                    .child(
                        row()
                            .child(div().flex_1().child(d.manual.clone()))
                            .child(self.button("manual", "Connect", "", Action::Manual, true)),
                    ),
            )
        })
    }

    pub fn adapters(&self) -> Div {
        let d = self.d;
        let mut list = col()
            .child(
                self.title("Choose a connection")
                    .debug_selector(|| "adapter-heading".into()),
            )
            .child(self.sub(
                "Use a direct cable for the fastest transfer. Choose Wi-Fi only on a trusted network.",
            ));
        if d.adapters.is_empty() {
            list = list.child(self.card().child(self.media_row(
                self.symbol(PC, self.p.icon, 40.),
                "No connections found",
                "Plug in Ethernet or connect to Wi-Fi, then refresh adapters.",
                div(),
            )));
        }
        let fastest = d
            .adapters
            .iter()
            .filter(|a| !a.is_wifi() && a.speed != u64::MAX)
            .map(|a| a.speed)
            .max()
            .unwrap_or(0);
        for (i, a) in d.adapters.iter().enumerate() {
            let glyph = match a.kind {
                LinkKind::Wifi => WIFI,
                LinkKind::Usb => BOLT,
                LinkKind::Ethernet => LAN,
            };
            let is_fastest = !a.is_wifi() && fastest > 0 && a.speed == fastest;
            list = list.child(self.card().child(self.media_row(
                self.symbol(glyph, self.p.icon, 40.),
                a.name.clone(),
                format!("{}   ·   {}", a.ip, a.speed_label()),
                row()
                    .gap(px(8.))
                    .when(is_fastest, |s| {
                        s.child(
                            div()
                                .h(px(16.))
                                .px(px(6.))
                                .rounded(px(2.))
                                .bg(rgb(self.p.accent))
                                .flex()
                                .items_center()
                                .justify_center()
                                .flex_shrink_0()
                                .text_size(px(11.))
                                .line_height(px(11.))
                                .font_weight(FontWeight(530.))
                                .text_color(rgb(0x080808))
                                .child("Fastest"),
                        )
                    })
                    .child(self.button(
                        ("use", i),
                        "Start server",
                        "",
                        Action::Start(a.clone()),
                        is_fastest,
                    )),
            )));
        }
        list.child(self.sub(
            "For USB-C, both computers need compatible USB4 or Thunderbolt networking. A regular charging cable won't create a link.",
        ))
        .child(row().child(self.button(
            "rescan",
            "Refresh adapters",
            "",
            Action::Refresh,
            false,
        )))
    }

    pub fn ready(&self, peer: &str) -> Div {
        let hover = self.p.hover_fill();
        let pressed = self.p.pressed_fill();
        let mut actions = col()
            .gap(px(2.))
            .p(px(4.))
            .rounded(px(8.))
            .bg(rgb(self.p.card()));
        for (label, glyph, page, description) in [
            ("Send", UPLOAD, Page::Send, "Choose files or folders"),
            ("Receive", DOWNLOAD, Page::Receive, "View or change the save location"),
        ] {
            actions = actions.child(
                self.click(label, Action::Page(page))
                    .debug_selector(move || label.into())
                    .w_full()
                    .h(px(64.))
                    .px(px(14.))
                    .gap(px(14.))
                    .rounded(px(6.))
                    .justify_start()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(pressed))
                    .child(icon(glyph, 20., self.p.icon))
                    .child(
                        col()
                            .flex_1()
                            .gap(px(1.))
                            .child(self.label(label))
                            .child(self.sub(description)),
                    )
                    .child(icon(CHEVRON_RIGHT, 14., self.p.text_faint)),
            );
        }
        col()
            .child(
                row()
                    .justify_between()
                    .items_center()
                    .child(self.title("File transfer"))
                    .child(self.link("back-home", "Back", BACK, Action::Page(Page::Home))),
            )
            .child(
                row()
                    .child(icon(PC, 20., self.p.icon))
                    .child(
                        col()
                            .gap(px(1.))
                            .min_w_0()
                            .flex_1()
                            .child(self.label(peer.to_owned()).truncate())
                            .child(self.sub("Connected and encrypted")),
                    )
                    .child(
                        self.link("devices", "Devices", PC, Action::Page(Page::Devices))
                            .debug_selector(|| "device-list".into()),
                    ),
            )
            .child(actions)
    }

    pub fn receive(&self, peer: &str) -> Div {
        col()
            .child(
                row()
                    .gap(px(12.))
                    .items_center()
                    .child(self.symbol(DOWNLOAD, self.p.icon, 44.))
                    .child(
                        col()
                            .gap(px(2.))
                            .child(self.title("Receive"))
                            .child(self.sub(format!("Waiting for files from {peer}…"))),
                    ),
            )
            .child(self.card().child(self.destination()))
            .child(
                self.card().child(
                    row()
                        .gap(px(12.))
                        .items_center()
                        .child(icon(SHIELD, 20., self.p.icon))
                        .child(
                            self.sub(if self.d.prefs.auto {
                                "Trusted transfers are accepted automatically."
                            } else {
                                "You'll be asked to approve incoming transfers."
                            })
                            .flex_1(),
                        ),
                ),
            )
    }
}
