use super::{
    format::{bytes, policy},
    primitives::{View, col, row, text},
};
use crate::{
    app::Action,
    art::{CHECK, CHEVRON_DOWN, DOWNLOAD, INFO, icon},
    link::{Offer, OfferChannel},
};
use gpui::{Div, prelude::*, px};
use tethr::transfer::Conflict;

impl View<'_, '_> {
    pub fn inbox(&self, o: &Offer) -> Div {
        let mut out = col()
            .child(
                row()
                    .gap(px(12.))
                    .items_center()
                    .child(self.symbol(DOWNLOAD, self.p.icon, 44.))
                    .child(
                        col()
                            .gap(px(2.))
                            .child(self.title("Incoming transfer"))
                            .child(self.sub(format!(
                                "{}   ·   {} items   ·   {}",
                                o.peer.name,
                                o.manifest.items.len(),
                                bytes(o.manifest.total())
                            ))),
                    ),
            )
            .child(self.card().child(self.destination()));

        let mut choices = row().flex_wrap().gap(px(2.));
        for (idx, c) in [Conflict::KeepBoth, Conflict::Replace, Conflict::Skip]
            .into_iter()
            .enumerate()
        {
            choices = choices.child(self.choice(
                ("policy", idx),
                policy(c),
                "",
                Action::Conflict(c),
                c == o.policy,
            ));
        }

        let can_compare = matches!(o.channel, OfferChannel::Initial(_));
        out = out
            .child(
                col()
                    .gap(px(2.))
                    .child(self.label("Existing files"))
                    .child(self.sub(
                        "This choice applies to all of them unless you change one below.",
                    )),
            )
            .child(
                row()
                    .flex_wrap()
                    .child(self.segment_track(choices))
                    .when(can_compare, |s| {
                        s.child(self.button(
                            "compare-offer",
                            "Compare",
                            "",
                            Action::CompareOffer,
                            false,
                        ))
                    }),
            );

        let mut files = col().gap(px(6.));
        if let Some(matches) = &o.compared {
            if matches.is_empty() {
                files = files.child(self.sub("No existing files at this destination."));
            }
            for (i, detail) in matches.iter().take(100) {
                let item = &o.manifest.items[*i];
                let choice = o.overrides.get(i).copied().unwrap_or(o.policy);
                files = files.child(
                    row()
                        .child(
                            col()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.))
                                .child(self.label(item.path.clone()).truncate())
                                .child(self.sub(format!(
                                    "{} incoming · {}",
                                    bytes(item.size),
                                    detail
                                ))),
                        )
                        .child(self.button(
                            ("override", *i),
                            policy(choice),
                            CHEVRON_DOWN,
                            Action::Override(*i),
                            false,
                        )),
                );
            }
            if matches.len() > 100 {
                files = files.child(self.sub(format!("+ {} more conflicts", matches.len() - 100)));
            }
        } else {
            for item in o.manifest.items.iter().take(50) {
                files = files.child(
                    row()
                        .child(self.sub(item.path.clone()).flex_1().truncate())
                        .child(self.sub(bytes(item.size))),
                );
            }
            if o.manifest.items.len() > 50 {
                files = files.child(self.sub(format!("+ {} more", o.manifest.items.len() - 50)));
            }
        }

        let missing = o
            .manifest
            .total()
            .saturating_sub(self.d.free.unwrap_or(u64::MAX));
        out.child(self.card().child(self.label("Files")).child(files))
            .when(missing > 0, |s| {
                s.child(
                    row()
                        .gap(px(8.))
                        .items_center()
                        .child(icon(INFO, 16., self.p.warning))
                        .child(text(
                            format!(
                                "Up to {} more space needed for a full copy.",
                                bytes(missing)
                            ),
                            13.,
                            self.p.warning,
                        )),
                )
            })
            .child(
                row()
                    .justify_end()
                    .child(self.button("decline", "Decline", "", Action::Accept(false), false))
                    .child(self.button("accept", "Accept", CHECK, Action::Accept(true), true)),
            )
    }
}
