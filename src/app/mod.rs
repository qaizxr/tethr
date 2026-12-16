mod actions;
mod events;

use crate::{
    direct::{self, DirectEvent, DirectPicker},
    link::{ActiveServer, LinkState},
    prefs::{HistoryFilter, MenuId, Prefs, Record, SpeedTab, storage},
    review::{self, StagedSelection},
    shell::{self, Integration},
    transfers::{DiskBench, TransferManager},
};
use gpui::{Context, Entity, Window, prelude::*};
use gpui_kit::component::input::{InputEvent, InputState};
use std::{
    net::SocketAddrV4,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tethr::{
    adapters::{self, Adapter, LinkKind},
    transfer::{self, Conflict},
};

const INVALID_FIELD_MSG: &str = "Enter a laptop name and a port from 1024 to 65535.";

fn free_space(dir: &Path) -> Option<u64> {
    dir.ancestors().find_map(|p| fs2::available_space(p).ok())
}

fn adapters_structurally_equal(a: &[Adapter], b: &[Adapter]) -> bool {
    a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.matches_endpoint(y))
}

pub(super) struct DialogGuard(Arc<AtomicBool>);

impl Drop for DialogGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Wifi,
    Ethernet,
    Usb,
    Transfers,
    History,
    Speed,
    Inbox,
    Settings,
}

impl Page {
    pub fn for_kind(kind: LinkKind) -> Self {
        match kind {
            LinkKind::Wifi => Self::Wifi,
            LinkKind::Ethernet => Self::Ethernet,
            LinkKind::Usb => Self::Usb,
        }
    }

    pub fn kind(self) -> Option<LinkKind> {
        match self {
            Self::Wifi => Some(LinkKind::Wifi),
            Self::Ethernet => Some(LinkKind::Ethernet),
            Self::Usb => Some(LinkKind::Usb),
            _ => None,
        }
    }

    pub fn is_connection(self) -> bool {
        self.kind().is_some()
    }
}

#[derive(Clone)]
pub enum Action {
    DirectSearch,
    DirectConnect(String),
    WifiSettings,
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
    Start(Adapter),
    CheckConnection(LinkKind),
    ToggleDevices,
    ReviewStaged,
    ToggleStagedReview,
    ToggleAdvanced,
    ToggleInboxOptions,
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
    Menu(MenuId),
    ReduceMotion,
    ToggleNetwork,
    ToggleFiles(u64),
    Forget(String),
    Auto,
    DefaultConflict(Conflict),
    Dismiss,
    Reorder(usize),
    RemoveQueued(usize),
    RunQueued(usize),
}

pub enum Local {
    Paths(Vec<PathBuf>),
    Dir(PathBuf),
    Disk(u64, PathBuf, Result<String, String>),
    Refreshed {
        generation: u64,
        adapters: Result<Vec<Adapter>, String>,
        free: Option<u64>,
    },
    Scan(u64, Result<review::Selection, String>),
    Message {
        text: String,
        error: bool,
    },
}

pub const SIDEBAR_EXPANDED_WIDTH: f32 = 216.;

pub struct Desktop {
    pub page_focus: gpui::FocusHandle,
    pub shell: shell::Shell,
    pub prefs: Prefs,
    pub page: Page,
    pub rendered_route: Option<(Page, bool)>,
    pub open_menu: Option<MenuId>,
    pub content_scroll: gpui::ScrollHandle,
    pub settings_scroll: gpui::ScrollHandle,
    pub history_search: Entity<InputState>,
    pub manual: Entity<InputState>,
    pub device: Entity<InputState>,
    pub port: Entity<InputState>,
    pub browsing_devices: bool,
    pub connection_help: Option<LinkKind>,
    pub review_staged_offline: bool,
    pub network_details: bool,
    pub show_advanced: bool,
    pub inbox_options_open: bool,
    pub setup_speed: bool,
    pub edits: Option<Instant>,
    pub confirm_discard: bool,
    pub copy_addr_until: Option<Instant>,
    pub link: LinkState,
    pub direct: DirectPicker,
    pub adapters: Vec<Adapter>,
    pub message: String,
    pub message_is_error: bool,
    pub staged: StagedSelection,
    pub transfers: TransferManager,
    local: mpsc::Receiver<Local>,
    pub(super) tx: mpsc::Sender<Local>,
    last_refresh: Instant,
    refresh_in_flight: bool,
    refresh_gen: u64,
    pub(super) disk_gen: u64,
    dialog_open: Arc<AtomicBool>,
    pub free: Option<u64>,
    pub speed_tab: SpeedTab,
    pub history_filter: HistoryFilter,
    pub disk: DiskBench,
}

impl Desktop {
    pub fn new(
        mut prefs: Prefs,
        cli_paths: Vec<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if !cfg!(test) {
            shell::remove_legacy_startup();
            prefs.startup = shell::is_startup_enabled();
            prefs.explorer = crate::prefs::is_explorer_enabled();
        }
        let (tx, local) = mpsc::channel();
        let make_field = |text: &str, placeholder: &str, w: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder(placeholder.to_owned())
                    .default_value(text.to_owned())
            })
        };
        let manual = make_field("", "192.168.1.24", w, cx);
        let device = make_field(&prefs.name, "Laptop name", w, cx);
        let port = make_field(&prefs.port.to_string(), "47321", w, cx);
        let history_search = make_field("", "Search history", w, cx);

        for f in [&device, &port] {
            cx.subscribe(f, |this, _, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    this.edits = Some(Instant::now());
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.edits = None;
                    if this.apply_field_edits(cx) {
                        this.restart_server_in_place();
                    }
                    cx.notify();
                }
                _ => {}
            })
            .detach();
        }
        cx.subscribe_in(&manual, w, |this, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.act(Action::Manual, w, cx);
            }
        })
        .detach();
        cx.subscribe(&history_search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            loop {
                let cadence = this
                    .read_with(cx, |this, _| this.poll_cadence())
                    .unwrap_or(Duration::from_millis(83));
                cx.background_executor().timer(cadence).await;
                if this
                    .update(cx, |this, cx| {
                        let mut dirty = false;
                        if this
                            .edits
                            .is_some_and(|time| time.elapsed() >= Duration::from_millis(600))
                        {
                            this.edits = None;
                            if this.apply_field_edits(cx) {
                                this.restart_server_in_place();
                            }
                            dirty = true;
                        }
                        if this
                            .copy_addr_until
                            .is_some_and(|until| Instant::now() >= until)
                        {
                            this.copy_addr_until = None;
                            dirty = true;
                        }
                        dirty |= this.poll();
                        if dirty {
                            cx.notify();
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
                    this.persist_window_and_prefs(w);
                    true
                }
            })
            .unwrap_or(true)
        });

        let pending = std::mem::take(&mut prefs.pending);
        let mut this = Self {
            page_focus: cx.focus_handle(),
            shell: shell::Shell::new(w),
            prefs,
            page: Page::Wifi,
            rendered_route: None,
            open_menu: None,
            content_scroll: gpui::ScrollHandle::new(),
            settings_scroll: gpui::ScrollHandle::new(),
            history_search,
            manual,
            device,
            port,
            browsing_devices: false,
            connection_help: None,
            review_staged_offline: false,
            network_details: false,
            show_advanced: false,
            inbox_options_open: false,
            setup_speed: false,
            edits: None,
            confirm_discard: false,
            copy_addr_until: None,
            link: LinkState::default(),
            direct: DirectPicker::default(),
            adapters: Vec::new(),
            message: String::new(),
            message_is_error: false,
            staged: StagedSelection::new(cli_paths),
            transfers: TransferManager::new(pending),
            local,
            tx,
            last_refresh: Instant::now(),
            refresh_in_flight: false,
            refresh_gen: 0,
            disk_gen: 0,
            dialog_open: Arc::new(AtomicBool::new(false)),
            free: None,
            speed_tab: SpeedTab::Network,
            history_filter: HistoryFilter::All,
            disk: DiskBench::Idle,
        };
        this.refresh();
        this.rescan();
        this
    }

    pub fn set_info(&mut self, msg: impl Into<String>) {
        self.message = msg.into();
        self.message_is_error = false;
    }

    pub fn set_error(&mut self, msg: impl Into<String>) {
        self.message = msg.into();
        self.message_is_error = true;
    }

    pub fn clear_message(&mut self) {
        self.message.clear();
        self.message_is_error = false;
    }

    pub fn has_blocking_modal(&self) -> bool {
        self.link.has_modal() || self.direct.is_open() || self.confirm_discard
    }

    pub(super) fn try_open_dialog(&self) -> Option<DialogGuard> {
        if self
            .dialog_open
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            Some(DialogGuard(self.dialog_open.clone()))
        } else {
            None
        }
    }

    pub fn is_address_copied(&self) -> bool {
        self.copy_addr_until
            .is_some_and(|until| Instant::now() < until)
    }

    /// Adaptive sleep cadence for the background poll loop.
    pub fn poll_cadence(&self) -> Duration {
        let interactive = self.transfers.has_active()
            || self.direct.is_busy()
            || self.disk.is_running()
            || self.edits.is_some()
            || self.is_address_copied()
            || matches!(self.staged.state, crate::review::ScanState::Scanning(_))
            || self.link.running().is_some_and(|a| {
                !a.ready
                    || a.pair_attempt.is_some()
                    || !a.pairing.is_empty()
                    || !a.offers.is_empty()
                    || (self.page.is_connection() && (a.peers.is_empty() || self.browsing_devices))
            });
        if interactive {
            Duration::from_millis(83)
        } else if self.link.is_running() {
            Duration::from_millis(250)
        } else {
            Duration::from_millis(500)
        }
    }

    /// If currently on Wi-Fi while a faster wired (Ethernet or USB) link is
    /// available, returns that wired adapter so the Wi-Fi screen can offer a one-click switch.
    pub fn faster_wired_adapter(&self) -> Option<&Adapter> {
        let active = self.link.active_adapter()?;
        if !active.is_wifi() {
            return None;
        }
        LinkKind::Ethernet
            .adapter(&self.adapters)
            .or_else(|| LinkKind::Usb.adapter(&self.adapters))
    }

    /// Page for the adapter the server is currently using, or Wi-Fi when offline.
    pub fn active_connection_page(&self) -> Page {
        self.link
            .active_adapter()
            .map_or(Page::Wifi, |a| Page::for_kind(a.kind))
    }

    /// Page to land on when sending: the active connection if one is running,
    /// otherwise the best available adapter (Ethernet, then Thunderbolt, then Wi-Fi).
    pub fn recommended_connection_page(&self) -> Page {
        if self.link.active_adapter().is_some() {
            return self.active_connection_page();
        }
        LinkKind::best(&self.adapters).map_or(Page::Wifi, |a| Page::for_kind(a.kind))
    }

    pub fn format_local_address(&self) -> Option<String> {
        let active = self.link.running()?;
        if active.port == Prefs::default().port {
            Some(active.adapter.ip.to_string())
        } else {
            Some(format!("{}:{}", active.adapter.ip, active.port))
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
    pub fn apply_field_edits(&mut self, cx: &Context<Self>) -> bool {
        let name = self.device.read(cx).value().trim().to_owned();
        let port = self
            .port
            .read(cx)
            .value()
            .trim()
            .parse::<u16>()
            .unwrap_or(0);
        if !crate::prefs::is_valid_device_name(&name) || port < 1024 {
            self.set_error(INVALID_FIELD_MSG);
            return false;
        }
        if self.message == INVALID_FIELD_MSG {
            self.clear_message();
        }
        if name != self.prefs.name || port != self.prefs.port {
            self.prefs.name = name;
            self.prefs.port = port;
            self.link.clear_backoff();
            self.clear_message();
            self.save();
            return true;
        }
        false
    }

    pub fn save(&mut self) {
        self.prefs.pending = self.transfers.pending_for_save();
        if let Err(e) = self.prefs.save() {
            self.set_error(format!("Could not save preferences. {e}"));
        }
    }

    fn capture_window_size(&mut self, w: &Window) {
        if w.is_maximized() {
            return;
        }
        let sz = w.viewport_size();
        let width: f32 = sz.width.into();
        let height: f32 = sz.height.into();
        if width.is_finite() && height.is_finite() && width >= 200. && height >= 200. {
            self.prefs.width = width;
            self.prefs.height = height;
        }
    }

    pub(super) fn persist_window_and_prefs(&mut self, w: &Window) {
        self.capture_window_size(w);
        self.save();
    }

    pub fn refresh(&mut self) {
        if self.refresh_in_flight {
            return;
        }
        self.last_refresh = Instant::now();
        self.refresh_in_flight = true;
        self.refresh_gen = self.refresh_gen.wrapping_add(1);
        let generation = self.refresh_gen;
        let tx = self.tx.clone();
        let dir = self.prefs.dir.clone();
        std::thread::spawn(move || {
            let adapters = adapters::list().map_err(|e| e.to_string());
            let free = free_space(&dir);
            let _ = tx.send(Local::Refreshed {
                generation,
                adapters,
                free,
            });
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
        if paths.is_empty() {
            return;
        }
        let added = self.staged.append_unique(paths);
        if added > 0 {
            self.rescan();
        }
        if !self.link.peers().is_empty() && !self.staged.is_empty() {
            self.browsing_devices = false;
            self.page = self.active_connection_page();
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
        self.browsing_devices = false;
        if self.page == Page::Inbox {
            self.page = self.active_connection_page();
        }
    }

    pub fn start_server(
        &mut self,
        adapter: Adapter,
        direct_session: Option<direct::Session>,
        navigate: bool,
    ) -> bool {
        let target = Page::for_kind(adapter.kind);
        if let Some(active) = self.link.running() {
            if active.adapter.matches_endpoint(&adapter)
                && active.port == self.prefs.port
                && active.name == self.prefs.name
                && direct_session.is_none()
            {
                if navigate {
                    self.connection_help = None;
                    self.page = target;
                }
                return true;
            }
            self.tear_down_server(None, None, false);
        }
        // Invalidate any in-flight adapter enumeration snapshot so a stale
        // pre-Wi-Fi-Direct refresh cannot tear down the newly started server.
        self.refresh_gen = self.refresh_gen.wrapping_add(1);
        self.refresh_in_flight = false;
        self.last_refresh = Instant::now();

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
                    self.set_info(msg);
                }
                self.network_details = false;
                self.connection_help = None;
                self.browsing_devices = false;
                self.link = LinkState::Running(Box::new(active));
                if navigate {
                    self.page = target;
                }
                true
            }
            Err(e) => {
                self.link.go_offline(None, Some(Duration::from_secs(5)));
                if navigate || self.message.is_empty() {
                    self.set_error(e.to_string());
                }
                false
            }
        }
    }

    pub fn restart_server_in_place(&mut self) {
        let has_interaction = self.link.has_pending_interaction();
        let Some(active) = self.link.running_mut() else {
            self.ensure_auto_server();
            return;
        };
        if self.transfers.has_active_or_queued() || has_interaction {
            active.pending_restart = true;
            self.set_info(if self.transfers.has_active_or_queued() {
                "Saved. Network settings will apply once active transfers finish."
            } else {
                "Saved. Network settings will apply once the current prompt is closed."
            });
            return;
        }
        let adapter = active.adapter.clone();
        let session = active._direct_session.take();
        self.tear_down_server(None, None, false);
        if !self.start_server(adapter, session, false) {
            self.escape_connected_page();
        } else if self.page == Page::Inbox {
            self.page = self.active_connection_page();
        }
    }

    pub(super) fn maybe_flush_pending_restart(&mut self) {
        let ready = self.link.running().is_some_and(|s| s.pending_restart)
            && !self.transfers.has_active_or_queued()
            && !self.link.has_pending_interaction();
        if ready {
            self.restart_server_in_place();
        }
    }

    pub fn ensure_auto_server(&mut self) {
        if cfg!(test) || self.direct.is_open() || !self.link.can_auto_start() {
            return;
        }
        let Some(adapter) = self.link.pick_auto_adapter(&self.adapters) else {
            return;
        };
        let target = Page::for_kind(adapter.kind);
        if self.start_server(adapter, None, false) {
            // Auto-start picks the best wired link; if the user is sitting on a
            // connection screen, move them to the one that just became active.
            if self.page.is_connection() {
                self.page = target;
            }
            if self.message.starts_with("Connection lost.") {
                self.clear_message();
            }
        }
    }

    /// Start searching over Wi-Fi when the Wi-Fi screen is shown. Opening
    /// the screen is the manual choice Wi-Fi always required (background
    /// auto-start still never picks Wi-Fi); the poll-driven path also
    /// covers the app launching straight onto the Wi-Fi screen.
    /// `user_initiated` (sidebar navigation) clears any backoff; the
    /// background path respects it.
    pub fn ensure_wifi_searching(&mut self, user_initiated: bool) -> bool {
        if self.direct.is_open() || self.link.running().is_some() {
            return false;
        }
        if !user_initiated && (cfg!(test) || !self.link.can_auto_start()) {
            return false;
        }
        let Some(adapter) = LinkKind::Wifi.adapter(&self.adapters).cloned() else {
            return false;
        };
        if user_initiated {
            self.link.clear_backoff();
        }
        self.start_server(adapter, None, false)
    }

    pub fn poll(&mut self) -> bool {
        let mut dirty = false;
        if self.page == Page::Wifi && self.ensure_wifi_searching(false) {
            dirty = true;
        }
        let forwarded = self.shell.take_incoming_paths();
        if !forwarded.is_empty() {
            self.add_paths(forwarded);
            dirty = true;
        }
        if let Some(ev) = self.direct.poll() {
            dirty = true;
            match ev {
                DirectEvent::DevicesUpdated => {}
                DirectEvent::Connected(adapter, session) => {
                    if self.link.is_running() && self.transfers.has_active_or_queued() {
                        self.set_error(
                            "Finish or cancel the active transfer before switching to Wi-Fi Direct.",
                        );
                        drop(session);
                    } else {
                        self.start_server(adapter, Some(session), true);
                    }
                }
                DirectEvent::Failed(err) => {
                    self.set_error(format!("Wi-Fi Direct failed. {err:#}"));
                }
            }
        }
        while let Ok(event) = self.local.try_recv() {
            dirty = true;
            match event {
                Local::Paths(paths) => self.add_paths(paths),
                Local::Dir(dir) => {
                    self.disk_gen = self.disk_gen.wrapping_add(1);
                    self.disk = DiskBench::Idle;
                    self.prefs.dir = dir;
                    self.free = free_space(&self.prefs.dir);
                    if let Some(active) = self.link.running_mut() {
                        for offer in &mut active.offers {
                            offer.compared = None;
                            offer.compared_dir = None;
                            offer.review_page = 0;
                            offer.overrides.clear();
                        }
                    }
                    self.save();
                    self.refresh_gen = self.refresh_gen.wrapping_add(1);
                    self.refresh_in_flight = false;
                    self.refresh();
                }
                Local::Refreshed {
                    generation,
                    adapters,
                    free,
                } => {
                    if generation != self.refresh_gen {
                        continue;
                    }
                    self.refresh_in_flight = false;
                    self.free = free;
                    if let Ok(adapters) = adapters {
                        self.on_adapters(adapters);
                    }
                }
                Local::Disk(id, dir, result) => {
                    if matches!(&self.disk, DiskBench::Running { id: cur, dir: d } if *cur == id && *d == dir)
                    {
                        self.disk = DiskBench::Finished(result);
                    }
                }
                Local::Scan(id, res) => self.staged.apply_scan(id, res),
                Local::Message { text, error } => {
                    if error {
                        self.set_error(text);
                    } else {
                        self.set_info(text);
                    }
                }
            }
        }
        let interval = if self.page.is_connection() { 2 } else { 5 };
        if self.last_refresh.elapsed().as_secs() >= interval {
            self.refresh();
        }
        if !self.link.is_running() && !self.adapters.is_empty() {
            self.ensure_auto_server();
        }
        if let Some(gen_id) = self.link.running().map(|s| s.generation) {
            while let Some(ev) = self
                .link
                .running()
                .filter(|s| s.generation == gen_id)
                .and_then(|s| s.server.events.try_recv().ok())
            {
                dirty = true;
                self.event(ev);
                if self.link.running().map(|s| s.generation) != Some(gen_id) {
                    break;
                }
            }
        }
        if let Some(active) = self.link.running_mut() {
            dirty |= active.tick();
        }
        self.maybe_flush_pending_restart();
        dirty
    }

    fn on_adapters(&mut self, adapters: Vec<Adapter>) {
        let changed = !adapters_structurally_equal(&adapters, &self.adapters);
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
                self.set_error("Connection lost. Reconnect a network to resume automatically.");
            }
        }
    }
}
