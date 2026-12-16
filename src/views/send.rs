use super::{
    format::bytes,
    primitives::{View, col, row, txt},
};
use crate::{
    app::Action,
    art::{CLOSE, FILE, FOLDER, PC, PLUS, UPLOAD, glyph},
    review::ScanState,
};
use gpui::{Div, SharedString, div, linear_color_stop, linear_gradient, prelude::*, px};
use gpui_kit::component::alert::Alert;

impl View<'_, '_> {
    pub fn send_panel(&self, peer: &str) -> Div {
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

        if empty {
            let (title, hint) = if peer.is_empty() {
                (
                    "Drop files or folders here",
                    "Add files or folders, then connect a laptop to send them.".to_owned(),
                )
            } else {
                (
                    "Drop files to send",
                    format!("Encrypted and sent directly to {peer}. Nothing goes to the cloud."),
                )
            };
            return col()
                .w_full()
                .items_center()
                .gap(px(10.))
                .py(px(44.))
                .px(px(24.))
                .rounded(px(18.))
                .border_1()
                .border_color(self.th.border)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(self.th.primary.opacity(0.14), 0.),
                    linear_color_stop(self.th.muted.opacity(0.35), 0.6),
                ))
                .child(
                    div()
                        .size(px(52.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(self.th.primary.opacity(0.14))
                        .child(glyph(UPLOAD, 23., self.th.primary)),
                )
                .child(txt(title, 17., 640., 24., self.th.foreground))
                .child(self.sub(hint).max_w(px(460.)).text_center())
                .child(row().gap(px(8.)).pt(px(8.)).child(buttons));
        }

        let mut page = col().w_full().gap(px(14.));
        let summary = match &self.d.staged.state {
            ScanState::Empty | ScanState::Scanning(_) => self
                .card()
                .child(self.busy("scan-spinner", "Checking file sizes…")),
            ScanState::Failed(error) => row()
                .w_full()
                .gap(px(12.))
                .items_center()
                .child(
                    div().flex_1().child(
                        Alert::warning("scan-failed-alert", error.clone())
                            .title("Couldn’t read selected files")
                            .w_full(),
                    ),
                )
                .child(self.button("rescan", "Try again", None, Action::RescanSelection, false)),
            ScanState::Ready(m) => {
                let destination = if peer.is_empty() {
                    "Ready once a laptop connects".to_owned()
                } else {
                    format!("Send to {peer}")
                };
                let mut text_col = col()
                    .flex_1()
                    .min_w(px(180.))
                    .gap(px(3.))
                    .child(txt(destination, 15., 600., 22., self.th.foreground).truncate())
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
                        450.,
                        18.,
                        self.th.warning,
                    ));
                }
                let cta = if peer.is_empty() {
                    self.button(
                        "send-connect",
                        "Find a laptop",
                        Some(PC),
                        Action::ToggleStagedReview,
                        true,
                    )
                } else {
                    self.button("start-send", "Send", Some(UPLOAD), Action::Send, true)
                        .debug_selector(|| "start-send".into())
                };
                self.panel()
                    .p(px(18.))
                    .bg(linear_gradient(
                        120.,
                        linear_color_stop(self.th.primary.opacity(0.14), 0.),
                        linear_color_stop(self.th.muted.opacity(0.35), 0.5),
                    ))
                    .child(
                        row()
                            .flex_wrap()
                            .gap(px(10.))
                            .child(
                                div()
                                    .size(px(40.))
                                    .rounded(px(11.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(self.th.primary.opacity(0.14))
                                    .child(glyph(UPLOAD, 20., self.th.primary)),
                            )
                            .child(text_col)
                            .child(buttons)
                            .child(cta),
                    )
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
                .py(px(12.))
                .gap(px(12.))
                .hover(move |s| s.bg(self.th.accent.opacity(0.55)))
                .child(
                    div()
                        .size(px(32.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.))
                        .bg(self.th.muted.opacity(0.55))
                        .child(glyph(icon, 16., self.th.muted_foreground)),
                )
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
                    "Remove",
                )
                .debug_selector(move || rm_sel.clone()),
            );
            if i > 0 {
                rows = rows.child(self.inset_divider(16.));
            }
            rows = rows.child(line);
        }
        if total_paths > MAX_VISIBLE_ROWS {
            let extra = total_paths - MAX_VISIBLE_ROWS;
            rows = rows
                .child(self.inset_divider(16.))
                .child(row().px(px(16.)).py(px(10.)).child(self.sub(format!(
                    "+ {extra} more {} selected",
                    if extra == 1 { "item" } else { "items" }
                ))));
        }
        page.child(rows)
    }
}
