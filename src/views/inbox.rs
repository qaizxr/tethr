use super::{
    format::bytes,
    primitives::{View, col, hint_tooltip, item_icon, row},
};
use crate::{
    app::Action,
    art::{CHECK, DOWNLOAD, glyph},
    link::{Offer, OfferChannel},
};
use gpui::{Div, prelude::*, px};

impl View<'_, '_> {
    pub fn inbox(&self, o: &Offer) -> Div {
        let count = o.manifest.items.len();
        let missing = o
            .manifest
            .total()
            .saturating_sub(self.d.free.unwrap_or(u64::MAX));
        let mut destination = self
            .card()
            .child(self.label("Save location"))
            .child(self.destination());
        if missing > 0 {
            destination = destination.child(self.warning(format!(
                "A full copy may need {} more space. Free up space or choose another folder.",
                bytes(missing)
            )));
        }
        let mut out = col()
            .gap(px(16.))
            .child(
                row()
                    .gap(px(12.))
                    .child(self.symbol(DOWNLOAD))
                    .child(
                        col()
                            .gap(px(2.))
                            .flex_1()
                            .min_w_0()
                            .child(self.page_title("Incoming transfer"))
                            .child(self.sub(format!("From {}", o.peer.name)).truncate()),
                    )
                    .child(
                        self.num_sub(format!(
                            "{count} {} · {}",
                            if count == 1 { "item" } else { "items" },
                            bytes(o.manifest.total())
                        ))
                        .flex_shrink_0()
                        .whitespace_nowrap(),
                    ),
            )
            .child(destination);

        let can_compare = matches!(o.channel, OfferChannel::Initial(_));
        let comparing = matches!(o.channel, OfferChannel::Comparing { .. });
        let mut choice_row = row().gap(px(8.)).flex_shrink_0().child(
            self.policy_picker("policy", o.policy, Action::Conflict)
                .debug_selector(|| "policy".into()),
        );
        if can_compare {
            choice_row = choice_row.child(self.button(
                "compare-offer",
                "Compare",
                None,
                Action::CompareOffer,
                false,
            ));
        } else if comparing {
            choice_row = choice_row.child(self.busy("compare-spinner", "Comparing…"));
        }
        out = out.child(
            self.card()
                .child(
                    row()
                        .justify_between()
                        .gap(px(12.))
                        .child(self.label("Existing files"))
                        .child(choice_row),
                )
                .child(self.sub(if can_compare {
                    "Compare files to choose how to handle each conflict."
                } else if comparing {
                    "Checking existing files at the save location…"
                } else {
                    "Changing the default resets individual choices below."
                })),
        );

        const PAGE_SIZE: usize = 12;
        let total = o.compared.as_ref().map_or(count, Vec::len);
        let pages = total.div_ceil(PAGE_SIZE);
        let page = o.review_page.min(pages.saturating_sub(1));
        let start = page * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(total);
        let mut files = col().gap(px(6.));
        if let Some(matches) = &o.compared {
            if matches.is_empty() {
                files = files.child(self.sub("No existing files at this destination."));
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
                        .py(px(3.))
                        .child(glyph(item_icon(item.dir), 16., self.p.icon_muted))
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
            "Conflicts"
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
        out = out.child(self.card().child(header).child(files));
        if pages > 1 {
            out = out.child(self.sub("Accept or decline applies to the entire transfer."));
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
