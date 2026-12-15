use super::{
    format::bytes,
    primitives::{View, col, row, txt},
};
use crate::{
    app::Action,
    art::{CLOSE, FILE, FOLDER, PC, PLUS, UPLOAD, glyph},
    review::ScanState,
};
use gpui::{Div, SharedString, prelude::*, px};
use tethr::components::controls::{self, CalloutTone};

impl View<'_, '_> {
    pub fn send_review(&self, peer: &str) -> Div {
        let empty = self.d.staged.is_empty();
        let buttons = row()
            .gap(px(8.))
            .child(
                self.button("files", "Add files", Some(PLUS), Action::AddFiles, empty)
                    .debug_selector(|| "files".into()),
            )
            .child(
                self.button(
                    "folder",
                    "Add folder",
                    Some(FOLDER),
                    Action::AddFolder,
                    false,
                )
                .debug_selector(|| "folder".into()),
            );
        let title = self.page_title("Send files");
        if empty {
            let hint = if peer.is_empty() {
                "You can connect a laptop after choosing your files.".to_owned()
            } else {
                format!("Review your selection before sending to {peer}.")
            };
            return col().w_full().gap(px(16.)).child(title).child(
                self.prompt_card(UPLOAD, "Drop files and folders here")
                    .child(self.sub(hint).max_w(px(510.)).text_center())
                    .child(buttons),
            );
        }
        let mut page = col()
            .w_full()
            .gap(px(16.))
            .child(row().justify_between().child(title).child(buttons));
        let summary = match &self.d.staged.state {
            ScanState::Empty | ScanState::Scanning(_) => self
                .card()
                .child(self.busy("scan-spinner", "Checking file sizes…")),
            ScanState::Failed(error) => controls::callout(
                CalloutTone::Warning,
                false,
                None,
                Some("Could not review selection".into()),
                Some(error.clone().into()),
                None,
                Some(
                    self.button("rescan", "Try again", None, Action::RescanSelection, false)
                        .into_any_element(),
                ),
                self.p,
            ),
            ScanState::Ready(m) => {
                let destination = if peer.is_empty() {
                    "Connect a laptop to send these items".to_owned()
                } else {
                    format!("Send to {peer}")
                };
                let mut text_col = col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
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
                        12.,
                        400.,
                        18.,
                        self.p.warning.fg,
                    ));
                }
                let cta = if peer.is_empty() {
                    self.button(
                        "send-connect",
                        "Connect",
                        Some(PC),
                        Action::Page(self.d.home()),
                        true,
                    )
                } else {
                    self.button(
                        "start-send",
                        "Start transfer",
                        Some(UPLOAD),
                        Action::Send,
                        true,
                    )
                };
                self.card()
                    .child(row().gap(px(8.)).child(text_col).child(cta))
            }
        };
        page = page.child(summary);
        let ready = match &self.d.staged.state {
            ScanState::Ready(m) => Some(m),
            _ => None,
        };
        const MAX_VISIBLE_ROWS: usize = 100;
        let total_paths = self.d.staged.paths.len();
        let mut rows = self.panel();
        for (i, path) in self
            .d
            .staged
            .paths
            .iter()
            .take(MAX_VISIBLE_ROWS)
            .enumerate()
        {
            let name = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned();
            let entry = ready.and_then(|m| m.entry_for(&name));
            let icon = if entry.is_some_and(|e| e.folder) {
                FOLDER
            } else {
                FILE
            };
            let mut middle = col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(self.label(name).truncate());
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                middle = middle.child(self.truncated_path(
                    ("send-parent", i),
                    parent.display().to_string(),
                    true,
                ));
            }
            let rm_key = format!("remove-{i}");
            let rm_sel = rm_key.clone();
            let mut line = row()
                .px(px(16.))
                .py(px(10.))
                .gap(px(12.))
                .child(glyph(icon, 18., self.p.icon_muted))
                .child(middle);
            if let Some(e) = entry {
                line = line.child(
                    self.num_sub(bytes(e.bytes))
                        .flex_shrink_0()
                        .whitespace_nowrap(),
                );
            }
            line = line.child(
                self.icon_button(
                    SharedString::from(rm_key),
                    CLOSE,
                    Action::Remove(i),
                    "Remove from selection",
                )
                .debug_selector(move || rm_sel.clone()),
            );
            if i > 0 {
                rows = rows.child(self.divider());
            }
            rows = rows.child(line);
        }
        if total_paths > MAX_VISIBLE_ROWS {
            let extra = total_paths - MAX_VISIBLE_ROWS;
            rows = rows
                .child(self.divider())
                .child(row().px(px(16.)).py(px(10.)).child(self.sub(format!(
                    "+ {extra} more {} selected",
                    if extra == 1 { "item" } else { "items" }
                ))));
        }
        page.child(rows)
    }
}
