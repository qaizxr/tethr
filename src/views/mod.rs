mod chrome;
mod devices;
mod format;
mod history;
mod home;
mod inbox;
mod primitives;
mod send;
mod settings;
mod speed;
mod transfers;

use crate::app::{Action, Desktop, Page, SIDEBAR_COLLAPSED_WIDTH, SIDEBAR_EXPANDED_WIDTH};
use primitives::Ui;
use rune::{Cx, El, ScrollSpec, col, el, row};

pub fn snapshot(s: &Desktop, cx: &mut Cx<Desktop>) -> El {
    use crate::scenes::Preview;
    let adapter = crate::scenes::ethernet();
    let laptop = crate::scenes::laptop();
    let nearby = [crate::link::DiscoveredPeer {
        name: laptop.name.clone(),
        addr: laptop.addr,
        seen: std::time::Instant::now(),
    }];
    let discovery = devices::Discovery {
        adapter: &adapter,
        ready: s.preview != Preview::Starting,
        port: s.prefs.port,
        attempting: s.preview == Preview::Connecting,
        slow: s.preview == Preview::Slow,
        peers: &[],
        found: if s.preview == Preview::Nearby {
            &nearby
        } else {
            &[]
        },
    };
    let peer = (matches!(s.page, Page::Ready | Page::Send | Page::Receive)
        || s.preview == Preview::Benchmark)
        .then_some(&laptop);
    let offer = matches!(s.preview, Preview::Offer | Preview::Conflicts)
        .then(|| crate::scenes::incoming(laptop.clone(), s.preview == Preview::Conflicts));
    let pairing = (s.preview == Preview::Pairing).then_some((&laptop, "483261"));
    render(s, cx, Some(discovery), peer, offer.as_ref(), pairing)
}

pub fn view(s: &Desktop, cx: &mut Cx<Desktop>) -> El {
    let discovery = s.link.running().map(|a| devices::Discovery {
        adapter: &a.adapter,
        port: a.port,
        ready: a.ready,
        attempting: a.pair_attempt.is_some(),
        slow: a.started_at.elapsed().as_secs() >= 7,
        peers: &a.peers,
        found: &a.found,
    });
    let offer = s.link.running().and_then(|a| a.offers.front());
    let pairing = s
        .link
        .running()
        .and_then(|a| a.pairing.front())
        .map(|req| (&req.peer, req.code.as_str()));
    render(s, cx, discovery, s.link.current_peer(), offer, pairing)
}

fn render(
    s: &Desktop,
    cx: &mut Cx<Desktop>,
    discovery: Option<devices::Discovery<'_>>,
    current: Option<&tethr::network::Peer>,
    offer: Option<&crate::link::Offer>,
    pairing: Option<(&tethr::network::Peer, &str)>,
) -> El {
    cx.reduced_motion(s.prefs.reduce_motion || cx.system_reduced_motion());
    let dark = !s.prefs.appearance.is_light(!cx.system_dark());
    let k = crate::kit::kit(dark);
    cx.foreground(k.c.text_base);
    cx.web_focus();
    cx.press_on_return();
    cx.caption_color(if k.c.bg_deep.luminance() < 0.179 {
        rune::Color::WHITE
    } else {
        rune::Color::BLACK
    });
    let tip = rune_kit::TooltipStyle::from_kit(k, rune_kit::TooltipAppearance::Compact);
    cx.help_look(tip.help_look());
    let ui = Ui { s, k, dark };
    let (width, _) = cx.window_size();
    let insets = cx.chrome_insets();

    let peer = current.map_or("", |p| p.name.as_str());
    let showing_offer = offer.is_some() && s.page == Page::Receive;
    let offer_banner = offer
        .filter(|_| !showing_offer)
        .map(|o| ui.offer_banner(o));

    let body: El = if let Some(offer) = offer.filter(|_| showing_offer) {
        scroll_page(
            k,
            format!("inbox-{}", offer.peer.id),
            ui.inbox(offer).w_full().max_w(820.0),
        )
    } else if s.page == Page::Settings {
        ui.settings()
    } else {
        let page_el = match s.page {
            Page::Home => ui.home(),
            Page::Devices => ui.devices(discovery),
            Page::Settings => unreachable!(),
            Page::History => ui.history(),
            Page::Transfers => ui.transfers(),
            Page::Adapter => ui.adapters(),
            Page::Ready => ui.ready(
                peer,
                &current.map(|p| p.addr.ip().to_string()).unwrap_or_default(),
            ),
            Page::Receive => ui.receive(peer),
            Page::Send => ui.send_review(peer),
            Page::Speed => ui.speed_test(current),
        };
        let back = match s.page {
            Page::Home if s.direct.is_open() => {
                Some(("Back", Action::CancelDirect, "cancel-direct"))
            }
            Page::Devices | Page::Ready | Page::Adapter | Page::Send | Page::Receive => Some((
                if s.setup_speed {
                    "Back to speed test"
                } else if matches!(s.page, Page::Ready | Page::Devices) {
                    "Change connection"
                } else {
                    "Back"
                },
                Action::Back,
                "back-home",
            )),
            _ => None,
        };
        let mut inner = col().w_full().max_w(820.0).gap(14.0);
        if let Some((label, action, key)) = back {
            inner = inner.child(row().child(ui.back(label, action).key(key)));
        }
        if matches!(
            s.page,
            Page::Home | Page::Devices | Page::Ready | Page::Receive
        ) {
            inner = inner
                .min_h_frac(1.0)
                .child(col().grow(1.0).center().child(page_el));
        } else {
            inner = inner.pb(24.0).child(page_el);
        }
        scroll_page(k, format!("page-{:?}", s.page), inner)
    };

    let foreground = col()
        .w_full()
        .h_full()
        .clip_rounded(k.radius.xl)
        .children(offer_banner)
        .child(if s.message.is_empty() {
            el().h(0.0)
        } else {
            ui.message_banner()
        })
        .child(body);

    let content = k
        .elevate(
            el().key("main-panel")
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .min_h(0.0)
                .mt(1.0)
                .mr(8.0)
                .mb(8.0)
                .radius(k.radius.xl)
                .fill(k.c.bg_base),
            &k.elevation.raised,
        )
        .child(foreground);

    let expanded = s.sidebar_expanded_for_width(width);
    let rail_width = if expanded {
        SIDEBAR_EXPANDED_WIDTH
    } else {
        SIDEBAR_COLLAPSED_WIDTH
    };
    let nav = el().key("nav-rail").w(rail_width).h_full().shrink();
    let nav = nav.child(ui.navigation(expanded, offer.is_some()));

    let mut root = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(k.c.bg_deep)
        .on_layout(|s: &mut Desktop, rect: [f32; 4]| {
            let size = (rect[2], rect[3]);
            if s.last_size != size {
                s.last_size = size;
            }
        })
        .on_drop_files(|s: &mut Desktop, paths, _| {
            s.add_paths(paths.to_vec());
        })
        .child(ui.titlebar(expanded, insets, width))
        .child(
            row()
                .grow(1.0)
                .min_h(0.0)
                .shrink()
                .child(nav)
                .child(content),
        );

    let mut dialogs = Vec::new();
    if let Some((peer, code)) = pairing {
        ui.pairing_dialog(peer, code).build(k, &mut dialogs);
    }
    if s.confirm_discard {
        ui.confirm_discard_dialog().build(k, &mut dialogs);
    }
    if s.open_menu == Some(crate::prefs::MenuId::ClearHistory) {
        ui.clear_history_dialog().build(k, &mut dialogs);
    }
    root = root.children(dialogs);
    // Rune keeps presence fades under reduced motion unless the subtree opts out.
    if cx.is_reduced_motion() {
        root = root.instant_changes();
    }
    root
}

fn scroll_page(k: &rune_kit::Kit, key: String, inner: El) -> El {
    let scroller = col()
        .key(key)
        .scroll(ScrollSpec::default())
        .items_center()
        .grow(1.0)
        .min_h(0.0)
        .px(24.0)
        .py(18.0)
        .child(inner);
    k.scroll_bar(scroller)
}
