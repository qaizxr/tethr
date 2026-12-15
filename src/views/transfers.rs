use super::{
    format::{bytes, duration, speed},
    primitives::{View, col, row, transfer_icon},
};
use crate::{
    app::{Action, Page},
    art::{CLOSE, DOWNLOAD, FOLDER, HISTORY, UPLOAD},
    prefs::JobKind,
};
use gpui::{Div, SharedString, div, prelude::*, px};
use tethr::components::controls::{self, BadgeVariant};

impl View<'_, '_> {
    fn rates(&self, rate: f64) -> Div {
        row()
            .gap(px(12.))
            .child(self.metric(speed(rate, self.d.prefs.gbits)))
            .child(self.num_sub(speed(rate, !self.d.prefs.gbits)))
    }

    pub fn transfers(&self) -> Div {
        if self.d.transfers.jobs.is_empty() && self.d.transfers.queue.is_empty() {
            let (label, page) = if !self.d.staged.is_empty() {
                ("Review selected files", Page::Send)
            } else if self.d.link.current_peer().is_some() {
                ("Send files", Page::Send)
            } else {
                ("Connect a laptop", self.d.home())
            };
            return col()
                .w_full()
                .gap(px(18.))
                .child(self.page_title("Transfers"))
                .child(
                    self.empty_state(
                        DOWNLOAD,
                        "No transfers",
                        "Track files you send and receive here.",
                    )
                    .child(self.button(
                        "empty-transfers-cta",
                        label,
                        None,
                        Action::Page(page),
                        true,
                    )),
                );
        }

        let mut list = col().w_full().gap(px(18.)).child(
            row()
                .justify_between()
                .child(self.page_title("Transfers"))
                .child(
                    self.segmented(
                        "units",
                        vec![
                            ("MB/s".into(), !self.d.prefs.gbits, Action::SetUnits(false)),
                            ("Gbps".into(), self.d.prefs.gbits, Action::SetUnits(true)),
                        ],
                        true,
                    )
                    .debug_selector(|| "units".into()),
                ),
        );

        let mut recent = col().gap(px(14.));
        let mut has_recent = false;
        let newest = self.d.transfers.jobs.iter().rev();
        let active = newest.clone().filter(|j| j.is_active());
        for j in active.chain(newest.filter(|j| !j.is_active()).take(30)) {
            let finishing = j.kind != JobKind::SpeedTest
                && j.total > 0
                && j.done >= j.total
                && j.control.active_time().is_some();
            let benchmark = j.kind == JobKind::SpeedTest;
            let preparing = j.done == 0 && j.samples.is_empty() && !finishing;
            let frac = if finishing {
                1.0
            } else {
                (j.done as f32 / j.total.max(1) as f32).clamp(0., 0.99)
            };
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
                self.status_pill(j.is_complete()).into_any_element()
            } else if j.paused() {
                controls::badge("Paused", BadgeVariant::Warning, self.p).into_any_element()
            } else if finishing {
                row()
                    .gap(px(6.))
                    .flex_shrink_0()
                    .child(self.loader(("job-spin", j.id as usize), 14.))
                    .child(controls::badge("Verifying…", BadgeVariant::Accent, self.p))
                    .into_any_element()
            } else if preparing {
                self.loader(("job-spin", j.id as usize), 16.)
            } else if benchmark {
                self.num_sub(bytes(j.done))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .into_any_element()
            } else {
                controls::badge(
                    format!("{:.0}%", frac * 100.),
                    BadgeVariant::Neutral,
                    self.p,
                )
                .into_any_element()
            };
            let mut card = self.card().child(self.media_row(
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
                    let folder_selector = format!("folder{}", j.id);
                    card = card.child(
                        row().child(
                            self.link(
                                SharedString::from(folder_selector.clone()),
                                "Open folder",
                                Some(FOLDER),
                                Action::Folder(path.clone()),
                            )
                            .ml(px(-10.))
                            .debug_selector(move || folder_selector.clone()),
                        ),
                    );
                }
            } else {
                let eta =
                    if !j.paused() && j.speed.is_finite() && j.speed >= 1.0 && j.total > j.done {
                        let seconds = (j.total - j.done) as f64 / j.speed;
                        if seconds.is_finite() && seconds < 86_400. * 365. {
                            format!("{} left", duration(seconds.ceil()))
                        } else {
                            String::new()
                        }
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
                            .child(self.rates(j.speed))
                            .child(self.num_sub(eta)),
                    );
                    if j.samples.len() > 1 {
                        card = card.child(self.graph(&j.samples));
                    }
                }
                if !benchmark && !preparing && j.total > 0 {
                    card = card
                        .child(controls::progress_bar(Some(frac), self.p))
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
                let mut actions = row().gap(px(8.));
                if !benchmark {
                    actions = actions.child(self.button(
                        SharedString::from(format!("pause-{}", j.id)),
                        if j.paused() { "Resume" } else { "Pause" },
                        None,
                        Action::Pause(j.id),
                        false,
                    ));
                }
                actions = actions.child(self.button(
                    SharedString::from(format!("cancel-{}", j.id)),
                    if benchmark { "Stop" } else { "Cancel" },
                    None,
                    Action::Cancel(j.id),
                    false,
                ));
                if !benchmark {
                    let details_key = format!("details-{}", j.id);
                    let details_sel = details_key.clone();
                    actions = actions.child(div().flex_1()).child(
                        self.link(
                            SharedString::from(details_key),
                            if j.expanded {
                                "Hide details"
                            } else {
                                "Details"
                            },
                            Some(FOLDER),
                            Action::ToggleFiles(j.id),
                        )
                        .debug_selector(move || details_sel.clone()),
                    );
                }
                card = card.child(self.divider()).child(actions);
            }

            if j.expanded && j.is_active() && !benchmark {
                card = card.child(self.divider()).child(self.sub(format!(
                    "Elapsed {}",
                    duration(j.started.elapsed().as_secs_f64())
                )));
                if let Some(dir) = &j.destination {
                    card = card.child(self.truncated_path(
                        SharedString::from(format!("job-dir-{}", j.id)),
                        dir.display().to_string(),
                        true,
                    ));
                }
                for (pi, path) in j.paths.iter().take(8).enumerate() {
                    card = card.child(self.truncated_path(
                        SharedString::from(format!("job-path-{}-{pi}", j.id)),
                        path.display().to_string(),
                        true,
                    ));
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

        let online_peers = self.d.link.peers();
        if !self.d.transfers.queue.is_empty() {
            list = list.child(self.title(format!("Queue ({})", self.d.transfers.queue.len())));
        }
        for (i, queued) in self.d.transfers.queue.iter().enumerate() {
            let can_start = online_peers.iter().any(|peer| peer.id == queued.peer.id)
                && !self.d.transfers.jobs.iter().any(|j| {
                    j.kind == JobKind::Send && j.peer.id == queued.peer.id && j.is_active()
                });
            let mut trailing = row().gap(px(6.)).flex_shrink_0();
            if can_start {
                trailing = trailing.child(self.button(
                    SharedString::from(format!("startjob-{i}")),
                    "Start",
                    Some(UPLOAD),
                    Action::RunQueued(i),
                    true,
                ));
            }
            if i > 0 {
                trailing = trailing.child(self.link(
                    SharedString::from(format!("earlier-{i}")),
                    "Move up",
                    None,
                    Action::Reorder(i),
                ));
            }
            trailing = trailing.child(self.link(
                SharedString::from(format!("removejob-{i}")),
                "Remove",
                Some(CLOSE),
                Action::RemoveQueued(i),
            ));
            list = list.child(self.card().child(self.media_row(
                self.symbol(UPLOAD),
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
                        .child(self.title("Recent transfers"))
                        .child(self.link(
                            "view-history",
                            "View history",
                            Some(HISTORY),
                            Action::Page(Page::History),
                        )),
                )
                .child(recent);
        }
        list
    }
}
