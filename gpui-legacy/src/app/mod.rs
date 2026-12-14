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
use gpui::{Context, Entity, Window, prelude::*};
use tethr::{
    adapters::{self, Adapter, LinkKind},
    components::{InputAppearance, TextInput},
    network::Event,
    transfer::{self, Conflict},
};
use std::{
    cell::Cell,
    net::SocketAddrV4,
    path::PathBuf,
    rc::Rc,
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
    Override(usize),
    Background,
    Integration(Integration),
    Export,
    Page(Page),
    Back,
    Start(Adapter),
    SettingsCategory(SettingsCategory),
    CheckConnection(LinkKind),
    SetupSpeed,
    CopyAddress,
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
    Paths(Vec<PathBuf>),
    Dir(PathBuf),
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
    pub page_focus: gpui::FocusHandle,
    pub shell: shell::Shell,
    pub prefs: Prefs,
    pub page: Page,
    pub rendered_route: Option<(Page, bool)>,
    pub settings_category: SettingsCategory,
    pub open_menu: Option<MenuId>,
    pub content_scroll: gpui::ScrollHandle,
    pub settings_scroll: gpui::ScrollHandle,
    pub search: Entity<TextInput>,
    pub history_search: Entity<TextInput>,
    pub manual: Entity<TextInput>,
    pub device: Entity<TextInput>,
    pub port: Entity<TextInput>,
    pub network_details: bool,
    pub sidebar_collapsed: bool,
    /// Last laid-out rail width in px (0 until first render). Written by the
    /// sidebar spring animator so labels can follow the animated width.
    pub sidebar_width: Rc<Cell<f32>>,
    pub setup_speed: bool,
    pub edits: Option<Instant>,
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
}

impl Desktop {
    pub fn new(
        prefs: Prefs,
        cli_paths: Vec<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (tx, local) = mpsc::channel();
        let make_field = |text: &str, placeholder: &str, w: &mut Window, cx: &mut Context<Self>| {
            let e = cx.new(|cx| TextInput::new(placeholder, InputAppearance::Desktop, cx));
            if !text.is_empty() {
                e.update(cx, |input, cx| input.set_content(text.to_owned(), w, cx));
            }
            e
        };
        let manual = make_field("", "192.168.1.24", w, cx);
        let device = make_field(&prefs.name, "Device name", w, cx);
        let port = make_field(&prefs.port.to_string(), "47321", w, cx);
        let search = make_field("", "Search settings", w, cx);
        let history_search = make_field("", "Search history", w, cx);
        for f in [&device, &port] {
            cx.observe(f, |this, _, cx| {
                this.edits = Some(Instant::now());
                cx.notify()
            })
            .detach();
        }
        for f in [&search, &history_search] {
            cx.observe(f, |_, _, cx| cx.notify()).detach();
        }
        cx.spawn(async move |this, cx| {
            loop {
                // ~12 FPS cadence (83 ms) for debounced field edits and poll().
                cx.background_executor()
                    .timer(Duration::from_millis(83))
                    .await;
                if this
                    .update(cx, |this, cx| {
                        if this
                            .edits
                            .is_some_and(|time| time.elapsed() >= Duration::from_millis(600))
                        {
                            this.edits = None;
                            if this.apply_field_edits(cx) {
                                this.restart_server_in_place();
                            }
                            cx.notify();
                        }
                        if this.poll() {
                            cx.notify()
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |w, cx| {
            weak.update(cx, |this, cx| {
                let quitting = this.shell.take_quit_requested();
                if !quitting && (this.transfers.has_active() || this.prefs.background) {
                    this.shell.hide(w);
                    false
                } else {
                    if this.edits.take().is_some() {
                        this.apply_field_edits(cx);
                    }
                    let sz = w.viewport_size();
                    this.prefs.width = sz.width.into();
                    this.prefs.height = sz.height.into();
                    this.save();
                    true
                }
            })
            .unwrap_or(true)
        });
        let mut prefs = prefs;
        let pending = std::mem::take(&mut prefs.pending);
        let mut this = Self {
            page_focus: cx.focus_handle(),
            shell: shell::Shell::new(w),
            prefs,
            page: Page::Home,
            rendered_route: None,
            settings_category: SettingsCategory::General,
            open_menu: None,
            content_scroll: gpui::ScrollHandle::new(),
            settings_scroll: gpui::ScrollHandle::new(),
            search,
            history_search,
            manual,
            device,
            port,
            network_details: false,
            sidebar_collapsed: false,
            sidebar_width: Rc::new(Cell::new(0.)),
            setup_speed: false,
            edits: None,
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

    pub fn home(&self) -> Page {
        if !self.link.peers().is_empty() {
            Page::Ready
        } else if self.link.is_running() {
            Page::Devices
        } else {
            Page::Home
        }
    }

    pub fn navigate(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            self.content_scroll.set_offset(Default::default());
            w.focus(&self.page_focus, cx);
        }
    }

    /// Validate and save Device name / Server port. Returns `true` if either changed.
    pub fn apply_field_edits(&mut self, cx: &mut Context<Self>) -> bool {
        let name = self.device.read(cx).text().trim().to_owned();
        let port = self.port.read(cx).text().trim().parse::<u16>().unwrap_or(0);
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

    pub(super) fn persist_window_and_prefs(&mut self, w: &Window) {
        let sz = w.viewport_size();
        self.prefs.width = sz.width.into();
        self.prefs.height = sz.height.into();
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
        let incoming = self.shell.take_incoming_paths();
        if !incoming.is_empty() {
            self.add_paths(incoming);
            dirty = true;
        }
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
                Local::Paths(paths) => self.add_paths(paths),
                Local::Dir(dir) => {
                    self.disk = DiskBench::Idle;
                    self.prefs.dir = dir;
                    if let Some(offer) = self.link.running_mut().and_then(|s| s.offers.front_mut())
                    {
                        offer.compared = None;
                        offer.overrides.clear();
                    }
                    self.save();
                    self.refresh();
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
