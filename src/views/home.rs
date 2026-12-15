use super::primitives::{View, col, hint_tooltip, row, txt};
use crate::{
    app::{Action, Page},
    art::{
        CHEVRON_RIGHT, CLOSE, Icon, LAN, PC, PLUG, POWER, SETTINGS, UPLOAD, WIFI, WIFI_DIRECT,
        discovery_art, glyph,
    },
};
use gpui::{Div, Stateful, div, prelude::*, px};
use tethr::{
    adapters::LinkKind,
    components::controls::{self, BadgeVariant, CalloutTone},
    theme::StateColors,
};

impl View<'_, '_> {
    #[allow(clippy::too_many_arguments)]
    fn connection_card(
        &self,
        id: &'static str,
        icon: Icon,
        title: &'static str,
        subtitle: String,
        detail: String,
        accent: StateColors,
        help: Option<&'static str>,
        action: Action,
    ) -> Stateful<Div> {
        // Footer verb slot: a badge when the adapter is ready/connected,
        // otherwise the plain-language outcome in text_base (constant
        // weight, so the footer never shifts between states).
        let status = match &action {
            Action::Start(a)
                if self
                    .d
                    .link
                    .active_adapter()
                    .is_some_and(|live| live.matches_endpoint(a))
                    && self.d.link.running().is_some_and(|s| s.ready) =>
            {
                // Listening shows a plain "Open" verb, not a badge: the
                // slot grammar is imperative ("Open"/"Set up"/"Search")
                // or a status badge, never an adjective.
                if self.d.link.peers().is_empty() {
                    Some(self.label("Open").into_any_element())
                } else {
                    Some(
                        controls::badge("Connected", BadgeVariant::Success, self.p)
                            .into_any_element(),
                    )
                }
            }
            Action::Start(_) => {
                Some(controls::badge("Ready", BadgeVariant::Success, self.p).into_any_element())
            }
            Action::DirectSearch => Some(self.label("Search").into_any_element()),
            _ => Some(self.label("Set up").into_any_element()),
        };
        // Primary choice row: large icon tile, title/subtitle/detail
        // stack, and the outcome verb/chevron trailing on the same
        // baseline — one choice per full-width row.
        let p = self.p;
        let tile = div()
            .size(px(if self.tall { 52. } else { 40. }))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(accent.bg)
            .rounded(px(8.))
            .group_hover(id, move |s| s.bg(accent.border))
            .child(glyph(icon, 24., accent.fg));
        let trailing = row()
            .gap(px(8.))
            .items_center()
            .flex_shrink_0()
            .children(status)
            .child(glyph(CHEVRON_RIGHT, 16., p.icon_base));
        let mut card = div()
            .id(id)
            .debug_selector(move || id.into())
            .group(id)
            .flex()
            .flex_col()
            .w_full()
            .p(px(if self.tall { 22. } else { 14. }))
            .bg(p.layer_01)
            .rounded(px(8.))
            .cursor_pointer()
            .focusable()
            .tab_stop(!self.inert)
            .focus_visible(move |s| s.border_1().border_color(p.border_focus))
            .hover(move |s| s.bg(p.layer_02))
            .active(move |s| s.bg(p.pressed))
            .on_click(self.cx.listener(move |this, _, w, cx| {
                this.act(action.clone(), w, cx);
            }))
            .child(
                row()
                    .w_full()
                    .gap(px(14.))
                    .items_center()
                    .child(tile)
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(self.metric(title).truncate())
                            .child(self.sub(subtitle).truncate())
                            .child(
                                self.xsmall(detail.clone(), p.text_faint)
                                    .id(format!("{id}-detail"))
                                    .truncate()
                                    .tooltip(hint_tooltip(detail)),
                            ),
                    )
                    .child(trailing),
            );
        if let Some(help) = help {
            card = card.tooltip(hint_tooltip(help));
        }
        card
    }

    pub(super) fn connection_notice(&self, kind: LinkKind) -> Div {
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
        let close = self
            .icon_button("close-notice", CLOSE, Action::Dismiss, "Close")
            .debug_selector(|| "close".into());

        if let Some(adapter) = kind.adapter(&self.d.adapters) {
            let trailing = row()
                .gap(px(6.))
                .child(
                    self.button(
                        "start-detected",
                        "Connect",
                        Some(POWER),
                        Action::Start(adapter.clone()),
                        true,
                    )
                    .debug_selector(|| "start-detected".into()),
                )
                .child(close);
            controls::callout(
                CalloutTone::Success,
                false,
                None,
                Some(format!("{name} is ready").into()),
                Some(format!("{} · {}", adapter.name, adapter.speed_label()).into()),
                None,
                Some(trailing.into_any_element()),
                self.p,
            )
            .debug_selector(|| "connection-notice".into())
        } else {
            let trailing = row()
                .gap(px(6.))
                .child(
                    self.button(
                        "check-again",
                        "Check again",
                        None,
                        Action::CheckConnection(kind),
                        false,
                    )
                    .debug_selector(|| "check-again".into()),
                )
                .child(close);
            controls::callout(
                CalloutTone::Neutral,
                false,
                None,
                Some(title.into()),
                Some(hint.into()),
                None,
                Some(trailing.into_any_element()),
                self.p,
            )
            .debug_selector(|| "connection-notice".into())
        }
    }

    fn wifi_direct(&self) -> Div {
        let mut page = col().w_full().max_w(px(600.)).gap(px(16.));
        if self.d.direct.is_busy() {
            let connecting = matches!(
                self.d.direct,
                crate::direct::DirectPicker::Connecting { .. }
            );
            return page
                .child(self.discovery(
                    if connecting {
                        "Connecting with Wi-Fi Direct…"
                    } else {
                        "Searching for paired laptops…"
                    },
                    "Keep Wi-Fi on and both laptops close together.",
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
            return page.child(self.discovery_empty());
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
                        )),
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
                        "Paired in Windows",
                        self.button(
                            gpui::SharedString::from(key),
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
            self.sub("Choose a laptop you trust, then compare the pairing code on both screens."),
        )
    }

    fn discovery_empty(&self) -> Div {
        col()
            .items_center()
            .gap(px(10.))
            .child(discovery_art(116., self.p.icon_muted))
            .child(self.title("No paired laptops found").text_center())
            .child(
                self.sub("Pair the laptops in Windows Settings, then search again.")
                    .text_center(),
            )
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
            )
    }

    pub fn home(&self) -> Div {
        if self.d.direct.is_open() {
            return self.wifi_direct();
        }
        let network = |id, kind: LinkKind, title: &'static str, icon| {
            let adapter = kind.adapter(&self.d.adapters);
            let action =
                adapter.map_or(Action::CheckConnection(kind), |a| Action::Start(a.clone()));
            let available = adapter.is_some();
            // Subtitle is the permanent requirement (short enough to never
            // truncate at default window size); adapter name/speed moves
            // to the footer detail line.
            let subtitle = match kind {
                LinkKind::Wifi => "Same trusted network",
                LinkKind::Usb => "USB4 or Thunderbolt",
                LinkKind::Ethernet => "Connect by cable",
            }
            .to_owned();
            let detail = adapter.map_or_else(
                || "No adapter detected".to_owned(),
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
            let accent = match kind {
                LinkKind::Wifi => self.p.mode_wifi,
                LinkKind::Usb => self.p.mode_usb,
                LinkKind::Ethernet => self.p.mode_ethernet,
            };
            self.connection_card(id, icon, title, subtitle, detail, accent, tip, action)
        };
        let direct = self.connection_card(
            "wifi-direct",
            WIFI_DIRECT,
            "Wi-Fi Direct",
            "Find a paired laptop".into(),
            "Requires Windows pairing.".into(),
            self.p.mode_direct,
            None,
            Action::DirectSearch,
        );
        let cards = col()
            .debug_selector(|| "connection-cards".into())
            .w_full()
            .gap(px(12.))
            .child(network("connection-wifi", LinkKind::Wifi, "Wi-Fi", WIFI))
            .child(network("connection-usb", LinkKind::Usb, "USB", PLUG))
            .child(network(
                "connection-ethernet",
                LinkKind::Ethernet,
                "Ethernet",
                LAN,
            ))
            .child(direct);
        let mut page = col()
            .debug_selector(|| "home-page".into())
            .w_full()
            .gap(px(18.))
            .child(
                col()
                    .gap(px(6.))
                    .child(txt("Connection mode", 24., 560., 32., self.p.text_base))
                    .child(self.sub("Choose how laptops connect. Files stay local.")),
            )
            .child(cards);

        let notice_el = self
            .d
            .connection_help
            .map(|kind| self.connection_notice(kind));
        let staged_el = (!self.d.staged.is_empty()).then(|| {
            let count = self.d.staged.paths.len();
            controls::callout(
                CalloutTone::Neutral,
                false,
                Some(glyph(UPLOAD, 16., self.p.icon_muted).into_any_element()),
                None,
                Some(
                    format!(
                        "{count} {} ready to send once you connect",
                        if count == 1 { "item" } else { "items" }
                    )
                    .into(),
                ),
                None,
                Some(
                    self.link("home-review", "Review", None, Action::Page(Page::Send))
                        .debug_selector(|| "home-review".into())
                        .into_any_element(),
                ),
                self.p,
            )
        });
        if self.tall {
            // Reserved notice slot inside the centered block: its height
            // is fixed at the two-callout size whether or not anything is
            // showing, so the cards never move when a notice appears or
            // is dismissed.
            let mut slot = div()
                .w_full()
                .min_h(px(172.))
                .flex()
                .flex_col()
                .gap(px(12.));
            if let Some(notice) = notice_el {
                slot = slot.child(notice);
            }
            if let Some(callout) = staged_el {
                slot = slot.child(callout);
            }
            page = page.child(slot);
        } else {
            if let Some(notice) = notice_el {
                page = page.child(notice);
            }
            if let Some(callout) = staged_el {
                page = page.child(callout);
            }
        }
        page
    }
}
