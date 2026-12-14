use super::{format::bytes, primitives::Ui};
use crate::{
    app::Action,
    art::{CHECK, DOWNLOAD, FILE, FOLDER, glyph},
    link::{Offer, OfferChannel},
};
use rune::{El, col, row};

impl Ui<'_> {
    pub fn inbox(&self, o: &Offer) -> El {
        let count = o.manifest.items.len();
        let missing = o
            .manifest
            .total()
            .saturating_sub(self.s.free.unwrap_or(u64::MAX));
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
            .gap(16.0)
            .child(
                row()
                    .center_y()
                    .gap(12.0)
                    .child(self.symbol(&DOWNLOAD))
                    .child(
                        col()
                            .gap(2.0)
                            .grow(1.0)
                            .shrink()
                            .min_w(0.0)
                            .child(self.page_title("Incoming transfer"))
                            .child(
                                self.sub(format!("From {}", o.peer.name))
                                    .truncate()
                                    .help(o.peer.name.clone()),
                            ),
                    )
                    .child(self.num_sub(format!(
                        "{count} {} · {}",
                        if count == 1 { "item" } else { "items" },
                        bytes(o.manifest.total())
                    ))),
            )
            .child(destination);

        let can_compare = matches!(o.channel, OfferChannel::Initial(_));
        let mut choice_row = row()
            .gap(8.0)
            .center_y()
            .child(self.policy_picker(o.policy, Action::Conflict).key("policy"));
        if can_compare {
            choice_row =
                choice_row.child(self.button("Compare", None, Action::CompareOffer, false));
        }
        out = out.child(
            self.card()
                .child(
                    row()
                        .center_y()
                        .justify_between()
                        .gap(12.0)
                        .child(self.label("Existing files"))
                        .child(choice_row),
                )
                .child(self.sub(if can_compare {
                    "Compare files to choose how to handle each conflict."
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
        let mut files = col().gap(6.0);
        if let Some(matches) = &o.compared {
            if matches.is_empty() {
                files = files.child(self.sub("No existing files at this destination."));
            }
            for (i, detail) in &matches[start..end] {
                let idx = *i;
                let item = &o.manifest.items[*i];
                let choice = o.overrides.get(i).copied().unwrap_or(o.policy);
                let btn = self
                    .policy_picker(choice, move |policy| Action::Override(idx, policy))
                    .key(format!("override-{i}"));
                files = files.child(
                    row()
                        .key(format!("offer-conflict-{i}"))
                        .gap(8.0)
                        .center_y()
                        .child(
                            col()
                                .grow(1.0)
                                .shrink()
                                .min_w(0.0)
                                .gap(2.0)
                                .child(
                                    self.label(item.path.clone())
                                        .truncate()
                                        .help(item.path.clone()),
                                )
                                .child(
                                    self.sub(format!("{} incoming · {}", bytes(item.size), detail))
                                        .w_full()
                                        .wrap_anywhere(),
                                ),
                        )
                        .child(btn),
                );
            }
        } else {
            for (idx, item) in o.manifest.items[start..end].iter().enumerate() {
                files = files.child(
                    row()
                        .key(format!("offer-item-{}", start + idx))
                        .gap(10.0)
                        .center_y()
                        .py(3.0)
                        .child(glyph(
                            if item.dir { &FOLDER } else { FILE },
                            16.0,
                            self.k.c.icon_muted,
                        ))
                        .child(
                            self.sub(item.path.clone())
                                .grow(1.0)
                                .shrink()
                                .min_w(0.0)
                                .truncate()
                                .help(item.path.clone()),
                        )
                        .child(self.num_sub(if item.dir {
                            "Folder".into()
                        } else {
                            bytes(item.size)
                        })),
                );
            }
        }
        let title = if o.compared.is_some() {
            "Conflicts"
        } else {
            "Files and folders"
        };
        let mut header = row().center_y().justify_between().child(self.label(title));
        if pages > 1 {
            let mut controls = row()
                .center_y()
                .gap(10.0)
                .child(self.sub(format!("{}–{end} of {total}", start + 1)));
            if page > 0 {
                controls = controls.child(self.button(
                    "Previous",
                    None,
                    Action::ReviewPage(page - 1),
                    false,
                ));
            }
            if page + 1 < pages {
                controls =
                    controls.child(self.button("Next", None, Action::ReviewPage(page + 1), false));
            }
            header = header.child(controls);
        }
        out = out.child(self.card().child(header).child(files));
        if pages > 1 {
            out = out.child(self.sub("Accept or decline applies to the entire transfer."));
        }

        out.child(
            row()
                .justify_end()
                .gap(8.0)
                .child(self.button("Decline", None, Action::Accept(false), false))
                .child(
                    self.button("Accept", Some(&CHECK), Action::Accept(true), true)
                        .key("accept-offer"),
                ),
        )
    }
}
