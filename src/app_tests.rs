use crate::{
    app::{Action, Desktop, Page},
    direct::{Device, DirectPicker},
    prefs::{COMPLETE_STATUS, JobKind, Prefs, Record, SettingsCategory, SpeedTab},
    review::StagedSelection,
    transfers::QueuedSend,
};
use rune::{Env, Key, KeyEvent, Mods, Runtime};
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

fn runtime(state: Desktop, width: f32, height: f32) -> Runtime<Desktop> {
    Runtime::new(state, crate::views::view, (width, height), Env::new(true, 1.0))
}

fn fresh(width: f32, height: f32) -> Runtime<Desktop> {
    runtime(Desktop::new(Prefs::default(), Vec::new()), width, height)
}

fn settle(rt: &mut Runtime<Desktop>) {
    for _ in 0..90 {
        rt.frame(1.0 / 60.0);
    }
}

fn click(rt: &mut Runtime<Desktop>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}

fn escape(rt: &mut Runtime<Desktop>) {
    rt.update(|s, tx| {
        let ev = KeyEvent { key: Key::Escape, mods: Mods::default() };
        crate::on_key_capture(s, &ev, tx);
    });
    rt.frame(0.0);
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

#[test]
fn review_removes_only_the_chosen_item() {
    let mut rt = fresh(1000.0, 680.0);
    rt.frame(0.0);
    rt.update(|s, tx| {
        s.staged.paths = vec!["a.txt".into(), "b.txt".into(), "c.txt".into()];
        s.act(Action::Remove(1), tx);
        assert_eq!(
            s.staged.paths,
            vec![PathBuf::from("a.txt"), PathBuf::from("c.txt")]
        );
    });
}

#[test]
fn tab_focus_lands_on_a_control() {
    let mut rt = fresh(1000.0, 680.0);
    rt.frame(0.0);
    rt.key(KeyEvent { key: Key::Tab, mods: Mods::default() });
    rt.frame(0.0);
    assert!(rt.presented_focus_key().is_some());
}

#[test]
fn compact_window_actions() {
    let mut rt = fresh(740.0, 540.0);
    rt.frame(0.0);
    for id in ["home", "transfers", "benchmark", "history", "settings"] {
        assert!(rt.find(id).is_some(), "missing {id}");
    }
    click(&mut rt, "settings");
    settle(&mut rt);
    assert_eq!(rt.state.page, Page::Settings);
}

#[test]
fn direct_picker_can_return_home() {
    let mut rt = fresh(1000.0, 680.0);
    rt.update(|s, _| {
        s.direct = DirectPicker::Picking(vec![Device {
            id: "dev-1".into(),
            name: "Surface".into(),
        }]);
    });
    rt.frame(0.0);
    click(&mut rt, "cancel-direct");
    assert!(!rt.state.direct.is_open());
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

#[test]
fn find_history_by_device_and_file_then_reset() {
    let mut rt = fresh(1000.0, 680.0);
    rt.update(|s, _| {
        s.prefs.history = sample_records();
        s.page = Page::History;
    });
    rt.frame(0.0);
    rt.update(|s, _| s.history_search.replace_text("studio slides"));
    rt.frame(0.0);
    assert!(rt.find("retry-0").is_some());
    escape(&mut rt);
    assert!(rt.state.history_search.text.is_empty());
}

#[test]
fn connection_notices() {
    let mut rt = fresh(1000.0, 680.0);
    rt.frame(0.0);
    for (label, kind, card_key) in [
        ("Wi-Fi", LinkKind::Wifi, "connection-wifi"),
        ("USB", LinkKind::Usb, "connection-usb"),
        ("Ethernet", LinkKind::Ethernet, "connection-ethernet"),
    ] {
        rt.update(|s, _| {
            s.adapters.clear();
            s.connection_help = None;
        });
        rt.frame(0.0);
        click(&mut rt, card_key);
        settle(&mut rt);
        assert!(rt.find("connection-notice").is_some(), "notice for {label}");
        rt.update(|s, _| {
            s.adapters = vec![sample_adapter(label, Ipv4Addr::new(192, 168, 1, 10), kind)];
        });
        rt.frame(0.0);
        assert!(rt.find("start-detected").is_some());
        click(&mut rt, "close");
        settle(&mut rt);
        assert!(rt.find("connection-notice").is_none());
    }
}

#[test]
fn sidebar_toggles_and_auto_collapses() {
    let mut rt = fresh(1000.0, 680.0);
    rt.frame(0.0);
    settle(&mut rt);
    let width = |rt: &Runtime<Desktop>| rt.presented("home").unwrap().0[2];
    // Expanded at desktop width: the nav item spans the 216px rail minus the
    // pane's 8px padding on each side.
    assert!((width(&rt) - 200.0).abs() < 1.0, "expanded {}", width(&rt));
    click(&mut rt, "toggle-sidebar");
    settle(&mut rt);
    assert!((width(&rt) - 40.0).abs() < 1.0, "collapsed {}", width(&rt));
    click(&mut rt, "toggle-sidebar");
    settle(&mut rt);
    assert!((width(&rt) - 200.0).abs() < 1.0, "re-expanded {}", width(&rt));
    // Below 920px the rail auto-collapses regardless of the manual preference…
    rt.set_viewport((740.0, 540.0), 1.0);
    settle(&mut rt);
    assert!((width(&rt) - 40.0).abs() < 1.0, "narrow {}", width(&rt));
    // …and widening past the breakpoint restores it.
    rt.set_viewport((1000.0, 680.0), 1.0);
    settle(&mut rt);
    assert!((width(&rt) - 200.0).abs() < 1.0, "wide {}", width(&rt));
}

#[test]
fn initial_connected_and_lifecycle_flow() {
    let mut rt = fresh(1000.0, 680.0);
    rt.frame(0.0);
    assert!(rt.find("Send").is_none());
    for (width, height) in [(740.0f32, 540.0f32), (1000.0, 680.0)] {
        rt.set_viewport((width, height), 1.0);
        settle(&mut rt);
        for id in ["home", "benchmark", "history", "settings", "connection-wifi"] {
            assert!(rt.find(id).is_some(), "missing {id} at {width}x{height}");
        }
        click(&mut rt, "settings");
        settle(&mut rt);
        assert_eq!(rt.state.page, Page::Settings);
        click(&mut rt, "home");
        settle(&mut rt);
    }

    // Queued send surfaces the Transfers badge.
    rt.update(|s, _| {
        s.transfers.queue.push_back(QueuedSend {
            peer: Peer {
                session_only: false,
                id: "badge-test".into(),
                name: "Badge test".into(),
                addr: "127.0.0.1:47321".parse().unwrap(),
            },
            paths: vec![],
        });
    });
    rt.frame(0.0);
    assert!(rt.find("transfers-badge").is_some());
    rt.update(|s, _| s.transfers.queue.clear());
    rt.frame(0.0);
    assert!(rt.find("transfers-badge").is_none());

    // Staged files on the home screen show the review row.
    rt.update(|s, _| s.staged.paths.push(PathBuf::from("staged.txt")));
    rt.frame(0.0);
    assert!(rt.find("home-review").is_some());
    rt.update(|s, _| s.staged.paths.clear());
    rt.frame(0.0);
    assert!(rt.find("home-review").is_none());

    // Speed page offers a connection path while no peer is connected.
    rt.update(|s, _| s.page = Page::Speed);
    rt.frame(0.0);
    assert!(rt.find("speed-connect").is_some());
    click(&mut rt, "speed-connect");
    settle(&mut rt);
    assert!(rt.find("adapter-heading").is_some());
    escape(&mut rt);
    settle(&mut rt);
    assert!(rt.find("speed-connect").is_some());
    rt.update(|s, _| s.speed_tab = SpeedTab::Drive);
    rt.frame(0.0);
    assert!(rt.find("drive-run").is_some());
    assert!(rt.find("speed-connect").is_none());
    rt.update(|s, _| s.speed_tab = SpeedTab::Network);

    // History summary, filters, and clear confirmation.
    rt.update(|s, _| {
        s.prefs.history.push(Record {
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
        s.page = Page::History;
    });
    rt.frame(0.0);
    assert!(rt.find("history-summary").is_some());
    assert!(rt.find("retry-0").is_some());
    for (filter, visible) in [
        (crate::prefs::HistoryFilter::Received, false),
        (crate::prefs::HistoryFilter::Sent, true),
        (crate::prefs::HistoryFilter::All, true),
    ] {
        rt.update(|s, _| s.history_filter = filter);
        rt.frame(0.0);
        assert_eq!(rt.find("retry-0").is_some(), visible, "{filter:?}");
    }
    for action in ["cancel-clear", "confirm-clear"] {
        click(&mut rt, "clear-history");
        settle(&mut rt);
        assert!(rt.find("clear-confirmation").is_some());
        click(&mut rt, action);
        settle(&mut rt);
        assert!(rt.find("clear-confirmation").is_none());
        assert_eq!(rt.find("history-summary").is_some(), action == "cancel-clear");
    }

    // Connected peer flow (requires a running ActiveServer on loopback).
    let loopback = sample_adapter("Ethernet", Ipv4Addr::LOCALHOST, LinkKind::Ethernet);
    rt.update(|s, _| {
        s.adapters = vec![loopback.clone()];
        s.message.clear();
        assert!(s.start_server(loopback.clone(), None, false), "{}", s.message);
        s.page = Page::Devices;
        s.setup_speed = true;
    });
    rt.frame(0.0);
    rt.update(|s, _| {
        s.event(Event::Connected(Peer {
            session_only: false,
            id: "local-test".into(),
            name: "Test laptop".into(),
            addr: "127.0.0.1:47321".parse().unwrap(),
        }));
    });
    rt.frame(0.0);
    assert!(rt.find("speed-run").is_some());
    rt.update(|s, _| s.page = Page::Ready);
    rt.frame(0.0);
    assert!(rt.find("Send").is_some());
    click(&mut rt, "Send");
    settle(&mut rt);
    assert!(rt.find("files").is_some());

    for page in [
        Page::Devices,
        Page::Adapter,
        Page::Settings,
        Page::History,
        Page::Receive,
        Page::Speed,
        Page::Transfers,
    ] {
        rt.update(|s, _| s.page = page);
        rt.frame(0.0);
    }
    rt.set_viewport((740.0, 540.0), 1.0);
    for category in SettingsCategory::ALL {
        rt.update(|s, _| {
            s.page = Page::Settings;
            s.settings_category = category;
        });
        rt.frame(0.0);
    }
    rt.update(|s, _| s.search.replace_text("speed unit"));
    rt.frame(0.0);
    let tree = rt.accessibility_tree();
    let labels: Vec<&str> = tree.nodes.iter().filter_map(|(_, n)| n.label()).collect();
    assert!(labels.contains(&"Transfers"));
    assert!(!labels.contains(&"About"));

    rt.update(|s, _| {
        let peer = s.link.peers()[0].clone();
        s.event(Event::Started {
            job: 42,
            peer,
            sending: false,
            count: 5,
            total: 1000,
            control: Control::default(),
            destination: None,
        });
        s.event(Event::Progress {
            job: 42,
            done: 500,
            total: 1000,
            speed: 100.,
            file: "notes.txt".into(),
            index: 2,
        });
        s.transfers.jobs[0].expanded = true;
    });
    rt.frame(0.0);
    rt.update(|s, _| {
        s.event(Event::Finished(42, FinishOutcome::Completed));
        assert!(s.transfers.jobs[0].elapsed > 0.);
        assert_eq!(s.prefs.history[0].bytes, 500);
    });

    // Automatic server lifecycle: Back from Devices keeps the server up;
    // renaming restarts in place without leaving Settings.
    rt.update(|s, tx| {
        s.page = Page::Devices;
        s.act(Action::Back, tx);
        assert_eq!(s.page, Page::Home);
        assert!(s.link.is_running());
    });
    rt.update(|s, _| {
        s.device.replace_text("Tethr-Test");
        s.page = Page::Settings;
        assert!(s.apply_field_edits());
        s.restart_server_in_place();
        assert_eq!(s.page, Page::Settings);
        assert!(s.link.is_running());
        assert!(!s.link.running().unwrap().pending_restart);
    });
    rt.update(|s, tx| {
        s.prefs.trusted.insert("peer-1".into(), "Other".into());
        s.page = Page::Settings;
        s.act(Action::Forget("peer-1".into()), tx);
        assert_eq!(s.page, Page::Settings);
        assert!(s.link.is_running());
        assert!(!s.prefs.trusted.contains_key("peer-1"));
    });
    rt.update(|s, _| s.link.go_offline(None, None));
}

#[test]
fn sidebar_tracks_content_during_motion() {
    let mut rt = fresh(1000.0, 680.0);
    settle(&mut rt);
    for _ in 0..2 {
        click(&mut rt, "toggle-sidebar");
        let mut intermediate = false;
        let mut fading = false;
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
            let rail = rt.presented("nav-rail").unwrap().0;
            let panel = rt.presented("main-panel").unwrap().0;
            assert!((rail[2] - panel[0]).abs() < 0.5, "{rail:?} {panel:?}");
            fading |= rt.presented("home-label").is_some_and(|(_, a)| a > 0.0 && a < 1.0);
            intermediate |= (57.0..215.0).contains(&rail[2]);
        }
        assert!(intermediate);
        assert!(fading, "sidebar label should fade");
    }
    rt.update(|s, _| s.prefs.reduce_motion = true);
    rt.frame(0.0);
    assert!(rt.reduced_motion());
    click(&mut rt, "toggle-sidebar");
    assert_eq!(rt.presented("main-panel").unwrap().0[0], 56.0);
}

#[test]
fn home_stays_centered() {
    let mut rt = fresh(1000.0, 680.0);
    for (w, h, scale) in [(1000.0, 680.0, 1.0), (740.0, 540.0, 1.5), (1440.0, 900.0, 2.0)] {
        rt.set_viewport((w, h), scale);
        settle(&mut rt);
        let panel = rt.presented("main-panel").unwrap().0;
        let page = rt.presented("home-page").unwrap().0;
        let wifi = rt.presented("connection-wifi").unwrap().0;
        let ethernet = rt.presented("connection-ethernet").unwrap().0;
        assert_eq!(wifi[0], ethernet[0]);
        assert!(wifi[1] + wifi[3] < ethernet[1]);
        for axis in 0..2 {
            let center = |r: [f32; 4]| r[axis] + r[axis + 2] / 2.0;
            assert!((center(panel) - center(page)).abs() < 2.0, "{panel:?} {page:?}");
        }
        assert_eq!(rt.find("toggle-sidebar").is_some(), w >= 920.0);
    }
}

#[test]
fn page_fades_respect_system_motion() {
    let mut rt = fresh(1000.0, 680.0);
    settle(&mut rt);
    click(&mut rt, "history");
    rt.frame(0.05);
    let opacity = rt.presented("page-History").unwrap().1;
    assert!(opacity > 0.0 && opacity < 1.0, "{opacity}");
    settle(&mut rt);
    rt.set_system_reduced_motion(true);
    rt.frame(0.0);
    click(&mut rt, "home");
    assert!(rt.reduced_motion());
    assert_eq!(rt.presented("connection-wifi").unwrap().1, 1.0);
}

#[test]
fn discard_dialog_can_be_cancelled_in_compact_mode() {
    let mut rt = fresh(740.0, 540.0);
    rt.update(|s, _| s.confirm_discard = true);
    settle(&mut rt);
    click(&mut rt, "cancel-discard");
    assert!(!rt.state.confirm_discard);
}

fn preview(scene: &str, width: f32, height: f32) -> Runtime<Desktop> {
    let mut state = Desktop::new(Prefs::default(), Vec::new());
    let (_, setup) = crate::scenes::SCENES.iter().find(|(name, _)| *name == scene).unwrap();
    setup(&mut state);
    let mut rt = Runtime::new(state, crate::views::snapshot, (width, height), Env::new(true, 1.0));
    rt.set_system_reduced_motion(true);
    rt.frame(0.0);
    rt
}

#[test]
fn discovery_manual_entry_and_escape() {
    let mut rt = preview("search", 740.0, 540.0);
    assert!(rt.find("search-status").is_some());
    assert!(rt.find("local-address").is_some());
    click(&mut rt, "toggle-network");
    assert!(rt.find("manual-address").is_some());
    assert!(rt.find("manual-connect").is_some());
    escape(&mut rt);
    assert_eq!(rt.state.page, Page::Devices);
    assert!(rt.find("manual-address").is_none());
    assert!(rt.find("search-status").is_some());
    escape(&mut rt);
    assert_eq!(rt.state.page, Page::Home);
}

#[test]
fn page_tabs_select_by_pointer_and_keyboard() {
    let mut settings = preview("settings", 740.0, 540.0);
    click(&mut settings, "settings-tabs-Transfers");
    assert_eq!(settings.state.settings_category, SettingsCategory::Transfers);
    settings.update(|_, tx| tx.focus("settings-tabs-Transfers", true));
    settings.frame(0.0);
    settings.key(KeyEvent { key: Key::Right, mods: Mods::default() });
    settings.frame(0.0);
    assert_eq!(settings.state.settings_category, SettingsCategory::Network);
    assert!(settings.find("server-port").is_some());
    settings.update(|s, tx| {
        let ev = KeyEvent { key: Key::Command('f'), mods: Mods { ctrl: true, ..Mods::default() } };
        assert!(crate::on_key_capture(s, &ev, tx));
    });
    settings.frame(0.0);
    assert!(settings.state.search.focused);

    let mut speed = preview("speed", 740.0, 540.0);
    click(&mut speed, "test-tabs-Local drive");
    assert_eq!(speed.state.speed_tab, SpeedTab::Drive);

    let mut history = preview("activity", 740.0, 540.0);
    click(&mut history, "history-filters-Received");
    assert_eq!(history.state.history_filter, crate::prefs::HistoryFilter::Received);
}

#[test]
fn compact_preview_controls_fit_the_panel() {
    for (scene, key) in [
        ("settings", "settings-tabs-About"),
        ("activity", "history-filters-Interrupted"),
        ("speed", "test-tabs-Local drive"),
        ("slow", "toggle-network"),
        ("manual", "manual-connect"),
        ("nearby", "connect-0"),
        ("ready", "Receive"),
        ("send", "files"),
        ("review", "remove-2"),
        ("activity", "history-filters"),
        ("network", "server-port"),
        ("offer", "policy"),
        ("conflicts", "override-1"),
        ("drive", "drive-run"),
        ("benchmark", "cancel-speed1"),
        ("speed-result", "speed-run"),
        ("progress", "details-1"),
    ] {
        let mut rt = preview(scene, 740.0, 540.0);
        for (w, h, scale) in [(740.0, 540.0, 1.0), (920.0, 600.0, 1.5), (1000.0, 680.0, 2.0)] {
            rt.set_viewport((w,h),scale);
            rt.frame(0.0);
            let panel = rt.presented("main-panel").unwrap().0;
            let r = rt.presented(key).unwrap_or_else(|| panic!("{scene} missing {key}")).0;
            assert!(r[0] >= panel[0] && r[0]+r[2] <= panel[0]+panel[2]+1.0, "{scene} {key} {r:?} outside {panel:?}");
            assert!(r[1] >= panel[1] && r[1]+r[3] <= panel[1]+panel[3]+1.0, "{scene} {key} {r:?} outside {panel:?}");
        }
    }
}
