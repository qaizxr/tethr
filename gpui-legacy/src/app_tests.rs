use crate::{
    app::{Action, Desktop, Page},
    direct::{Device, DirectPicker},
    prefs::{COMPLETE_STATUS, JobKind, Prefs, Record, SettingsCategory, SpeedTab},
    review::StagedSelection,
    transfers::QueuedSend,
};
use gpui::{px, size};
use tethr::{
    adapters::{Adapter, LinkKind},
    network::{Event, FinishOutcome, Peer},
    transfer::Control,
};
use std::{net::Ipv4Addr, path::PathBuf};

fn sample_adapter(name: &str, ip: Ipv4Addr, kind: LinkKind) -> Adapter {
    Adapter {
        name: name.into(),
        ip,
        prefix: 24,
        speed: 1_000_000_000,
        kind,
    }
}

#[test]
fn selection_preserves_first_occurrence_across_batches() {
    let mut staged = StagedSelection::new(vec![PathBuf::from("original")]);
    let incoming: Vec<_> = (0..5000).map(|n| PathBuf::from(format!("{n}.jpg"))).collect();
    staged.append_unique(vec!["original".into(), "0.jpg".into(), "0.jpg".into()]);
    staged.append_unique(incoming.clone());
    assert_eq!(staged.paths.len(), 5001);
    assert_eq!(staged.paths[0], PathBuf::from("original"));
    assert_eq!(&staged.paths[1..], incoming.as_slice());
}

#[gpui::test]
fn review_removes_only_the_chosen_item(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(|w, cx| Desktop::new(Prefs::default(), vec![], w, cx));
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
fn tab_focus_lands_on_a_control(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(|w, cx| Desktop::new(Prefs::default(), vec![], w, cx));
    cx.run_until_parked();
    let root_focus = view.read_with(cx, |this, _| this.page_focus.clone());
    cx.update(|w, cx| w.focus(&root_focus, cx));
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    let still_root = cx.update(|w, _| root_focus.is_focused(w));
    assert!(!still_root);
}

#[gpui::test]
fn compact_window_actions(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(|w, cx| Desktop::new(Prefs::default(), vec![], w, cx));
    let handle = cx.update(|w, _| w.window_handle());
    cx.simulate_window_resize(handle, size(px(740.), px(540.)));
    cx.run_until_parked();
    for id in ["home", "transfers", "benchmark", "history", "settings"] {
        assert!(cx.debug_bounds(id).is_some(), "missing {id}");
    }
    let settings = cx.debug_bounds("settings").unwrap();
    cx.simulate_click(settings.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |this, _| assert_eq!(this.page, Page::Settings));
}

#[gpui::test]
fn direct_picker_can_return_home(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(|w, cx| Desktop::new(Prefs::default(), vec![], w, cx));
    view.update(cx, |this, cx| {
        this.direct = DirectPicker::Picking(vec![Device {
            id: "dev-1".into(),
            name: "Surface".into(),
        }]);
        cx.notify();
    });
    cx.run_until_parked();
    let cancel = cx.debug_bounds("cancel-direct").unwrap();
    cx.simulate_click(cancel.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |this, _| assert!(!this.direct.is_open()));
}

#[gpui::test]
fn find_history_by_device_and_file_then_reset(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(|w, cx| Desktop::new(Prefs::default(), vec![], w, cx));
    view.update(cx, |this, cx| {
        this.prefs.history = vec![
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
        ];
        this.page = Page::History;
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|w, cx| {
        view.read(cx)
            .history_search
            .clone()
            .update(cx, |field, cx| field.set_content("studio slides", w, cx));
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("retry-0").is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let query = view.read_with(cx, |this, cx| this.history_search.read(cx).text().to_owned());
    assert!(query.is_empty());
}

#[gpui::test]
fn connection_notices(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(|w, cx| Desktop::new(Prefs::default(), vec![], w, cx));
    for (label, kind) in [
        ("Wi-Fi", LinkKind::Wifi),
        ("USB", LinkKind::Usb),
        ("Ethernet", LinkKind::Ethernet),
    ] {
        view.update(cx, |this, cx| {
            this.adapters.clear();
            this.connection_help = None;
            cx.notify();
        });
        cx.run_until_parked();
        let card = cx.debug_bounds(label).unwrap();
        cx.simulate_click(card.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("connection-notice").is_some());
        view.update(cx, |this, cx| {
            this.adapters = vec![sample_adapter(label, Ipv4Addr::new(192, 168, 1, 10), kind)];
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("start-detected").is_some());
        let close = cx.debug_bounds("close-notice").unwrap();
        cx.simulate_click(close.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("connection-notice").is_none());
    }
}

#[gpui::test]
fn initial_and_connected_flow(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(|w, cx| Desktop::new(Prefs::default(), vec![], w, cx));
    let handle = cx.update(|w, _| w.window_handle());
    cx.simulate_window_resize(handle, size(px(1000.), px(680.)));
    cx.run_until_parked();
    assert!(cx.debug_bounds("Send").is_none());
    for (width, height) in [(740., 540.), (1000., 680.)] {
        cx.simulate_window_resize(handle, size(px(width), px(height)));
        cx.run_until_parked();
        let wifi = cx.debug_bounds("Wi-Fi").unwrap();
        let usb = cx.debug_bounds("USB").unwrap();
        let ethernet = cx.debug_bounds("Ethernet").unwrap();
        let home = cx.debug_bounds("home").unwrap();
        let speed = cx.debug_bounds("benchmark").unwrap();
        let history = cx.debug_bounds("history").unwrap();
        let settings = cx.debug_bounds("settings").unwrap();
        assert!(home.bottom() < speed.top() && speed.bottom() < history.top());
        assert!(history.bottom() < settings.top());
        assert!(home.right() < wifi.left());
        assert!(wifi.left() > px(0.));
        assert!(usb.left() > px(0.));
        assert!(ethernet.right() < px(width));
        cx.simulate_click(settings.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        view.update(cx, |this, _| assert_eq!(this.page, Page::Settings));
        cx.simulate_click(home.center(), gpui::Modifiers::none());
        cx.run_until_parked();
    }
    // Queued send surfaces the Transfers badge.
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
    let transfers = cx.debug_bounds("transfers").unwrap();
    let badge = cx.debug_bounds("transfers-badge").unwrap();
    assert_eq!(badge.size.height, px(18.));
    assert!(badge.left() > transfers.center().x && badge.right() <= transfers.right());
    view.update(cx, |this, cx| {
        this.transfers.queue.clear();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("transfers-badge").is_none());

    // Staged files on the home screen show the review row.
    view.update(cx, |this, cx| {
        this.staged.paths.push(PathBuf::from("staged.txt"));
        cx.notify();
    });
    cx.run_until_parked();
    let review = cx.debug_bounds("home-review").unwrap();
    assert!(review.top() > px(38.));
    view.update(cx, |this, cx| {
        this.staged.paths.clear();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("home-review").is_none());

    // Speed page offers a connection path while no peer is connected.
    view.update(cx, |this, cx| {
        this.page = Page::Speed;
        cx.notify();
    });
    cx.run_until_parked();
    let setup = cx.debug_bounds("speed-connect").unwrap();
    cx.simulate_click(setup.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("adapter-heading").is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.debug_bounds("speed-connect").is_some());
    let drive = cx.debug_bounds("drive-tab").unwrap();
    cx.simulate_click(drive.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("drive-run").is_some());
    assert!(cx.debug_bounds("speed-connect").is_none());
    view.update(cx, |this, cx| {
        this.speed_tab = SpeedTab::Network;
        cx.notify();
    });

    // History summary, filters, and clear confirmation.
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
    for (filter, visible) in [("filter-3", false), ("filter-1", true), ("filter-0", true)] {
        let tab = cx.debug_bounds(filter).unwrap();
        cx.simulate_click(tab.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("retry-0").is_some(), visible);
    }
    for action in ["cancel-clear", "confirm-clear"] {
        let clear = cx.debug_bounds("clear-history").unwrap();
        cx.simulate_click(clear.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("clear-confirmation").is_some());
        let button = cx.debug_bounds(action).unwrap();
        cx.simulate_click(button.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("clear-confirmation").is_none());
        assert_eq!(
            cx.debug_bounds("history-summary").is_some(),
            action == "cancel-clear"
        );
    }

    // Connected peer flow (requires a running ActiveServer).
    let loopback = sample_adapter("Ethernet", Ipv4Addr::LOCALHOST, LinkKind::Ethernet);
    view.update(cx, |this, cx| {
        this.adapters = vec![loopback.clone()];
        assert!(this.start_server(loopback, None, false));
        this.page = Page::Devices;
        this.setup_speed = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("history-summary").is_none());
    view.update(cx, |this, cx| {
        this.event(Event::Connected(Peer {
            session_only: false,
            id: "local-test".into(),
            name: "Test laptop".into(),
            addr: "127.0.0.1:47321".parse().unwrap(),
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
    assert!(cx.debug_bounds("Receive").is_some());
    let send = cx.debug_bounds("Send").unwrap();
    cx.simulate_click(send.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("files").is_some());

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
        view.read(cx)
            .search
            .clone()
            .update(cx, |field, cx| field.set_content("speed unit", w, cx));
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("Transfers").is_some());
    assert!(cx.debug_bounds("About").is_none());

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
    view.update(cx, |this, cx| {
        this.event(Event::Finished(42, FinishOutcome::Completed));
        assert!(this.transfers.jobs[0].elapsed > 0.);
        assert_eq!(this.prefs.history[0].bytes, 500);
        this.link.go_offline(None, None);
        cx.notify();
    });
    cx.run_until_parked();
}

#[gpui::test]
fn automatic_server_lifecycle(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(|w, cx| Desktop::new(Prefs::default(), vec![], w, cx));
    let loopback = sample_adapter("Ethernet", Ipv4Addr::LOCALHOST, LinkKind::Ethernet);
    view.update(cx, |this, cx| {
        this.adapters = vec![loopback.clone()];
        assert!(this.start_server(loopback, None, false));
        assert!(this.link.is_running());
        assert_eq!(this.page, Page::Home);
        cx.notify();
    });
    cx.run_until_parked();

    // Clicking Back from Devices returns to Page::Home while keeping the server up.
    cx.update(|w, cx| {
        view.update(cx, |this, cx| {
            this.page = Page::Devices;
            this.act(Action::Back, w, cx);
            assert_eq!(this.page, Page::Home);
            assert!(this.link.is_running());
        });
    });

    // Changing device name in Settings restarts in place without leaving Settings.
    cx.update(|w, cx| {
        let device_input = view.read(cx).device.clone();
        device_input.update(cx, |field, cx| field.set_content("Tethr-Test", w, cx));
        view.update(cx, |this, cx| {
            this.page = Page::Settings;
            assert!(this.apply_field_edits(cx));
            this.restart_server_in_place();
            assert_eq!(this.page, Page::Settings);
            assert!(this.link.is_running());
            assert!(!this.link.running().unwrap().pending_restart);
        });
    });

    // Forgetting a trusted peer restarts in place without leaving Settings.
    cx.update(|w, cx| {
        view.update(cx, |this, cx| {
            this.prefs.trusted.insert("peer-1".into(), "Other".into());
            this.page = Page::Settings;
            this.act(Action::Forget("peer-1".into()), w, cx);
            assert_eq!(this.page, Page::Settings);
            assert!(this.link.is_running());
            assert!(!this.prefs.trusted.contains_key("peer-1"));
        });
    });

    // Dropping the ActiveServer tears down cleanly.
    view.update(cx, |this, _| this.link.go_offline(None, None));
}

#[gpui::test]
fn sidebar_toggles_and_auto_collapses(cx: &mut gpui::TestAppContext) {
    let (_view, cx) = cx.add_window_view(|w, cx| Desktop::new(Prefs::default(), vec![], w, cx));
    let handle = cx.update(|w, _| w.window_handle());
    // Expanded at desktop width: the nav item spans the 216px rail minus the
    // pane's 8px padding on each side.
    cx.simulate_window_resize(handle, size(px(1000.), px(680.)));
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("home").unwrap().size.width, px(200.));
    // Toggling collapses to the 56px icon rail.
    let toggle = cx.debug_bounds("toggle-sidebar").unwrap();
    cx.simulate_click(toggle.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("home").unwrap().size.width, px(40.));
    // Toggling again re-expands.
    cx.simulate_click(toggle.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("home").unwrap().size.width, px(200.));
    // Below 920px the rail auto-collapses regardless of the manual preference…
    cx.simulate_window_resize(handle, size(px(740.), px(540.)));
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("home").unwrap().size.width, px(40.));
    // …and widening past the breakpoint restores it.
    cx.simulate_window_resize(handle, size(px(1000.), px(680.)));
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("home").unwrap().size.width, px(200.));
}
