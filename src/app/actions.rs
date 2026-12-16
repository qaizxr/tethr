use super::{Action, Desktop, Local, Page};
use crate::{
    link::OfferChannel,
    prefs::{HistoryFilter, JobKind, MenuId},
    shell::{self, Integration},
    transfers::{DiskBench, Job, QueuedSend, disk_test},
};
use gpui::{ClipboardItem, Context, Focusable, Window};
use std::{
    fs,
    net::{Ipv4Addr, SocketAddrV4},
    time::{Duration, Instant},
};
use tethr::transfer;

impl Desktop {
    pub fn act(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        let keep_message = matches!(
            action,
            Action::Menu(_)
                | Action::ToggleFiles(_)
                | Action::ToggleNetwork
                | Action::ToggleDevices
                | Action::ToggleStagedReview
                | Action::ToggleAdvanced
                | Action::ToggleInboxOptions
                | Action::SpeedTab(_)
                | Action::HistoryFilter(_)
                | Action::SetUnits(_)
                | Action::ReduceMotion
                | Action::CopyAddress
                | Action::ReviewPage(_)
                | Action::Page(_)
        );
        if !keep_message {
            self.clear_message();
        }
        if !matches!(
            action,
            Action::Menu(_) | Action::ToggleFiles(_) | Action::CheckConnection(_)
        ) {
            self.connection_help = None;
        }
        let previous_menu = self.open_menu.take();
        let mut persist = false;

        match action {
            Action::DirectSearch => self.direct.search(),
            Action::WifiSettings => shell::open_url(shell::WIFI_DIRECT_SETTINGS_URI),
            Action::DirectConnect(id) => self.direct.connect(id),
            Action::CancelDirect => {
                self.direct.close();
                w.focus(&self.page_focus, cx);
                self.ensure_auto_server();
            }
            Action::Menu(menu) => {
                if previous_menu != Some(menu) {
                    self.open_menu = Some(menu);
                }
                cx.notify();
                return;
            }
            Action::ToggleNetwork => {
                self.network_details = !self.network_details;
                if self.network_details {
                    w.focus(&self.manual.read(cx).focus_handle(cx), cx);
                }
            }
            Action::ToggleDevices => {
                self.browsing_devices = !self.browsing_devices;
                if !self.browsing_devices {
                    self.network_details = false;
                }
            }
            Action::CheckConnection(kind) => {
                self.refresh();
                self.connection_help = Some(kind);
            }
            Action::ReviewStaged => {
                self.review_staged_offline = true;
                self.browsing_devices = false;
                let page = self.recommended_connection_page();
                self.navigate(page, w, cx);
                self.refresh();
            }
            Action::ToggleStagedReview => {
                self.review_staged_offline = !self.review_staged_offline;
            }
            Action::ToggleAdvanced => {
                self.show_advanced = !self.show_advanced;
            }
            Action::ToggleInboxOptions => {
                self.inbox_options_open = !self.inbox_options_open;
            }
            Action::ToggleFiles(id) => {
                if let Some(job) = self.transfers.jobs.iter_mut().find(|j| j.id == id) {
                    job.expanded = !job.expanded;
                }
            }
            Action::Page(p) => {
                self.setup_speed = false;
                if self.direct.is_open() && p != Page::Wifi {
                    self.direct.close();
                    self.ensure_auto_server();
                }
                if p.is_connection() {
                    self.browsing_devices = false;
                    self.review_staged_offline = false;
                }
                self.navigate(p, w, cx);
                if p == Page::Wifi {
                    // The Wi-Fi screen searches as soon as it is opened.
                    self.ensure_wifi_searching(true);
                }
                if p == Page::Inbox || p.is_connection() {
                    self.refresh();
                }
            }
            Action::Start(expected) => {
                if self.edits.take().is_some() {
                    self.apply_field_edits(cx);
                    if self.message_is_error {
                        cx.notify();
                        return;
                    }
                }
                let Some(live) = self
                    .adapters
                    .iter()
                    .find(|a| a.matches_endpoint(&expected))
                    .cloned()
                else {
                    self.set_error("Connection changed. Choose a connection again.");
                    cx.notify();
                    return;
                };
                if let Some(active) = self.link.running()
                    && (!active.adapter.matches_endpoint(&live)
                        || active.port != self.prefs.port
                        || active.name != self.prefs.name)
                    && self.transfers.has_active_or_queued()
                {
                    self.set_error(
                        "Finish or cancel the active transfer before switching connections.",
                    );
                    cx.notify();
                    return;
                }
                self.link.clear_backoff();
                self.start_server(live, None, true);
            }
            Action::DiscardPartials => {
                if self.transfers.has_active() {
                    self.set_error("Wait for active transfers to finish first.");
                } else {
                    self.confirm_discard = true;
                }
            }
            Action::ConfirmDiscard => {
                self.confirm_discard = false;
                if self.transfers.has_active() {
                    self.set_error("Wait for active transfers to finish first.");
                    cx.notify();
                    return;
                }
                let tx = self.tx.clone();
                let dir = self.prefs.dir.clone();
                std::thread::spawn(move || {
                    let (text, error) = match transfer::discard_partials(&dir) {
                        Ok(n) => (
                            if n == 0 {
                                "No leftover files found.".into()
                            } else {
                                format!("Cleared {n} leftover files.")
                            },
                            false,
                        ),
                        Err(e) => (e.to_string(), true),
                    };
                    let _ = tx.send(Local::Message { text, error });
                });
            }
            Action::CancelDiscard => {
                self.confirm_discard = false;
                w.focus(&self.page_focus, cx);
            }
            Action::SetupSpeed => {
                self.setup_speed = true;
                self.browsing_devices = true;
                let page = self.recommended_connection_page();
                self.navigate(page, w, cx);
                self.refresh();
            }
            Action::CopyAddress => {
                if let Some(address) = self.format_local_address() {
                    cx.write_to_clipboard(ClipboardItem::new_string(address));
                    self.copy_addr_until = Some(Instant::now() + Duration::from_secs(2));
                }
            }
            Action::Connect(addr) => {
                if let Some(active) = self.link.running_mut() {
                    active.declined_peers.remove(&addr);
                    active.connect(addr);
                }
            }
            Action::Manual => {
                let Some((local_ip, local_port)) =
                    self.link.running().map(|a| (a.adapter.ip, a.port))
                else {
                    self.set_error("Connect to a network first.");
                    cx.notify();
                    return;
                };
                let raw = self.manual.read(cx).value().trim().to_owned();
                let parsed = raw
                    .parse::<SocketAddrV4>()
                    .ok()
                    .filter(|a| a.port() > 0)
                    .or_else(|| {
                        raw.parse::<Ipv4Addr>()
                            .ok()
                            .map(|ip| SocketAddrV4::new(ip, local_port))
                    });
                match parsed {
                    Some(addr)
                        if *addr.ip() == local_ip
                            || self.adapters.iter().any(|a| a.ip == *addr.ip()) =>
                    {
                        self.set_error(
                            "That’s this laptop’s own address. Enter the other laptop’s address instead.",
                        );
                    }
                    Some(addr) => {
                        if let Some(active) = self.link.running_mut() {
                            active.declined_peers.remove(&addr);
                            active.connect(addr);
                        }
                    }
                    None => {
                        self.set_error("Enter a valid address, like 192.168.1.24.");
                    }
                }
            }
            Action::Choose(i) => {
                let valid = if let Some(active) = self.link.running_mut()
                    && i < active.peers.len()
                {
                    active.selected_peer = i;
                    true
                } else {
                    false
                };
                if valid && self.page != Page::Speed {
                    self.browsing_devices = false;
                    let page = self.active_connection_page();
                    self.navigate(page, w, cx);
                }
            }
            Action::Pair(ok) => {
                if let Some(active) = self.link.running_mut()
                    && let Some(req) = active.pairing.pop_front()
                {
                    if !ok {
                        active.declined_peers.insert(req.peer.addr);
                        active.last_auto_attempted = Some(req.peer.addr);
                    }
                    let _ = req.reply.send(ok);
                }
                w.focus(&self.page_focus, cx);
                self.maybe_flush_pending_restart();
            }
            Action::ReviewPage(page) => {
                if let Some(offer) = self.link.running_mut().and_then(|s| s.offers.front_mut()) {
                    let total = offer
                        .compared
                        .as_ref()
                        .map_or(offer.manifest.items.len(), Vec::len);
                    let max_page = total.div_ceil(12).saturating_sub(1);
                    offer.review_page = page.min(max_page);
                }
            }
            Action::Override(i, policy) => {
                if let Some(o) = self.link.running_mut().and_then(|s| s.offers.front_mut())
                    && i < o.manifest.items.len()
                {
                    o.overrides.insert(i, policy);
                }
            }
            Action::CompareOffer => {
                let dir = self.prefs.dir.clone();
                if let Some(o) = self.link.running_mut().and_then(|s| s.offers.front_mut())
                    && o.begin_compare(dir)
                {
                    self.inbox_options_open = true;
                    self.set_info("Checking for matching files…");
                }
            }
            Action::Conflict(c) => {
                if let Some(o) = self.link.running_mut().and_then(|s| s.offers.front_mut()) {
                    o.policy = c;
                    o.overrides.clear();
                }
            }
            Action::Accept(ok) => {
                let dir = self.prefs.dir.clone();
                let mut waiting_for_compare = false;
                if let Some(active) = self.link.running_mut() {
                    if let Some(front) = active.offers.front()
                        && matches!(front.channel, OfferChannel::Comparing { .. })
                    {
                        if ok {
                            waiting_for_compare = true;
                        } else if let Some(o) = active.offers.pop_front() {
                            active.declined_compares.push((
                                o.peer.id,
                                o.manifest.items.len(),
                                o.manifest.total(),
                            ));
                        }
                    } else if let Some(o) = active.offers.pop_front() {
                        o.respond(ok, dir);
                    }
                }
                if waiting_for_compare {
                    self.set_info("Waiting for file check to finish…");
                } else {
                    self.inbox_options_open = false;
                    let has_more = self.link.running().is_some_and(|s| !s.offers.is_empty());
                    if !has_more && self.page == Page::Inbox {
                        let target = if ok {
                            Page::Transfers
                        } else {
                            self.active_connection_page()
                        };
                        self.navigate(target, w, cx);
                    }
                }
                self.maybe_flush_pending_restart();
            }
            Action::AddFiles | Action::AddFolder | Action::Destination => {
                let Some(guard) = self.try_open_dialog() else {
                    return;
                };
                let tx = self.tx.clone();
                let start_dir = self.prefs.dir.clone();
                std::thread::spawn(move || {
                    let _guard = guard;
                    let dlg = rfd::FileDialog::new();
                    let ev = match action {
                        Action::AddFiles => {
                            dlg.set_title("Add files").pick_files().map(Local::Paths)
                        }
                        Action::AddFolder => {
                            dlg.set_title("Add folder").pick_folders().map(Local::Paths)
                        }
                        _ => dlg
                            .set_title("Save location")
                            .set_directory(start_dir)
                            .pick_folder()
                            .map(Local::Dir),
                    };
                    if let Some(e) = ev {
                        let _ = tx.send(e);
                    }
                });
            }
            Action::RescanSelection => self.rescan(),
            Action::Remove(i) => {
                if self.staged.remove(i) {
                    self.rescan();
                }
            }
            Action::Send => {
                if let Some(peer) = self.link.current_peer().cloned() {
                    if let Some(paths) = self.staged.take_ready() {
                        self.transfers.queue.push_back(QueuedSend { peer, paths });
                        self.review_staged_offline = false;
                        self.navigate(Page::Transfers, w, cx);
                        if let Some(active) = self.link.running() {
                            self.transfers.run_queue(&active.server, &active.peers);
                        }
                        persist = true;
                    }
                } else {
                    self.set_error("Connect to a laptop first, then send your files.");
                }
            }
            Action::Reorder(i) => {
                if i > 0 && i < self.transfers.queue.len() {
                    self.transfers.queue.swap(i - 1, i);
                    persist = true;
                }
            }
            Action::RemoveQueued(i) => {
                if i < self.transfers.queue.len() && self.transfers.queue.remove(i).is_some() {
                    persist = true;
                    self.maybe_flush_pending_restart();
                }
            }
            Action::RunQueued(i) => {
                if let Some(active) = self.link.running()
                    && self
                        .transfers
                        .run_queued_at(i, &active.server, &active.peers)
                {
                    persist = true;
                }
            }
            Action::SpeedTab(tab) => self.speed_tab = tab,
            Action::HistoryFilter(filter) => self.history_filter = filter,
            Action::ClearSearch | Action::ResetHistory => {
                if matches!(action, Action::ResetHistory) {
                    self.history_filter = HistoryFilter::All;
                }
                self.history_search
                    .update(cx, |input, cx| input.set_value("", w, cx));
                w.focus(&self.history_search.read(cx).focus_handle(cx), cx);
            }
            Action::Benchmark => {
                if self
                    .transfers
                    .jobs
                    .iter()
                    .any(|j| j.kind == JobKind::SpeedTest && j.is_active())
                {
                    return;
                }
                if let Some(active) = self.link.running()
                    && let Some(peer) = active.current_peer().cloned()
                {
                    let (id, c) = active.server.test(peer.clone());
                    self.transfers
                        .jobs
                        .push(Job::new(id, peer, JobKind::SpeedTest, c));
                }
            }
            Action::Disk => {
                if !self.disk.is_running() {
                    self.disk_gen = self.disk_gen.wrapping_add(1);
                    let id = self.disk_gen;
                    let tx = self.tx.clone();
                    let dir = self.prefs.dir.clone();
                    self.disk = DiskBench::Running {
                        id,
                        dir: dir.clone(),
                    };
                    std::thread::spawn(move || {
                        let _ = tx.send(Local::Disk(
                            id,
                            dir.clone(),
                            disk_test(&dir).map_err(|e| e.to_string()),
                        ));
                    });
                }
            }
            Action::Pause(id) => {
                if let Some(j) = self
                    .transfers
                    .jobs
                    .iter()
                    .find(|j| j.id == id && j.is_active() && j.kind != JobKind::SpeedTest)
                {
                    j.control.toggle_pause();
                    self.update_taskbar_progress();
                }
            }
            Action::Cancel(id) => {
                if let Some(j) = self.transfers.jobs.iter().find(|j| j.id == id) {
                    j.control.cancel();
                }
            }
            Action::ClearHistory if previous_menu == Some(MenuId::ClearHistory) => {
                self.history_search
                    .update(cx, |input, cx| input.set_value("", w, cx));
                self.history_filter = HistoryFilter::All;
                self.prefs.history.clear();
                self.transfers.jobs.retain(Job::is_active);
                persist = true;
            }
            Action::ClearHistory => {}
            Action::Retry(i) => {
                if let Some(r) = self.prefs.history.get(i)
                    && !r.paths.is_empty()
                {
                    let files = r.paths.clone();
                    self.add_paths(files);
                    self.browsing_devices = false;
                    self.review_staged_offline = self.link.peers().is_empty();
                    let page = self.recommended_connection_page();
                    self.navigate(page, w, cx);
                }
            }
            Action::Folder(path) => shell::open_folder(&path),
            Action::SetUnits(gbits) => {
                self.prefs.gbits = gbits;
                persist = true;
            }
            Action::Auto => {
                self.prefs.auto = !self.prefs.auto;
                persist = true;
            }
            Action::DefaultConflict(policy) => {
                self.prefs.conflict = policy;
                persist = true;
            }
            Action::ReduceMotion => {
                self.prefs.reduce_motion = !self.prefs.reduce_motion;
                persist = true;
            }
            Action::Forget(id) => {
                self.prefs.trusted.remove(&id);
                self.transfers.queue.retain(|q| q.peer.id != id);
                for j in &self.transfers.jobs {
                    if j.is_active() && j.peer.id == id {
                        j.control.cancel();
                    }
                }
                if let Some(active) = self.link.running_mut() {
                    active.forgotten_peers.insert(id.clone());
                    active.decline_offers_for(&id);
                    active.pairing.retain(|p| p.peer.id != id);
                }
                self.persist_window_and_prefs(w);
                self.restart_server_in_place();
            }
            Action::Integration(kind) => {
                let on = match kind {
                    Integration::Startup => self.prefs.startup,
                    Integration::ExplorerContextMenu => self.prefs.explorer,
                };
                match shell::integrate(kind, !on) {
                    Ok(()) => {
                        match kind {
                            Integration::Startup => self.prefs.startup = !on,
                            Integration::ExplorerContextMenu => self.prefs.explorer = !on,
                        }
                        persist = true;
                    }
                    Err(e) => self.set_error(e.to_string()),
                }
            }
            Action::Export => {
                let Some(guard) = self.try_open_dialog() else {
                    return;
                };
                let report = self.prefs.diagnostics_report(self.adapters.len());
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let _guard = guard;
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("Export diagnostics")
                        .set_file_name("tethr-diagnostics.txt")
                        .save_file()
                    {
                        let (text, error) = match fs::write(&path, &report) {
                            Ok(()) => ("Diagnostics exported.".into(), false),
                            Err(e) => (e.to_string(), true),
                        };
                        let _ = tx.send(Local::Message { text, error });
                    }
                });
            }
            Action::Dismiss => {
                self.clear_message();
                self.connection_help = None;
            }
            Action::Background => {
                self.prefs.background = !self.prefs.background;
                persist = true;
            }
        }
        if persist {
            self.persist_window_and_prefs(w);
        }
        cx.notify();
    }
}
