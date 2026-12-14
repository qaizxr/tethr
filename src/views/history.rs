use super::{
    format::{ago, bytes, duration, speed},
    primitives::{Ui, transfer_icon, txt},
};
use crate::{
    app::Action,
    art::{FOLDER, HISTORY, UPLOAD},
    prefs::{HistoryFilter, JobKind, MenuId},
};
use rune::{El, col, row};

impl Ui<'_> {
    pub fn history(&self) -> El {
        let mut list = col().gap(16.0);
        let mut header = row()
            .wrap()
            .justify_between()
            .center_y()
            .gap(12.0)
            .child(self.page_title("History"));
        if !self.s.prefs.history.is_empty() {
            header = header.child(
                row().gap(8.0).center_y().child(self.history_field()).child(
                    self.button(
                        "Clear history…",
                        None,
                        Action::Menu(MenuId::ClearHistory),
                        false,
                    )
                    .key("clear-history"),
                ),
            );
        }
        list = list.child(header.key("history-header"));
        if self.s.prefs.history.is_empty() {
            return list.child(self.empty_state(
                &HISTORY,
                "No history",
                "File transfers and network test results will appear here.",
            ));
        }

        let query = self.s.history_search.text.trim().to_lowercase();
        let records: Vec<_> = self
            .s
            .prefs
            .history
            .iter()
            .enumerate()
            .filter(|(_, r)| self.s.history_filter.matches(r))
            .filter(|(_, r)| r.matches_search(&query))
            .collect();

        list = list.child(self.page_tabs(
            "history-filters",
            "History",
            HistoryFilter::ALL.map(|(filter, name)| {
                (
                    name,
                    None,
                    filter == self.s.history_filter,
                    Action::HistoryFilter(filter),
                )
            }),
        ));

        if records.is_empty() {
            return list.child(
                self.empty_state(
                    &crate::art::MAGNIFYING_GLASS,
                    "No matching activity",
                    "Try another search or change the filter.",
                )
                .child(self.button(
                    "Show all activity",
                    None,
                    Action::ResetHistory,
                    false,
                )),
            );
        }

        let total: u64 = records
            .iter()
            .filter(|(_, r)| r.kind != JobKind::SpeedTest)
            .map(|(_, r)| r.bytes)
            .sum();
        let done = records.iter().filter(|(_, r)| r.is_complete()).count();
        list = list.child(
            self.num_sub(format!(
                "{} {} · {} completed · {} in files",
                records.len(),
                if records.len() == 1 {
                    "entry"
                } else {
                    "entries"
                },
                done,
                bytes(total)
            ))
            .key("history-summary"),
        );

        let mut entries = self.panel();
        for (n, (i, r)) in records.into_iter().enumerate() {
            if n > 0 {
                entries = entries.child(self.divider());
            }
            let complete = r.is_complete();
            let detail = if r.kind == JobKind::SpeedTest {
                if r.link.is_empty() {
                    "Network benchmark".to_owned()
                } else {
                    format!("Network benchmark · {}", r.link)
                }
            } else if r.paths.len() > 1 {
                format!("{} items · {}", r.paths.len(), r.file)
            } else if !r.file.is_empty() {
                r.file.clone()
            } else {
                r.link.clone()
            };
            let mut stats = vec![bytes(r.bytes)];
            if !r.link.is_empty() && r.kind != JobKind::SpeedTest {
                stats.push(r.link.clone());
            }
            stats.push(duration(r.elapsed));
            if r.bytes > 0 && r.elapsed >= 0.05 {
                stats.insert(0, speed(r.bytes as f64 / r.elapsed, self.s.prefs.gbits));
            }

            let mut right = col()
                .gap(8.0)
                .items_end()
                .child(self.status_pill(complete))
                .child(txt(ago(r.when), self.k.ty.text_xsmall, self.k.c.text_faint));
            if let Some(path) = &r.destination {
                right = right.child(
                    self.link("Open folder", Some(&FOLDER), Action::Folder(path.clone()))
                        .mr(-10.0)
                        .key(format!("folder-{i}")),
                );
            }
            if !r.paths.is_empty() {
                right = right.child(
                    self.link("Review & retry", Some(&UPLOAD), Action::Retry(i))
                        .mr(-10.0)
                        .key(format!("retry-{i}")),
                );
            }

            let mut middle = col().gap(3.0).grow(1.0).shrink().min_w(0.0).child(
                self.label(format!("{} · {}", r.kind.label(), r.peer))
                    .truncate(),
            );
            if !detail.is_empty() {
                middle = middle.child(self.sub(detail.clone()).truncate().help(detail));
            }
            middle = middle.child(self.num_sub(stats.join(" · ")).truncate());
            if !complete {
                middle = middle.child(
                    txt(r.status.clone(), self.k.ty.text_xsmall, self.k.c.warning.fg)
                        .w_full()
                        .wrap_anywhere(),
                );
            }
            entries = entries.child(
                row()
                    .key(format!("history-{i}"))
                    .w_full()
                    .px(16.0)
                    .py(12.0)
                    .gap(12.0)
                    .center_y()
                    .child(self.symbol(transfer_icon(r.kind)))
                    .child(middle)
                    .child(right),
            );
        }
        list.child(entries.key("history-entries"))
    }
}
