use super::{
    format::bytes,
    primitives::{View, col, row},
};
use crate::{
    app::Action,
    art::{DOWNLOAD, FOLDER, INFO, MAGNIFYING_GLASS, PC, SETTINGS, SHIELD, brand_lockup, glyph},
    prefs::{Prefs, SettingsCategory},
    scroll,
    shell::Integration,
};
use gpui::{Div, SharedString, div, prelude::*, px};
use tethr::components::controls::{self, BadgeVariant, ButtonVariant};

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
            .px(px(16.))
            .py(px(12.))
            .gap(px(16.))
            .child(copy)
            .child(control)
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
        let control = controls::switch_control(SharedString::from(key), on, self.p)
            .tab_stop(!self.inert)
            .on_click(self.cx.listener(move |this, _, w, cx| {
                this.act(action.clone(), w, cx);
            }));
        self.setting_row(title, desc, control)
    }

    pub fn settings(&self) -> Div {
        let prefs = &self.d.prefs;
        let query = self.d.search.read(self.cx).text().trim().to_lowercase();
        let results: Vec<SettingsCategory> = SettingsCategory::ALL
            .into_iter()
            .filter(|cat| {
                let keywords = cat.keywords();
                query.split_whitespace().all(|word| keywords.contains(word))
            })
            .collect();
        let active = if results.contains(&self.d.settings_category) {
            self.d.settings_category
        } else {
            results
                .first()
                .copied()
                .unwrap_or(SettingsCategory::General)
        };

        let tabs_el = (!results.is_empty()).then(|| {
            let mut bar = row()
                .flex_wrap()
                .justify_between()
                .gap(px(8.))
                .child(self.page_tabs(
                    "settings-tabs",
                    results.iter().copied().map(|category| {
                        let icon = match category {
                            SettingsCategory::General => SETTINGS,
                            SettingsCategory::Transfers => FOLDER,
                            SettingsCategory::Network => PC,
                            SettingsCategory::About => INFO,
                        };
                        (
                            category.label(),
                            Some(icon),
                            category == active,
                            Action::SettingsCategory(category),
                        )
                    }),
                ));
            if !query.is_empty() {
                bar = bar.child(
                    row()
                        .gap(px(6.))
                        .flex_shrink_0()
                        .child(self.xsmall(
                            format!(
                                "{} {} matching",
                                results.len(),
                                if results.len() == 1 {
                                    "category"
                                } else {
                                    "categories"
                                }
                            ),
                            self.p.text_muted,
                        ))
                        .child(
                            controls::button(
                                "clear-settings-filter",
                                "Clear",
                                ButtonVariant::Ghost,
                                self.p,
                            )
                            .tab_stop(!self.inert)
                            .on_click(self.cx.listener(
                                |this, _, w, cx| {
                                    this.search.update(cx, |input, cx| input.clear(w, cx));
                                    cx.notify();
                                },
                            )),
                        ),
                );
            }
            bar
        });

        let pane_body = if results.is_empty() {
            self.empty_state(
                MAGNIFYING_GLASS,
                "No settings found",
                "Try a different search term.",
            )
            .child(
                controls::button(
                    "clear-settings-search",
                    "Clear search",
                    ButtonVariant::Neutral,
                    self.p,
                )
                .tab_stop(!self.inert)
                .on_click(self.cx.listener(|this, _, w, cx| {
                    this.search.update(cx, |input, cx| input.clear(w, cx));
                    cx.notify();
                })),
            )
        } else {
            match active {
                SettingsCategory::General => self.settings_general(prefs),
                SettingsCategory::Transfers => self.settings_transfers(prefs),
                SettingsCategory::Network => self.settings_network(prefs),
                SettingsCategory::About => self.settings_about(),
            }
        };

        let content = col()
            .w_full()
            .max_w(px(820.))
            .pb(px(24.))
            .gap(px(16.))
            .child(
                row()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(12.))
                    .child(self.page_title("Settings"))
                    .child(
                        div()
                            .w(px(220.))
                            .debug_selector(|| "settings-search".into())
                            .child(self.d.search.clone()),
                    ),
            )
            .children(tabs_el)
            .child(pane_body);

        scroll::viewport(
            div()
                .id("settings-scroll")
                .flex()
                .flex_col()
                .items_center()
                .px(px(24.))
                .py(px(18.))
                .child(content),
            &self.d.settings_scroll,
            self.p.text_faint,
        )
        .flex_1()
    }

    fn settings_general(&self, prefs: &Prefs) -> Div {
        let interface = self.panel().child(self.toggle_row(
            "Reduce motion",
            "Limit animations. Tethr also follows Windows motion settings.",
            prefs.reduce_motion,
            Action::ReduceMotion,
        ));

        let windows = self
            .panel()
            .child(self.toggle_row(
                "Launch at sign-in",
                "Open Tethr automatically when you sign in to Windows.",
                prefs.startup,
                Action::Integration(Integration::Startup),
            ))
            .child(self.divider())
            .child(self.toggle_row(
                "File Explorer · Send with Tethr",
                "Add a \u{201c}Send with Tethr\u{201d} action to the right-click menu.",
                prefs.explorer,
                Action::Integration(Integration::ExplorerContextMenu),
            ))
            .child(self.divider())
            .child(self.toggle_row(
                "Close to system tray when idle",
                "Hide to the tray instead of quitting. Click the tray icon to restore.",
                prefs.background,
                Action::Background,
            ));

        col()
            .gap(px(18.))
            .child(self.setting_group("Interface", interface))
            .child(self.setting_group("Windows integration", windows))
    }

    fn settings_transfers(&self, prefs: &Prefs) -> Div {
        let free_label = self.d.free.map_or_else(
            || prefs.dir.display().to_string(),
            |free| format!("{} · {} available", prefs.dir.display(), bytes(free)),
        );
        let destination_row = self.setting_row(
            "Save location",
            free_label,
            self.button("settings-dest", "Browse", None, Action::Destination, false),
        );

        let behavior = self
            .panel()
            .child(destination_row)
            .child(self.divider())
            .child(self.setting_row(
                "Existing files",
                "When a file has the same name.",
                self.policy_picker("default-conflict", prefs.conflict, Action::DefaultConflict),
            ))
            .child(self.divider())
            .child(self.segmented_row(
                "settings-units",
                "Primary speed unit",
                "Show throughput in megabytes or gigabits per second.",
                vec![
                    ("MB/s", !prefs.gbits, Action::SetUnits(false)),
                    ("Gbps", prefs.gbits, Action::SetUnits(true)),
                ],
            ));

        let maintenance = self.panel().child(self.setting_row(
            "Unfinished downloads",
            "Delete partial staging files left behind by cancelled transfers.",
            self.button(
                "discard-partials",
                "Discard…",
                None,
                Action::DiscardPartials,
                false,
            ),
        ));

        col()
            .gap(px(18.))
            .child(self.setting_group("Destination and defaults", behavior))
            .child(self.setting_group("Maintenance", maintenance))
    }

    fn settings_network(&self, prefs: &Prefs) -> Div {
        let active = self.d.link.running();
        let (status, variant, detail) = match active {
            Some(a) if !a.peers.is_empty() => (
                "Connected",
                BadgeVariant::Success,
                if a.ready {
                    format!("{} · {}:{}", prefs.name, a.adapter.ip, a.port)
                } else {
                    prefs.name.clone()
                },
            ),
            Some(a) if a.ready => (
                "Listening",
                BadgeVariant::Accent,
                format!("{} · {}:{}", prefs.name, a.adapter.ip, a.port),
            ),
            Some(_) => ("Starting…", BadgeVariant::Neutral, prefs.name.clone()),
            None => ("Offline", BadgeVariant::Neutral, prefs.name.clone()),
        };
        let status_badge = controls::badge(status, variant, self.p);
        let dev_text = self.d.device.read(self.cx).text().trim();
        let dev_error = if dev_text.is_empty() {
            Some("Enter a device name.")
        } else if !is_valid_device_name(dev_text) {
            Some("Use up to 64 printable characters.")
        } else {
            None
        };
        let port_text = self.d.port.read(self.cx).text().trim();
        let port_error = match port_text.parse::<u16>() {
            Ok(p) if p >= 1024 => None,
            _ => Some("Use a port from 1024 to 65535."),
        };

        let mut dev_col = col()
            .gap(px(6.))
            .flex_1()
            .min_w(px(180.))
            .child(self.section("Device name"))
            .child(
                div()
                    .debug_selector(|| "device-name".into())
                    .child(self.d.device.clone()),
            );
        if let Some(err) = dev_error {
            dev_col = dev_col.child(
                self.xsmall(err, self.p.danger.fg)
                    .debug_selector(|| "device-name-error".into()),
            );
        }

        let mut port_col = col()
            .gap(px(6.))
            .w(px(148.))
            .child(self.section("Server port"))
            .child(
                div()
                    .debug_selector(|| "server-port".into())
                    .child(self.d.port.clone()),
            );
        if let Some(err) = port_error {
            port_col = port_col.child(
                self.xsmall(err, self.p.danger.fg)
                    .debug_selector(|| "server-port-error".into()),
            );
        }

        let identity = self
            .panel()
            .child(self.setting_row("Server status", detail, status_badge))
            .child(self.divider())
            .child(
                col()
                    .px(px(16.))
                    .py(px(14.))
                    .gap(px(10.))
                    .child(
                        row()
                            .flex_wrap()
                            .items_start()
                            .gap(px(14.))
                            .child(dev_col)
                            .child(port_col),
                    )
                    .child(self.xsmall(
                        "Visible to nearby laptops on your network. Changes apply automatically when idle.",
                        self.p.text_muted,
                    )),
            );

        let mut trust = self.panel().child(self.toggle_row(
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
            trust = trust.child(self.divider()).child(
                row()
                    .px(px(16.))
                    .py(px(12.))
                    .gap(px(10.))
                    .child(glyph(SHIELD, 15., self.p.icon_faint))
                    .child(self.xsmall("Paired laptops will appear here.", self.p.text_faint)),
            );
        } else {
            for (i, (id, name)) in trusted.into_iter().enumerate() {
                trust = trust.child(self.divider()).child(self.setting_row(
                    name.clone(),
                    format!("{}…", id.chars().take(12).collect::<String>()),
                    self.button(
                        SharedString::from(format!("forget-{i}")),
                        "Forget",
                        None,
                        Action::Forget(id.clone()),
                        false,
                    ),
                ));
            }
        }

        col()
            .gap(px(18.))
            .child(self.setting_group("Device and server", identity))
            .child(self.setting_group("Trust and pairing", trust))
    }

    fn settings_about(&self) -> Div {
        let shortcut_row = |v: &View<'_, '_>, what: &'static str, keys: &'static str| {
            let parts: Vec<&str> = keys.split(" + ").collect();
            row()
                .w_full()
                .px(px(16.))
                .py(px(10.))
                .gap(px(12.))
                .justify_between()
                .child(v.label(what))
                .child(controls::keybind(&parts, v.p))
        };

        let app_card = self.panel().child(
            row()
                .px(px(16.))
                .py(px(14.))
                .justify_between()
                .gap(px(12.))
                .child(
                    col()
                        .gap(px(8.))
                        .child(brand_lockup(true))
                        .child(self.sub(format!(
                            "Version {} · Hammerscale",
                            env!("CARGO_PKG_VERSION")
                        )))
                        .child(self.sub("Encrypted transfers between Windows laptops."))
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
                                        .text_size(px(12.))
                                        .line_height(px(16.))
                                        .text_color(self.p.info.fg)
                                        .hover(|s| s.underline())
                                        .on_click(self.cx.listener(|_, _, _, cx| {
                                            cx.open_url("https://github.com/qaizxr");
                                        }))
                                        .child("Qaiser Farooq"),
                                ),
                        ),
                )
                .child(self.button(
                    "export-diag",
                    "Export diagnostics",
                    Some(DOWNLOAD),
                    Action::Export,
                    false,
                )),
        );

        let mut shortcuts = self.panel();
        for (i, (what, keys)) in [
            ("Home, Transfers, Speed test, History", "Ctrl + 1–4"),
            ("Settings", "Ctrl + ,"),
            ("Transfers", "Ctrl + T"),
            ("History", "Ctrl + H"),
            ("Search History or Settings", "Ctrl + F"),
            ("Close dialog", "Esc"),
            ("Next control", "Tab"),
            ("Activate focused control", "Enter"),
        ]
        .into_iter()
        .enumerate()
        {
            if i > 0 {
                shortcuts = shortcuts.child(self.divider());
            }
            shortcuts = shortcuts.child(shortcut_row(self, what, keys));
        }

        col()
            .gap(px(18.))
            .child(self.setting_group("Application", app_card))
            .child(self.setting_group("Keyboard shortcuts", shortcuts))
    }
}
