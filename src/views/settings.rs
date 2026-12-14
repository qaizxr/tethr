use super::{
    format::bytes,
    primitives::{Ui, txt},
};
use crate::{
    app::{Action, Desktop},
    art::{FOLDER, INFO, MONITOR, SETTINGS_GEAR, SHIELD, brand_lockup, glyph},
    prefs::{Appearance, Prefs, SettingsCategory},
    shell::Integration,
};
use rune::{El, Icon, Tx, col, el, row};

impl Ui<'_> {
    fn setting_group(&self, title: &'static str, card: El) -> El {
        col()
            .gap(8.0)
            .child(el().px(4.0).child(self.section(title)))
            .child(card)
    }

    fn setting_row(&self, title: impl Into<String>, desc: impl Into<String>, control: El) -> El {
        let title = title.into();
        let desc = desc.into();
        let mut copy = col()
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .gap(3.0)
            .child(self.label(title).wrap());
        if !desc.is_empty() {
            copy = copy.child(self.sub(desc).w_full().wrap());
        }
        row()
            .w_full()
            .px(16.0)
            .py(12.0)
            .gap(16.0)
            .center_y()
            .child(copy)
            .child(control)
    }

    fn segmented_row(
        &self,
        title: &'static str,
        desc: &'static str,
        options: Vec<(&'static str, bool, Action)>,
    ) -> El {
        let labels: Vec<&str> = options.iter().map(|(l, _, _)| *l).collect();
        let selected = options.iter().position(|(_, sel, _)| *sel);
        let actions: Vec<Action> = options.into_iter().map(|(_, _, a)| a).collect();
        let control = self.segmented(&labels, selected, move |s, i, tx| {
            s.act(actions[i].clone(), tx)
        });
        self.setting_row(title, desc, control)
    }

    fn toggle_row(&self, title: &'static str, desc: &'static str, on: bool, action: Action) -> El {
        self.setting_row(
            title,
            desc,
            rune_kit::Switch::new(on)
                .web()
                .hide_label()
                .label(title)
                .on_toggle_tx(move |s: &mut Desktop, tx: &mut Tx| {
                    let action = action.clone();
                    s.act(action, tx)
                })
                .build(self.k)
                .key(format!("toggle-{title}")),
        )
    }

    pub fn settings(&self) -> El {
        let prefs = &self.s.prefs;
        let query = self.s.search.text.trim().to_lowercase();
        let results: Vec<SettingsCategory> = SettingsCategory::ALL
            .into_iter()
            .filter(|cat| {
                let keywords = cat.keywords();
                query.split_whitespace().all(|word| keywords.contains(word))
            })
            .collect();
        let active = if results.contains(&self.s.settings_category) {
            self.s.settings_category
        } else {
            results
                .first()
                .copied()
                .unwrap_or(SettingsCategory::General)
        };

        let tabs_el = (!results.is_empty()).then(|| {
            self.page_tabs(
                "settings-tabs",
                "Settings",
                results.iter().copied().map(|category| {
                    let icon: &'static Icon = match category {
                        SettingsCategory::General => &SETTINGS_GEAR,
                        SettingsCategory::Transfers => &FOLDER,
                        SettingsCategory::Network => &MONITOR,
                        SettingsCategory::About => &INFO,
                    };
                    (
                        category.label(),
                        Some(icon),
                        category == active,
                        Action::SettingsCategory(category),
                    )
                }),
            )
        });

        let pane_body = if results.is_empty() {
            self.empty_state(
                &crate::art::MAGNIFYING_GLASS,
                "No settings found",
                "Try a different search term.",
            )
            .child(self.button(
                "Clear search",
                None,
                Action::SettingsCategory(self.s.settings_category),
                false,
            ))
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
            .max_w(820.0)
            .gap(16.0)
            .child(
                row()
                    .wrap()
                    .justify_between()
                    .center_y()
                    .gap(12.0)
                    .child(self.page_title("Settings"))
                    .child(self.search_field()),
            )
            .children(tabs_el)
            .child(pane_body);
        super::scroll_page(self.k, "settings-scroll".into(), content)
    }

    fn settings_general(&self, prefs: &Prefs) -> El {
        let interface = self
            .panel()
            .child(self.segmented_row(
                "Appearance",
                "Choose a color theme or follow Windows.",
                vec![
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
            .child(self.divider())
            .child(self.toggle_row(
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
            .gap(18.0)
            .child(self.setting_group("Interface", interface))
            .child(self.setting_group("Windows integration", windows))
    }

    fn settings_transfers(&self, prefs: &Prefs) -> El {
        let free_label = self.s.free.map_or_else(
            || prefs.dir.display().to_string(),
            |free| format!("{} · {} available", prefs.dir.display(), bytes(free)),
        );
        let destination_row = self.setting_row(
            "Save location",
            free_label,
            self.button("Browse", None, Action::Destination, false),
        );

        let behavior = self
            .panel()
            .child(destination_row.help(prefs.dir.display().to_string()))
            .child(self.divider())
            .child(self.setting_row(
                "Existing files",
                "When a file has the same name.",
                self.policy_picker(prefs.conflict, Action::DefaultConflict),
            ))
            .child(self.divider())
            .child(self.segmented_row(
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
            self.button("Discard…", None, Action::DiscardPartials, false),
        ));

        col()
            .gap(18.0)
            .child(self.setting_group("Destination and defaults", behavior))
            .child(self.setting_group("Maintenance", maintenance))
    }

    fn settings_network(&self, prefs: &Prefs) -> El {
        let active = self.s.link.running();
        let (status, variant, detail) = match active {
            Some(a) if !a.peers.is_empty() => (
                "Connected",
                rune_kit::BadgeVariant::Success,
                if a.ready {
                    format!("{} · {}:{}", prefs.name, a.adapter.ip, a.port)
                } else {
                    prefs.name.clone()
                },
            ),
            Some(a) if a.ready => (
                "Listening",
                rune_kit::BadgeVariant::Accent,
                format!("{} · {}:{}", prefs.name, a.adapter.ip, a.port),
            ),
            Some(_) => (
                "Starting…",
                rune_kit::BadgeVariant::Neutral,
                prefs.name.clone(),
            ),
            None => (
                "Offline",
                rune_kit::BadgeVariant::Neutral,
                prefs.name.clone(),
            ),
        };
        let status_badge = rune_kit::Badge::new(status).variant(variant).build(self.k);
        let identity = self
            .panel()
            .child(
                self.setting_row("Server status", detail, status_badge)
                    .key("server-status"),
            )
            .child(self.divider())
            .child(
                col()
                    .px(16.0)
                    .py(14.0)
                    .gap(10.0)
                    .child(
                        row()
                            .wrap()
                            .items_end()
                            .gap(14.0)
                            .child(
                                col()
                                    .gap(6.0)
                                    .grow(1.0)
                                    .min_w(180.0)
                                    .child(txt(
                                        "Device name",
                                        self.k.ty.text_xsmall_medium,
                                        self.k.c.text_muted,
                                    ))
                                    .child(self.device_field()),
                            )
                            .child(
                                col()
                                    .gap(6.0)
                                    .w(128.0)
                                    .child(txt(
                                        "Server port",
                                        self.k.ty.text_xsmall_medium,
                                        self.k.c.text_muted,
                                    ))
                                    .child(self.port_field()),
                            ),
                    )
                    .child(txt(
                        "Visible to nearby laptops on your network. Changes apply automatically when idle.",
                        self.k.ty.text_xsmall,
                        self.k.c.text_muted,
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
                    .px(16.0)
                    .py(12.0)
                    .gap(10.0)
                    .center_y()
                    .child(glyph(&SHIELD, 15.0, self.k.c.icon_faint))
                    .child(txt(
                        "Paired laptops will appear here.",
                        self.k.ty.text_xsmall,
                        self.k.c.text_faint,
                    )),
            );
        } else {
            for (i, (id, name)) in trusted.into_iter().enumerate() {
                trust = trust.child(self.divider()).child(
                    self.setting_row(
                        name.clone(),
                        format!("{}…", id.chars().take(12).collect::<String>()),
                        self.button("Forget", None, Action::Forget(id.clone()), false)
                            .key(format!("forget-{i}")),
                    ),
                );
            }
        }

        col()
            .gap(18.0)
            .child(self.setting_group("Device and server", identity))
            .child(self.setting_group("Trust and pairing", trust))
    }

    fn settings_about(&self) -> El {
        let shortcut_row = |ui: &Ui<'_>, what: &'static str, keys: &'static str| {
            row()
                .w_full()
                .px(16.0)
                .py(10.0)
                .gap(12.0)
                .center_y()
                .justify_between()
                .child(ui.label(what))
                .child(
                    rune_kit::Keybind::new(&keys.split(" + ").collect::<Vec<_>>())
                        .keep_case()
                        .build(ui.k),
                )
        };

        let app_card = self.panel().child(
            row()
                .px(16.0)
                .py(14.0)
                .justify_between()
                .center_y()
                .gap(12.0)
                .child(
                    col()
                        .gap(8.0)
                        .child(brand_lockup(self.dark))
                        .child(self.sub(format!(
                            "Version {} · Hammerscale",
                            env!("CARGO_PKG_VERSION")
                        )))
                        .child(self.sub("Encrypted transfers between Windows laptops.")),
                )
                .child(self.button(
                    "Export diagnostics",
                    Some(&crate::art::DOWNLOAD),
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
            ("Toggle sidebar", "Ctrl + B"),
            ("Search History or Settings", "Ctrl + F"),
            ("Back / Close", "Esc"),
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
            .gap(18.0)
            .child(self.setting_group("Application", app_card))
            .child(self.setting_group("Keyboard shortcuts", shortcuts))
    }
}
