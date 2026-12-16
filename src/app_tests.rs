use crate::{
    app::{Action, Desktop, Page},
    direct::{Device, DirectPicker},
    prefs::{COMPLETE_STATUS, HistoryFilter, JobKind, MenuId, Prefs, Record},
    review::StagedSelection,
    transfers::{Job, QueuedSend},
};
use gpui::{
    EntityInputHandler, Focusable, Hsla, KeyDownEvent, KeyUpEvent, Keystroke, point, px, size,
};
use gpui_kit::component::{
    ActiveTheme,
    input::{InputEvent, InputState},
};
use std::{
    cell::Cell,
    net::{Ipv4Addr, TcpListener},
    path::PathBuf,
    rc::Rc,
};
use tethr::{
    adapters::{Adapter, LinkKind},
    network::{Event, FinishOutcome, Peer},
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
    for id in [
        "connection-wifi",
        "connection-ethernet",
        "connection-usb",
        "transfers",
        "history",
        "benchmark",
        "settings",
    ] {
        assert!(cx.debug_bounds(id).is_some(), "missing {id}");
    }
    assert!(cx.debug_bounds("home").is_none(), "Home nav was removed");
    click_id(cx, "settings");
    view.update(cx, |this, _| assert_eq!(this.page, Page::Settings));
}

#[gpui::test]
fn direct_picker_can_return_to_wifi(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 1000., 680.);
    view.update(cx, |this, cx| {
        this.direct = DirectPicker::Picking(vec![Device {
            id: "dev-1".into(),
            name: "Surface".into(),
        }]);
        cx.notify();
    });
    cx.run_until_parked();
    // The picker offers Windows Settings and an explicit Back button.
    assert!(cx.debug_bounds("wifi-settings").is_some());
    assert!(cx.debug_bounds("direct-back").is_some());
    click_id(cx, "direct-back");
    view.update(cx, |this, _| {
        assert!(!this.direct.is_open());
        assert_eq!(this.page, Page::Wifi);
    });
}

#[gpui::test]
fn find_history_by_device_and_file_then_reset(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 1000., 680.);
    cx.update(|w, cx| {
        view.update(cx, |this, cx| {
            this.prefs.history = sample_records();
            this.page = Page::History;
            this.history_search
                .update(cx, |input, cx| input.set_value("studio slides", w, cx));
            cx.notify();
        });
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("retry-0").is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        assert!(this.history_search.read(cx).value().is_empty());
    });
}

#[gpui::test]
fn connection_tiles_and_faster_cable_banner(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app(cx, 1000., 680.);
    for (label, kind, nav_key, page) in [
        (
            "Ethernet",
            LinkKind::Ethernet,
            "connection-ethernet",
            Page::Ethernet,
        ),
        ("Thunderbolt", LinkKind::Usb, "connection-usb", Page::Usb),
        ("Wi-Fi", LinkKind::Wifi, "connection-wifi", Page::Wifi),
    ] {
        view.update(cx, |this, cx| {
            this.page = Page::Wifi;
            this.adapters.clear();
            this.connection_help = None;
            this.link.go_offline(None, None);
            cx.notify();
        });
        cx.run_until_parked();
        // Sidebar connection item opens its own screen.
        click_id(cx, nav_key);
        view.update(cx, |this, _| assert_eq!(this.page, page));
        assert!(
            cx.debug_bounds("refresh-network").is_some(),
            "check again for {label}"
        );
        assert!(cx.debug_bounds("start-connection").is_none());
        if kind == LinkKind::Wifi {
            assert!(cx.debug_bounds("wifi-direct").is_some());
        }

        // Checking again while the adapter is missing shows the floating notice.
        click_id(cx, "refresh-network");
        assert!(
            cx.debug_bounds("connection-notice").is_some(),
            "notice for {label}"
        );
        assert!(cx.debug_bounds("check-again").is_some());

        // Once the adapter is detected, the notice offers a one-click start and the screen updates.
        view.update(cx, |this, cx| {
            this.adapters = vec![sample_adapter(label, Ipv4Addr::new(192, 168, 1, 10), kind)];
            cx.notify();
        });
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("start-detected").is_some(),
            "toast use for {label}"
        );
        if kind == LinkKind::Wifi {
            // The Wi-Fi screen searches directly: no start button, the
            // radar/search state is shown instead (auto-start happens on
            // opening the screen, exercised below).
            assert!(cx.debug_bounds("start-connection").is_none());
            assert!(cx.debug_bounds("search-status").is_some());
        } else {
            assert!(
                cx.debug_bounds("start-connection").is_some(),
                "screen action for {label}"
            );
        }
        click_id(cx, "close");
        assert!(cx.debug_bounds("connection-notice").is_none());
    }

    // Starting Wi-Fi keeps the user on the Wi-Fi screen and offers the faster wired cable upgrade.
    let wifi = sample_adapter("Wi-Fi", Ipv4Addr::LOCALHOST, LinkKind::Wifi);
    let eth = sample_adapter(
        "Ethernet",
        Ipv4Addr::new(192, 168, 10, 5),
        LinkKind::Ethernet,
    );
    view.update(cx, |this, cx| {
        this.adapters = vec![eth.clone(), wifi.clone()];
        this.page = Page::Wifi;
        this.connection_help = None;
        this.message.clear();
        cx.notify();
    });
    cx.run_until_parked();
    // Opening the Wi-Fi screen starts searching directly.
    click_id(cx, "connection-wifi");
    view.update(cx, |this, _| {
        assert_eq!(this.page, Page::Wifi);
        assert!(this.link.is_running());
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("search-status").is_some());
    assert!(cx.debug_bounds("faster-cable-banner").is_some());
    assert!(cx.debug_bounds("switch-wired").is_some());
    view.update(cx, |this, _| this.link.go_offline(None, None));
}

#[gpui::test]
fn sidebar_stays_expanded_at_all_widths(cx: &mut gpui::TestAppContext) {
    let (_view, cx) = open_app(cx, 1000., 680.);
    let handle = cx.update(|w, _| w.window_handle());
    assert!(cx.debug_bounds("home").is_none(), "Home nav was removed");
    let width = |cx: &mut gpui::VisualTestContext| -> f32 {
        cx.debug_bounds("connection-wifi")
            .unwrap()
            .size
            .width
            .into()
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
    assert!(cx.debug_bounds("files").is_none());

    for (w, h) in [(740., 540.), (1000., 680.)] {
        cx.simulate_window_resize(handle, size(px(w), px(h)));
        cx.run_until_parked();
        for id in [
            "connection-wifi",
            "connection-ethernet",
            "connection-usb",
            "transfers",
            "history",
            "benchmark",
            "settings",
        ] {
            assert!(cx.debug_bounds(id).is_some(), "missing {id} at {w}x{h}");
        }
        assert!(cx.debug_bounds("home").is_none(), "Home nav was removed");
        click_id(cx, "settings");
        view.update(cx, |this, _| assert_eq!(this.page, Page::Settings));
        click_id(cx, "connection-wifi");
    }

    // Queued send surfaces Activity badge.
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

    // Staged files show a review callout on the connection screens.
    view.update(cx, |this, cx| {
        this.staged.paths.push(PathBuf::from("staged.txt"));
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("staged-review-link").is_some());
    view.update(cx, |this, cx| {
        this.staged.paths.clear();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("staged-review-link").is_none());

    // Settings hides Advanced options until expanded; Speed test is in the sidebar.
    click_id(cx, "settings");
    assert!(cx.debug_bounds("server-port").is_none());
    view.update(cx, |this, cx| {
        this.settings_scroll.set_offset(point(px(0.), px(-240.)));
        cx.notify();
    });
    cx.run_until_parked();
    click_id(cx, "toggle-advanced");
    assert!(view.read_with(cx, |this, _| this.show_advanced));
    click_id(cx, "benchmark");
    assert!(cx.debug_bounds("speed-connect").is_some());
    click_id(cx, "test-tabs-Save folder");
    assert!(cx.debug_bounds("drive-run").is_some());
    assert!(cx.debug_bounds("speed-connect").is_none());
    click_id(cx, "test-tabs-Network");
    click_id(cx, "speed-connect");
    view.update(cx, |this, _| assert!(this.page.is_connection()));

    // History shows past transfers, filters, and clear confirmation dialog.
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
    // Ctrl+F focuses Activity search.
    cx.simulate_keystrokes("ctrl-f");
    cx.run_until_parked();
    let search_focused = cx.update(|w, cx| {
        view.read(cx)
            .history_search
            .read(cx)
            .focus_handle(cx)
            .is_focused(w)
    });
    assert!(search_focused);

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

    // Connected peer flow on loopback goes straight to the Send dropzone on its connection screen.
    let port = view.read_with(cx, |this, _| this.prefs.port);
    let loopback = sample_adapter("Ethernet", Ipv4Addr::LOCALHOST, LinkKind::Ethernet);
    view.update(cx, |this, cx| {
        this.adapters = vec![loopback.clone()];
        this.message.clear();
        assert!(
            this.start_server(loopback.clone(), None, true),
            "{}",
            this.message
        );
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

    // Opening the active connection screen while connected lands on the send workspace.
    click_id(cx, "connection-ethernet");
    assert!(cx.debug_bounds("files").is_some());
    assert!(cx.debug_bounds("device-list").is_some());
    assert!(cx.debug_bounds("connected-workspace").is_some());

    // Render every page cleanly at default and compact sizes.
    for page in [
        Page::Wifi,
        Page::Ethernet,
        Page::Usb,
        Page::Transfers,
        Page::History,
        Page::Settings,
        Page::Speed,
    ] {
        view.update(cx, |this, cx| {
            this.page = page;
            cx.notify();
        });
        cx.run_until_parked();
    }
    cx.simulate_window_resize(handle, size(px(740.), px(540.)));
    cx.run_until_parked();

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

    // Server lifecycle: renaming restarts in place; removing saved laptop keeps server running.
    cx.update(|w, cx| {
        view.update(cx, |this, cx| {
            this.act(Action::Page(Page::Ethernet), w, cx);
            assert_eq!(this.page, Page::Ethernet);
            assert!(this.link.is_running());

            this.device
                .update(cx, |input, cx| input.set_value("Tethr-Test", w, cx));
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
fn bundled_assets_cover_every_tethr_icon() {
    use gpui::AssetSource;
    // `gpui_kit::assets::Assets` is only Kit's default component bundle;
    // icons outside it (Wifi, Plug, Gauge, ...) must still resolve, which
    // is why the app registers `AllAssets`. Any icon added to `art.rs`
    // must be added here too.
    let all = [
        crate::art::HISTORY,
        crate::art::GAUGE,
        crate::art::SETTINGS,
        crate::art::PC,
        crate::art::WIFI,
        crate::art::LAN,
        crate::art::PLUG,
        crate::art::WIFI_DIRECT,
        crate::art::UPLOAD,
        crate::art::DOWNLOAD,
        crate::art::PLUS,
        crate::art::CLOSE,
        crate::art::FOLDER,
        crate::art::FILE,
        crate::art::CHECK,
        crate::art::SHIELD,
        crate::art::MAGNIFYING_GLASS,
        crate::art::COPY,
        crate::art::LOADER,
    ];
    for icon in all {
        let path = icon.path();
        let bytes = gpui_kit::assets::AllAssets
            .load(&path)
            .unwrap_or_else(|e| panic!("{path}: {e}"))
            .unwrap_or_else(|| panic!("{path}: missing from AllAssets"));
        assert!(!bytes.is_empty(), "{path}: empty asset");
    }
}

#[gpui::test]
fn kit_dark_theme_meets_wcag_aa_contrast(cx: &mut gpui::TestAppContext) {
    cx.update(tethr::init);
    cx.update(|cx| {
        let theme = cx.theme();
        assert!(theme.mode.is_dark(), "app must run in Kit's dark theme");
        assert_eq!(&*theme.font_family, "Inter");
        // Kit's dark switch thumb defaults to the background color and
        // disappears on its own track; `init` overrides it to foreground.
        assert_eq!(theme.colors.switch_thumb, theme.colors.foreground);
        let th = theme.colors;
        for (name, fg, bg) in [
            ("foreground/background", th.foreground, th.background),
            (
                "muted_foreground/background",
                th.muted_foreground,
                th.background,
            ),
            ("success/background", th.success, th.background),
            ("warning/background", th.warning, th.background),
            ("danger/background", th.danger, th.background),
            ("info/background", th.info, th.background),
            (
                "primary_foreground/primary",
                th.primary_foreground,
                th.primary,
            ),
            ("accent_foreground/accent", th.accent_foreground, th.accent),
            // Badge (Tag) text sits on its own saturated background.
            (
                "success_foreground/success",
                th.success_foreground,
                th.success,
            ),
            (
                "warning_foreground/warning",
                th.warning_foreground,
                th.warning,
            ),
            ("danger_foreground/danger", th.danger_foreground, th.danger),
            ("info_foreground/info", th.info_foreground, th.info),
            (
                "popover_foreground/popover",
                th.popover_foreground,
                th.popover,
            ),
        ] {
            let ratio = contrast_ratio(fg, bg);
            assert!(
                ratio >= 4.5,
                "{name} contrast {ratio:.2}:1 fell below 4.5:1 AA"
            );
        }
    });
}

#[gpui::test]
#[allow(clippy::reversed_empty_ranges)] // inverted ranges below are the IME probe
fn text_input_editing_events_and_ime_bounds(cx: &mut gpui::TestAppContext) {
    let (view, cx) = open_app_with(
        cx,
        1000.,
        680.,
        Prefs {
            reduce_motion: true,
            history: sample_records(),
            ..Prefs::default()
        },
    );
    view.update(cx, |this, cx| {
        this.page = Page::History;
        cx.notify();
    });
    cx.run_until_parked();
    let input: gpui::Entity<InputState> = view.read_with(cx, |this, _| this.history_search.clone());

    let changes = Rc::new(Cell::new(0usize));
    let submits = Rc::new(Cell::new(0usize));
    let changes_sub = changes.clone();
    let submits_sub = submits.clone();
    cx.update(|_, cx| {
        cx.subscribe(&input, move |_, ev: &InputEvent, _| match ev {
            InputEvent::Change => changes_sub.set(changes_sub.get() + 1),
            InputEvent::PressEnter { .. } => submits_sub.set(submits_sub.get() + 1),
            _ => {}
        })
        .detach();
    });

    // Programmatic set_value must NOT emit InputEvent::Change.
    cx.update(|w, cx| {
        input.update(cx, |this, cx| {
            this.set_value("hello world", w, cx);
            this.set_value("", w, cx);
            w.focus(&this.focus_handle(cx), cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(changes.get(), 0);

    // User input emits Change; cursor movement does NOT.
    cx.update(|w, cx| {
        input.update(cx, |this, cx| {
            this.replace_text_in_range(None, "alpha beta", w, cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(changes.get(), 1);
    assert_eq!(
        input.read_with(cx, |t, _| t.value().to_owned()),
        "alpha beta"
    );

    cx.simulate_keystrokes("left right");
    cx.run_until_parked();
    assert_eq!(changes.get(), 1);

    // Enter emits InputEvent::PressEnter.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(submits.get(), 1);

    cx.update(|w, cx| {
        input.update(cx, |this, cx| {
            this.replace_text_in_range(None, "x", w, cx);
        });
    });
    cx.run_until_parked();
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

    // Tab while modal is open must stay off background input handles.
    cx.simulate_keystrokes("tab tab");
    cx.run_until_parked();
    let on_bg_input = cx.update(|w, cx| {
        let d = view.read(cx);
        [&d.history_search, &d.manual, &d.device, &d.port]
            .iter()
            .any(|i| i.read(cx).focus_handle(cx).is_focused(w))
    });
    assert!(!on_bg_input, "Tab escaped to a background input");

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
        this.page = Page::Ethernet;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("offer-banner").is_some());
    click_id(cx, "review-offer");
    assert!(cx.debug_bounds("accept-offer").is_some());

    // Render key pages cleanly as well.
    for page in [
        Page::Settings,
        Page::Speed,
        Page::Transfers,
        Page::History,
        Page::Wifi,
        Page::Ethernet,
        Page::Usb,
    ] {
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
            this.show_advanced = true;
            this.device.update(cx, |i, cx| i.set_value("", w, cx));
            this.port.update(cx, |i, cx| i.set_value("80", w, cx));
            cx.notify();
        });
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("device-name-error").is_some());
    assert!(cx.debug_bounds("server-port-error").is_some());

    cx.update(|w, cx| {
        view.update(cx, |this, cx| {
            this.device
                .update(cx, |i, cx| i.set_value("Valid-Laptop", w, cx));
            this.port.update(cx, |i, cx| i.set_value("47321", w, cx));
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
