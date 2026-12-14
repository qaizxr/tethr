use super::{
    format::bytes,
    primitives::{View, col, dot, row, text},
};
use crate::{
    app::Action,
    art::{CLOSE, DOWNLOAD, FOLDER, INFO, PC, SETTINGS, SHIELD, app_mark, icon},
    prefs::{Appearance, Prefs, SettingsCategory},
    scroll,
    shell::Integration,
};
use gpui::{Animation, Div, FontWeight, IntoElement, div, prelude::*, px, rgb};
use tethr::transfer::Conflict;
use std::time::Duration;

impl View<'_, '_> {
    fn setting_group(&self, title: &'static str, card: Div) -> Div {
        col()
            .gap(px(8.))
            .child(
                text(title, 11., self.p.text_faint)
                    .line_height(px(14.))
                    .font_weight(FontWeight(600.))
                    .px(px(4.)),
            )
            .child(card)
    }

    fn setting_card(&self) -> Div {
        col()
            .gap(px(0.))
            .rounded(px(12.))
            .overflow_hidden()
            .bg(rgb(self.p.card()))
    }

    fn setting_row(
        &self,
        title: impl Into<gpui::SharedString>,
        desc: impl Into<gpui::SharedString>,
        control: impl IntoElement,
    ) -> Div {
        let desc = desc.into();
        row()
            .px(px(16.))
            .py(px(13.))
            .min_h(px(58.))
            .justify_between()
            .items_center()
            .gap(px(16.))
            .child(
                col()
                    .gap(px(2.))
                    .flex_1()
                    .min_w_0()
                    .child(
                        text(title, 13.5, self.p.text)
                            .line_height(px(19.))
                            .font_weight(FontWeight(530.)),
                    )
                    .when(!desc.is_empty(), |s| {
                        s.child(
                            text(desc, 12.5, self.p.text_muted)
                                .line_height(px(18.))
                                .font_weight(FontWeight(430.)),
                        )
                    }),
            )
            .child(control)
    }

    fn segmented_row(
        &self,
        id: &'static str,
        title: &'static str,
        desc: &'static str,
        options: &[(&'static str, bool, Action)],
    ) -> Div {
        let mut items = row().gap(px(2.));
        for (i, (label, selected, action)) in options.iter().enumerate() {
            items = items.child(self.choice((id, i), label, "", action.clone(), *selected));
        }
        self.setting_row(title, desc, self.segment_track(items))
    }

    fn toggle_row(
        &self,
        id: &'static str,
        title: &'static str,
        desc: &'static str,
        on: bool,
        action: Action,
    ) -> gpui::Stateful<Div> {
        let hover = self.p.hover_fill();
        let pressed = self.p.pressed_fill();
        self.click(id, action)
            .px(px(16.))
            .py(px(13.))
            .min_h(px(58.))
            .justify_between()
            .items_center()
            .gap(px(16.))
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(pressed))
            .child(
                col()
                    .gap(px(2.))
                    .flex_1()
                    .min_w_0()
                    .child(
                        text(title, 13.5, self.p.text)
                            .line_height(px(19.))
                            .font_weight(FontWeight(530.)),
                    )
                    .when(!desc.is_empty(), |s| {
                        s.child(
                            text(desc, 12.5, self.p.text_muted)
                                .line_height(px(18.))
                                .font_weight(FontWeight(430.)),
                        )
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .w(px(38.))
                    .h(px(22.))
                    .px(px(3.))
                    .rounded_full()
                    .when(on, |s| s.justify_end().bg(rgb(self.p.accent)))
                    .when(!on, |s| s.bg(rgb(self.p.switch_off)))
                    .child(
                        div()
                            .flex_shrink_0()
                            .size(px(16.))
                            .rounded_full()
                            .bg(rgb(0xffffff)),
                    ),
            )
    }

    pub fn settings(&self) -> Div {
        let d = self.d;
        let prefs = &d.prefs;

        let query = d.search.read(self.cx).text().trim().to_lowercase();
        let results: Vec<SettingsCategory> = SettingsCategory::ALL
            .into_iter()
            .filter(|cat| {
                let keywords = cat.keywords();
                query.split_whitespace().all(|word| keywords.contains(word))
            })
            .collect();
        let active = if results.contains(&d.settings_category) {
            d.settings_category
        } else {
            results.first().copied().unwrap_or(SettingsCategory::General)
        };

        let mut tab_items = row().flex_wrap().gap(px(2.));
        for category in &results {
            let name = category.label();
            let glyph = match category {
                SettingsCategory::General => SETTINGS,
                SettingsCategory::Transfers => FOLDER,
                SettingsCategory::Network => PC,
                SettingsCategory::About => INFO,
            };
            tab_items = tab_items.child(
                self.choice(
                    ("category", *category as usize),
                    name,
                    glyph,
                    Action::SettingsCategory(*category),
                    *category == active,
                )
                .debug_selector(move || name.into()),
            );
        }
        let tabs = row().child(self.segment_track(tab_items));

        let pane_body = if results.is_empty() {
            self.setting_card().p(px(20.)).gap(px(8.)).child(
                col()
                    .gap(px(6.))
                    .child(self.label("No settings found"))
                    .child(self.sub("Try a different search term."))
                    .child(
                        row().pt(px(4.)).child(self.button(
                            "reset-search",
                            "Clear search",
                            CLOSE,
                            Action::SettingsCategory(d.settings_category),
                            false,
                        )),
                    ),
            )
        } else {
            match active {
                SettingsCategory::General => self.settings_general(prefs),
                SettingsCategory::Transfers => self.settings_transfers(prefs),
                SettingsCategory::Network => self.settings_network(prefs),
                SettingsCategory::About => self.settings_about(),
            }
        };

        let pane_el = self.maybe_animate(
            pane_body,
            ("settings-pane", active as usize),
            Animation::new(Duration::from_millis(180)).with_easing(gpui::ease_out_quint()),
            |el, t| el.opacity(0.35 + 0.65 * t).mt(px((1. - t) * 6.)),
        );

        scroll::viewport(
            div()
                .id(("settings-scroll", active as usize))
                .p(px(24.))
                .child(
                    col()
                        .max_w(px(820.))
                        .gap(px(18.))
                        .child(
                            row()
                                .flex_wrap()
                                .justify_between()
                                .items_center()
                                .gap(px(12.))
                                .child(self.title("Settings"))
                                .child(div().w(px(220.)).child(d.search.clone())),
                        )
                        .when(!results.is_empty(), |s| s.child(tabs))
                        .child(pane_el),
                ),
            &d.settings_scroll,
            self.p.text_faint,
        )
        .h_full()
        .flex_1()
    }

    fn settings_general(&self, prefs: &Prefs) -> Div {
        let interface = self
            .setting_card()
            .child(self.segmented_row(
                "appearance",
                "Appearance",
                "Choose a color theme or follow Windows.",
                &[
                    (
                        Appearance::System.label(),
                        prefs.appearance == Appearance::System,
                        Action::SelectAppearance(Appearance::System),
                    ),
                    (
                        Appearance::Light.label(),
                        prefs.appearance == Appearance::Light,
                        Action::SelectAppearance(Appearance::Light),
                    ),
                    (
                        Appearance::Dark.label(),
                        prefs.appearance == Appearance::Dark,
                        Action::SelectAppearance(Appearance::Dark),
                    ),
                ],
            ))
            .child(self.toggle_row(
                "motion",
                "Reduce motion",
                "Disable transitions and card reveals.",
                prefs.reduce_motion,
                Action::ReduceMotion,
            ));

        let windows = self
            .setting_card()
            .child(self.toggle_row(
                "startup",
                "Launch at sign-in",
                "Open Tethr automatically when you sign in to Windows.",
                prefs.startup,
                Action::Integration(Integration::Startup),
            ))
            .child(self.toggle_row(
                "explorer",
                "File Explorer · Send with Tethr",
                "Add a \u{201c}Send with Tethr\u{201d} action to the right-click menu.",
                prefs.explorer,
                Action::Integration(Integration::ExplorerContextMenu),
            ))
            .child(self.toggle_row(
                "background",
                "Close to system tray when idle",
                "Hide to the tray instead of quitting. Click the tray icon to restore.",
                prefs.background,
                Action::Background,
            ));

        col()
            .gap(px(18.))
            .child(self.setting_group("INTERFACE", interface))
            .child(self.setting_group("WINDOWS INTEGRATION", windows))
    }

    fn settings_transfers(&self, prefs: &Prefs) -> Div {
        let free_label = self
            .d
            .free
            .map(|n| format!("{} · {} available", prefs.dir.display(), bytes(n)))
            .unwrap_or_else(|| prefs.dir.display().to_string());
        let destination_row = self.setting_row(
            "Save location",
            free_label,
            self.button("browse", "Browse", "", Action::Destination, false),
        );

        let behavior = self
            .setting_card()
            .child(destination_row)
            .child(self.segmented_row(
                "conflict",
                "Existing files",
                "Default action when a file already exists at the destination.",
                &[
                    (
                        "Keep both",
                        prefs.conflict == Conflict::KeepBoth,
                        Action::DefaultConflict(Conflict::KeepBoth),
                    ),
                    (
                        "Skip",
                        prefs.conflict == Conflict::Skip,
                        Action::DefaultConflict(Conflict::Skip),
                    ),
                    (
                        "Replace",
                        prefs.conflict == Conflict::Replace,
                        Action::DefaultConflict(Conflict::Replace),
                    ),
                ],
            ))
            .child(self.segmented_row(
                "unit",
                "Primary speed unit",
                "Show throughput in megabytes or gigabits per second.",
                &[
                    ("MB/s", !prefs.gbits, Action::SetUnits(false)),
                    ("Gbps", prefs.gbits, Action::SetUnits(true)),
                ],
            ));

        let maintenance = self.setting_card().child(self.setting_row(
            "Unfinished downloads",
            "Delete partial staging files left behind by cancelled transfers.",
            self.button("discard", "Discard…", "", Action::DiscardPartials, false),
        ));

        col()
            .gap(px(18.))
            .child(self.setting_group("DESTINATION & DEFAULTS", behavior))
            .child(self.setting_group("MAINTENANCE", maintenance))
    }

    fn settings_network(&self, prefs: &Prefs) -> Div {
        let (status, dot_color, detail) = match self.d.link.running() {
            Some(active) if !active.peers.is_empty() => (
                "Connected",
                self.p.success,
                if active.ready {
                    format!(
                        "{} · {}:{}",
                        prefs.name, active.adapter.ip, active.port
                    )
                } else {
                    prefs.name.clone()
                },
            ),
            Some(active) if active.ready => (
                "Listening",
                self.p.info,
                format!(
                    "{} · {}:{}",
                    prefs.name, active.adapter.ip, active.port
                ),
            ),
            Some(_) => ("Starting…", self.p.text_faint, prefs.name.clone()),
            None => ("Offline", self.p.text_faint, prefs.name.clone()),
        };
        let status_badge = row()
            .gap(px(8.))
            .px(px(10.))
            .py(px(5.))
            .rounded(px(6.))
            .bg(rgb(self.p.layer_hi))
            .flex_shrink_0()
            .child(dot(dot_color).flex_shrink_0())
            .child(
                text(status, 12.5, self.p.text)
                    .line_height(px(16.))
                    .font_weight(FontWeight(530.)),
            );

        let identity = self
            .setting_card()
            .child(
                self.setting_row("Server status", detail, status_badge)
                    .debug_selector(|| "server-status".into()),
            )
            .child(
                col()
                    .px(px(16.))
                    .py(px(14.))
                    .gap(px(10.))
                .child(
                    row()
                        .flex_wrap()
                        .items_end()
                        .gap(px(14.))
                        .child(
                            col()
                                .gap(px(6.))
                                .flex_1()
                                .min_w(px(180.))
                                .child(
                                    text("Device name", 12.5, self.p.text_muted)
                                        .font_weight(FontWeight(500.)),
                                )
                                .child(self.d.device.clone()),
                        )
                        .child(
                            col()
                                .gap(px(6.))
                                .w(px(128.))
                                .child(
                                    text("Server port", 12.5, self.p.text_muted)
                                        .font_weight(FontWeight(500.)),
                                )
                                .child(self.d.port.clone()),
                        ),
                )
                .child(
                    text(
                        "Visible to nearby laptops on your network. Changes apply automatically when idle.",
                        12.,
                        self.p.text_faint,
                    )
                    .line_height(px(17.)),
                ),
        );

        let mut trust = self.setting_card().child(self.toggle_row(
            "auto",
            "Auto-accept from trusted devices",
            "Start incoming transfers automatically and always keep both copies.",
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
            trust = trust.child(
                row()
                    .px(px(16.))
                    .py(px(12.))
                    .gap(px(10.))
                    .items_center()
                    .child(icon(SHIELD, 15., self.p.text_faint))
                    .child(
                        text(
                            "No trusted devices paired yet. Pair once to trust automatically.",
                            12.5,
                            self.p.text_faint,
                        )
                        .line_height(px(18.)),
                    ),
            );
        } else {
            for (i, (id, name)) in trusted.into_iter().enumerate() {
                trust = trust.child(
                    self.setting_row(
                        name.clone(),
                        format!("{}…", id.chars().take(12).collect::<String>()),
                        self.button(
                            ("forget", i),
                            "Forget",
                            "",
                            Action::Forget(id.clone()),
                            false,
                        ),
                    ),
                );
            }
        }

        col()
            .gap(px(18.))
            .child(self.setting_group("IDENTITY", identity))
            .child(self.setting_group("TRUST & PAIRING", trust))
    }

    fn settings_about(&self) -> Div {
        let shortcut_row = |what: &'static str, keys: &'static str| {
            row()
                .px(px(16.))
                .py(px(10.))
                .justify_between()
                .items_center()
                .gap(px(12.))
                .child(
                    text(what, 13., self.p.text_muted)
                        .line_height(px(18.))
                        .font_weight(FontWeight(440.)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .h(px(22.))
                        .px(px(8.))
                        .rounded(px(5.))
                        .bg(rgb(self.p.layer_hi))
                        .flex_shrink_0()
                        .child(
                            text(keys, 11.5, self.p.text)
                                .line_height(px(14.))
                                .font_weight(FontWeight(530.)),
                        ),
                )
        };

        let app_card = self.setting_card().child(
            row()
                .px(px(16.))
                .py(px(14.))
                .justify_between()
                .items_center()
                .gap(px(12.))
                .child(
                    row()
                        .gap(px(12.))
                        .items_center()
                        .child(app_mark(42.))
                        .child(
                            col()
                                .gap(px(2.))
                                .child(
                                    text(
                                        format!(
                                            "Tethr {} by Hammerscale",
                                            env!("CARGO_PKG_VERSION")
                                        ),
                                        14.,
                                        self.p.text,
                                    )
                                    .font_weight(FontWeight(580.)),
                                )
                                .child(self.sub(
                                    "Encrypted high-speed file transfers between Windows laptops.",
                                )),
                        ),
                )
                .child(self.button(
                    "export",
                    "Export diagnostics",
                    DOWNLOAD,
                    Action::Export,
                    false,
                )),
        );

        let mut shortcuts = self.setting_card();
        for (what, keys) in [
            ("Home, Transfers, Speed test, History", "Ctrl + 1–4"),
            ("Settings", "Ctrl + ,"),
            ("Transfers", "Ctrl + T"),
            ("History", "Ctrl + H"),
            ("Search History or Settings", "Ctrl + F"),
            ("Back / Close", "Esc"),
            ("Next control", "Tab"),
            ("Activate focused control", "Enter"),
        ]
        .into_iter()
        {
            shortcuts = shortcuts.child(shortcut_row(what, keys));
        }

        col()
            .gap(px(18.))
            .child(app_card)
            .child(self.setting_group("KEYBOARD SHORTCUTS", shortcuts))
    }
}
