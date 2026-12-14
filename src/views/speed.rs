use super::{
    format::{bytes, duration, speed},
    primitives::Ui,
};
use crate::{
    app::{Action, Desktop},
    art::{CHECK, CLOSE, FOLDER, GAUGE, LAN, PC, glyph},
    prefs::{JobKind, SpeedTab},
    transfers::DiskBench,
};
use rune::{El, Tx, col, el, row};

impl Ui<'_> {
    fn gauge(&self, frac: f32, value: &str, sub: &str) -> El {
        let ring = rune_kit::ProgressCircle::new(frac)
            .size(164.0)
            .thickness(10.0)
            .color(self.k.c.icon_accent)
            .track_color(self.k.c.layer_03)
            .label("Speed")
            .value_text(value.to_owned())
            .build(self.k);
        el().size(164.0, 164.0).center().child(ring).child(
            el().absolute(0.0, 0.0).w_full().h_full().center().child(
                col()
                    .items_center()
                    .gap(2.0)
                    .child(self.metric_large(value.to_owned()))
                    .child(self.num_sub(sub.to_owned())),
            ),
        )
    }

    fn tabs(&self) -> El {
        self.page_tabs(
            "test-tabs",
            "Speed test",
            [
                ("Network", SpeedTab::Network),
                ("Local drive", SpeedTab::Drive),
            ]
            .map(|(name, tab)| (name, None, self.s.speed_tab == tab, Action::SpeedTab(tab))),
        )
    }

    fn units(&self) -> El {
        self.segmented(
            &["MB/s", "Gbps"],
            Some(if self.s.prefs.gbits { 1 } else { 0 }),
            |s: &mut Desktop, i, tx: &mut Tx| s.act(Action::SetUnits(i == 1), tx),
        )
    }

    pub fn speed_test(&self, active_peer: Option<&tethr::network::Peer>) -> El {
        let running = self
            .s
            .transfers
            .jobs
            .iter()
            .rev()
            .find(|j| j.kind == JobKind::SpeedTest && j.is_active());
        let finished = self.s.transfers.jobs.iter().rev().find(|j| {
            j.kind == JobKind::SpeedTest
                && !j.is_active()
                && active_peer.is_some_and(|p| p.id == j.peer.id)
        });

        let header = row()
            .wrap()
            .justify_between()
            .center_y()
            .gap(12.0)
            .child(self.page_title("Speed test"))
            .child(self.tabs());

        let page = col().gap(16.0).child(header);
        if self.s.speed_tab == SpeedTab::Drive {
            return self.drive_speed_panel(page);
        }

        let mut net = self.card().key("network-test").gap(16.0);
        if active_peer.is_none() && running.is_none() {
            let serving = self.s.link.is_running();
            return page.child(
                self.prompt_card(
                    GAUGE,
                    if serving {
                        "Choose a laptop to test"
                    } else {
                        "Test your network speed"
                    },
                )
                .key("connect-for-test")
                .child(self.sub(
                    "Measure the connection between two laptops without writing files to disk.",
                ))
                .child(
                    row().wrap().justify_center().gap(10.0).child(
                        self.button(
                            if serving {
                                "Find a laptop"
                            } else {
                                "Choose network"
                            },
                            Some(if serving { &PC } else { &LAN }),
                            Action::SetupSpeed,
                            true,
                        )
                        .key("speed-connect"),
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
        // Scale the gauge against adapter link speed (or 1 Gbps floor) so the arc fills naturally.
        let max_bps = self
            .s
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
            speed(rate, self.s.prefs.gbits)
        } else {
            "—".to_owned()
        };
        let sub_val = if rate > 0.0 {
            speed(rate, !self.s.prefs.gbits)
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
            .gap(2.0)
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .child(self.label(target.clone()).truncate().help(target));
        if let Some(a) = self.s.link.active_adapter() {
            target_col = target_col.child(
                self.sub(format!("{} · {}", a.name, a.speed_label()))
                    .truncate(),
            );
        }
        net = net.child(
            row()
                .justify_between()
                .center_y()
                .gap(8.0)
                .child(target_col)
                .child(self.units()),
        );

        let peers = self.s.link.peers();
        let selected_idx = self.s.link.running().map_or(0, |s| s.selected_peer);
        if peers.len() > 1 && running.is_none() {
            let labels: Vec<String> = peers.iter().map(|p| p.name.clone()).collect();
            let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            net = net.child(
                rune_kit::SegmentedControl::new(&label_refs, Some(selected_idx))
                    .width(None)
                    .on_pick(|s: &mut Desktop, i, tx: &mut Tx| s.act(Action::Choose(i), tx))
                    .build(self.k)
                    .key("test-peers"),
            );
        }

        let mut measurement = row()
            .key("network-gauge")
            .wrap()
            .center()
            .gap(20.0)
            .child(self.gauge(frac, &primary_val, &sub_val));
        if let Some(job) = running.or(finished).filter(|job| job.samples.len() > 1) {
            measurement = measurement.child(
                col()
                    .grow(1.0)
                    .shrink()
                    .min_w(200.0)
                    .gap(10.0)
                    .child(self.section("Throughput"))
                    .child(self.graph(job.id, &job.samples).key("speed-graph")),
            );
        }
        net = net.child(self.divider()).child(measurement);

        if let Some(j) = running {
            net = net.child(
                row()
                    .justify_between()
                    .center_y()
                    .gap(8.0)
                    .child(self.num_sub(format!(
                        "{} sent · {}",
                        bytes(j.done),
                        duration(j.started.elapsed().as_secs_f64())
                    )))
                    .child(
                        self.button("Stop", Some(&CLOSE), Action::Cancel(j.id), false)
                            .key(format!("cancel-speed{}", j.id)),
                    ),
            );
        } else if let Some(j) = finished {
            if j.is_complete() {
                net = net.child(
                    row()
                        .justify_center()
                        .gap(8.0)
                        .center_y()
                        .child(glyph(&CHECK, 15.0, self.k.c.success.fg))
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
                row().key("test-actions").justify_center().child(
                    self.button(
                        if finished.is_some() {
                            "Run again"
                        } else {
                            "Start test"
                        },
                        Some(&GAUGE),
                        Action::Benchmark,
                        true,
                    )
                    .key("speed-run"),
                ),
            );
        }
        page.child(net)
    }

    fn drive_speed_panel(&self, page: El) -> El {
        let mut result = col().items_center().gap(12.0).py(20.0);
        result = match &self.s.disk {
            DiskBench::Running { .. } => result.child(self.busy("Testing local drive…")).child(
                rune_kit::Progress::new(None)
                    .label("Testing drive")
                    .build(self.k)
                    .w(260.0),
            ),
            DiskBench::Finished(Ok(v)) => result
                .child(glyph(&CHECK, 32.0, self.k.c.success.fg))
                .child(self.label("Drive test complete"))
                .child(self.metric(v.clone())),
            DiskBench::Finished(Err(error)) => self
                .warning(format!("Drive test failed. {error}"))
                .key("drive-error"),
            DiskBench::Idle => result
                .child(glyph(&FOLDER, 32.0, self.k.c.icon_muted))
                .child(self.label("Test your save location"))
                .child(
                    self.sub("Writes a temporary 128 MiB file, then measures cached read speed."),
                ),
        };

        let mut store = self
            .card()
            .key("drive-test")
            .gap(16.0)
            .child(self.destination().key("drive-destination"))
            .child(self.divider())
            .child(col().key("drive-gauge").child(result));
        if !self.s.disk.is_running() {
            store = store.child(
                row().key("drive-actions").justify_center().child(
                    self.button(
                        if self.s.disk.result().is_some() {
                            "Run again"
                        } else {
                            "Test drive"
                        },
                        Some(&GAUGE),
                        Action::Disk,
                        true,
                    )
                    .key("drive-run"),
                ),
            );
        }
        page.child(store)
    }
}
