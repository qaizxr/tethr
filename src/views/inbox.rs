use super::{
    format::{bytes, policy},
    primitives::{View, col, hint_tooltip, item_icon, row},
};
use crate::{
    app::Action,
    art::{CHECK, DOWNLOAD, glyph},
    link::{Offer, OfferChannel},
};
use gpui::{Div, div, prelude::*, px};

impl View<'_, '_> {
    pub fn inbox(&self, o: &Offer) -> Div {
        let count = o.manifest.items.len();
        let missing = o
            .manifest
            .total()
            .saturating_sub(self.d.free.unwrap_or(u64::MAX));
        let mut destination = self
            .panel()
            .p(px(18.))
            .gap(px(14.))
            .child(self.section("Save to"))
            .child(self.destination());
        if missing > 0 {
            destination = destination.child(self.warning(
                "inbox-space-warning",
                format!(
                    "You may need {} more free space. Free up space or pick another folder.",
                    bytes(missing)
                ),
            ));
        }
        let mut out = col()
            .gap(px(16.))
            .child(
                row()
                    .gap(px(14.))
                    .child(
                        div()
                            .size(px(44.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(12.))
                            .bg(self.th.primary.opacity(0.14))
                            .child(glyph(DOWNLOAD, 22., self.th.primary)),
                    )
                    .child(
                        col()
                            .gap(px(2.))
                            .flex_1()
                            .min_w_0()
                            .child(self.page_title("Incoming files"))
                            .child(self.sub(format!("From {}", o.peer.name)).truncate()),
                    )
                    .child(
                        col()
                            .flex_shrink_0()
                            .items_end()
                            .gap(px(2.))
                            .child(self.label(format!(
                                "{count} {}",
                                if count == 1 { "item" } else { "items" }
                            )))
                            .child(self.num_sub(bytes(o.manifest.total())))
                            .whitespace_nowrap(),
                    ),
            )
            .child(destination);

        let can_compare = matches!(o.channel, OfferChannel::Initial(_));
        let comparing = matches!(o.channel, OfferChannel::Comparing { .. });
        let show_conflict_options = self.d.inbox_options_open || comparing || o.compared.is_some();

        if show_conflict_options {
            let mut choice_row = row().gap(px(10.)).flex_shrink_0().child(
                self.policy_picker("policy", o.policy, Action::Conflict)
                    .debug_selector(|| "policy".into()),
            );
            if can_compare {
                choice_row = choice_row.child(self.button(
                    "compare-offer",
                    "Check duplicates",
                    None,
                    Action::CompareOffer,
                    false,
                ));
            } else if comparing {
                choice_row = choice_row.child(self.busy("compare-spinner", "Checking…"));
            }
            out = out.child(
                self.panel()
                    .p(px(18.))
                    .gap(px(10.))
                    .child(
                        row()
                            .flex_wrap()
                            .justify_between()
                            .gap(px(12.))
                            .child(self.label("If a file already exists"))
                            .child(choice_row),
                    )
                    .child(self.sub(if can_compare {
                        "Check duplicates to decide file by file."
                    } else if comparing {
                        "Checking existing files in your save folder…"
                    } else {
                        "Changing the default resets individual choices below."
                    })),
            );
        } else {
            out = out.child(
                self.panel().px(px(18.)).py(px(14.)).child(
                    row()
                        .justify_between()
                        .gap(px(12.))
                        .child(self.sub(format!("If a file already exists: {}", policy(o.policy))))
                        .child(
                            self.link("inbox-options", "Change", None, Action::ToggleInboxOptions)
                                .debug_selector(|| "inbox-options".into()),
                        ),
                ),
            );
        }

        const PAGE_SIZE: usize = 12;
        let total = o.compared.as_ref().map_or(count, Vec::len);
        let pages = total.div_ceil(PAGE_SIZE);
        let page = o.review_page.min(pages.saturating_sub(1));
        let start = page * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(total);
        let mut files = col().gap(px(6.));
        if let Some(matches) = &o.compared {
            if matches.is_empty() {
                files = files.child(self.sub("No matching files in your save folder."));
            }
            for (i, detail) in &matches[start..end] {
                let idx = *i;
                let Some(item) = o.manifest.items.get(idx) else {
                    continue;
                };
                let choice = o.overrides.get(i).copied().unwrap_or(o.policy);
                let sel = format!("override-{i}");
                let btn = self
                    .policy_picker(sel.clone(), choice, move |policy| {
                        Action::Override(idx, policy)
                    })
                    .debug_selector(move || sel.clone());
                files = files.child(
                    row()
                        .gap(px(8.))
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.))
                                .child(self.truncated_path(
                                    ("inbox-conflict", idx),
                                    item.path.clone(),
                                    false,
                                ))
                                .child(
                                    self.sub(format!("{} incoming · {}", bytes(item.size), detail))
                                        .truncate(),
                                ),
                        )
                        .child(btn),
                );
            }
        } else {
            for (row_idx, item) in o.manifest.items[start..end].iter().enumerate() {
                let path = item.path.clone();
                let tip = path.clone();
                files = files.child(
                    row()
                        .gap(px(10.))
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(px(8.))
                        .hover(move |s| s.bg(self.th.accent.opacity(0.55)))
                        .child(glyph(item_icon(item.dir), 16., self.th.muted_foreground))
                        .child(
                            self.sub(path)
                                .id(("inbox-item", start + row_idx))
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .tooltip(hint_tooltip(tip)),
                        )
                        .child(
                            self.num_sub(if item.dir {
                                "Folder".into()
                            } else {
                                bytes(item.size)
                            })
                            .flex_shrink_0()
                            .whitespace_nowrap(),
                        ),
                );
            }
        }

        let title = if o.compared.is_some() {
            "Matching files"
        } else {
            "Files and folders"
        };
        let mut header = row().justify_between().child(self.label(title));
        if pages > 1 {
            let mut controls = row()
                .gap(px(10.))
                .child(self.sub(format!("{}–{end} of {total}", start + 1)));
            if page > 0 {
                controls = controls.child(self.button(
                    "prev-page",
                    "Previous",
                    None,
                    Action::ReviewPage(page - 1),
                    false,
                ));
            }
            if page + 1 < pages {
                controls = controls.child(self.button(
                    "next-page",
                    "Next",
                    None,
                    Action::ReviewPage(page + 1),
                    false,
                ));
            }
            header = header.child(controls);
        }
        out = out.child(
            self.panel()
                .p(px(18.))
                .gap(px(12.))
                .child(header)
                .child(files),
        );
        if pages > 1 {
            out = out.child(self.sub("Accept or decline applies to all files in this transfer."));
        }

        let mut footer = row().justify_end().gap(px(8.)).child(self.button(
            "decline-offer",
            "Decline",
            None,
            Action::Accept(false),
            false,
        ));
        if !comparing {
            footer = footer.child(
                self.button(
                    "accept-offer",
                    "Accept",
                    Some(CHECK),
                    Action::Accept(true),
                    true,
                )
                .debug_selector(|| "accept-offer".into()),
            );
        }
        out.child(footer)
    }
}
