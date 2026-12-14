use super::{
    format::{bytes, duration, speed},
    primitives::{View, col, row, text},
};
use crate::{
    app::Action,
    art::{CHECK, CLOSE, FOLDER, GAUGE, LAN, PC, graph, icon, speedometer},
    prefs::{JobKind, SpeedTab},
    transfers::DiskBench,
};
use gpui::{Animation, Div, FontWeight, div, prelude::*, px, rgb};
use std::time::Duration;

impl View<'_, '_> {
    pub fn speed_test(&self, peer: String) -> Div {
        let d = self.d;
        let active_peer = d.link.current_peer();
        let running = d
            .transfers
            .jobs
            .iter()
            .rev()
            .find(|j| j.kind == JobKind::SpeedTest && j.is_active());
        let finished = d.transfers.jobs.iter().rev().find(|j| {
            j.kind == JobKind::SpeedTest
                && !j.is_active()
                && active_peer.is_some_and(|p| p.id == j.peer.id)
        });

        let header = row()
            .flex_wrap()
            .justify_between()
            .items_center()
            .gap(px(12.))
            .child(self.title("Speed test"))
            .child(
                self.segment_track(
                    row()
                        .gap(px(2.))
                        .child(self.choice(
                            "network-tab",
                            "Network",
                            GAUGE,
                            Action::SpeedTab(SpeedTab::Network),
                            d.speed_tab == SpeedTab::Network,
                        ))
                        .child(
                            self.choice(
                                "drive-tab",
                                "Local drive",
                                FOLDER,
                                Action::SpeedTab(SpeedTab::Drive),
                                d.speed_tab == SpeedTab::Drive,
                            )
                            .debug_selector(|| "drive-tab".into()),
                        ),
                )
                .debug_selector(|| "test-tabs".into()),
            );

        let page = col().gap(px(16.)).child(header);
        if d.speed_tab == SpeedTab::Drive {
            return self.drive_speed_panel(page);
        }

        let mut net = self.card().p(px(20.)).gap(px(16.));
        if peer.is_empty() && running.is_none() {
            let serving = d.link.is_running();
            return page.child(
                net.items_center()
                    .py(px(28.))
                    .child(speedometer(
                        0.0,
                        "—",
                        if serving {
                            "Waiting for another laptop"
                        } else {
                            "Connect a laptop to test"
                        },
                        &self.p,
                    ))
                    .child(
                        row()
                            .flex_wrap()
                            .justify_center()
                            .gap(px(10.))
                            .child(
                                self.button(
                                    "speed-connect",
                                    if serving {
                                        "Open Devices"
                                    } else {
                                        "Choose network"
                                    },
                                    if serving { PC } else { LAN },
                                    Action::SetupSpeed,
                                    true,
                                )
                                .debug_selector(|| "speed-connect".into()),
                            )
                            .child(self.link(
                                "offline-drive",
                                "Test local drive",
                                FOLDER,
                                Action::SpeedTab(SpeedTab::Drive),
                            )),
                    ),
            );
        }

        let target = running.map(|j| j.peer.name.clone()).unwrap_or(peer);
        let rate = running
            .map(|j| j.speed)
            .or_else(|| finished.filter(|j| j.is_complete()).map(|j| j.speed))
            .unwrap_or(0.0);
        // Scale speedometer against adapter link speed (or 1 Gbps floor) so the arc fills naturally.
        let max_bps = d
            .link
            .active_adapter()
            .map(|a| (a.speed as f64 / 8.0).max(125_000_000.0))
            .unwrap_or(125_000_000.0);
        let frac = if rate > 0.0 {
            (rate / max_bps).clamp(0.04, 1.0) as f32
        } else {
            0.0
        };
        let primary_val = if rate > 0.0 {
            speed(rate, d.prefs.gbits)
        } else {
            "0.0".to_owned()
        };
        let sub_val = if rate > 0.0 {
            speed(rate, !d.prefs.gbits)
        } else {
            format!("Target · {target}")
        };

        net = net.child(
            row()
                .justify_between()
                .items_center()
                .child(
                    col()
                        .gap(px(2.))
                        .flex_1()
                        .min_w_0()
                        .child(self.label(target).truncate())
                        .when_some(d.link.active_adapter(), |s, a| {
                            s.child(
                                self.sub(format!("{} · {}", a.name, a.speed_label()))
                                    .truncate(),
                            )
                        }),
                )
                .child(self.segment_track(
                    row()
                        .gap(px(2.))
                        .child(self.choice(
                            "units-mb",
                            "MB/s",
                            "",
                            Action::SetUnits(false),
                            !d.prefs.gbits,
                        ))
                        .child(self.choice(
                            "units-gb",
                            "Gbps",
                            "",
                            Action::SetUnits(true),
                            d.prefs.gbits,
                        )),
                )),
        );

        let peers = d.link.peers();
        let selected_idx = d.link.running().map_or(0, |s| s.selected_peer);
        if peers.len() > 1 && running.is_none() {
            let mut devices = row().flex_wrap().gap(px(2.));
            for (i, p) in peers.iter().enumerate() {
                devices = devices.child(self.choice(
                    ("test-peer", i),
                    &p.name,
                    PC,
                    Action::Choose(i),
                    i == selected_idx,
                ));
            }
            net = net.child(row().child(self.segment_track(devices)));
        }

        net = net.child(
            div()
                .flex()
                .justify_center()
                .child(speedometer(frac, primary_val, sub_val, &self.p)),
        );

        if let Some(j) = running {
            net = net
                .child(graph(&j.samples, self.p.accent))
                .child(
                    row()
                        .justify_between()
                        .items_center()
                        .child(self.sub(format!(
                            "{} sent · {}",
                            bytes(j.done),
                            duration(j.started.elapsed().as_secs_f64())
                        )))
                        .child(self.button(
                            format!("cancel-speed{}", j.id),
                            "Stop",
                            CLOSE,
                            Action::Cancel(j.id),
                            false,
                        )),
                );
        } else if let Some(j) = finished {
            if j.is_complete() {
                net = net
                    .child(graph(&j.samples, self.p.accent))
                    .child(
                        row()
                            .justify_center()
                            .gap(px(8.))
                            .child(icon(CHECK, 15., self.p.success))
                            .child(self.sub(format!(
                                "Average over {} · {} transferred",
                                duration(j.elapsed),
                                bytes(j.done)
                            ))),
                    );
            } else {
                net = net.child(
                    row()
                        .justify_center()
                        .gap(px(8.))
                        .child(icon(CLOSE, 15., self.p.warning))
                        .child(
                            text(j.result.clone().unwrap_or_default(), 13., self.p.warning)
                                .font_weight(FontWeight(530.))
                                .truncate(),
                        ),
                );
            }
        }

        if running.is_none() {
            net = net.child(
                row().justify_center().child(
                    self.button(
                        "run",
                        if finished.is_some() {
                            "Run again"
                        } else {
                            "Start test"
                        },
                        GAUGE,
                        Action::Benchmark,
                        true,
                    )
                    .debug_selector(|| "speed-run".into()),
                ),
            );
        }
        page.child(net)
    }

    fn drive_speed_panel(&self, page: Div) -> Div {
        let d = self.d;
        let gauge_el = if d.disk.is_running() {
            let gauge = div()
                .flex()
                .justify_center()
                .child(speedometer(0.65, "…", "Testing drive", &self.p));
            self.maybe_animate(
                gauge,
                "drive-pulse",
                Animation::new(Duration::from_millis(900))
                    .repeat()
                    .with_easing(gpui::pulsating_between(0.45, 1.0)),
                |el, t| el.opacity(t),
            )
        } else {
            let (frac, val, sub) = match &d.disk {
                DiskBench::Finished(Ok(v)) => (0.85, "DONE".to_owned(), v.clone()),
                DiskBench::Finished(Err(_)) => {
                    (0.0, "ERR".to_owned(), "Drive test failed".to_owned())
                }
                _ => (0.0, "0.0".to_owned(), "Ready to test".to_owned()),
            };
            div()
                .flex()
                .justify_center()
                .child(speedometer(frac, val, sub, &self.p))
                .into_any_element()
        };

        let mut store = self
            .card()
            .p(px(20.))
            .gap(px(16.))
            .child(self.destination())
            .child(gauge_el);
        if !d.disk.is_running() {
            if let Some(Err(error)) = d.disk.result() {
                store = store.child(
                    row()
                        .p(px(12.))
                        .rounded(px(8.))
                        .bg(rgb(self.p.layer_hi))
                        .child(icon(CLOSE, 16., self.p.warning))
                        .child(text(
                            format!("Drive test failed: {error}"),
                            13.,
                            self.p.warning,
                        )),
                );
            }
            store = store.child(
                row().justify_center().child(
                    self.button(
                        "disk",
                        if d.disk.result().is_some() {
                            "Run again"
                        } else {
                            "Test drive"
                        },
                        GAUGE,
                        Action::Disk,
                        true,
                    )
                    .debug_selector(|| "drive-run".into()),
                ),
            );
        }
        page.child(store)
    }
}
