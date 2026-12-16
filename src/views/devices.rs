use super::primitives::{View, col, hint_tooltip, row, txt};
use crate::{
    app::Action,
    art::{CHECK, COPY, PC, WIFI, WIFI_DIRECT, discovery_art, glyph},
    link::ActiveServer,
};
use gpui::{Div, SharedString, TimedTransformation, Transformation, div, prelude::*, px, svg};
use gpui_kit::component::{alert::Alert, input::Input};
use std::time::Duration;
use tethr::adapters::LinkKind;

impl View<'_, '_> {
    pub fn discovery(&self, status: &str, hint: &str) -> Div {
        col()
            .items_center()
            .gap(px(10.))
            .py(px(6.))
            .child(discovery_art(116., self.th.muted_foreground))
            .child(self.busy("discovery-spinner", status.to_owned()))
            .child(self.sub(hint.to_owned()).max_w(px(440.)).text_center())
    }

    /// Animated radar for the Wi-Fi search screen: concentric rings, a
    /// rotating sweep wedge, and the Wi-Fi mark at the centre. The sweep
    /// is a timed SVG rotation; reduced-motion prefs freeze it.
    pub fn radar(&self) -> Div {
        let accent = self.th.blue_light;
        const SIZE: f32 = 176.;
        let ring = |d: f32, alpha: f32| {
            div()
                .absolute()
                .left(px((SIZE - d) / 2.))
                .top(px((SIZE - d) / 2.))
                .size(px(d))
                .rounded_full()
                .border_1()
                .border_color(self.th.muted_foreground.opacity(alpha))
        };
        const SWEEP: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><path d="M72 72 L62 4 L82 4 Z" fill="black"/></svg>"#;
        let mut sweep = svg()
            .data(SWEEP)
            .absolute()
            .left_0()
            .top_0()
            .size(px(SIZE))
            .flex_shrink_0()
            .text_color(accent.opacity(0.38));
        if !self.d.prefs.reduce_motion {
            sweep = sweep.with_timed_transformation(TimedTransformation::rotation(
                Duration::from_millis(2600),
                Transformation::default(),
            ));
        }
        div()
            .relative()
            .size(px(SIZE))
            .flex_shrink_0()
            .child(ring(SIZE, 0.32))
            .child(ring(122., 0.5))
            .child(ring(68., 0.75))
            .child(sweep)
            .child(
                div()
                    .absolute()
                    .left(px((SIZE - 44.) / 2.))
                    .top(px((SIZE - 44.) / 2.))
                    .size(px(44.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(self.th.muted.opacity(0.55))
                    .border_1()
                    .border_color(self.th.border)
                    .child(glyph(WIFI, 20., accent)),
            )
    }

    fn wifi_searching_block(&self, title: &str, sub: &str) -> Div {
        col()
            .w_full()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(18.))
            .py(px(28.))
            .debug_selector(|| "search-status".into())
            .child(self.radar())
            .child(txt(title, 19., 620., 26., self.th.foreground).text_center())
            .child(self.sub(sub.to_owned()).text_center().max_w(px(440.)))
    }

    /// The Wi-Fi screen: searching starts as soon as the screen opens.
    /// Radar and status sit in the centre; Wi-Fi Direct and manual
    /// address entry are options along the bottom.
    pub(super) fn wifi_search_page(&self) -> Div {
        let mut page = col().w_full().h_full().gap(px(18.));
        if let Some(banner) = self.faster_cable_banner() {
            page = page.child(banner);
        }
        let Some(active) = self.d.link.running() else {
            // Auto-start is pending (or in connection backoff): show the
            // searching state regardless, with Wi-Fi Direct available.
            return page
                .child(self.wifi_searching_block(
                    "Searching for other laptop",
                    "Open Tethr on the other laptop, same network.",
                ))
                .child(
                    self.panel().child(
                        row()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap(px(10.))
                            .px(px(16.))
                            .py(px(10.))
                            .child(self.sub("No network needed with Wi-Fi Direct."))
                            .child(
                                self.link(
                                    "wifi-direct",
                                    "Wi-Fi Direct",
                                    Some(WIFI_DIRECT),
                                    Action::DirectSearch,
                                )
                                .debug_selector(|| "wifi-direct".into()),
                            ),
                    ),
                );
        };

        let attempting = active.pair_attempt.is_some();
        let searching = active.peers.is_empty() && active.found.is_empty();
        let slow = active.started_at.elapsed().as_secs() >= 7;

        if self.d.browsing_devices && !active.peers.is_empty() {
            page = page
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .gap(px(12.))
                        .child(self.sub("Pick a laptop below to send files to it."))
                        .child(
                            self.button(
                                "done-browsing",
                                "Done",
                                None,
                                Action::ToggleDevices,
                                false,
                            )
                            .debug_selector(|| "done-browsing".into()),
                        ),
                )
                .child(self.panel().child(self.device_rows(active)));
        } else if searching {
            let (title, sub) = if attempting {
                (
                    "Connecting…",
                    "Confirm the 6-digit code on both laptops.",
                )
            } else if !active.ready {
                (
                    "Searching for other laptop",
                    "Preparing this laptop for nearby connections.",
                )
            } else if slow {
                (
                    "Searching for other laptop",
                    "Still looking — same network on both laptops, and Tethr open on both.",
                )
            } else {
                (
                    "Searching for other laptop",
                    "Open Tethr on the other laptop, same network.",
                )
            };
            page = page.child(self.wifi_searching_block(title, sub));
        } else {
            page = page
                .child(
                    col()
                        .gap(px(8.))
                        .child(div().px(px(4.)).child(self.section("Nearby laptops")))
                        .child(self.panel().child(self.device_rows(active))),
                );
        }

        if active.ready && !attempting {
            // Pin the options to the bottom of the screen. The searching
            // block already flexes; this spacer covers the device-list
            // state.
            page = page
                .child(div().flex_1())
                .child(self.panel().child(self.search_options_content()));
        }
        page
    }

    pub fn faster_cable_banner(&self) -> Option<Div> {
        let wired = self.d.faster_wired_adapter()?;
        let kind_name = match wired.kind {
            LinkKind::Ethernet => "Ethernet",
            LinkKind::Usb => "Thunderbolt",
            LinkKind::Wifi => return None,
        };
        Some(
            div().debug_selector(|| "faster-cable-banner".into()).child(
                row()
                    .w_full()
                    .gap(px(12.))
                    .items_center()
                    .child(
                        div().flex_1().child(
                            Alert::success(
                                "faster-cable-alert",
                                format!("{} — switch for faster transfers.", wired.summary()),
                            )
                            .title(format!("{kind_name} cable detected"))
                            .w_full(),
                        ),
                    )
                    .child(
                        self.button(
                            "switch-wired",
                            "Switch",
                            None,
                            Action::Start(wired.clone()),
                            true,
                        )
                        .debug_selector(|| "switch-wired".into()),
                    ),
            ),
        )
    }

    /// Connected and nearby laptop rows for the active connection.
    fn device_rows(&self, active: &ActiveServer) -> Div {
        let th = self.th;
        let attempting = active.pair_attempt.is_some();
        let mut rows = col().w_full();
        let mut first = true;

        for (i, peer) in active.peers.iter().enumerate() {
            if !first {
                rows = rows.child(self.inset_divider(16.));
            }
            first = false;
            let key = format!("choose-{i}");
            let selector = key.clone();
            rows = rows.child(
                row()
                    .w_full()
                    .px(px(16.))
                    .py(px(12.))
                    .gap(px(12.))
                    .hover(move |s| s.bg(th.accent.opacity(0.55)))
                    .child(self.symbol(PC))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(self.label(peer.name.clone()).truncate())
                            .child(self.xsmall("Connected", th.success)),
                    )
                    .child(
                        div().flex_shrink_0().child(
                            self.button(
                                SharedString::from(key),
                                "Open",
                                None,
                                Action::Choose(i),
                                false,
                            )
                            .debug_selector(move || selector.clone()),
                        ),
                    ),
            );
        }

        for (i, peer) in active.found.iter().enumerate() {
            if active.peers.iter().any(|known| known.addr == peer.addr) {
                continue;
            }
            if !first {
                rows = rows.child(self.inset_divider(16.));
            }
            first = false;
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
            rows = rows.child(
                row()
                    .w_full()
                    .px(px(16.))
                    .py(px(12.))
                    .gap(px(12.))
                    .hover(move |s| s.bg(th.accent.opacity(0.55)))
                    .child(self.symbol(PC))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(self.label(peer.name.clone()).truncate())
                            .child(self.xsmall("Nearby laptop", th.muted_foreground)),
                    )
                    .child(div().flex_shrink_0().child(trailing)),
            );
        }
        rows
    }

    /// Bottom options for an active connection: this laptop's address
    /// with Copy, plus manual address entry and Wi-Fi Direct.
    fn search_options_content(&self) -> Div {
        let th = self.th;
        let copied = self.d.is_address_copied();
        let mut left = row().gap(px(8.)).flex_1().min_w(px(180.));
        if let Some(address) = self.d.format_local_address() {
            left = left
                .child(self.xsmall("This laptop", th.muted_foreground))
                .child(
                    self.mono_addr(address)
                        .debug_selector(|| "local-address".into()),
                )
                .child(
                    self.link(
                        "copy-address",
                        if copied { "Copied" } else { "Copy" },
                        Some(if copied { CHECK } else { COPY }),
                        Action::CopyAddress,
                    )
                    .debug_selector(|| "copy-address".into())
                    .tooltip(hint_tooltip("Copy this laptop’s address")),
                );
        }
        let right = row()
            // Wide gap so Wi-Fi Direct's leading icon groups with its
            // own label instead of reading as part of "Enter address".
            .gap(px(12.))
            .flex_shrink_0()
            .child(
                self.link(
                    "toggle-network",
                    if self.d.network_details {
                        "Hide"
                    } else {
                        "Enter address"
                    },
                    None,
                    Action::ToggleNetwork,
                )
                .debug_selector(|| "toggle-network".into()),
            )
            .child(
                self.link(
                    "wifi-direct",
                    "Wi-Fi Direct",
                    Some(WIFI_DIRECT),
                    Action::DirectSearch,
                )
                .debug_selector(|| "wifi-direct".into()),
            );

        let mut content = col().w_full().child(
            row()
                .w_full()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .px(px(16.))
                .py(px(10.))
                .child(left)
                .child(right),
        );
        if self.d.network_details {
            content = content.child(self.inset_divider(16.)).child(
                col()
                    .w_full()
                    .px(px(16.))
                    .py(px(12.))
                    .gap(px(8.))
                    .child(self.xsmall(
                        "Enter the address shown on the other laptop:",
                        th.muted_foreground,
                    ))
                    .child(
                        row()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .debug_selector(|| "manual-address".into())
                                    .child(Input::new(&self.d.manual)),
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
                    ),
            );
        }
        content
    }

    pub fn nearby_laptops_section(&self) -> Div {
        let mut section = col().w_full().gap(px(10.));

        let Some(active) = self.d.link.running() else {
            return section;
        };

        let attempting = active.pair_attempt.is_some();
        let searching = active.peers.is_empty() && active.found.is_empty();
        let slow = active.started_at.elapsed().as_secs() >= 7;
        let kind_name = match active.adapter.kind {
            LinkKind::Ethernet => "Ethernet",
            LinkKind::Usb => "Thunderbolt",
            LinkKind::Wifi => "Wi-Fi",
        };

        if let Some(banner) = self.faster_cable_banner() {
            section = section.child(banner);
        }

        let mut card = self.panel();
        if searching {
            let (status, hint) = if attempting {
                (
                    "Connecting…".to_owned(),
                    "Confirm the 6-digit code on both laptops.".to_owned(),
                )
            } else if !active.ready {
                (
                    "Getting ready…".to_owned(),
                    "Preparing this laptop for nearby connections.".to_owned(),
                )
            } else if slow {
                (
                    "Still looking…".to_owned(),
                    "Same network on both laptops, and Tethr open on both.".to_owned(),
                )
            } else {
                let hint = match active.adapter.kind {
                    LinkKind::Ethernet => "Open Tethr on the other laptop.",
                    LinkKind::Usb => "Open Tethr on the other laptop.",
                    LinkKind::Wifi => "Open Tethr on the other laptop, same network.",
                };
                (
                    format!("Looking for the other laptop over {kind_name}…"),
                    hint.to_owned(),
                )
            };
            card = card.child(
                col()
                    .w_full()
                    .items_center()
                    .gap(px(8.))
                    .py(px(28.))
                    .px(px(20.))
                    .debug_selector(|| "search-status".into())
                    .child(self.busy("discovery-spinner", status))
                    .child(self.sub(hint).max_w(px(420.)).text_center()),
            );
        } else {
            card = card.child(self.device_rows(active));
        }

        if active.ready && !attempting {
            card = card
                .child(self.inset_divider(16.))
                .child(self.search_options_content());
        }

        section.child(card)
    }
}
