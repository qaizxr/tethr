use super::{
    format::bytes,
    primitives::{BadgeTone, View, col, row},
};
use crate::{
    app::Action,
    art::{DOWNLOAD, SHIELD, brand_lockup, glyph},
    prefs::Prefs,
    scroll,
    shell::Integration,
};
use gpui::{Div, SharedString, div, prelude::*, px};
use gpui_kit::component::{input::Input, switch::Switch};

fn is_valid_device_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

impl View<'_, '_> {
    fn setting_group(&self, title: &'static str, card: Div) -> Div {
        col()
            .gap(px(8.))
            .child(div().px(px(4.)).child(self.section(title)))
            .child(card)
    }

    fn setting_row(
        &self,
        title: impl Into<SharedString>,
        desc: impl Into<SharedString>,
        control: impl IntoElement,
    ) -> Div {
        let desc = desc.into();
        let mut copy = col()
            .flex_1()
            .min_w_0()
            .gap(px(3.))
            .child(self.label(title));
        if !desc.is_empty() {
            copy = copy.child(self.sub(desc));
        }
        row()
            .w_full()
            .px(px(18.))
            .py(px(14.))
            .gap(px(16.))
            .child(copy)
            .child(div().flex_shrink_0().child(control))
    }

    fn segmented_row(
        &self,
        key: &'static str,
        title: &'static str,
        desc: &'static str,
        options: Vec<(&'static str, bool, Action)>,
    ) -> Div {
        let mapped = options
            .into_iter()
            .map(|(l, sel, act)| (l.to_owned(), sel, act))
            .collect();
        self.setting_row(title, desc, self.segmented(key, mapped, true))
    }

    fn toggle_row(&self, title: &'static str, desc: &'static str, on: bool, action: Action) -> Div {
        let key = format!("toggle-{title}");
        let control = Switch::new(key)
            .checked(on)
            .tab_stop(!self.inert)
            .on_change(self.cx.listener(move |this, _value, w, cx| {
                this.act(action.clone(), w, cx);
            }));
        self.setting_row(title, desc, control)
    }

    pub fn settings(&self) -> Div {
        let prefs = &self.d.prefs;

        let content = col()
            .w_full()
            .max_w(px(820.))
            .pb(px(24.))
            .gap(px(24.))
            .child(self.page_title("Settings"))
            .child(self.settings_basics(prefs))
            .child(self.settings_saved_laptops(prefs))
            .child(self.settings_windows(prefs))
            .child(self.settings_advanced(prefs))
            .child(self.settings_about());

        scroll::viewport(
            div()
                .id("settings-scroll")
                .flex()
                .flex_col()
                .items_center()
                .px(px(28.))
                .py(px(24.))
                .child(content),
            &self.d.settings_scroll,
            self.th.muted_foreground.opacity(0.75),
        )
        .flex_1()
    }

    fn settings_basics(&self, prefs: &Prefs) -> Div {
        let dev_text = self.d.device.read(self.cx).value();
        let dev_text = dev_text.trim();
        let dev_error = if dev_text.is_empty() {
            Some("Enter a laptop name.")
        } else if !is_valid_device_name(dev_text) {
            Some("Use up to 64 printable characters.")
        } else {
            None
        };

        let mut name_input = col().w(px(240.)).gap(px(4.)).child(
            div()
                .debug_selector(|| "device-name".into())
                .child(Input::new(&self.d.device)),
        );
        if let Some(err) = dev_error {
            name_input = name_input.child(
                self.xsmall(err, self.th.danger)
                    .debug_selector(|| "device-name-error".into()),
            );
        }
        let name_row = self.setting_row(
            "Laptop name",
            "Shown to nearby laptops on your network.",
            name_input,
        );

        let free_label = self.d.free.map_or_else(
            || prefs.dir.display().to_string(),
            |free| format!("{} · {} available", prefs.dir.display(), bytes(free)),
        );
        let save_row = self.setting_row(
            "Save folder",
            free_label,
            self.button("settings-dest", "Change", None, Action::Destination, false),
        );

        let card = self
            .panel()
            .child(name_row)
            .child(self.inset_divider(18.))
            .child(save_row);
        self.setting_group("This laptop", card)
    }

    fn settings_saved_laptops(&self, prefs: &Prefs) -> Div {
        let mut trust = self.panel().child(self.toggle_row(
            "Accept automatically from saved laptops",
            "Save incoming files without asking and keep both copies if names match.",
            prefs.auto,
            Action::Auto,
        ));
        let mut trusted: Vec<_> = prefs.trusted.iter().collect();
        trusted.sort_by(|(id_a, name_a), (id_b, name_b)| {
            name_a
                .to_lowercase()
                .cmp(&name_b.to_lowercase())
                .then_with(|| id_a.cmp(id_b))
        });
        if trusted.is_empty() {
            trust = trust.child(self.inset_divider(18.)).child(
                row()
                    .px(px(18.))
                    .py(px(14.))
                    .gap(px(10.))
                    .child(glyph(SHIELD, 15., self.th.muted_foreground))
                    .child(self.xsmall(
                        "Laptops you connect to will be saved here.",
                        self.th.muted_foreground,
                    )),
            );
        } else {
            for (i, (id, name)) in trusted.into_iter().enumerate() {
                trust = trust.child(self.inset_divider(18.)).child(self.setting_row(
                    name.clone(),
                    "Saved laptop",
                    self.button(
                        SharedString::from(format!("forget-{i}")),
                        "Remove",
                        None,
                        Action::Forget(id.clone()),
                        false,
                    ),
                ));
            }
        }
        self.setting_group("Saved laptops", trust)
    }

    fn settings_windows(&self, prefs: &Prefs) -> Div {
        let windows = self
            .panel()
            .child(self.toggle_row(
                "Start when you sign in",
                "Open Tethr automatically when you sign in to Windows.",
                prefs.startup,
                Action::Integration(Integration::Startup),
            ))
            .child(self.inset_divider(18.))
            .child(self.toggle_row(
                "Add “Send with Tethr” to right-click menu",
                "Send files or folders straight from File Explorer.",
                prefs.explorer,
                Action::Integration(Integration::ExplorerContextMenu),
            ))
            .child(self.inset_divider(18.))
            .child(self.toggle_row(
                "Keep running in the tray when closed",
                "Hide Tethr to the system tray instead of quitting.",
                prefs.background,
                Action::Background,
            ));

        self.setting_group("Windows", windows)
    }

    fn settings_advanced(&self, prefs: &Prefs) -> Div {
        let toggle = self
            .button(
                "toggle-advanced",
                if self.d.show_advanced { "Hide" } else { "Show" },
                None,
                Action::ToggleAdvanced,
                false,
            )
            .debug_selector(|| "toggle-advanced".into());

        let mut panel = self.panel().child(self.setting_row(
            "Advanced options",
            "File conflicts, port, speed format, and troubleshooting.",
            toggle,
        ));

        if !self.d.show_advanced {
            return self.setting_group("Advanced", panel);
        }

        let port_text = self.d.port.read(self.cx).value();
        let port_text = port_text.trim();
        let port_error = match port_text.parse::<u16>() {
            Ok(p) if p >= 1024 => None,
            _ => Some("Use a port from 1024 to 65535."),
        };
        let mut port_col = col().gap(px(6.)).w(px(120.)).child(
            div()
                .debug_selector(|| "server-port".into())
                .child(Input::new(&self.d.port)),
        );
        if let Some(err) = port_error {
            port_col = port_col.child(
                self.xsmall(err, self.th.danger)
                    .debug_selector(|| "server-port-error".into()),
            );
        }

        panel = panel
            .child(self.inset_divider(18.))
            .child(self.setting_row(
                "If a file already exists",
                "Default choice when saving incoming files with the same name.",
                self.policy_picker("default-conflict", prefs.conflict, Action::DefaultConflict),
            ))
            .child(self.inset_divider(18.))
            .child(self.segmented_row(
                "settings-units",
                "Speed format",
                "Show transfer speeds in MB/s or Gbps.",
                vec![
                    ("MB/s", !prefs.gbits, Action::SetUnits(false)),
                    ("Gbps", prefs.gbits, Action::SetUnits(true)),
                ],
            ))
            .child(self.inset_divider(18.))
            .child(self.toggle_row(
                "Reduce animations",
                "Turn down motion. Tethr also follows your Windows animation setting.",
                prefs.reduce_motion,
                Action::ReduceMotion,
            ))
            .child(self.inset_divider(18.))
            .child(self.setting_row(
                "Connection port",
                "Default is 47321. Both laptops must use the same port.",
                port_col,
            ))
            .child(self.inset_divider(18.))
            .child(self.setting_row(
                "Leftover transfer files",
                "Remove unfinished files left behind by cancelled transfers.",
                self.button(
                    "discard-partials",
                    "Clear…",
                    None,
                    Action::DiscardPartials,
                    false,
                ),
            ))
            .child(self.inset_divider(18.))
            .child(self.setting_row(
                "Diagnostics",
                "Save a summary log without file names or laptop names.",
                self.button(
                    "export-diag",
                    "Export log",
                    Some(DOWNLOAD),
                    Action::Export,
                    false,
                ),
            ));

        self.setting_group("Advanced", panel)
    }

    fn settings_about(&self) -> Div {
        let app_card = self.panel().child(
            col()
                .px(px(20.))
                .py(px(18.))
                .gap(px(8.))
                .child(brand_lockup(true))
                .child(
                    row()
                        .gap(px(8.))
                        .child(self.sub("Private, encrypted local file transfers for Windows."))
                        .child(self.badge(
                            format!("v{}", env!("CARGO_PKG_VERSION")),
                            BadgeTone::Neutral,
                        )),
                )
                .child(
                    row()
                        .items_center()
                        .gap(px(4.))
                        .child(self.sub("Made by"))
                        .child(
                            div()
                                .id("author-github")
                                .debug_selector(|| "author-github".into())
                                .cursor_pointer()
                                .focusable()
                                .tab_stop(!self.inert)
                                // Match the neighbouring `sub()` text
                                // (13px/20px) so the row reads as one line.
                                .text_size(px(13.))
                                .line_height(px(20.))
                                .text_color(self.th.info)
                                .on_click(self.cx.listener(|_, _, _, cx| {
                                    cx.open_url("https://github.com/qaizxr");
                                }))
                                .child("Qaiser Farooq"),
                        ),
                ),
        );
        self.setting_group("About", app_card)
    }
}
