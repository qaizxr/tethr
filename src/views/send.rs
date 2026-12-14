use super::{
    format::bytes,
    primitives::{Ui, txt},
};
use crate::{
    app::Action,
    art::{CLOSE, FOLDER, PC, PLUS, UPLOAD, glyph},
    review::ScanState,
};
use rune::{El, col, row};

impl Ui<'_> {
    pub fn send_review(&self, peer: &str) -> El {
        let empty = self.s.staged.is_empty();
        let buttons = row()
            .center_y()
            .gap(8.0)
            .child(
                self.button("Add files", Some(&PLUS), Action::AddFiles, empty)
                    .key("files"),
            )
            .child(
                self.button("Add folder", Some(&FOLDER), Action::AddFolder, false)
                    .key("folder"),
            );
        let title = self.page_title("Send files");
        if empty {
            let hint = if peer.is_empty() {
                "You can connect a laptop after choosing your files.".to_owned()
            } else {
                format!("Review your selection before sending to {peer}.")
            };
            return col().gap(16.0).child(title).child(
                self.prompt_card(&UPLOAD, "Drop files and folders here")
                    .child(self.sub(hint.clone()).truncate().max_w(510.0).help(hint))
                    .child(buttons),
            );
        }
        let mut page = col().gap(16.0).child(
            row()
                .center_y()
                .justify_between()
                .child(title)
                .child(buttons),
        );
        let summary =
            match &self.s.staged.state {
                ScanState::Empty | ScanState::Scanning(_) => {
                    self.card().child(self.busy("Checking file sizes…"))
                }
                ScanState::Failed(error) => rune_kit::Callout::warning()
                    .title("Could not review selection")
                    .child(
                        txt(error.clone(), self.k.ty.ui, self.k.c.text_base)
                            .w_full()
                            .wrap_anywhere(),
                    )
                    .action(self.button("Try again", None, Action::RescanSelection, false))
                    .build(self.k),
                ScanState::Ready(m) => {
                    let destination = if peer.is_empty() {
                        "Connect a laptop to send these items".to_owned()
                    } else {
                        format!("Send to {peer}")
                    };
                    let mut text_col = col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(2.0)
                        .child(self.label(destination).truncate())
                        .child(self.sub(format!(
                            "{} {} · {}",
                            m.count,
                            if m.count == 1 { "item" } else { "items" },
                            bytes(m.total)
                        )));
                    if m.skipped > 0 {
                        text_col = text_col.child(txt(
                            format!("{} skipped", m.skipped),
                            self.k.ty.text_small,
                            self.k.c.warning.fg,
                        ));
                    }
                    self.card()
                        .child(row().gap(8.0).center_y().child(text_col).child(
                            if peer.is_empty() {
                                self.button("Connect", Some(&PC), Action::Page(self.s.home()), true)
                            } else {
                                self.button("Start transfer", Some(&UPLOAD), Action::Send, true)
                            },
                        ))
                }
            };
        page = page.child(summary);
        let ready = match &self.s.staged.state {
            ScanState::Ready(m) => Some(m),
            _ => None,
        };
        let mut rows = self.panel();
        for (i, path) in self.s.staged.paths.iter().enumerate() {
            let name = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned();
            let entry = ready.and_then(|m| m.entries.get(&name));
            let icon = if entry.is_some_and(|e| e.folder) {
                &FOLDER
            } else {
                &crate::art::FILE
            };
            let mut middle = col().grow(1.0).shrink().min_w(0.0).gap(2.0).child(
                self.label(name.clone())
                    .truncate()
                    .key(format!("selection-{name}")),
            );
            if let Some(parent) = path.parent() {
                middle = middle.child(
                    txt(
                        parent.display().to_string(),
                        self.k.ty.text_xsmall,
                        self.k.c.text_muted,
                    )
                    .truncate(),
                );
            }
            let mut line = row()
                .px(16.0)
                .py(10.0)
                .gap(12.0)
                .center_y()
                .child(glyph(icon, 18.0, self.k.c.icon_muted))
                .child(middle.help(path.display().to_string()));
            if let Some(e) = entry {
                line = line.child(self.num_sub(bytes(e.bytes)));
            }
            line = line.child(
                self.icon_button(&CLOSE, Action::Remove(i), "Remove from selection")
                    .key(format!("remove-{i}")),
            );
            if i > 0 {
                rows = rows.child(self.divider());
            }
            rows = rows.child(line.key(format!("selection-path-{i}")));
        }
        page.child(rows)
    }
}
