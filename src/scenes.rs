//! Headless UI examples. Use in-memory data so previews do not require another laptop.
use crate::{
    app::{Desktop, Page},
    direct::{Device, DirectPicker},
    prefs::{Appearance, COMPLETE_STATUS, JobKind, Record, SettingsCategory, SpeedTab},
    review::ScanState,
    transfers::{DiskBench, Job, QueuedSend},
};
use std::time::{SystemTime, UNIX_EPOCH};
use tethr::{
    adapters::{Adapter, LinkKind},
    network::Peer,
    transfer::{Control, Item, Manifest},
};

#[derive(Default, PartialEq, Eq)]
pub enum Preview {
    #[default]
    None,
    Nearby,
    Starting,
    Slow,
    Connecting,
    Pairing,
    Benchmark,
    Offer,
    Conflicts,
}

pub const SCENES: &[(&str, fn(&mut Desktop))] = &[
    ("default", |_| {}),
    ("light", |s| s.prefs.appearance = Appearance::Light),
    ("dark", |s| s.prefs.appearance = Appearance::Dark),
    ("history", |s| s.page = Page::History),
    ("transfers", |s| s.page = Page::Transfers),
    ("settings", |s| s.page = Page::Settings),
    ("settings-empty", |s| {
        s.page = Page::Settings;
        s.search.replace_text("printer");
    }),
    ("settings-light", |s| {
        s.page = Page::Settings;
        s.prefs.appearance = Appearance::Light;
    }),
    ("network", |s| settings(s, SettingsCategory::Network)),
    ("defaults", |s| settings(s, SettingsCategory::Transfers)),
    ("about", |s| settings(s, SettingsCategory::About)),
    ("about-light", |s| {
        settings(s, SettingsCategory::About);
        s.prefs.appearance = Appearance::Light;
    }),
    ("speed", |s| s.page = Page::Speed),
    ("drive", |s| {
        s.page = Page::Speed;
        s.speed_tab = SpeedTab::Drive;
        s.free = Some(185_000_000_000);
    }),
    ("drive-result", |s| {
        s.free = Some(185_000_000_000);
        s.page = Page::Speed;
        s.speed_tab = SpeedTab::Drive;
        s.disk = DiskBench::Finished(Ok("Write 1426 MiB/s · Cached read 3127 MiB/s".into()));
    }),
    ("adapters", |s| {
        s.page = Page::Adapter;
        s.adapters = vec![ethernet()];
    }),
    ("direct", |s| {
        s.direct = DirectPicker::Picking(vec![Device {
            id: "1".into(),
            name: "Studio".into(),
        }])
    }),
    ("direct-empty", |s| s.direct = DirectPicker::Picking(vec![])),
    ("send", |s| s.page = Page::Send),
    ("review-error", |s| {
        s.page = Page::Send;
        s.staged.paths = vec![std::path::PathBuf::from(r"C:\Projects\Storyboard.pdf")];
        s.staged.state = ScanState::Failed("Storyboard.pdf is no longer available.".into());
    }),
    ("review", |s| {
        s.page = Page::Send;
        let files = manifest();
        s.staged.paths = files
            .items
            .iter()
            .map(|i| std::path::Path::new(r"C:\Projects").join(&i.path))
            .collect();
        s.staged.state = ScanState::Ready(files.into());
    }),
    ("activity", activity),
    ("activity-empty", |s| {
        activity(s);
        s.history_search.replace_text("Receipts");
    }),
    ("progress", progress),
    ("benchmark", |s| {
        progress(s);
        s.transfers.queue.clear();
        s.page = Page::Speed;
        s.preview = Preview::Benchmark;
        s.transfers.jobs[0].kind = JobKind::SpeedTest;
    }),
    ("speed-result", |s| {
        progress(s);
        s.transfers.queue.clear();
        s.page = Page::Speed;
        s.preview = Preview::Benchmark;
        let j = &mut s.transfers.jobs[0];
        j.kind = JobKind::SpeedTest;
        j.result = Some(COMPLETE_STATUS.into());
        j.elapsed = 4.4;
    }),
    ("search", |s| s.page = Page::Devices),
    ("manual", |s| {
        s.page = Page::Devices;
        s.network_details = true;
    }),
    ("nearby", |s| {
        s.page = Page::Devices;
        s.preview = Preview::Nearby;
    }),
    ("starting", |s| {
        s.page = Page::Devices;
        s.preview = Preview::Starting;
    }),
    ("slow", |s| {
        s.page = Page::Devices;
        s.preview = Preview::Slow;
    }),
    ("connecting", |s| {
        s.page = Page::Devices;
        s.preview = Preview::Connecting;
    }),
    ("pairing", |s| {
        s.page = Page::Devices;
        s.preview = Preview::Pairing;
    }),
    ("offer", |s| {
        s.page = Page::Receive;
        s.preview = Preview::Offer;
        s.free = Some(185_000_000_000);
    }),
    ("low-space", |s| {
        s.page = Page::Receive;
        s.preview = Preview::Offer;
        s.free = Some(5_000_000);
    }),
    ("conflicts", |s| {
        s.page = Page::Receive;
        s.preview = Preview::Conflicts;
        s.free = Some(185_000_000_000);
    }),
    ("discard", |s| {
        settings(s, SettingsCategory::Transfers);
        s.confirm_discard = true;
    }),
    ("notice", |s| s.connection_help = Some(LinkKind::Usb)),
    ("paused", |s| {
        progress(s);
        s.transfers.jobs[0].control.toggle_pause();
    }),
    ("drive-error", |s| {
        s.free = Some(185_000_000_000);
        s.page = Page::Speed;
        s.speed_tab = SpeedTab::Drive;
        s.disk = DiskBench::Finished(Err("The folder is unavailable.".into()));
    }),
    ("ready", |s| s.page = Page::Ready),
    ("receive", |s| {
        s.page = Page::Receive;
        s.free = Some(185_000_000_000);
    }),
    ("collapsed", |s| {
        s.sidebar_collapsed = true;
    }),
    ("clear-history", |s| {
        activity(s);
        s.open_menu = Some(crate::prefs::MenuId::ClearHistory);
    }),
];

pub fn incoming(peer: Peer, compared: bool) -> crate::link::Offer {
    use crate::link::OfferChannel;
    use tokio::sync::oneshot;
    crate::link::Offer {
        peer,
        manifest: manifest(),
        channel: if compared {
            OfferChannel::Compared(oneshot::channel().0)
        } else {
            OfferChannel::Initial(oneshot::channel().0)
        },
        policy: tethr::transfer::Conflict::KeepBoth,
        overrides: Default::default(),
        review_page: 0,
        compared: compared.then(|| vec![(1, "Different contents · incoming file is newer".into())]),
    }
}

fn settings(s: &mut Desktop, category: SettingsCategory) {
    s.page = Page::Settings;
    s.settings_category = category;
}

pub fn ethernet() -> Adapter {
    Adapter {
        name: "Ethernet".into(),
        kind: LinkKind::Ethernet,
        ip: [192, 168, 1, 12].into(),
        prefix: 24,
        speed: 1_000_000_000,
    }
}

pub fn laptop() -> Peer {
    Peer {
        id: "studio".into(),
        name: "Studio".into(),
        addr: "192.168.1.24:47321".parse().unwrap(),
        session_only: false,
    }
}

pub fn manifest() -> Manifest {
    let items = [
        ("Demo reel.mp4", 772_000_000),
        ("Storyboard.pdf", 8_000_000),
        ("Notes.txt", 1500),
    ]
    .into_iter()
    .map(|(name, size)| Item {
        path: name.into(),
        size,
        modified: 0,
        dir: false,
        hidden: false,
    })
    .collect();
    Manifest { items, skipped: 0 }
}

fn activity(s: &mut Desktop) {
    s.page = Page::History;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    for (i, kind) in [JobKind::Send, JobKind::Receive, JobKind::SpeedTest]
        .into_iter()
        .enumerate()
    {
        s.prefs.history.push(Record {
            link: "Ethernet".into(),
            file: "Demo reel.mp4".into(),
            peer: "Studio".into(),
            kind,
            bytes: 772_000_000,
            elapsed: 8.0,
            status: if i == 0 {
                "Connection lost"
            } else {
                COMPLETE_STATUS
            }
            .into(),
            destination: (i == 1).then(|| s.prefs.dir.clone()),
            paths: if i == 0 {
                vec!["Demo reel.mp4".into()]
            } else {
                vec![]
            },
            when: now.saturating_sub(3600 * i as u64),
        });
    }
}

fn progress(s: &mut Desktop) {
    s.page = Page::Transfers;
    let mut job = Job::new(1, laptop(), JobKind::Send, Control::default());
    job.total = 780_000_000;
    job.done = 410_000_000;
    job.count = 3;
    job.index = 1;
    job.speed = 94_000_000.;
    job.current = "Demo reel.mp4".into();
    job.samples = (0..48)
        .map(|i| (82.0 + (i as f64 * 0.5).sin() * 9.0 + (i % 7) as f64) * 1e6)
        .collect();
    s.transfers.jobs.push(job);
    s.transfers.queue.push_back(QueuedSend {
        peer: laptop(),
        paths: vec!["Notes.txt".into()],
    });
}
