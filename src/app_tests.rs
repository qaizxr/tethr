use crate::{
    app::{Action, Desktop, Page},
    direct::{Device, DirectPicker},
    prefs::{COMPLETE_STATUS, HistoryFilter, JobKind, MenuId, Prefs, Record, SettingsCategory},
    review::StagedSelection,
    transfers::{Job, QueuedSend},
};
use gpui::{
    Bounds, EntityInputHandler, Focusable, Hsla, KeyDownEvent, KeyUpEvent, Keystroke, point, px,
    size,
};
use std::{
    cell::Cell,
    net::{Ipv4Addr, TcpListener},
    path::PathBuf,
    rc::Rc,
};
use tethr::{
    adapters::{Adapter, LinkKind},
    components::{InputAppearance, InputEvent, TextInput},
    network::{Event, FinishOutcome, Peer},
    theme,
    transfer::{Control, Item, Manifest},
};

fn free_test_port() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|l| l.local_addr())
        .map(|a| a.port().max(1024))
        .unwrap_or(47400)
}

fn sample_adapter(name: &str, ip: Ipv4Addr, kind: LinkKind) -> Adapter {
    Adapter {
        name: name.into(),
        ip,
        prefix: 24,
        speed: 1_000_000_000,
        kind,
    }
}

fn sample_records() -> Vec<Record> {
    vec![
        Record {
            link: "Ethernet".into(),
            file: "slides.pptx".into(),
            peer: "Studio".into(),
            kind: JobKind::Send,
            bytes: 1024,
            elapsed: 1.0,
            status: COMPLETE_STATUS.into(),
            destination: None,
            paths: vec!["slides.pptx".into()],
            when: 0,
        },
        Record {
            link: "Wi-Fi".into(),
            file: "photo.jpg".into(),
            peer: "Laptop".into(),
            kind: JobKind::Receive,
            bytes: 2048,
            elapsed: 2.0,
            status: COMPLETE_STATUS.into(),
            destination: None,
            paths: vec![],
            when: 0,
        },
    ]
}

fn open_app_with(
    cx: &mut gpui::TestAppContext,
    w_px: f32,
    h_px: f32,
    mut prefs: Prefs,
) -> (gpui::Entity<Desktop>, &mut gpui::VisualTestContext) {
    cx.update(tethr::init);
    if prefs.port == Prefs::default().port {
        prefs.port = free_test_port();
    }
    let (view, cx) = cx.add_window_view(move |w, cx| Desktop::new(prefs, vec![], w, cx));
    let handle = cx.update(|w, _| w.window_handle());
    cx.simulate_window_resize(handle, size(px(w_px), px(h_px)));
    cx.run_until_parked();
    (view, cx)
}

fn open_app(
    cx: &mut gpui::TestAppContext,
    w_px: f32,
    h_px: f32,
) -> (gpui::Entity<Desktop>, &mut gpui::VisualTestContext) {
    open_app_with(
        cx,
        w_px,
        h_px,
        Prefs {
            reduce_motion: true,
            ..Prefs::default()
        },
    )
}

fn press_key(cx: &mut gpui::VisualTestContext, key: &'static str) {
    let keystroke = Keystroke::parse(key).unwrap();
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

fn click_id(cx: &mut gpui::VisualTestContext, id: &'static str) {
    let bounds = cx
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing element {id}"));
    cx.simulate_click(bounds.center(), gpui::Modifiers::none());
    cx.run_until_parked();
}

#[test]
fn selection_preserves_first_occurrence_across_batches() {
    let mut staged = StagedSelection::new(vec![PathBuf::from("original")]);
    let incoming: Vec<_> = (0..5000)
        .map(|n| PathBuf::from(format!("{n}.jpg")))
        .collect();
    staged.append_unique(vec!["original".into(), "0.jpg".into(), "0.jpg".into()]);
    staged.append_unique(incoming.clone());
    assert_eq!(staged.paths.len(), 5001);
    assert_eq!(staged.paths[0], PathBuf::from("original"));
    assert_eq!(&staged.paths[1..], incoming.as_slice());
}

#[gpui::test]
fn review_removes_only_the_chosen_item(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 1000., 680.);
    cx.update(|w, cx| {
        view.update(cx, |this, cx| {
            this.staged.paths = vec!["a.txt".into(), "b.txt".into(), "c.txt".into()];
            this.act(Action::Remove(1), w, cx);
            assert_eq!(
                this.staged.paths,
                vec![PathBuf::from("a.txt"), PathBuf::from("c.txt")]
            );
        });
    });
}

#[gpui::test]
fn compact_window_actions(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 740., 540.);
    for id in ["home", "transfers", "benchmark", "history", "settings"] {
        assert!(cx.debug_bounds(id).is_some(), "missing {id}");
    }
    click_id(cx, "settings");
    view.update(cx, |this, _| assert_eq!(this.page, Page::Settings));
}

#[gpui::test]
fn direct_picker_can_return_home(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 1000., 680.);
    view.update(cx, |this, cx| {
        this.direct = DirectPicker::Picking(vec![Device {
            id: "dev-1".into(),
            name: "Surface".into(),
        }]);
        cx.notify();
    });
    cx.run_until_parked();
    // The picker offers a shortcut to Windows Settings for pairing.
    assert!(cx.debug_bounds("wifi-settings").is_some());
    // No back button: pressing Home again leaves the direct picker.
    click_id(cx, "home");
    view.update(cx, |this, _| assert!(!this.direct.is_open()));
}

#[gpui::test]
fn find_history_by_device_and_file_then_reset(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 1000., 680.);
    cx.update(|w, cx| {
        view.update(cx, |this, cx| {
            this.prefs.history = sample_records();
            this.page = Page::History;
            this.history_search
                .update(cx, |input, cx| input.set_content("studio slides", w, cx));
            cx.notify();
        });
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("retry-0").is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        assert!(this.history_search.read(cx).text().is_empty());
    });
}

#[gpui::test]
fn connection_notices(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 1000., 680.);
    for (label, kind, card_key) in [
        ("Wi-Fi", LinkKind::Wifi, "connection-wifi"),
        ("USB", LinkKind::Usb, "connection-usb"),
        ("Ethernet", LinkKind::Ethernet, "connection-ethernet"),
    ] {
        view.update(cx, |this, cx| {
            this.adapters.clear();
            this.connection_help = None;
            cx.notify();
        });
        cx.run_until_parked();
        click_id(cx, card_key);
        assert!(
            cx.debug_bounds("connection-notice").is_some(),
            "notice for {label}"
        );
        view.update(cx, |this, cx| {
            this.adapters = vec![sample_adapter(label, Ipv4Addr::new(192, 168, 1, 10), kind)];
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("start-detected").is_some());
        click_id(cx, "close");
        assert!(cx.debug_bounds("connection-notice").is_none());
    }
}

#[gpui::test]
fn sidebar_stays_expanded_at_all_widths(cx: &mut gpui::TestAppContext) {
    let (_view, cx) = open_app(cx, 1000., 680.);
    let handle = cx.update(|w, _| w.window_handle());
    let width = |cx: &mut gpui::VisualTestContext| -> f32 {
        cx.debug_bounds("home").unwrap().size.width.into()
    };
    assert!((width(cx) - 200.).abs() < 1., "expanded {}", width(cx));
    assert!(cx.debug_bounds("toggle-sidebar").is_none());

    cx.simulate_window_resize(handle, size(px(740.), px(540.)));
    cx.run_until_parked();
    assert!((width(cx) - 200.).abs() < 1., "narrow {}", width(cx));
    assert!(cx.debug_bounds("toggle-sidebar").is_none());
}

#[gpui::test]
fn discard_dialog_can_be_cancelled_in_compact_mode(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 740., 540.);
    view.update(cx, |this, cx| {
        this.confirm_discard = true;
        cx.notify();
    });
    cx.run_until_parked();
    click_id(cx, "cancel-discard");
    view.update(cx, |this, _| assert!(!this.confirm_discard));
}

#[gpui::test]
fn initial_connected_and_lifecycle_flow(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 1000., 680.);
    let handle = cx.update(|w, _| w.window_handle());
    assert!(cx.debug_bounds("Send").is_none());

    for (w, h) in [(740., 540.), (1000., 680.)] {
        cx.simulate_window_resize(handle, size(px(w), px(h)));
        cx.run_until_parked();
        for id in [
            "home",
            "benchmark",
            "history",
            "settings",
            "connection-wifi",
        ] {
            assert!(cx.debug_bounds(id).is_some(), "missing {id} at {w}x{h}");
        }
        click_id(cx, "settings");
        view.update(cx, |this, _| assert_eq!(this.page, Page::Settings));
        click_id(cx, "home");
    }

    // Queued send surfaces Transfers badge.
    view.update(cx, |this, cx| {
        this.transfers.queue.push_back(QueuedSend {
            peer: Peer {
                session_only: false,
                id: "badge-test".into(),
                name: "Badge test".into(),
                addr: "127.0.0.1:47321".parse().unwrap(),
            },
            paths: vec![],
        });
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("transfers-badge").is_some());
    view.update(cx, |this, cx| {
        this.transfers.queue.clear();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("transfers-badge").is_none());

    // Staged files show review callout on Home.
    view.update(cx, |this, cx| {
        this.staged.paths.push(PathBuf::from("staged.txt"));
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("home-review").is_some());
    view.update(cx, |this, cx| {
        this.staged.paths.clear();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("home-review").is_none());

    // Speed page offers connection path and drive tab.
    view.update(cx, |this, cx| {
        this.page = Page::Speed;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("speed-connect").is_some());
    click_id(cx, "speed-connect");
    assert!(cx.debug_bounds("adapter-heading").is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    // Esc no longer acts as Back; sidebar navigation returns to Speed test.
    assert!(cx.debug_bounds("adapter-heading").is_some());
    click_id(cx, "benchmark");
    assert!(cx.debug_bounds("speed-connect").is_some());
    click_id(cx, "test-tabs-Local drive");
    assert!(cx.debug_bounds("drive-run").is_some());
    assert!(cx.debug_bounds("speed-connect").is_none());
    click_id(cx, "test-tabs-Network");

    // History summary, filters, and clear confirmation dialog.
    view.update(cx, |this, cx| {
        this.prefs.history.push(Record {
            link: "Ethernet".into(),
            file: "report.pdf".into(),
            peer: "Test laptop".into(),
            kind: JobKind::Send,
            bytes: 2048,
            elapsed: 2.0,
            status: COMPLETE_STATUS.into(),
            destination: None,
            paths: vec![PathBuf::from("report.pdf")],
            when: 0,
        });
        this.page = Page::History;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("history-summary").is_some());
    assert!(cx.debug_bounds("retry-0").is_some());
    for (filter, visible) in [
        (HistoryFilter::Received, false),
        (HistoryFilter::Sent, true),
        (HistoryFilter::All, true),
    ] {
        view.update(cx, |this, cx| {
            this.history_filter = filter;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("retry-0").is_some(), visible, "{filter:?}");
    }
    for action in ["cancel-clear", "confirm-clear"] {
        click_id(cx, "clear-history");
        assert!(cx.debug_bounds("clear-confirmation").is_some());
        click_id(cx, action);
        assert!(cx.debug_bounds("clear-confirmation").is_none());
        assert_eq!(
            cx.debug_bounds("history-summary").is_some(),
            action == "cancel-clear"
        );
    }

    // Connected peer flow on loopback using ephemeral test port.
    let port = view.read_with(cx, |this, _| this.prefs.port);
    let loopback = sample_adapter("Ethernet", Ipv4Addr::LOCALHOST, LinkKind::Ethernet);
    view.update(cx, |this, cx| {
        this.adapters = vec![loopback.clone()];
        this.message.clear();
        assert!(
            this.start_server(loopback.clone(), None, false),
            "{}",
            this.message
        );
        this.page = Page::Devices;
        this.setup_speed = true;
        cx.notify();
    });
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        this.event(Event::Connected(Peer {
            session_only: false,
            id: "local-test".into(),
            name: "Test laptop".into(),
            addr: format!("127.0.0.1:{port}").parse().unwrap(),
        }));
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("speed-run").is_some());

    view.update(cx, |this, cx| {
        this.page = Page::Ready;
        cx.notify();
    });
    cx.run_until_parked();
    click_id(cx, "Send");
    assert!(cx.debug_bounds("files").is_some());

    // Render every page cleanly including compact Settings + search.
    for page in [
        Page::Devices,
        Page::Adapter,
        Page::Settings,
        Page::History,
        Page::Receive,
        Page::Speed,
        Page::Transfers,
    ] {
        view.update(cx, |this, cx| {
            this.page = page;
            cx.notify();
        });
        cx.run_until_parked();
    }

    cx.simulate_window_resize(handle, size(px(740.), px(540.)));
    for category in SettingsCategory::ALL {
        view.update(cx, |this, cx| {
            this.page = Page::Settings;
            this.settings_category = category;
            cx.notify();
        });
        cx.run_until_parked();
    }
    cx.update(|w, cx| {
        view.update(cx, |this, cx| {
            this.search
                .update(cx, |input, cx| input.set_content("speed unit", w, cx));
            cx.notify();
        });
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("settings-tabs-Transfers").is_some());
    assert!(cx.debug_bounds("settings-tabs-About").is_none());

    // Ctrl+F focuses settings search.
    cx.simulate_keystrokes("ctrl-f");
    cx.run_until_parked();
    let search_focused =
        cx.update(|w, cx| view.read(cx).search.read(cx).focus_handle(cx).is_focused(w));
    assert!(search_focused);

    // Transfer progress & finish updates history.
    view.update(cx, |this, cx| {
        let peer = this.link.peers()[0].clone();
        this.event(Event::Started {
            job: 42,
            peer,
            sending: false,
            count: 5,
            total: 1000,
            control: Control::default(),
            destination: None,
        });
        this.event(Event::Progress {
            job: 42,
            done: 500,
            total: 1000,
            speed: 100.,
            file: "notes.txt".into(),
            index: 2,
        });
        this.transfers.jobs[0].expanded = true;
        cx.notify();
    });
    cx.run_until_parked();
    view.update(cx, |this, _| {
        this.event(Event::Finished(42, FinishOutcome::Completed));
        assert!(this.transfers.jobs[0].elapsed > 0.);
        assert_eq!(this.prefs.history[0].bytes, 500);
    });

    // Server lifecycle: Home from Devices keeps server running; renaming restarts in place.
    cx.update(|w, cx| {
        view.update(cx, |this, cx| {
            this.page = Page::Devices;
            this.act(Action::Page(Page::Home), w, cx);
            assert_eq!(this.page, Page::Home);
            assert!(this.link.is_running());

            this.device
                .update(cx, |input, cx| input.set_content("Tethr-Test", w, cx));
            this.page = Page::Settings;
            assert!(this.apply_field_edits(cx));
            this.restart_server_in_place();
            assert_eq!(this.page, Page::Settings);
            assert!(this.link.is_running());
            assert!(!this.link.running().unwrap().pending_restart);

            this.prefs.trusted.insert("peer-1".into(), "Other".into());
            this.act(Action::Forget("peer-1".into()), w, cx);
            assert_eq!(this.page, Page::Settings);
            assert!(this.link.is_running());
            assert!(!this.prefs.trusted.contains_key("peer-1"));

            this.link.go_offline(None, None);
        });
    });
}

fn rel_luminance(c: Hsla) -> f64 {
    let rgb = c.to_rgb();
    let lin = |ch: f32| {
        let ch = ch as f64;
        if ch <= 0.04045 {
            ch / 12.92
        } else {
            ((ch + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b)
}

fn contrast_ratio(a: Hsla, b: Hsla) -> f64 {
    let la = rel_luminance(a);
    let lb = rel_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[gpui::test]
fn open_folder_on_completed_transfer_does_not_crash(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 1000., 680.);
    let dir = std::env::temp_dir().join(format!("tethr-open-folder-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    // Render a completed receive job whose card carries the Open folder link.
    let mut job = Job::new(
        999,
        Peer {
            session_only: false,
            id: "peer-1".into(),
            name: "Other".into(),
            addr: "127.0.0.1:47321".parse().unwrap(),
        },
        JobKind::Receive,
        Control::default(),
    );
    job.done = 100;
    job.total = 100;
    job.elapsed = 1.0;
    job.result = Some(COMPLETE_STATUS.into());
    // Real receive destinations come from canonicalized save locations,
    // which carry a verbatim `\\?\` prefix on Windows.
    job.destination = Some(std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone()));
    view.update(cx, |this, cx| {
        this.page = Page::Transfers;
        this.transfers.jobs.push(job);
        cx.notify();
    });
    cx.run_until_parked();

    // Drive the real mouse-click path on the Open folder link (which
    // dispatches Action::Folder to shell::open_folder).
    click_id(cx, "folder999");
    assert_eq!(view.read_with(cx, |this, _| this.page), Page::Transfers);
    cx.run_until_parked();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn palette_meets_wcag_aa_contrast() {
    let p = theme::palette();
    for (name, fg, bg) in [
        ("text_base/bg_base", p.text_base, p.bg_base),
        ("text_muted/bg_base", p.text_muted, p.bg_base),
        ("text_faint/bg_base", p.text_faint, p.bg_base),
        ("text_faint/layer_01", p.text_faint, p.layer_01),
        ("success.fg/success.bg", p.success.fg, p.success.bg),
        ("warning.fg/warning.bg", p.warning.fg, p.warning.bg),
        ("danger.fg/danger.bg", p.danger.fg, p.danger.bg),
        ("info.fg/info.bg", p.info.fg, p.info.bg),
        ("mode_wifi.fg/mode_wifi.bg", p.mode_wifi.fg, p.mode_wifi.bg),
        ("mode_usb.fg/mode_usb.bg", p.mode_usb.fg, p.mode_usb.bg),
        (
            "mode_ethernet.fg/mode_ethernet.bg",
            p.mode_ethernet.fg,
            p.mode_ethernet.bg,
        ),
        (
            "mode_direct.fg/mode_direct.bg",
            p.mode_direct.fg,
            p.mode_direct.bg,
        ),
    ] {
        let ratio = contrast_ratio(fg, bg);
        assert!(
            ratio >= 4.5,
            "{name} contrast {ratio:.2}:1 fell below 4.5:1 AA"
        );
    }
}

#[gpui::test]
#[allow(clippy::reversed_empty_ranges)] // inverted ranges below are the C6 IME probe
fn text_input_editing_events_and_ime_bounds(cx: &mut gpui::TestAppContext) {
    cx.update(tethr::init);
    let (input, cx) =
        cx.add_window_view(|_, cx| TextInput::new("Placeholder", InputAppearance::Desktop, cx));
    cx.run_until_parked();

    let changes = Rc::new(Cell::new(0usize));
    let submits = Rc::new(Cell::new(0usize));
    let changes_sub = changes.clone();
    let submits_sub = submits.clone();
    cx.update(|_, cx| {
        cx.subscribe(&input, move |_, ev: &InputEvent, _| match ev {
            InputEvent::Changed => changes_sub.set(changes_sub.get() + 1),
            InputEvent::Submit => submits_sub.set(submits_sub.get() + 1),
        })
        .detach();
    });

    // Programmatic set_content / clear must NOT emit InputEvent::Changed.
    cx.update(|w, cx| {
        input.update(cx, |this, cx| {
            this.set_content("hello world", w, cx);
            this.clear(w, cx);
            w.focus(&this.focus_handle(cx), cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(changes.get(), 0);

    // User input emits Changed; cursor movement does NOT.
    cx.update(|w, cx| {
        input.update(cx, |this, cx| {
            this.replace_text_in_range(None, "alpha beta", w, cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(changes.get(), 1);
    assert_eq!(
        input.read_with(cx, |t, _| t.text().to_owned()),
        "alpha beta"
    );

    // Caret / word navigation and selection shortcuts do not emit Changed.
    cx.simulate_keystrokes("ctrl-left shift-home left right");
    cx.run_until_parked();
    assert_eq!(changes.get(), 1);

    // Enter emits InputEvent::Submit.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(submits.get(), 1);

    // C6: Inverted & out-of-bounds UTF-16 IME ranges must never panic.
    cx.update(|w, cx| {
        input.update(cx, |this, cx| {
            let mut actual = None;
            let _ = this.text_for_range(5..1, &mut actual, w, cx);
            let _ = this.text_for_range(999..1000, &mut actual, w, cx);
            this.set_selected_text_range(8..2, w, cx);
            this.replace_and_mark_text_in_range(Some(99..1), "café", Some(10..0), w, cx);
            let _ = this.bounds_for_range(
                50..0,
                Bounds::new(point(px(0.), px(0.)), size(px(120.), px(24.))),
                w,
                cx,
            );
            // Mutate content before next paint (stale last_layout) then click.
            this.replace_text_in_range(None, "x", w, cx);
        });
    });
    if let Some(bounds) = cx.debug_bounds("input-value") {
        cx.simulate_click(bounds.center(), gpui::Modifiers::none());
        cx.run_until_parked();
    }
}

#[gpui::test]
fn keyboard_tab_navigation_and_activation(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 1000., 680.);
    // Verify Tab advances focus onto interactive controls rather than staying stuck on root.
    let root_id = cx.update(|_, cx| view.read(cx).page_focus.clone());
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    let focused_after_tab = cx.update(|w, cx| w.focused(cx));
    assert!(focused_after_tab.is_some(), "Tab should focus a control");
    assert_ne!(
        focused_after_tab.as_ref(),
        Some(&root_id),
        "Tab should leave root page_focus"
    );

    // Enter activates the focused control without losing focus entirely.
    press_key(cx, "enter");
    let focused_after_enter = cx.update(|w, cx| w.focused(cx));
    assert!(
        focused_after_enter.is_some(),
        "Enter should keep a control focused"
    );
}

#[gpui::test]
fn modal_scrim_escape_priority_and_focus_trap(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 1000., 680.);
    let port = view.read_with(cx, |this, _| this.prefs.port);
    let loopback = sample_adapter("Ethernet", Ipv4Addr::LOCALHOST, LinkKind::Ethernet);
    let (_tx, _rx) = tokio::sync::oneshot::channel::<bool>();
    view.update(cx, |this, cx| {
        this.adapters = vec![loopback.clone()];
        assert!(this.start_server(loopback.clone(), None, false));
        this.event(Event::Pair(
            Peer {
                session_only: false,
                id: "pair-peer".into(),
                name: "Peer".into(),
                addr: format!("127.0.0.1:{port}").parse().unwrap(),
            },
            "123456".into(),
            _tx,
        ));
        this.confirm_discard = true;
        this.open_menu = Some(MenuId::ClearHistory);
        cx.notify();
    });
    cx.run_until_parked();

    // H25: Modal scrim must sit below the 40px titlebar.
    let scrim = cx.debug_bounds("modal-scrim").expect("missing modal-scrim");
    assert!(
        f32::from(scrim.origin.y) >= 39.5,
        "modal scrim covered titlebar: y={:?}",
        scrim.origin.y
    );

    // Tab while modal is open must stay off background TextInput handles.
    cx.simulate_keystrokes("tab tab");
    cx.run_until_parked();
    let on_bg_input = cx.update(|w, cx| {
        let d = view.read(cx);
        [&d.search, &d.history_search, &d.manual, &d.device, &d.port]
            .iter()
            .any(|i| i.read(cx).focus_handle(cx).is_focused(w))
    });
    assert!(!on_bg_input, "Tab escaped to a background TextInput");

    // Escape z-order: open_menu -> confirm_discard -> pairing.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |d, _| {
        assert_eq!(d.open_menu, None);
        assert!(d.confirm_discard);
        assert!(d.link.has_modal());
    });

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |d, _| {
        assert!(!d.confirm_discard);
        assert!(d.link.has_modal());
    });

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |d, _| {
        assert!(!d.link.has_modal());
    });

    view.update(cx, |this, _| this.link.go_offline(None, None));
}

#[cfg(windows)]
#[gpui::test]
fn windows_caption_controls_present_and_safe(cx: &mut gpui::TestAppContext) {
    let (_view, cx) = open_app(cx, 1000., 680.);
    for id in ["win-caption-min", "win-caption-max", "win-caption-close"] {
        let bounds = cx
            .debug_bounds(id)
            .unwrap_or_else(|| panic!("missing caption control {id}"));
        assert!(f32::from(bounds.size.height) <= 41.0);
    }
    // Clicking the GPUI element directly must NOT remove the window via a rogue on_click
    // handler; native WindowControlArea::Close handles WM_CLOSE -> on_window_should_close.
    click_id(cx, "win-caption-close");
    assert!(
        cx.debug_bounds("win-caption-close").is_some(),
        "caption close should not bypass on_window_should_close via remove_window()"
    );
}

#[gpui::test]
fn inbox_pairing_dialog(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app_with(
        cx,
        1000.,
        680.,
        Prefs {
            reduce_motion: true,
            ..Prefs::default()
        },
    );
    let port = view.read_with(cx, |this, _| this.prefs.port);
    let loopback = sample_adapter("Ethernet", Ipv4Addr::LOCALHOST, LinkKind::Ethernet);
    let peer = Peer {
        session_only: false,
        id: "pair-peer".into(),
        name: "Pair Laptop".into(),
        addr: format!("127.0.0.1:{port}").parse().unwrap(),
    };
    let (pair_tx, _pair_rx) = tokio::sync::oneshot::channel();
    view.update(cx, |this, cx| {
        this.adapters = vec![loopback.clone()];
        assert!(this.start_server(loopback.clone(), None, false));
        this.event(Event::Pair(peer.clone(), "654321".into(), pair_tx));
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("pairing-dialog").is_some());
    click_id(cx, "pair-decline");
    assert!(cx.debug_bounds("pairing-dialog").is_none());

    let (offer_tx, _offer_rx) = tokio::sync::oneshot::channel();
    let manifest = Manifest {
        items: (0..15)
            .map(|i| Item {
                path: format!("folder/file-{i}.bin"),
                size: 4096,
                dir: false,
                modified: 0,
                hidden: false,
            })
            .collect(),
        skipped: 0,
    };
    view.update(cx, |this, cx| {
        this.event(Event::Connected(peer.clone()));
        this.event(Event::Offer(peer.clone(), manifest, offer_tx));
        this.page = Page::Home;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("offer-banner").is_some());
    click_id(cx, "review-offer");
    assert!(cx.debug_bounds("accept-offer").is_some());

    // Render key pages cleanly as well.
    for page in [Page::Settings, Page::Speed, Page::Transfers, Page::History] {
        view.update(cx, |this, cx| {
            this.page = page;
            cx.notify();
        });
        cx.run_until_parked();
    }
    view.update(cx, |this, _| this.link.go_offline(None, None));
}

#[gpui::test]
fn settings_inline_validation_and_speed_gauge(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 1000., 680.);
    cx.update(|w, cx| {
        view.update(cx, |this, cx| {
            this.page = Page::Settings;
            this.settings_category = SettingsCategory::Network;
            this.device.update(cx, |i, cx| i.set_content("", w, cx));
            this.port.update(cx, |i, cx| i.set_content("80", w, cx));
            cx.notify();
        });
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("device-name-error").is_some());
    assert!(cx.debug_bounds("server-port-error").is_some());

    cx.update(|w, cx| {
        view.update(cx, |this, cx| {
            this.device
                .update(cx, |i, cx| i.set_content("Valid-Laptop", w, cx));
            this.port.update(cx, |i, cx| i.set_content("47321", w, cx));
            cx.notify();
        });
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("device-name-error").is_none());
    assert!(cx.debug_bounds("server-port-error").is_none());

    // Render 10G+ speed test gauge and Transfers view cleanly.
    let port = view.read_with(cx, |this, _| this.prefs.port);
    let peer = Peer {
        session_only: false,
        id: "speed-peer".into(),
        name: "10G Peer".into(),
        addr: format!("127.0.0.1:{port}").parse().unwrap(),
    };
    view.update(cx, |this, cx| {
        let control = Control::default();
        this.transfers
            .jobs
            .push(Job::new(99, peer.clone(), JobKind::SpeedTest, control));
        this.event(Event::Progress {
            job: 99,
            done: 1_562_500_000,
            total: 0,
            speed: 1_562_500_000.0,
            file: String::new(),
            index: 0,
        });
        this.page = Page::Speed;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("cancel-speed99").is_some());

    view.update(cx, |this, cx| {
        this.event(Event::Finished(99, FinishOutcome::Completed));
        assert!(this.transfers.jobs[0].elapsed > 0.);
        cx.notify();
    });
    cx.run_until_parked();
}
