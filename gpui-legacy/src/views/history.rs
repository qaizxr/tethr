use super::{
    format::{ago, bytes, duration, speed, transfer_glyph},
    primitives::{View, col, row, text},
};
use crate::{
    app::Action,
    art::{CLOSE, FOLDER, HISTORY, UPLOAD},
    prefs::{HistoryFilter, JobKind, MenuId},
};
use gpui::{Div, div, prelude::*, px, rgb};

impl View<'_, '_> {
    pub fn history(&self) -> Div {
        let d = self.d;
        let mut list = col().child(
            row()
                .justify_between()
                .child(self.title("History"))
                .when(!d.prefs.history.is_empty(), |s| {
                    s.child(
                        self.danger_link(
                            "clear",
                            "Clear history",
                            CLOSE,
                            Action::Menu(MenuId::ClearHistory),
                        )
                        .debug_selector(|| "clear-history".into()),
                    )
                }),
        );
        if d.prefs.history.is_empty() {
            return list.child(self.empty_state(
                HISTORY,
                "No history",
                "File transfers and network test results will appear here.",
            ));
        }
        if d.open_menu == Some(MenuId::ClearHistory) {
            list = list.child(
                self.card()
                    .debug_selector(|| "clear-confirmation".into())
                    .child(self.label("Clear all history?"))
                    .child(self.sub(
                        "This removes all transfer and speed test records, including filtered entries. Your files and active transfers stay in place.",
                    ))
                    .child(
                        row()
                            .justify_end()
                            .child(
                                self.button("cancel-clear", "Cancel", "", Action::Dismiss, false)
                                    .debug_selector(|| "cancel-clear".into()),
                            )
                            .child(
                                self.danger_button(
                                    "confirm-clear",
                                    "Clear all history",
                                    "",
                                    Action::ClearHistory,
                                )
                                .debug_selector(|| "confirm-clear".into()),
                            ),
                    ),
            );
        }

        let query = d.history_search.read(self.cx).text().trim().to_lowercase();
        list = list.child(
            row()
                .gap(px(6.))
                .child(
                    div()
                        .flex_1()
                        .debug_selector(|| "history-search".into())
                        .child(d.history_search.clone()),
                )
                .when(!query.is_empty(), |s| {
                    s.child(self.link("clear-search", "Clear search", CLOSE, Action::ClearSearch))
                }),
        );

        let records: Vec<_> = d
            .prefs
            .history
            .iter()
            .enumerate()
            .filter(|(_, r)| d.history_filter.matches(r))
            .filter(|(_, r)| r.matches_search(&query))
            .collect();

        let mut filters = row().flex_wrap().gap(px(2.));
        for (i, (filter, name)) in HistoryFilter::ALL.into_iter().enumerate() {
            filters = filters.child(
                self.choice(
                    ("filter", i),
                    name,
                    "",
                    Action::HistoryFilter(filter),
                    d.history_filter == filter,
                )
                .debug_selector(move || format!("filter-{i}")),
            );
        }
        list = list.child(row().child(self.segment_track(filters)));

        if records.is_empty() {
            return list.child(
                self.card()
                    .items_center()
                    .child(self.label("No matching activity"))
                    .child(self.link(
                        "show-all",
                        "Show all activity",
                        HISTORY,
                        Action::ResetHistory,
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
            row()
                .debug_selector(|| "history-summary".into())
                .child(self.sub(format!(
                    "{} entries   \u{00b7}   {} completed   \u{00b7}   {} in files",
                    records.len(),
                    done,
                    bytes(total)
                ))),
        );

        let mut entries = col()
            .gap(px(0.))
            .bg(rgb(self.p.card()))
            .rounded(px(8.))
            .overflow_hidden();
        for (i, r) in records {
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
                stats.insert(0, speed(r.bytes as f64 / r.elapsed, d.prefs.gbits));
            }

            let mut right = col()
                .gap(px(8.))
                .items_end()
                .flex_shrink_0()
                .child(self.status_pill(complete))
                .child(text(ago(r.when), 12., self.p.text_faint));
            if let Some(path) = &r.destination {
                right = right.child(
                    self.link(
                        ("folder", i),
                        "Open folder",
                        FOLDER,
                        Action::Folder(path.clone()),
                    )
                    .debug_selector(move || format!("folder-{i}")),
                );
            }
            if !r.paths.is_empty() {
                right = right.child(
                    self.link(("retry", i), "Review & retry", UPLOAD, Action::Retry(i))
                        .debug_selector(move || format!("retry-{i}")),
                );
            }

            entries = entries.child(
                div().px(px(14.)).py(px(10.)).child(
                    row()
                        .gap(px(14.))
                        .child(self.symbol(transfer_glyph(r.kind), self.p.icon, 40.))
                        .child(
                            col()
                                .gap(px(3.))
                                .flex_1()
                                .min_w_0()
                                .child(
                                    self.label(format!("{} · {}", r.kind.label(), r.peer))
                                        .truncate(),
                                )
                                .when(!detail.is_empty(), |s| {
                                    s.child(self.sub(detail.clone()).truncate())
                                })
                                .child(self.sub(stats.join("   ·   ")).truncate())
                                .when(!complete, |s| {
                                    s.child(
                                        text(r.status.clone(), 12., self.p.warning).truncate(),
                                    )
                                }),
                        )
                        .child(right),
                ),
            );
        }
        list.child(entries)
    }
}
