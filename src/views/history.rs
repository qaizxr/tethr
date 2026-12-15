use super::{
    format::{ago, bytes, duration, speed},
    primitives::{View, col, row, transfer_icon},
};
use crate::{
    app::Action,
    art::{FOLDER, HISTORY, MAGNIFYING_GLASS, UPLOAD},
    prefs::{HistoryFilter, JobKind, MenuId},
};
use gpui::{Div, SharedString, div, prelude::*, px};

impl View<'_, '_> {
    pub fn history(&self) -> Div {
        let mut list = col().w_full().gap(px(16.));
        let mut header = row()
            .flex_wrap()
            .justify_between()
            .gap(px(12.))
            .child(self.page_title("History"));
        if !self.d.prefs.history.is_empty() {
            header = header.child(
                row()
                    .gap(px(8.))
                    .child(
                        div()
                            .w(px(220.))
                            .debug_selector(|| "history-search".into())
                            .child(self.d.history_search.clone()),
                    )
                    .child(
                        self.button(
                            "clear-history",
                            "Clear history…",
                            None,
                            Action::Menu(MenuId::ClearHistory),
                            false,
                        )
                        .debug_selector(|| "clear-history".into()),
                    ),
            );
        }
        list = list.child(header);
        if self.d.prefs.history.is_empty() {
            return list.child(self.empty_state(
                HISTORY,
                "No history",
                "File transfers and network test results will appear here.",
            ));
        }

        let query = self
            .d
            .history_search
            .read(self.cx)
            .text()
            .trim()
            .to_lowercase();
        let records: Vec<_> = self
            .d
            .prefs
            .history
            .iter()
            .enumerate()
            .filter(|(_, r)| self.d.history_filter.matches(r))
            .filter(|(_, r)| r.matches_search(&query))
            .collect();

        list = list.child(
            self.page_tabs(
                "history-filters",
                HistoryFilter::ALL.map(|(filter, name)| {
                    (
                        name,
                        None,
                        filter == self.d.history_filter,
                        Action::HistoryFilter(filter),
                    )
                }),
            )
            .debug_selector(|| "history-filters".into()),
        );

        if records.is_empty() {
            return list.child(
                self.empty_state(
                    MAGNIFYING_GLASS,
                    "No matching activity",
                    "Try another search or change the filter.",
                )
                .child(self.button(
                    "reset-history",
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
            .debug_selector(|| "history-summary".into()),
        );

        const MAX_VISIBLE_HISTORY: usize = 50;
        let matching_count = records.len();
        let mut entries = self.panel();
        for (n, (i, r)) in records.into_iter().take(MAX_VISIBLE_HISTORY).enumerate() {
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
                stats.insert(0, speed(r.bytes as f64 / r.elapsed, self.d.prefs.gbits));
            }

            let mut right = col()
                .flex_shrink_0()
                .gap(px(6.))
                .items_end()
                .child(self.status_pill(complete))
                .child(self.xsmall(ago(r.when), self.p.text_faint));
            if let Some(path) = &r.destination {
                let folder_selector = format!("folder-{i}");
                right = right.child(
                    self.link(
                        SharedString::from(folder_selector.clone()),
                        "Open folder",
                        Some(FOLDER),
                        Action::Folder(path.clone()),
                    )
                    .mr(px(-10.))
                    .debug_selector(move || folder_selector.clone()),
                );
            }
            if !r.paths.is_empty() {
                let retry_key = format!("retry-{i}");
                let retry_sel = retry_key.clone();
                right = right.child(
                    self.link(
                        SharedString::from(retry_key),
                        "Review & retry",
                        Some(UPLOAD),
                        Action::Retry(i),
                    )
                    .debug_selector(move || retry_sel.clone())
                    .mr(px(-10.)),
                );
            }

            let mut middle = col().gap(px(3.)).flex_1().min_w_0().child(
                self.label(format!("{} · {}", r.kind.label(), r.peer))
                    .truncate(),
            );
            if !detail.is_empty() {
                middle = middle.child(self.sub(detail).truncate());
            }
            middle = middle.child(self.num_sub(stats.join(" · ")).truncate());
            if !complete {
                middle = middle.child(self.xsmall(r.status.clone(), self.p.warning.fg));
            }
            entries = entries.child(
                row()
                    .w_full()
                    .px(px(16.))
                    .py(px(12.))
                    .gap(px(12.))
                    .child(self.symbol(transfer_icon(r.kind)))
                    .child(middle)
                    .child(right),
            );
        }
        if matching_count > MAX_VISIBLE_HISTORY {
            entries = entries.child(self.divider()).child(
                row().px(px(16.)).py(px(10.)).child(self.sub(format!(
                    "Showing {MAX_VISIBLE_HISTORY} of {matching_count} matching entries · Use search or filters to narrow results"
                ))),
            );
        }
        list.child(entries)
    }
}
