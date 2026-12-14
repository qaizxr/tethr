use crate::{
    app::{Action, Desktop},
    art::{DOWNLOAD, FOLDER, glyph},
};
use rune::{Color, El, Icon, TextStyle, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, IconButton, IconButtonVariant, Kit, TextInput};
use std::time::Instant;
use tethr::network::Peer;

pub struct Ui<'a> {
    pub s: &'a Desktop,
    pub k: &'static Kit,
    pub dark: bool,
}

pub fn txt(s: impl Into<String>, style: TextStyle, color: Color) -> El {
    text(s.into()).font(style).color(color)
}

impl<'a> Ui<'a> {
    pub fn page_title(&self, s: impl Into<String>) -> El {
        txt(
            s,
            TextStyle::new(18.0, 530.0).lh(24.0).tracking(-0.2),
            self.k.c.text_base,
        )
    }

    pub fn title(&self, s: impl Into<String>) -> El {
        txt(s, self.k.ty.body_medium, self.k.c.text_base)
    }

    pub fn label(&self, s: impl Into<String>) -> El {
        txt(s, self.k.ty.ui_medium, self.k.c.text_base)
    }

    pub fn sub(&self, s: impl Into<String>) -> El {
        txt(s, self.k.ty.ui, self.k.c.text_muted)
    }

    pub fn metric(&self, s: impl Into<String>) -> El {
        txt(
            s,
            TextStyle::new(16.0, 560.0)
                .lh(20.0)
                .tracking(-0.15)
                .features("'tnum' 1"),
            self.k.c.text_base,
        )
    }

    pub fn metric_large(&self, s: impl Into<String>) -> El {
        txt(
            s,
            TextStyle::new(20.0, 560.0)
                .lh(24.0)
                .tracking(-0.2)
                .features("'tnum' 1"),
            self.k.c.text_base,
        )
    }

    pub fn num_sub(&self, s: impl Into<String>) -> El {
        txt(s, self.k.ty.ui.features("'tnum' 1"), self.k.c.text_muted)
    }

    pub fn mono_addr(&self, s: impl Into<String>) -> El {
        txt(
            s,
            TextStyle::new(13.0, 500.0).mono().lh(18.0),
            self.k.c.text_base,
        )
    }

    pub fn panel(&self) -> El {
        col()
            .fill(self.k.c.layer_01)
            .radius(self.k.radius.lg)
            .border(0.5, self.k.c.border_muted)
    }

    pub fn card(&self) -> El {
        self.panel().padding(16.0).gap(12.0)
    }

    pub fn prompt_card(&self, icon: &'static Icon, title: &'static str) -> El {
        self.card()
            .items_center()
            .py(44.0)
            .child(glyph(icon, 32.0, self.k.c.icon_muted))
            .child(self.label(title))
    }

    pub fn symbol(&self, icon: &'static Icon) -> El {
        el().size(36.0, 36.0)
            .fill(self.k.c.layer_02)
            .radius(self.k.radius.md)
            .border(0.5, self.k.c.border_muted)
            .center()
            .child(glyph(icon, 18.0, self.k.c.icon_base))
    }

    pub fn divider(&self) -> El {
        rune_kit::Divider::horizontal().build(self.k)
    }

    pub fn warning(&self, message: impl Into<String>) -> El {
        rune_kit::Callout::warning()
            .description(message)
            .build(self.k)
    }

    pub fn busy(&self, status: impl Into<String>) -> El {
        row()
            .gap(8.0)
            .center_y()
            .child(
                rune_kit::Loader::new()
                    .size(16.0)
                    .color(self.k.c.icon_muted)
                    .essential(true)
                    .build(self.k),
            )
            .child(self.label(status))
    }

    pub fn back(&self, label: &'static str, action: Action) -> El {
        self.link(label, Some(crate::art::BACK), action).ml(-10.0)
    }

    pub fn section(&self, name: impl Into<String>) -> El {
        txt(name, self.k.ty.text_xsmall_medium, self.k.c.text_muted)
    }

    pub fn action_card(
        &self,
        key: &'static str,
        icon: &'static Icon,
        title: &'static str,
        description: impl Into<String>,
        status: Option<El>,
        action: Action,
    ) -> El {
        let description = description.into();
        let header = row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(glyph(icon, 18.0, self.k.c.icon_base))
            .child(self.label(title).grow(1.0))
            .children(status)
            .child(
                glyph(&crate::art::CHEVRON_RIGHT, 16.0, self.k.c.icon_muted)
                    .group_color(self.k.c.icon_base),
            );
        let card = self
            .card()
            .key(key)
            .role("button")
            .label(title)
            .focusable(true)
            .press_on_return()
            .hover_group()
            .grow(1.0)
            .min_w(0.0)
            .child(header)
            .child(self.sub(description).w_full().wrap())
            .on_press(move |s: &mut Desktop, tx: &mut Tx| s.act(action.clone(), tx));
        self.k.focus_ring(
            self.k
                .interactive_with(card, self.k.c.layer_02, self.k.c.pressed),
            2.0,
            2.0,
        )
    }

    pub fn button(
        &self,
        label: impl Into<String>,
        icon: Option<&'static Icon>,
        action: Action,
        primary: bool,
    ) -> El {
        self.button_styled(label, icon, action, primary, false)
    }

    pub fn danger_button(
        &self,
        label: impl Into<String>,
        icon: Option<&'static Icon>,
        action: Action,
    ) -> El {
        self.button_styled(label, icon, action, false, true)
    }

    fn button_styled(
        &self,
        label: impl Into<String>,
        icon: Option<&'static Icon>,
        action: Action,
        primary: bool,
        danger: bool,
    ) -> El {
        let variant = if primary {
            ButtonVariant::Contrast
        } else if danger {
            ButtonVariant::Danger
        } else {
            ButtonVariant::Neutral
        };
        let mut b =
            Button::new(label)
                .variant(variant)
                .on_press(move |s: &mut Desktop, tx: &mut Tx| {
                    let action = action.clone();
                    s.act(action, tx)
                });
        if let Some(icon) = icon {
            b = b.icon(icon);
        }
        b.build(self.k)
    }

    /// Ghost text+icon action (back, dismiss-adjacent links, toolbar text buttons).
    pub fn link(
        &self,
        label: impl Into<String>,
        icon: Option<&'static Icon>,
        action: Action,
    ) -> El {
        let mut b = Button::new(label).variant(ButtonVariant::Ghost).on_press(
            move |s: &mut Desktop, tx: &mut Tx| {
                let action = action.clone();
                s.act(action, tx)
            },
        );
        if let Some(icon) = icon {
            b = b.icon(icon);
        }
        b.build(self.k)
    }

    pub fn icon_button(&self, icon: &'static Icon, action: Action, help: impl Into<String>) -> El {
        IconButton::new(icon)
            .variant(IconButtonVariant::Ghost)
            .help(help)
            .on_press(move |s: &mut Desktop, tx: &mut Tx| {
                let action = action.clone();
                s.act(action, tx)
            })
            .build(self.k)
    }

    /// OpenCode's navigation tabs sit directly on the page. Only the active
    /// tab gets a surface. Inline preference choices keep Rune's shared track.
    pub fn page_tabs(
        &self,
        key: &'static str,
        name: &'static str,
        options: impl IntoIterator<Item = (&'static str, Option<&'static Icon>, bool, Action)>,
    ) -> El {
        use rune_kit::headless::{TabItem, Tabs};

        let k = self.k;
        let mut tabs = Tabs::new(key)
            .label(name)
            .tablist(row().key(key).gap(6.0).center_y());
        let mut actions = Vec::new();
        for (title, icon, active, action) in options {
            let ink = if active {
                k.c.text_base
            } else {
                k.c.text_muted
            };
            let mut tab = row()
                .key(format!("{key}-{title}"))
                .h(k.text_size(if icon.is_some() { 28.0 } else { 24.0 }))
                .px(8.0)
                .gap(8.0)
                .center()
                .radius(k.radius.md)
                .hover_group();
            if let Some(icon) = icon {
                tab = tab.child(glyph(icon, k.text_size(16.0), ink).group_color(k.c.text_base));
            }
            tab = tab.child(txt(title, k.ty.ui_compact, ink).group_color(k.c.text_base));
            if active {
                tabs = tabs.selected(actions.len());
                tab = tab.fill(k.c.layer_03).border(0.5, k.c.border_muted);
            } else {
                tab = k.interactive_with(tab, k.c.layer_01, k.c.pressed);
            }
            tabs = tabs.tab(TabItem::new(title, title).trigger(k.focus_ring(tab, 2.0, 0.0)));
            actions.push(action);
        }
        tabs.on_select_tx(move |s: &mut Desktop, i, _, tx| s.act(actions[i].clone(), tx))
            .build_tablist()
    }

    pub fn segmented<F>(&self, labels: &[&str], selected: Option<usize>, pick: F) -> El
    where
        F: Fn(&mut Desktop, usize, &mut Tx) + Clone + 'static,
    {
        rune_kit::SegmentedControl::new(labels, selected)
            .fit()
            .on_pick(pick)
            .build(self.k)
    }

    pub fn policy_picker(
        &self,
        choice: tethr::transfer::Conflict,
        action: impl Fn(tethr::transfer::Conflict) -> Action + Clone + 'static,
    ) -> El {
        use tethr::transfer::Conflict;
        let policies = [Conflict::KeepBoth, Conflict::Skip, Conflict::Replace];
        let selected = policies.iter().position(|p| *p == choice);
        self.segmented(
            &policies.map(super::format::policy),
            selected,
            move |s, i, tx| s.act(action(policies[i]), tx),
        )
    }

    fn search_input(&self, edit: &rune::TextEdit, label: &'static str) -> TextInput {
        let mut field = TextInput::new(edit);
        if !edit.text.is_empty() {
            field = field.clear_button();
        }
        field
            .placeholder(label)
            .leading_icon(&crate::art::MAGNIFYING_GLASS)
            .width(Some(220.0))
            .label(label)
    }

    pub fn search_field(&self) -> El {
        self.search_input(&self.s.search, "Search settings")
            .on_edit(|s: &mut Desktop| &mut s.search)
            .build(self.k)
            .key("settings-search")
    }

    pub fn history_field(&self) -> El {
        self.search_input(&self.s.history_search, "Search history")
            .on_edit(|s: &mut Desktop| &mut s.history_search)
            .build(self.k)
            .key("history-search")
    }

    pub fn manual_field(&self) -> El {
        TextInput::new(&self.s.manual)
            .placeholder(format!(
                "192.168.1.24:{}",
                self.s.link.running().map_or(self.s.prefs.port, |a| a.port)
            ))
            .label("IP address")
            .width(None)
            .on_edit(|s: &mut Desktop| &mut s.manual)
            .on_submit(|s: &mut Desktop, tx: &mut Tx| s.act(Action::Manual, tx))
            .build(self.k)
            .key("manual-address")
    }

    pub fn device_field(&self) -> El {
        TextInput::new(&self.s.device)
            .placeholder("Device name")
            .label("Device name")
            .width(None)
            .on_edit(|s: &mut Desktop| &mut s.device)
            .on_change(|s: &mut Desktop, _| s.edits = Some(Instant::now()))
            .build(self.k)
            .key("device-name")
    }

    pub fn port_field(&self) -> El {
        TextInput::new(&self.s.port)
            .placeholder("47321")
            .label("Server port")
            .width(None)
            .on_edit(|s: &mut Desktop| &mut s.port)
            .on_change(|s: &mut Desktop, _| s.edits = Some(Instant::now()))
            .build(self.k)
            .key("server-port")
    }

    pub fn media_row(&self, leading: El, title: String, subtitle: String, trailing: El) -> El {
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(leading)
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .gap(3.0)
                    .child(self.label(title.clone()).truncate().help(title))
                    .child(self.sub(subtitle.clone()).truncate().help(subtitle)),
            )
            .child(trailing)
    }

    pub fn status_pill(&self, complete: bool) -> El {
        use rune_kit::{Badge, BadgeVariant};
        if complete {
            Badge::new("Complete").variant(BadgeVariant::Success)
        } else {
            Badge::new("Interrupted").variant(BadgeVariant::Warning)
        }
        .build(self.k)
    }

    pub fn empty_state(&self, icon: &'static Icon, title: &str, description: &str) -> El {
        col()
            .w_full()
            .py(64.0)
            .center()
            .gap(8.0)
            .child(self.panel().size(48.0, 48.0).center().child(glyph(
                icon,
                22.0,
                self.k.c.icon_muted,
            )))
            .child(self.label(title.to_owned()))
            .child(self.sub(description.to_owned()))
    }

    pub fn destination(&self) -> El {
        row()
            .gap(14.0)
            .center_y()
            .child(self.symbol(&FOLDER))
            .child(
                col()
                    .gap(3.0)
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .child(
                        self.label(self.s.prefs.dir.display().to_string())
                            .help(self.s.prefs.dir.display().to_string())
                            .truncate(),
                    )
                    .child(self.sub(match self.s.free {
                        Some(free) => format!("{} available", super::format::bytes(free)),
                        None => "Checking storage…".into(),
                    })),
            )
            .child(self.button("Browse", None, Action::Destination, false))
    }

    pub fn pairing_dialog(&self, peer: &Peer, code: &str) -> rune_kit::Dialog {
        let mut digits = row().justify_center().gap(6.0).py(10.0);
        for (i, digit) in code.chars().enumerate() {
            if i == 3 {
                digits = digits.child(el().w(8.0));
            }
            digits = digits.child(
                el().size(40.0, 48.0)
                    .fill(self.k.c.layer_02)
                    .radius(self.k.radius.md)
                    .border(0.5, self.k.c.border_base)
                    .center()
                    .child(txt(
                        digit.to_string(),
                        TextStyle::new(22.0, 560.0).mono().lh(26.0),
                        self.k.c.text_base,
                    )),
            );
        }
        rune_kit::Dialog::new("pairing-dialog", format!("Pair with {}?", peer.name))
            .open(true)
            .fit()
            .click_outside(false)
            .close_button(false)
            .description(format!(
                "Confirm all six digits match the laptop at {}.",
                peer.addr.ip()
            ))
            .child(digits)
            .footer(
                row()
                    .justify_end()
                    .gap(8.0)
                    .child(self.button("Decline", None, Action::Pair(false), false))
                    .child(
                        self.button(
                            "Codes match",
                            Some(&crate::art::CHECK),
                            Action::Pair(true),
                            true,
                        )
                        .default_button(),
                    ),
            )
    }

    pub fn confirm_discard_dialog(&self) -> rune_kit::Dialog {
        rune_kit::Dialog::new("discard-dialog", "Discard unfinished transfers?")
            .open(true)
            .fit()
            .click_outside(false)
            .on_close_tx(|s: &mut Desktop, tx| s.act(Action::CancelDiscard, tx))
            .description(format!(
                "Delete Tethr partial files in {}? Incomplete downloads will restart from the beginning.",
                self.s.prefs.dir.display()
            ))
            .footer(
                row().justify_end().gap(8.0)
                    .child(self.button("Cancel", None, Action::CancelDiscard, false).key("cancel-discard"))
                    .child(self.danger_button("Discard", None, Action::ConfirmDiscard)),
            )
    }

    pub fn clear_history_dialog(&self) -> rune_kit::Dialog {
        rune_kit::Dialog::new("clear-history-dialog", "Clear all history?")
            .open(true)
            .fit()
            .click_outside(false)
            .on_close_tx(|s: &mut Desktop, tx| s.act(Action::Dismiss, tx))
            .description(
                "This removes all transfer and speed test records, including filtered entries. Your files and active transfers stay in place.",
            )
            .footer(
                row()
                    .key("clear-confirmation")
                    .justify_end()
                    .gap(8.0)
                    .child(
                        self.button("Cancel", None, Action::Dismiss, false)
                            .key("cancel-clear"),
                    )
                    .child(
                        self.danger_button("Clear all history", None, Action::ClearHistory)
                            .key("confirm-clear"),
                    ),
            )
    }

    pub fn graph(&self, id: u64, history: &[f64]) -> El {
        let samples = &history[history.len().saturating_sub(64)..];
        rune_kit::BarChart::new(format!("throughput-{id}"))
            .label("Transfer speed")
            .height(84.0)
            .format({
                let bits = self.s.prefs.gbits;
                move |rate| super::format::speed(rate as f64, bits)
            })
            .bars(samples.iter().map(|rate| ("", *rate as f32)))
            .build(self.k)
    }
}

pub fn transfer_icon(kind: crate::prefs::JobKind) -> &'static Icon {
    match kind {
        crate::prefs::JobKind::SpeedTest => &crate::art::GAUGE,
        crate::prefs::JobKind::Receive => &DOWNLOAD,
        crate::prefs::JobKind::Send => &crate::art::UPLOAD,
    }
}
