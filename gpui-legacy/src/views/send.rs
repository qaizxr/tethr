use super::{
    format::bytes,
    primitives::{View, col, hint_tooltip, row, text},
};
use crate::{
    app::Action,
    art::{CLOSE, FILE, FOLDER, INFO, PC, PLUS, UPLOAD, icon},
    review::ScanState,
};
use gpui::{Div, prelude::*, px, rgb};

impl View<'_, '_> {
    pub fn send_review(&self, peer: &str) -> Div {
        let d = self.d;
        let mut page = col().child(self.title("Send files")).child(
            row()
                .flex_wrap()
                .child(
                    self.button("files", "Add files", PLUS, Action::AddFiles, false)
                        .debug_selector(|| "files".into()),
                )
                .child(self.button("folders", "Add folder", FOLDER, Action::AddFolder, false)),
        );
        if d.staged.is_empty() {
            return page.child(self.empty_state(
                UPLOAD,
                "Drop files and folders here",
                "You can review your selection before sending.",
            ));
        }
        let summary = match &d.staged.state {
            ScanState::Empty | ScanState::Scanning(_) => row().child(self.sub("Reviewing selection…")),
            ScanState::Failed(error) => row()
                .child(icon(INFO, 18., self.p.warning))
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(self.label("Could not review selection"))
                        .child(self.sub(error.clone())),
                )
                .child(self.button(
                    "retry-review",
                    "Try again",
                    "",
                    Action::RescanSelection,
                    false,
                )),
            ScanState::Ready(m) => {
                let destination = if peer.is_empty() {
                    "Connect a laptop to send these items".to_owned()
                } else {
                    format!("Send to {peer}")
                };
                row()
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(self.label(destination).truncate())
                            .child(self.sub(format!(
                                "{} {} · {}",
                                m.count,
                                if m.count == 1 { "item" } else { "items" },
                                bytes(m.total)
                            )))
                            .when(m.skipped > 0, |s| {
                                s.child(text(format!("{} skipped", m.skipped), 13., self.p.warning))
                            }),
                    )
                    .child(if peer.is_empty() {
                        self.button("send-connect", "Connect", PC, Action::Page(d.home()), true)
                    } else {
                        self.button("send", "Start transfer", UPLOAD, Action::Send, true)
                    })
            }
        };
        page = page.child(summary);
        let ready = match &d.staged.state {
            ScanState::Ready(m) => Some(m),
            _ => None,
        };
        let mut rows = col().gap(px(0.)).rounded(px(8.)).bg(rgb(self.p.card()));
        for (i, path) in d.staged.paths.iter().enumerate() {
            let name = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned();
            let entry = ready.and_then(|m| m.entries.get(&name));
            let glyph = if entry.is_some_and(|e| e.folder) {
                FOLDER
            } else {
                FILE
            };
            let full_path = path.display().to_string();
            rows = rows.child(
                row()
                    .px(px(12.))
                    .py(px(8.))
                    .gap(px(12.))
                    .child(icon(glyph, 19., self.p.text_faint))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .id(("selection-path", i))
                            .tooltip(hint_tooltip(full_path))
                            .child(
                                self.label(name.clone())
                                    .truncate()
                                    .debug_selector(move || format!("selection-{name}")),
                            )
                            .when_some(path.parent(), |s, parent| {
                                s.child(
                                    text(parent.display().to_string(), 12., self.p.text_muted)
                                        .truncate(),
                                )
                            }),
                    )
                    .when_some(entry, |s, e| s.child(self.sub(bytes(e.bytes))))
                    .child(
                        self.link(("remove", i), "", CLOSE, Action::Remove(i))
                            .debug_selector(move || format!("remove-{i}"))
                            .tooltip(hint_tooltip("Remove from selection")),
                    ),
            );
        }
        page.child(rows)
    }
}
