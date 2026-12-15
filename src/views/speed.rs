use super::{
    format::{bytes, duration, speed},
    primitives::{View, col, row, txt},
};
use crate::{
    app::Action,
    art::{CHECK, CLOSE, FOLDER, GAUGE, LAN, PC, glyph},
    prefs::{JobKind, SpeedTab},
    transfers::DiskBench,
};
use gpui::{Animation, Div, SharedString, div, prelude::*, px, relative};
use std::time::Duration;
use tethr::components::controls;

impl View<'_, '_> {
    fn gauge(&self, frac: f32, value: &str, sub: &str) -> Div {
        let ring = controls::progress_circle(frac, 164., 10., self.p.icon_accent, self.p.layer_03);
        let val_size = if value.len() >= 11 {
            15.
        } else if value.len() >= 9 {
            17.
        } else {
            20.
        };
        div()
            .relative()
            .size(px(164.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(ring)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .px(px(16.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(2.))
                    .child(
                        txt(
                            value.to_owned(),
                            val_size,
                            560.,
                            val_size + 4.,
                            self.p.text_base,
                        )
                        .whitespace_nowrap(),
                    )
                    .child(
                        txt(sub.to_owned(), 11., 440., 16., self.p.text_muted).whitespace_nowrap(),
                    ),
            )
    }

    fn tabs(&self) -> Div {
        self.page_tabs(
            "test-tabs",
            [
                ("Network", SpeedTab::Network),
                ("Local drive", SpeedTab::Drive),
            ]
            .map(|(name, tab)| (name, None, self.d.speed_tab == tab, Action::SpeedTab(tab))),
        )
    }

    fn units(&self) -> Div {
        self.segmented(
            "speed-units",
            vec![
                ("MB/s".into(), !self.d.prefs.gbits, Action::SetUnits(false)),
                ("Gbps".into(), self.d.prefs.gbits, Action::SetUnits(true)),
            ],
            true,
        )
    }

    pub fn speed_test(&self, active_peer: Option<&tethr::network::Peer>) -> Div {
        let running = self
            .d
            .transfers
            .jobs
            .iter()
            .rev()
            .find(|j| j.kind == JobKind::SpeedTest && j.is_active());
        let finished = self.d.transfers.jobs.iter().rev().find(|j| {
            j.kind == JobKind::SpeedTest
                && !j.is_active()
                && active_peer.is_some_and(|p| p.id == j.peer.id)
        });

        let header = row()
            .flex_wrap()
            .justify_between()
            .gap(px(12.))
            .child(self.page_title("Speed test"))
            .child(self.tabs());

        let page = col().w_full().gap(px(16.)).child(header);
        if self.d.speed_tab == SpeedTab::Drive {
            return self.drive_speed_panel(page);
        }

        if active_peer.is_none() && running.is_none() {
            let serving = self.d.link.is_running();
            return page.child(
                self.prompt_card(
                    GAUGE,
                    if serving {
                        "Choose a laptop to test"
                    } else {
                        "Test your network speed"
                    },
                )
                .child(
                    self.sub(
                        "Measure the connection between two laptops without writing files to disk.",
                    )
                    .text_center(),
                )
                .child(
                    row().justify_center().gap(px(10.)).child(
                        self.button(
                            "speed-connect",
                            if serving {
                                "Find a laptop"
                            } else {
                                "Choose network"
                            },
                            Some(if serving { PC } else { LAN }),
                            Action::SetupSpeed,
                            true,
                        )
                        .debug_selector(|| "speed-connect".into()),
                    ),
                ),
            );
        }

        let target = running
            .map(|j| &j.peer)
            .or(active_peer)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let rate = running
            .map(|j| j.speed)
            .or_else(|| finished.filter(|j| j.is_complete()).map(|j| j.speed))
            .unwrap_or(0.0);
        let max_bps = self
            .d
            .link
            .active_adapter()
            .filter(|a| a.speed != u64::MAX)
            .map(|a| (a.speed as f64 / 8.0).max(125_000_000.0))
            .unwrap_or(125_000_000.0);
        let frac = if rate > 0.0 {
            (rate / max_bps).clamp(0.04, 1.0) as f32
        } else {
            0.0
        };
        let primary_val = if rate > 0.0 {
            speed(rate, self.d.prefs.gbits)
        } else {
            "—".to_owned()
        };
        let sub_val = if running.is_some_and(|j| j.paused()) {
            "Paused".to_owned()
        } else if rate > 0.0 {
            speed(rate, !self.d.prefs.gbits)
        } else {
            if running.is_some() {
                "Starting…"
            } else if finished.is_some() {
                "No result"
            } else {
                "Ready to test"
            }
            .to_owned()
        };

        let mut target_col = col()
            .gap(px(2.))
            .flex_1()
            .min_w_0()
            .child(self.label(target).truncate());
        if let Some(a) = self.d.link.active_adapter() {
            target_col = target_col.child(
                self.sub(format!("{} · {}", a.name, a.speed_label()))
                    .truncate(),
            );
        }

        let mut net = self.card().gap(px(16.)).child(
            row()
                .justify_between()
                .gap(px(8.))
                .child(target_col)
                .child(self.units()),
        );

        let peers = self.d.link.peers();
        let selected_idx = self.d.link.running().map_or(0, |s| s.selected_peer);
        if peers.len() > 1 && running.is_none() {
            let options = peers
                .iter()
                .enumerate()
                .map(|(i, p)| (p.name.clone(), i == selected_idx, Action::Choose(i)))
                .collect();
            net = net.child(self.segmented("test-peers", options, false));
        }

        let mut measurement = row()
            .flex_wrap()
            .justify_center()
            .gap(px(20.))
            .child(self.gauge(frac, &primary_val, &sub_val));
        if let Some(job) = running.or(finished).filter(|job| job.samples.len() > 1) {
            measurement = measurement.child(
                col()
                    .flex_1()
                    .min_w(px(200.))
                    .gap(px(10.))
                    .child(self.section("Throughput"))
                    .child(self.graph(&job.samples)),
            );
        }
        net = net.child(self.divider()).child(measurement);

        if let Some(j) = running {
            let key = format!("cancel-speed{}", j.id);
            let sel = key.clone();
            let mut controls_row = row().gap(px(8.)).flex_shrink_0();
            if j.paused() {
                controls_row = controls_row.child(self.button(
                    SharedString::from(format!("resume-speed{}", j.id)),
                    "Resume",
                    None,
                    Action::Pause(j.id),
                    true,
                ));
            }
            controls_row = controls_row.child(
                self.button(
                    SharedString::from(key),
                    "Stop",
                    Some(CLOSE),
                    Action::Cancel(j.id),
                    false,
                )
                .debug_selector(move || sel.clone()),
            );
            net = net.child(
                row()
                    .justify_between()
                    .gap(px(8.))
                    .child(self.num_sub(format!(
                        "{} sent · {}",
                        bytes(j.done),
                        duration(j.started.elapsed().as_secs_f64())
                    )))
                    .child(controls_row),
            );
        } else if let Some(j) = finished {
            if j.is_complete() {
                net = net.child(
                    row()
                        .justify_center()
                        .gap(px(8.))
                        .child(glyph(CHECK, 15., self.p.success.fg))
                        .child(self.sub(format!(
                            "Average over {} · {} transferred",
                            duration(j.elapsed),
                            bytes(j.done)
                        ))),
                );
            } else {
                net = net.child(
                    self.warning(j.result.as_deref().unwrap_or("Network test interrupted.")),
                );
            }
        }

        if running.is_none() {
            net = net.child(
                row().justify_center().child(
                    self.button(
                        "speed-run",
                        if finished.is_some() {
                            "Run again"
                        } else {
                            "Start test"
                        },
                        Some(GAUGE),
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
        let mut result = col().items_center().gap(px(12.)).py(px(20.));
        result = match &self.d.disk {
            DiskBench::Running { .. } => result
                .child(self.busy("drive-spinner", "Testing local drive…"))
                .child(
                    div()
                        .w(px(260.))
                        .h(px(6.))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(self.p.layer_03)
                        .child(
                            self.maybe_animate(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .w(relative(0.35))
                                    .ml(relative(0.32))
                                    .bg(self.p.icon_accent)
                                    .opacity(0.85),
                                "drive-indeterminate",
                                Animation::new(Duration::from_millis(1200))
                                    .repeat()
                                    .with_easing(gpui::ease_in_out),
                                |el, t| {
                                    let pos = -0.35 + 1.35 * t;
                                    el.ml(relative(pos))
                                },
                            ),
                        ),
                ),
            DiskBench::Finished(Ok(v)) => result
                .child(glyph(CHECK, 32., self.p.success.fg))
                .child(self.label("Drive test complete"))
                .child(self.metric(v.clone())),
            DiskBench::Finished(Err(error)) => self.warning(format!("Drive test failed. {error}")),
            DiskBench::Idle => result
                .child(glyph(FOLDER, 32., self.p.icon_muted))
                .child(self.label("Test your save location"))
                .child(
                    self.sub("Writes a temporary 128 MiB file, then measures cached read speed.")
                        .text_center(),
                ),
        };

        let mut store = self
            .card()
            .gap(px(16.))
            .child(self.destination())
            .child(self.divider())
            .child(result);
        if !self.d.disk.is_running() {
            store = store.child(
                row().justify_center().child(
                    self.button(
                        "drive-run",
                        if self.d.disk.result().is_some() {
                            "Run again"
                        } else {
                            "Test drive"
                        },
                        Some(GAUGE),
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
