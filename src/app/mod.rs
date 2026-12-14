mod actions;
mod events;

use crate::{
    direct::{self, DirectEvent, DirectPicker},
    link::{ActiveServer, LinkState},
    prefs::{
        Appearance, HistoryFilter, MenuId, Prefs, Record, SettingsCategory, SpeedTab, storage,
    },
    review::{self, StagedSelection},
    shell::{self, Integration},
    transfers::{DiskBench, TransferManager},
};
use rune::TextEdit;
use tethr::{
    adapters::{self, Adapter, LinkKind},
    network::Event,
    transfer::{self, Conflict},
};
use std::{
    net::SocketAddrV4,
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    Devices,
    Ready,
    Send,
    Receive,
    History,
    Settings,
    Speed,
    Transfers,
    Adapter,
}

#[derive(Clone)]
pub enum Action {
    DirectSearch,
    DirectConnect(String),
    CancelDirect,
    DiscardPartials,
    ConfirmDiscard,
    CancelDiscard,
    Override(usize, Conflict),
    ReviewPage(usize),
    Background,
    Integration(Integration),
    Export,
    Page(Page),
    Back,
    Start(Adapter),
    SettingsCategory(SettingsCategory),
    CheckConnection(LinkKind),
    SetupSpeed,
    Connect(SocketAddrV4),
    Manual,
    Choose(usize),
    Pair(bool),
    Accept(bool),
    CompareOffer,
    Conflict(Conflict),
    AddFiles,
    AddFolder,
    Destination,
    Remove(usize),
    RescanSelection,
    Send,
    SpeedTab(SpeedTab),
    HistoryFilter(HistoryFilter),
    ClearSearch,
    ResetHistory,
    Benchmark,
    Disk,
    Pause(u64),
    Cancel(u64),
    SetUnits(bool),
    ClearHistory,
    Retry(usize),
    Folder(PathBuf),
    SelectAppearance(Appearance),
    Menu(MenuId),
    ReduceMotion,
    ToggleNetwork,
    ToggleSidebar,
    ToggleFiles(u64),
    Forget(String),
    Auto,
    DefaultConflict(Conflict),
    Dismiss,
    Refresh,
    Reorder(usize),
    RemoveQueued(usize),
    RunQueue,
}

pub enum Local {
    Disk(PathBuf, Result<String, String>),
    Refreshed {
        adapters: Vec<Adapter>,
        free: Option<u64>,
    },
    Scan(u64, Result<review::Selection, String>),
    Message(String),
}

pub const SIDEBAR_EXPANDED_WIDTH: f32 = 216.;
pub const SIDEBAR_COLLAPSED_WIDTH: f32 = 56.;
/// The navigation pane auto-collapses below this viewport width (DESIGN.md).
pub const SIDEBAR_AUTO_COLLAPSE_WIDTH: f32 = 920.;

pub struct Desktop {
    pub shell: shell::Shell,
    pub prefs: Prefs,
    pub page: Page,
    /// Synthetic connection state for the headless renderer only.
    pub preview: crate::scenes::Preview,
    pub settings_category: SettingsCategory,
    pub open_menu: Option<MenuId>,
    pub search: TextEdit,
    pub history_search: TextEdit,
    pub manual: TextEdit,
    pub device: TextEdit,
    pub port: TextEdit,
    pub network_details: bool,
    pub sidebar_collapsed: bool,
    pub setup_speed: bool,
    pub edits: Option<Instant>,
    pub confirm_discard: bool,
    /// Set by the tray Quit item: the next close request proceeds instead of
    /// hiding to the tray.
    pub quit_requested: bool,
    pub link: LinkState,
    pub direct: DirectPicker,
    pub adapters: Vec<Adapter>,
    pub message: String,
    pub connection_help: Option<LinkKind>,
    pub staged: StagedSelection,
    pub transfers: TransferManager,
    local: mpsc::Receiver<Local>,
    pub(super) tx: mpsc::Sender<Local>,
    last_refresh: Instant,
    refresh_in_flight: bool,
    pub free: Option<u64>,
    pub speed_tab: SpeedTab,
    pub history_filter: HistoryFilter,
    pub disk: DiskBench,
    /// Transient copied-confirmation state for the local address copy button.
    pub copy_addr: rune_kit::CopyButtonState,
    /// Sequence guard for the async launch-at-sign-in update.
    pub login_seq: u64,
    /// Last laid-out window size, kept by the root element's `on_layout`.
    pub last_size: (f32, f32),
    /// Set at startup so background work (login item) can post updates.
    pub app_handle: Option<rune::AppHandle<Desktop>>,
}

impl Desktop {
    pub fn new(prefs: Prefs, cli_paths: Vec<PathBuf>) -> Self {
        let (tx, local) = mpsc::channel();
        let mut prefs = prefs;
        let pending = std::mem::take(&mut prefs.pending);
        let device = TextEdit::new(prefs.name.clone());
        let port = TextEdit::new(prefs.port.to_string());
        let last_size = (prefs.width, prefs.height);
        let mut this = Self {
            shell: shell::Shell::new(),
            prefs,
            page: Page::Home,
            preview: Default::default(),
            settings_category: SettingsCategory::General,
            open_menu: None,
            search: TextEdit::new(""),
            history_search: TextEdit::new(""),
            manual: TextEdit::new(""),
            device,
            port,
            network_details: false,
            sidebar_collapsed: false,
            setup_speed: false,
            edits: None,
            confirm_discard: false,
            quit_requested: false,
            link: LinkState::default(),
            direct: DirectPicker::default(),
            adapters: Vec::new(),
            message: String::new(),
            connection_help: None,
            staged: StagedSelection::new(cli_paths),
            transfers: TransferManager::new(pending),
            local,
            tx,
            last_refresh: Instant::now(),
            refresh_in_flight: false,
            free: None,
            speed_tab: SpeedTab::Network,
            history_filter: HistoryFilter::All,
            disk: DiskBench::Idle,
            copy_addr: rune_kit::CopyButtonState::new(),
            login_seq: 0,
            last_size,
            app_handle: None,
        };
        this.refresh();
        this.rescan();
        this
    }

    /// Whether the sidebar should be shown expanded at this viewport width:
    /// manually expanded and at or above the auto-collapse breakpoint.
    pub fn sidebar_expanded_for_width(&self, viewport_width: f32) -> bool {
        !self.sidebar_collapsed && viewport_width >= SIDEBAR_AUTO_COLLAPSE_WIDTH
    }

    /// Adaptive sleep cadence for the background poll loop: 83 ms during live transfers,
    /// discovery, pairing, or edits; 250 ms while passively listening; 500 ms when idle.
    pub fn poll_cadence(&self) -> Duration {
        let interactive = self.transfers.has_active()
            || self.direct.is_busy()
            || self.disk.is_running()
            || self.edits.is_some()
            || self.copy_addr.is_copied()
            || matches!(self.staged.state, crate::review::ScanState::Scanning(_))
            || self.link.running().is_some_and(|a| {
                !a.ready
                    || a.pair_attempt.is_some()
                    || !a.pairing.is_empty()
                    || !a.offers.is_empty()
                    || self.page == Page::Devices
            });
        if interactive {
            Duration::from_millis(83)
        } else if self.link.is_running() {
            Duration::from_millis(250)
        } else {
            Duration::from_millis(500)
        }
    }

    pub fn home(&self) -> Page {
        if !self.link.peers().is_empty() {
            Page::Ready
        } else if self.link.is_running() {
            Page::Devices
        } else {
            Page::Home
        }
    }

    pub fn navigate(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
        }
    }

    /// Validate and save Device name / Server port. Returns `true` if either changed.
    pub fn apply_field_edits(&mut self) -> bool {
        let name = self.device.text.trim().to_owned();
        let port = self.port.text.trim().parse::<u16>().unwrap_or(0);
        if name.is_empty() || name.len() > 64 || name.chars().any(char::is_control) || port < 1024
        {
            self.message = "Enter a short device name and a port from 1024 to 65535.".into();
            return false;
        }
        if name != self.prefs.name || port != self.prefs.port {
            self.prefs.name = name;
            self.prefs.port = port;
            self.link.clear_backoff();
            self.message.clear();
            self.save();
            return true;
        }
        false
    }

    pub fn save(&mut self) {
        self.prefs.pending = self.transfers.pending_for_save();
        if let Err(e) = self.prefs.save() {
            self.message = format!("Could not save preferences. {e}")
        }
    }

    pub(super) fn persist_window_and_prefs(&mut self, size: (f32, f32)) {
        self.prefs.width = size.0;
        self.prefs.height = size.1;
        self.save();
    }

    pub fn refresh(&mut self) {
        if self.refresh_in_flight {
            return;
        }
        self.last_refresh = Instant::now();
        self.refresh_in_flight = true;
        let tx = self.tx.clone();
        let dir = self.prefs.dir.clone();
        std::thread::spawn(move || {
            let adapters = adapters::list().unwrap_or_default();
            let free = dir.ancestors().find_map(|p| fs2::available_space(p).ok());
            let _ = tx.send(Local::Refreshed { adapters, free });
        });
    }

    pub fn rescan(&mut self) {
        let Some((scan, paths)) = self.staged.begin_scan() else {
            return;
        };
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Local::Scan(
                scan,
                transfer::scan(&paths)
                    .map(|b| review::Selection::from(b.manifest))
                    .map_err(|e| e.to_string()),
            ));
        });
    }

    pub fn add_paths(&mut self, paths: Vec<PathBuf>) {
        self.staged.append_unique(paths);
        self.rescan();
        if !self.link.peers().is_empty() {
            self.page = Page::Send;
        }
    }

    pub(super) fn update_taskbar_progress(&self) {
        let (done, total, paused) = self.transfers.taskbar_progress();
        self.shell.progress(done, total, paused);
    }

    pub(super) fn append_records(&mut self, records: Vec<Record>) {
        if records.is_empty() {
            return;
        }
        for record in records {
            self.prefs.history.insert(0, record);
        }
        self.prefs.history.truncate(200);
        self.update_taskbar_progress();
        self.save();
    }

    pub(super) fn tear_down_server(
        &mut self,
        preferred_wired: Option<String>,
        backoff: Option<Duration>,
        requeue_sends: bool,
    ) {
        if requeue_sends {
            self.transfers.requeue_active_sends();
        }
        self.transfers.cancel_all();
        let link_name = self
            .link
            .active_adapter()
            .map(|a| a.name.clone())
            .unwrap_or_default();
        self.link.go_offline(preferred_wired, backoff);
        let interrupted = self.transfers.interrupt_active(&link_name);
        self.append_records(interrupted);
    }

    pub(super) fn escape_connected_page(&mut self) {
        if matches!(
            self.page,
            Page::Devices | Page::Ready | Page::Send | Page::Receive
        ) {
            self.page = Page::Home;
        }
    }

    pub fn start_server(
        &mut self,
        adapter: Adapter,
        direct_session: Option<direct::Session>,
        navigate: bool,
    ) -> bool {
        if let Some(active) = self.link.running() {
            if active.adapter.matches_endpoint(&adapter) && direct_session.is_none() {
                if navigate {
                    self.page = self.home();
                }
                return true;
            }
            self.tear_down_server(None, None, false);
        }
        match ActiveServer::start(
            adapter,
            self.prefs.port,
            self.prefs.name.clone(),
            &storage(),
            self.prefs.trusted.keys().cloned().collect(),
            direct_session,
        ) {
            Ok((active, warning)) => {
                if let Some(msg) = warning {
                    self.message = msg;
                }
                self.network_details = false;
                self.link = LinkState::Running(Box::new(active));
                if navigate {
                    self.page = Page::Devices;
                }
                true
            }
            Err(e) => {
                self.link.go_offline(None, Some(Duration::from_secs(5)));
                if navigate || self.message.is_empty() {
                    self.message = e.to_string();
                }
                false
            }
        }
    }

    pub fn restart_server_in_place(&mut self) {
        let Some(active) = self.link.running_mut() else {
            self.ensure_auto_server();
            return;
        };
        if self.transfers.has_active_or_queued() {
            active.pending_restart = true;
            self.message =
                "Saved. Network settings will apply once active transfers finish.".into();
            return;
        }
        let adapter = active.adapter.clone();
        // Move the Wi-Fi Direct session guard out before dropping the old server,
        // and only keep it alive if the new server starts cleanly.
        let session = active._direct_session.take();
        self.tear_down_server(None, None, false);
        self.start_server(adapter, session, false);
    }

    pub fn ensure_auto_server(&mut self) {
        if cfg!(test) || self.direct.is_open() || !self.link.can_auto_start() {
            return;
        }
        let Some(adapter) = self.link.pick_auto_adapter(&self.adapters) else {
            return;
        };
        if self.start_server(adapter, None, false) && self.message.starts_with("Connection lost.")
        {
            self.message.clear();
        }
    }

    pub fn poll(&mut self) -> bool {
        let mut dirty = false;
        if let Some(ev) = self.direct.poll() {
            dirty = true;
            match ev {
                DirectEvent::DevicesUpdated => {}
                DirectEvent::Connected(adapter, session) => {
                    if self.link.is_running() && self.transfers.has_active_or_queued() {
                        self.message =
                            "Finish or cancel the active transfer before switching to Wi-Fi Direct."
                                .into();
                        drop(session);
                    } else {
                        self.start_server(adapter, Some(session), true);
                    }
                }
                DirectEvent::Failed(err) => {
                    self.message = format!("Wi-Fi Direct failed. {err:#}");
                }
            }
        }
        while let Ok(event) = self.local.try_recv() {
            dirty = true;
            match event {
                Local::Refreshed { adapters, free } => {
                    self.refresh_in_flight = false;
                    self.free = free;
                    self.on_adapters(adapters);
                }
                Local::Disk(dir, result) => {
                    if matches!(&self.disk, DiskBench::Running { dir: d } if *d == dir) {
                        self.disk = DiskBench::Finished(result);
                    }
                }
                Local::Scan(id, res) => self.staged.apply_scan(id, res),
                Local::Message(msg) => self.message = msg,
            }
        }
        let interval = if self.page == Page::Home { 2 } else { 5 };
        if self.last_refresh.elapsed().as_secs() >= interval {
            self.refresh();
        }
        if !self.link.is_running() && !self.adapters.is_empty() {
            self.ensure_auto_server();
        }
        let events: Vec<Event> = self
            .link
            .running()
            .map(|s| s.server.events.try_iter().collect())
            .unwrap_or_default();
        for ev in events {
            dirty = true;
            self.event(ev);
        }
        if let Some(active) = self.link.running_mut() {
            dirty |= active.tick();
        }
        dirty
    }

    fn on_adapters(&mut self, adapters: Vec<Adapter>) {
        let changed = adapters != self.adapters;
        let mut dropped_active = false;
        if let Some(active) = self.link.running()
            && !adapters.iter().any(|n| n.ip == active.adapter.ip)
        {
            dropped_active = true;
            let wired = (!active.adapter.is_wifi()).then(|| active.adapter.name.clone());
            self.tear_down_server(wired, None, true);
            self.escape_connected_page();
        }
        self.adapters = adapters;
        if changed {
            self.link.clear_backoff();
        }
        if !self.link.is_running() {
            self.ensure_auto_server();
            if dropped_active && !self.link.is_running() {
                self.message =
                    "Connection lost. Reconnect a network to resume automatically.".into();
            }
        }
    }
}
