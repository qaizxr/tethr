use super::{Desktop, Page};
use crate::{
    link::{Offer, OfferChannel, PairingRequest},
    prefs::JobKind,
    transfers::{Job, Notification, QueuedSend},
};
use tethr::{
    network::{Event, FinishOutcome, OfferDecision},
    transfer::Conflict,
};
use std::{collections::HashMap, time::Duration};

impl Desktop {
    pub fn event(&mut self, e: Event) {
        match e {
            Event::Ready => {
                if let Some(active) = self.link.running_mut() {
                    active.ready = true;
                }
            }
            Event::Warning(s) => {
                self.message = s;
                if let Some(active) = self.link.running_mut() {
                    active.pair_attempt = None;
                    active.last_auto_attempted = None;
                }
            }
            Event::Failure(s) => {
                self.tear_down_server(None, Some(Duration::from_secs(10)), true);
                self.escape_connected_page();
                self.message = s;
            }
            Event::Found(name, addr) => {
                if let Some(active) = self.link.running_mut() {
                    active.record_found(name, addr, &self.prefs.trusted);
                }
            }
            Event::Pair(peer, code, reply) => {
                if let Some(active) = self.link.running_mut() {
                    active.pairing.push_back(PairingRequest { peer, code, reply });
                    active.pair_attempt = None;
                }
            }
            Event::Connected(peer) => {
                self.message.clear();
                if peer.session_only {
                    self.message =
                        "Temporary pairing. Confirm the code again when reconnecting.".into();
                } else {
                    self.prefs
                        .trusted
                        .insert(peer.id.clone(), peer.name.clone());
                }
                let first_peer = if let Some(active) = self.link.running_mut() {
                    active.pair_attempt = None;
                    active.peers.push(peer);
                    self.transfers.run_queue(&active.server, &active.peers);
                    active.peers.len() == 1
                } else {
                    false
                };
                self.save();
                if first_peer
                    && matches!(self.page, Page::Home | Page::Adapter | Page::Devices)
                {
                    if let Some(active) = self.link.running_mut() {
                        active.selected_peer = 0;
                    }
                    self.page = if self.setup_speed && self.page == Page::Devices {
                        self.setup_speed = false;
                        Page::Speed
                    } else if self.staged.is_empty() {
                        Page::Ready
                    } else {
                        Page::Send
                    };
                }
            }
            Event::Lost(peer) => {
                let became_empty = if let Some(active) = self.link.running_mut() {
                    active.last_auto_attempted = None;
                    active.peers.retain(|p| p.id != peer.id);
                    active.selected_peer = 0;
                    active.peers.is_empty()
                } else {
                    false
                };
                self.message = format!("{} disconnected. Waiting for reconnection.", peer.name);
                if became_empty
                    && matches!(self.page, Page::Ready | Page::Send | Page::Receive)
                {
                    self.page = Page::Devices;
                }
            }
            Event::Compared(peer, manifest, decision, comparison) => {
                self.message.clear();
                if let Some(active) = self.link.running_mut() {
                    active.offers.push_front(Offer {
                        peer,
                        manifest,
                        channel: OfferChannel::Compared(decision),
                        policy: self.prefs.conflict,
                        overrides: HashMap::new(),
                        review_page: 0,
                        compared: Some(comparison),
                    });
                }
            }
            Event::Offer(peer, manifest, decision) => {
                self.shell.notify("A laptop is offering a transfer.");
                if !peer.session_only
                    && self.prefs.auto
                    && self.prefs.trusted.contains_key(&peer.id)
                {
                    let _ = decision.send(OfferDecision::Accept {
                        dir: self.prefs.dir.clone(),
                        policy: Conflict::KeepBoth,
                        overrides: HashMap::new(),
                    });
                } else if let Some(active) = self.link.running_mut() {
                    active.offers.push_back(Offer {
                        peer,
                        manifest,
                        channel: OfferChannel::Initial(decision),
                        policy: self.prefs.conflict,
                        overrides: HashMap::new(),
                        review_page: 0,
                        compared: None,
                    });
                    self.page = Page::Receive;
                }
            }
            Event::Started {
                job,
                peer,
                sending,
                count,
                total,
                control,
                destination,
            } => {
                if !sending {
                    self.transfers
                        .jobs
                        .push(Job::new(job, peer, JobKind::Receive, control));
                    self.page = Page::Transfers;
                }
                if let Some(j) = self.transfers.jobs.iter_mut().find(|j| j.id == job) {
                    j.total = total;
                    j.count = count;
                    j.destination = destination;
                    j.current = if sending {
                        "Waiting for acceptance…"
                    } else {
                        "Preparing destination…"
                    }
                    .into();
                }
            }
            Event::Progress {
                job,
                done,
                total,
                speed,
                file,
                index,
            } => {
                self.transfers
                    .on_progress(job, done, total, speed, file, index);
                self.update_taskbar_progress();
            }
            Event::Finished(id, outcome) => {
                let retry = matches!(outcome, FinishOutcome::Retryable(_));
                if retry
                    && let Some(j) = self
                        .transfers
                        .jobs
                        .iter()
                        .find(|j| j.id == id && j.kind == JobKind::Send)
                {
                    self.transfers.queue.push_front(QueuedSend {
                        peer: j.peer.clone(),
                        paths: j.paths.clone(),
                    });
                }
                let link_name = self
                    .link
                    .active_adapter()
                    .map(|a| a.name.clone())
                    .unwrap_or_default();
                if let Some((record, note)) = self.transfers.finish(id, outcome, &link_name) {
                    match note {
                        Notification::Folder(path) => self.shell.notify_folder(path),
                        Notification::Message(msg) => self.shell.notify(msg),
                    }
                    self.append_records(vec![record]);
                }
                if !retry
                    && let Some(active) = self.link.running()
                {
                    self.transfers.run_queue(&active.server, &active.peers);
                }
                if self.link.running().is_some_and(|s| s.pending_restart)
                    && !self.transfers.has_active_or_queued()
                {
                    self.restart_server_in_place();
                }
            }
        }
    }
}
