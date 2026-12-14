use super::{
    format::{bytes, duration, transfer_glyph},
    primitives::{View, col, row, text},
};
use crate::{
    app::Action,
    art::{CLOSE, DOWNLOAD, FOLDER, UPLOAD, graph},
    prefs::JobKind,
};
use gpui::{Div, div, prelude::*, px, relative, rgb};

impl View<'_, '_> {
    pub fn transfers(&self) -> Div {
        let d = self.d;
        let mut list = col().child(
            row()
                .justify_between()
                .child(self.title("Transfers"))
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
        if d.transfers.jobs.is_empty() && d.transfers.queue.is_empty() {
            return list.child(self.empty_state(
                DOWNLOAD,
                "No transfers",
                "Send or receive files to see their progress here.",
            ));
        }

        let newest = d.transfers.jobs.iter().rev();
        let active = newest.clone().filter(|j| j.is_active());
        for j in active.chain(newest.filter(|j| !j.is_active()).take(30)) {
            let finishing = j.kind != JobKind::SpeedTest
                && j.done == j.total
                && j.control.active_time().is_some();
            let frac = (j.done as f32 / j.total.max(1) as f32).min(0.99);
            let subtitle = if j.kind == JobKind::SpeedTest {
                "Network benchmark".to_owned()
            } else if j.index == 0 {
                j.current.clone()
            } else {
                format!("{}/{} items", j.index, j.count)
            };
            let trailing = if j.is_active() {
                self.sub(bytes(j.done))
            } else {
                self.status_pill(j.is_complete())
            };
            let mut card = self.card().child(self.media_row(
                self.symbol(transfer_glyph(j.kind), self.p.icon, 40.),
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
                    card = card.child(text(result.clone(), 13., self.p.warning).truncate());
                }
                if let Some(path) = &j.destination {
                    card = card.child(self.link(
                        format!("folder{}", j.id),
                        "Open folder",
                        FOLDER,
                        Action::Folder(path.clone()),
                    ));
                }
            } else {
                let eta = if !j.paused() && j.speed > 0. && j.total > j.done {
                    let seconds = (j.total - j.done) as f64 / j.speed;
                    format!("{} to transfer", duration(seconds.ceil()))
                } else {
                    String::new()
                };
                card = card
                    .child(if j.paused() {
                        self.label("Paused")
                    } else if finishing {
                        self.label(if j.kind == JobKind::Send {
                            "Waiting for verification"
                        } else {
                            "Verifying and saving files"
                        })
                    } else {
                        self.rates(j.speed)
                    })
                    .child(graph(&j.samples, self.p.accent))
                    .child(
                        div()
                            .h(px(8.))
                            .rounded_full()
                            .bg(rgb(self.p.layer_hi))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(frac))
                                    .rounded_full()
                                    .bg(rgb(self.p.accent)),
                            ),
                    )
                    .child(
                        row()
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                self.sub(format!(
                                    "{:.0}%   ·   {} of {}   ·   {}/{} items",
                                    frac * 100.,
                                    bytes(j.done),
                                    bytes(j.total),
                                    j.index,
                                    j.count
                                ))
                                .min_w_0()
                                .truncate(),
                            )
                            .child(self.sub(eta).flex_shrink_0()),
                    )
                    .child(
                        row()
                            .child(self.button(
                                format!("pause{}", j.id),
                                if j.paused() { "Resume" } else { "Pause" },
                                "",
                                Action::Pause(j.id),
                                false,
                            ))
                            .child(self.button(
                                format!("cancel{}", j.id),
                                "Cancel",
                                "",
                                Action::Cancel(j.id),
                                false,
                            ))
                            .child(div().flex_1())
                            .child(self.link(
                                format!("details-{}", j.id),
                                if j.expanded {
                                    "Hide details"
                                } else {
                                    "File details"
                                },
                                FOLDER,
                                Action::ToggleFiles(j.id),
                            )),
                    );
            }

            if j.expanded && j.is_active() {
                card = card
                    .child(self.label(j.current.clone()).truncate())
                    .child(self.sub(format!(
                        "Elapsed {}",
                        duration(j.started.elapsed().as_secs_f64())
                    )));
                if let Some(dir) = &j.destination {
                    card = card.child(self.sub(dir.display().to_string()).truncate());
                }
                for path in j.paths.iter().take(8) {
                    card = card.child(self.sub(path.display().to_string()).truncate());
                }
                if j.paths.len() > 8 {
                    card = card.child(self.sub(format!(
                        "And {} more selections",
                        j.paths.len() - 8
                    )));
                }
            }
            list = list.child(card);
        }

        let online_peers = d.link.peers();
        for (i, queued) in d.transfers.queue.iter().enumerate() {
            let can_start = online_peers.iter().any(|peer| peer.id == queued.peer.id)
                && !d.transfers.jobs.iter().any(|j| {
                    j.kind == JobKind::Send && j.peer.id == queued.peer.id && j.is_active()
                });
            list = list.child(self.card().child(self.media_row(
                self.symbol(UPLOAD, self.p.icon, 40.),
                format!("Queued · {}", queued.peer.name),
                format!("{} selections", queued.paths.len()),
                row()
                    .gap(px(6.))
                    .when(can_start, |s| {
                        s.child(self.button(
                            ("startjob", i),
                            "Start",
                            UPLOAD,
                            Action::RunQueue,
                            true,
                        ))
                    })
                    .when(i > 0, |s| {
                        s.child(self.link(("earlier", i), "Move up", "", Action::Reorder(i)))
                    })
                    .child(self.link(
                        ("removejob", i),
                        "Remove",
                        CLOSE,
                        Action::RemoveQueued(i),
                    )),
            )));
        }
        list
    }
}
