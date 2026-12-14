use super::{
    format::{bytes, duration, speed},
    primitives::{Ui, transfer_icon},
};
use crate::{
    app::{Action, Desktop, Page},
    art::{CLOSE, DOWNLOAD, FOLDER, UPLOAD},
    prefs::JobKind,
};
use rune::{El, Tx, col, el, row};

impl Ui<'_> {
    fn rates(&self, rate: f64) -> El {
        row()
            .gap(12.0)
            .center_y()
            .child(self.metric(speed(rate, self.s.prefs.gbits)))
            .child(self.num_sub(speed(rate, !self.s.prefs.gbits)))
    }

    pub fn transfers(&self) -> El {
        if self.s.transfers.jobs.is_empty() && self.s.transfers.queue.is_empty() {
            let (label, page) = if !self.s.staged.is_empty() {
                ("Review selected files", Page::Send)
            } else if self.s.link.current_peer().is_some() {
                ("Send files", Page::Send)
            } else {
                ("Connect a laptop", self.s.home())
            };
            return col().gap(18.0).child(self.page_title("Transfers")).child(
                self.empty_state(
                    &DOWNLOAD,
                    "No transfers",
                    "Track files you send and receive here.",
                )
                .child(self.button(label, None, Action::Page(page), true)),
            );
        }
        let units = ["MB/s", "Gbps"];
        let units_sel = if self.s.prefs.gbits { 1 } else { 0 };
        let mut list = col().gap(18.0).child(
            row()
                .justify_between()
                .center_y()
                .child(self.page_title("Transfers"))
                .child(
                    self.segmented(
                        &units,
                        Some(units_sel),
                        |s: &mut Desktop, i, tx: &mut Tx| s.act(Action::SetUnits(i == 1), tx),
                    )
                    .key("units"),
                ),
        );

        let mut recent = col().gap(14.0);
        let mut has_recent = false;
        let newest = self.s.transfers.jobs.iter().rev();
        let active = newest.clone().filter(|j| j.is_active());
        for j in active.chain(newest.filter(|j| !j.is_active()).take(30)) {
            let finishing = j.kind != JobKind::SpeedTest
                && j.done == j.total
                && j.control.active_time().is_some();
            let benchmark = j.kind == JobKind::SpeedTest;
            let preparing = j.done == 0 && j.samples.is_empty() && !finishing;
            let frac = (j.done as f32 / j.total.max(1) as f32).min(0.99);
            let subtitle = if benchmark {
                "Network benchmark".to_owned()
            } else if j.is_active() {
                j.current.clone()
            } else {
                format!(
                    "{} {} · {}",
                    j.count,
                    if j.count == 1 { "item" } else { "items" },
                    bytes(j.done)
                )
            };
            let trailing = if !j.is_active() {
                self.status_pill(j.is_complete())
            } else if j.paused() {
                rune_kit::Badge::new("Paused")
                    .variant(rune_kit::BadgeVariant::Warning)
                    .build(self.k)
            } else if preparing || finishing {
                rune_kit::Loader::new()
                    .size(16.0)
                    .color(self.k.c.icon_muted)
                    .essential(true)
                    .build(self.k)
            } else if benchmark {
                self.num_sub(bytes(j.done))
            } else {
                rune_kit::Badge::new(format!("{:.0}%", frac * 100.))
                    .variant(rune_kit::BadgeVariant::Neutral)
                    .build(self.k)
            };
            let mut card = self.card().key(format!("job-{}", j.id)).child(self.media_row(
                self.symbol(transfer_icon(j.kind)),
                format!("{} · {}", j.kind.label(), j.peer.name),
                subtitle,
                trailing,
            ));

            if let Some(result) = &j.result {
                if j.is_complete() && j.done == 0 && j.kind != JobKind::SpeedTest {
                    card = card.child(self.sub("No file data needed"));
                } else if j.is_complete() {
                    let rate = if j.kind == JobKind::SpeedTest {
                        j.speed
                    } else {
                        j.done as f64 / j.elapsed.max(0.001)
                    };
                    card = card
                        .child(self.rates(rate))
                        .child(self.sub(format!("Average speed over {}", duration(j.elapsed))));
                } else {
                    card = card.child(self.warning(result.clone()));
                }
                if let Some(path) = &j.destination {
                    card = card.child(
                        self.link("Open folder", Some(&FOLDER), Action::Folder(path.clone()))
                            .key(format!("folder{}", j.id)),
                    );
                }
            } else {
                let eta = if !j.paused() && j.speed > 0. && j.total > j.done {
                    let seconds = (j.total - j.done) as f64 / j.speed;
                    format!("{} left", duration(seconds.ceil()))
                } else {
                    String::new()
                };
                if finishing {
                    card = card.child(self.sub(if j.kind == JobKind::Send {
                        "Waiting for verification…"
                    } else {
                        "Verifying and saving files…"
                    }));
                } else if !preparing && !j.paused() {
                    card = card.child(
                        row()
                            .justify_between()
                            .center_y()
                            .child(self.rates(j.speed))
                            .child(self.num_sub(eta)),
                    );
                    if j.samples.len() > 1 {
                        card = card.child(self.graph(j.id, &j.samples));
                    }
                }
                if !benchmark && !preparing && j.total > 0 {
                    card = card
                        .child(
                            rune_kit::Progress::new(Some(frac))
                                .build(self.k)
                                .key(format!("progress{}", j.id)),
                        )
                        .child(
                            row()
                                .justify_between()
                                .child(self.num_sub(format!(
                                    "{} of {}",
                                    bytes(j.done),
                                    bytes(j.total)
                                )))
                                .child(self.num_sub(format!("Item {} of {}", j.index, j.count))),
                        );
                }
                card = card.child(self.divider()).child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(self.button(
                            if j.paused() { "Resume" } else { "Pause" },
                            None,
                            Action::Pause(j.id),
                            false,
                        ))
                        .child(self.button("Cancel", None, Action::Cancel(j.id), false))
                        .child(el().grow(1.0))
                        .child(
                            self.link(
                                if j.expanded {
                                    "Hide details"
                                } else {
                                    "Details"
                                },
                                Some(&FOLDER),
                                Action::ToggleFiles(j.id),
                            )
                            .key(format!("details-{}", j.id)),
                        ),
                );
            }

            if j.expanded && j.is_active() {
                card = card.child(self.divider()).child(self.sub(format!(
                    "Elapsed {}",
                    duration(j.started.elapsed().as_secs_f64())
                )));
                if let Some(dir) = &j.destination {
                    card = card.child(
                        self.sub(dir.display().to_string())
                            .truncate()
                            .help(dir.display().to_string()),
                    );
                }
                for path in j.paths.iter().take(8) {
                    card = card.child(
                        self.sub(path.display().to_string())
                            .truncate()
                            .help(path.display().to_string()),
                    );
                }
                if j.paths.len() > 8 {
                    card =
                        card.child(self.sub(format!("And {} more selections", j.paths.len() - 8)));
                }
            }
            if j.is_active() {
                list = list.child(card);
            } else {
                has_recent = true;
                recent = recent.child(card);
            }
        }

        let online_peers = self.s.link.peers();
        if !self.s.transfers.queue.is_empty() {
            list = list.child(self.title(format!("Queue ({})", self.s.transfers.queue.len())));
        }
        for (i, queued) in self.s.transfers.queue.iter().enumerate() {
            let can_start = online_peers.iter().any(|peer| peer.id == queued.peer.id)
                && !self.s.transfers.jobs.iter().any(|j| {
                    j.kind == JobKind::Send && j.peer.id == queued.peer.id && j.is_active()
                });
            let mut trailing = row().gap(6.0).center_y();
            if can_start {
                trailing = trailing.child(
                    self.button("Start", Some(&UPLOAD), Action::RunQueue, true)
                        .key(format!("startjob-{i}")),
                );
            }
            if i > 0 {
                trailing = trailing.child(
                    self.link("Move up", None, Action::Reorder(i))
                        .key(format!("earlier-{i}")),
                );
            }
            trailing = trailing.child(
                self.link("Remove", Some(&CLOSE), Action::RemoveQueued(i))
                    .key(format!("removejob-{i}")),
            );
            list = list.child(self.card().key(format!("queued-{i}")).child(self.media_row(
                self.symbol(&UPLOAD),
                format!("Send to {}", queued.peer.name),
                format!(
                    "{} {} · {}",
                    queued.paths.len(),
                    if queued.paths.len() == 1 {
                        "selection"
                    } else {
                        "selections"
                    },
                    if can_start {
                        "Ready"
                    } else if online_peers.iter().any(|p| p.id == queued.peer.id) {
                        "Waiting for current transfer"
                    } else {
                        "Waiting for reconnection"
                    }
                ),
                trailing,
            )));
        }
        if has_recent {
            list = list
                .child(
                    row()
                        .justify_between()
                        .center_y()
                        .child(self.title("Recent transfers"))
                        .child(self.link(
                            "View history",
                            Some(crate::art::HISTORY),
                            Action::Page(Page::History),
                        )),
                )
                .child(recent);
        }
        list
    }
}
