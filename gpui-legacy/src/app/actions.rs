use super::{Action, Desktop, Local, Page};
use crate::{
    prefs::{HistoryFilter, JobKind, MenuId},
    shell::{self, Integration},
    transfers::{DiskBench, Job, QueuedSend, disk_test},
};
use gpui::{Context, Focusable, Window};
use tethr::transfer::{self, Conflict};
use std::{
    fs,
    net::{Ipv4Addr, SocketAddrV4},
};

impl Desktop {
    pub fn act(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        self.message.clear();
        self.connection_help = None;
        let previous_menu = self.open_menu.take();
        let mut persist = false;

        match action {
            Action::DirectSearch => self.direct.search(),
            Action::DirectConnect(id) => self.direct.connect(id),
            Action::CancelDirect => {
                self.direct.close();
                self.ensure_auto_server();
            }
            Action::Menu(menu) => {
                if previous_menu != Some(menu) {
                    self.open_menu = Some(menu);
                }
                cx.notify();
                return;
            }
            Action::ToggleNetwork => self.network_details = !self.network_details,
            Action::ToggleSidebar => {
                // Collapse when currently shown expanded; otherwise expand.
                // Below the auto-collapse width expanding only records the
                // preference, which takes effect when the window widens.
                let width: f32 = w.viewport_size().width.into();
                self.sidebar_collapsed = self.sidebar_expanded_for_width(width);
            }
            Action::ToggleFiles(id) => {
                if let Some(job) = self.transfers.jobs.iter_mut().find(|j| j.id == id) {
                    job.expanded = !job.expanded;
                }
            }
            Action::Page(p) => {
                self.setup_speed = false;
                self.navigate(p, w, cx);
                if p == Page::Receive || p == Page::Adapter {
                    self.refresh();
                }
            }
            Action::Back => {
                let target = if self.setup_speed {
                    Page::Speed
                } else if matches!(self.page, Page::Devices | Page::Ready) {
                    Page::Home
                } else {
                    self.home()
                };
                self.setup_speed = false;
                self.navigate(target, w, cx);
            }
            Action::SettingsCategory(category) => {
                self.settings_category = category;
                self.settings_scroll.set_offset(Default::default());
                self.search
                    .update(cx, |input, cx| input.set_content("", w, cx));
            }
            Action::CheckConnection(kind) => {
                self.refresh();
                self.connection_help = Some(kind);
            }
            Action::Start(expected) => {
                if self.edits.take().is_some() {
                    self.apply_field_edits(cx);
                }
                let Some(live) = self
                    .adapters
                    .iter()
                    .find(|a| a.matches_endpoint(&expected))
                    .cloned()
                else {
                    self.message = "Connection changed. Choose a connection again.".into();
                    cx.notify();
                    return;
                };
                if let Some(active) = self.link.running()
                    && !active.adapter.matches_endpoint(&live)
                    && self.transfers.has_active_or_queued()
                {
                    self.message =
                        "Finish or cancel the active transfer before switching connections.".into();
                    cx.notify();
                    return;
                }
                self.link.clear_backoff();
                self.start_server(live, None, true);
            }
            Action::DiscardPartials => {
                if self.transfers.has_active() {
                    self.message = "Wait for active transfers to finish first.".into();
                } else {
                    let tx = self.tx.clone();
                    let dir = self.prefs.dir.clone();
                    std::thread::spawn(move || {
                        if rfd::MessageDialog::new()
                            .set_title("Discard unfinished transfers?")
                            .set_description(format!(
                                "Delete Tethr partial files in {}? Incomplete downloads will restart from the beginning.",
                                dir.display()
                            ))
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show()
                            == rfd::MessageDialogResult::Yes
                        {
                            let msg = match transfer::discard_partials(&dir) {
                                Ok(n) => format!("Discarded {n} partial files."),
                                Err(e) => e.to_string(),
                            };
                            let _ = tx.send(Local::Message(msg));
                        }
                    });
                }
            }
            Action::SetupSpeed => {
                self.setup_speed = true;
                let target = if self.link.is_running() {
                    Page::Devices
                } else {
                    Page::Adapter
                };
                self.navigate(target, w, cx);
                self.refresh();
            }
            Action::CopyAddress => {
                if let Some(active) = self.link.running()
                    && active.ready
                {
                    let address = format!("{}:{}", active.adapter.ip, active.port);
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(address.clone()));
                    self.message = format!("Copied {address} to the clipboard.");
                }
            }
            Action::Connect(addr) => {
                if let Some(active) = self.link.running_mut() {
                    active.connect(addr);
                }
            }
            Action::Manual => {
                let Some(active) = self.link.running_mut() else {
                    self.message = "Connect to a network first.".into();
                    cx.notify();
                    return;
                };
                let raw = self.manual.read(cx).text().trim().to_owned();
                let parsed = raw
                    .parse::<SocketAddrV4>()
                    .ok()
                    .filter(|a| a.port() > 0)
                    .or_else(|| {
                        raw.parse::<Ipv4Addr>()
                            .ok()
                            .map(|ip| SocketAddrV4::new(ip, active.port))
                    });
                match parsed {
                    Some(addr) => active.connect(addr),
                    None => {
                        self.message =
                            "Enter a valid IPv4 address, optionally followed by a port.".into()
                    }
                }
            }
            Action::Choose(i) => {
                if let Some(active) = self.link.running_mut() {
                    active.selected_peer = i;
                }
                if self.page != Page::Speed {
                    self.navigate(Page::Ready, w, cx);
                }
            }
            Action::Pair(ok) => {
                if let Some(req) = self.link.running_mut().and_then(|s| s.pairing.pop_front()) {
                    let _ = req.reply.send(ok);
                }
            }
            Action::Override(i) => {
                if let Some(o) = self.link.running_mut().and_then(|s| s.offers.front_mut()) {
                    let c = o.overrides.entry(i).or_insert(o.policy);
                    *c = match *c {
                        Conflict::KeepBoth => Conflict::Skip,
                        Conflict::Skip => Conflict::Replace,
                        Conflict::Replace => Conflict::KeepBoth,
                    };
                }
            }
            Action::CompareOffer => {
                if let Some(o) = self.link.running_mut().and_then(|s| s.offers.pop_front()) {
                    self.message = "Comparing local and incoming checksums…".into();
                    o.request_compare(self.prefs.dir.clone());
                }
            }
            Action::Conflict(c) => {
                if let Some(o) = self.link.running_mut().and_then(|s| s.offers.front_mut()) {
                    o.policy = c;
                    o.overrides.clear();
                }
            }
            Action::Accept(ok) => {
                if let Some(o) = self.link.running_mut().and_then(|s| s.offers.pop_front()) {
                    o.respond(ok, self.prefs.dir.clone());
                }
            }
            Action::AddFiles | Action::AddFolder | Action::Destination => {
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let dlg = rfd::FileDialog::new();
                    let ev = match action {
                        Action::AddFiles => dlg.pick_files().map(Local::Paths),
                        Action::AddFolder => dlg.pick_folders().map(Local::Paths),
                        _ => dlg.pick_folder().map(Local::Dir),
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
                        self.navigate(Page::Transfers, w, cx);
                        if let Some(active) = self.link.running() {
                            self.transfers.run_queue(&active.server, &active.peers);
                        }
                        persist = true;
                    }
                } else {
                    self.message = "Connect to a laptop first, then start the transfer.".into();
                }
            }
            Action::Reorder(i) => {
                if i > 0 && i < self.transfers.queue.len() {
                    self.transfers.queue.swap(i - 1, i);
                    persist = true;
                }
            }
            Action::RemoveQueued(i) => {
                if self.transfers.queue.remove(i).is_some() {
                    persist = true;
                }
            }
            Action::RunQueue => {
                if let Some(active) = self.link.running() {
                    self.transfers.run_queue(&active.server, &active.peers);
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
                    .update(cx, |input, cx| input.clear(w, cx));
                w.focus(&self.history_search.read(cx).focus_handle(cx), cx);
            }
            Action::Benchmark => {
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
                    let tx = self.tx.clone();
                    let dir = self.prefs.dir.clone();
                    self.disk = DiskBench::Running { dir: dir.clone() };
                    std::thread::spawn(move || {
                        let _ = tx.send(Local::Disk(
                            dir.clone(),
                            disk_test(&dir).map_err(|e| e.to_string()),
                        ));
                    });
                }
            }
            Action::Pause(id) => {
                if let Some(j) = self.transfers.jobs.iter().find(|j| j.id == id) {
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
                    .update(cx, |input, cx| input.clear(w, cx));
                self.history_filter = HistoryFilter::All;
                self.prefs.history.clear();
                self.transfers.jobs.retain(Job::is_active);
                persist = true;
            }
            Action::ClearHistory => {}
            Action::Retry(i) => {
                if let Some(r) = self.prefs.history.get(i) {
                    let files = r.paths.clone();
                    self.add_paths(files);
                    let target = if self.link.peers().is_empty() {
                        self.home()
                    } else {
                        Page::Send
                    };
                    self.navigate(target, w, cx);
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
            Action::SelectAppearance(mode) => {
                self.prefs.appearance = mode;
                persist = true;
            }
            Action::ReduceMotion => {
                self.prefs.reduce_motion = !self.prefs.reduce_motion;
                persist = true;
            }
            Action::Forget(id) => {
                self.prefs.trusted.remove(&id);
                self.transfers.queue.retain(|q| q.peer.id != id);
                self.persist_window_and_prefs(w);
                self.restart_server_in_place();
            }
            Action::Integration(kind) => {
                let on = match kind {
                    Integration::Startup => &mut self.prefs.startup,
                    Integration::ExplorerContextMenu => &mut self.prefs.explorer,
                };
                match shell::integrate(kind, !*on) {
                    Ok(()) => {
                        *on = !*on;
                        persist = true;
                    }
                    Err(e) => self.message = e.to_string(),
                }
            }
            Action::Export => {
                let tx = self.tx.clone();
                let report = self.prefs.diagnostics_report(self.adapters.len());
                std::thread::spawn(move || {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("tethr-diagnostics.txt")
                        .save_file()
                    {
                        let msg = match fs::write(path, report) {
                            Ok(()) => "Diagnostics exported.".into(),
                            Err(e) => e.to_string(),
                        };
                        let _ = tx.send(Local::Message(msg));
                    }
                });
            }
            Action::Dismiss => {}
            Action::Background => {
                self.prefs.background = !self.prefs.background;
                persist = true;
            }
            Action::Refresh => self.refresh(),
        }
        if persist {
            self.persist_window_and_prefs(w);
        }
        cx.notify();
    }
}
