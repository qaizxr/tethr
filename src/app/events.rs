use super::{Desktop, Page};
use crate::{
    link::{Offer, OfferChannel, PairingRequest},
    prefs::JobKind,
    transfers::{Job, Notification, QueuedSend},
};
use std::{collections::HashMap, time::Duration};
use tethr::{
    network::{ComparedDecision, Event, FinishOutcome, OfferDecision},
    transfer::Conflict,
};

impl Desktop {
    pub fn event(&mut self, e: Event) {
        match e {
            Event::Ready => {
                if let Some(active) = self.link.running_mut() {
                    active.ready = true;
                }
            }
            Event::Warning(s) => {
                let declined = s.to_ascii_lowercase().contains("declined");
                self.set_error(s);
                if let Some(active) = self.link.running_mut() {
                    active.pair_attempt = None;
                    if declined && let Some(addr) = active.last_auto_attempted {
                        active.declined_peers.insert(addr);
                    }
                }
            }
            Event::Failure(s) => {
                self.tear_down_server(None, Some(Duration::from_secs(10)), true);
                self.escape_connected_page();
                self.set_error(s);
            }
            Event::Found(name, addr) => {
                if let Some(active) = self.link.running_mut() {
                    active.record_found(name, addr, &self.prefs.trusted);
                }
            }
            Event::Pair(peer, code, reply) => {
                if let Some(active) = self.link.running_mut() {
                    if active.forgotten_peers.contains(&peer.id) {
                        let _ = reply.send(false);
                        return;
                    }
                    active
                        .pairing
                        .push_back(PairingRequest { peer, code, reply });
                    active.pair_attempt = None;
                }
            }
            Event::Connected(peer) => {
                self.clear_message();
                self.direct.close();
                if peer.session_only {
                    self.set_info("Temporary session — you’ll confirm the code again next time.");
                } else {
                    self.prefs
                        .trusted
                        .insert(peer.id.clone(), peer.name.clone());
                }
                let first_peer = if let Some(active) = self.link.running_mut() {
                    active.pair_attempt = None;
                    active.declined_peers.remove(&peer.addr);
                    active.peers.push(peer);
                    self.transfers.run_queue(&active.server, &active.peers);
                    active.peers.len() == 1
                } else {
                    false
                };
                self.save();
                if first_peer && self.page.is_connection() {
                    if let Some(active) = self.link.running_mut() {
                        active.selected_peer = 0;
                    }
                    let from_speed = self.setup_speed;
                    self.setup_speed = false;
                    self.browsing_devices = false;
                    self.connection_help = None;
                    self.review_staged_offline = false;
                    self.network_details = false;
                    if from_speed {
                        self.page = Page::Speed;
                    } else {
                        self.page = self.active_connection_page();
                    }
                }
            }
            Event::Lost(peer) => {
                let became_empty = if let Some(active) = self.link.running_mut() {
                    active.last_auto_attempted = None;
                    active.declined_peers.remove(&peer.addr);
                    active.peers.retain(|p| p.id != peer.id);
                    active.decline_offers_for(&peer.id);
                    active.pairing.retain(|p| p.peer.id != peer.id);
                    if active.selected_peer >= active.peers.len() {
                        active.selected_peer = 0;
                    }
                    active.peers.is_empty()
                } else {
                    false
                };
                self.set_info(format!(
                    "{} disconnected. Waiting for reconnection.",
                    peer.name
                ));
                if became_empty {
                    self.browsing_devices = false;
                    if self.page == Page::Inbox {
                        self.page = self.active_connection_page();
                    }
                }
                self.maybe_flush_pending_restart();
            }
            Event::Compared(peer, manifest, decision, comparison) => {
                let current_dir = self.prefs.dir.clone();
                let mut stale_dir = false;
                let mut matched_in_place = false;
                if let Some(active) = self.link.running_mut() {
                    if active.forgotten_peers.contains(&peer.id) {
                        let _ = decision.send(ComparedDecision::Decline);
                        return;
                    }
                    let key = (peer.id.clone(), manifest.items.len(), manifest.total());
                    if let Some(pos) = active.declined_compares.iter().position(|k| *k == key) {
                        active.declined_compares.remove(pos);
                        let _ = decision.send(ComparedDecision::Decline);
                        return;
                    }
                    let found = active.offers.iter_mut().find_map(|o| {
                        if let OfferChannel::Comparing { dir, .. } = &o.channel
                            && o.peer.id == peer.id
                            && o.manifest.items.len() == manifest.items.len()
                            && o.manifest.total() == manifest.total()
                        {
                            Some((dir.clone(), o))
                        } else {
                            None
                        }
                    });
                    if let Some((cmp_dir, offer)) = found {
                        matched_in_place = true;
                        offer.channel = OfferChannel::Compared(decision);
                        offer.review_page = 0;
                        offer.overrides.clear();
                        if cmp_dir == current_dir {
                            offer.compared = Some(comparison);
                            offer.compared_dir = Some(cmp_dir);
                        } else {
                            // Save location changed while comparison was in flight:
                            // discard stale comparison results so they cannot apply to the new folder.
                            offer.compared = None;
                            offer.compared_dir = None;
                            stale_dir = true;
                        }
                    } else {
                        // Fallback (e.g. direct synthetic event): append to back so we never
                        // hijack another active offer at the front.
                        active.offers.push_back(Offer {
                            peer,
                            manifest,
                            channel: OfferChannel::Compared(decision),
                            policy: self.prefs.conflict,
                            overrides: HashMap::new(),
                            review_page: 0,
                            compared: Some(comparison),
                            compared_dir: Some(current_dir),
                        });
                    }
                } else {
                    let _ = decision.send(ComparedDecision::Decline);
                    return;
                }
                if stale_dir {
                    self.set_info(
                        "Save folder changed while checking files. Review the new folder before accepting.",
                    );
                } else if matched_in_place && self.message == "Checking for matching files…" {
                    self.clear_message();
                }
            }
            Event::Offer(peer, manifest, decision) => {
                if self
                    .link
                    .running()
                    .is_some_and(|a| a.forgotten_peers.contains(&peer.id))
                {
                    let _ = decision.send(OfferDecision::Decline);
                    return;
                }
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
                    self.shell.notify("A laptop wants to send you files.");
                    let dir = &self.prefs.dir;
                    let has_conflict = manifest
                        .items
                        .iter()
                        .take(200)
                        .any(|item| !item.dir && dir.join(&item.path).exists());
                    self.inbox_options_open = has_conflict;
                    active.offers.push_back(Offer {
                        peer,
                        manifest,
                        channel: OfferChannel::Initial(decision),
                        policy: self.prefs.conflict,
                        overrides: HashMap::new(),
                        review_page: 0,
                        compared: None,
                        compared_dir: None,
                    });
                    self.page = Page::Inbox;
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
                        "Getting ready…"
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
                        .find(|j| j.id == id && j.kind == JobKind::Send && j.is_active())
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
                if !retry && let Some(active) = self.link.running() {
                    self.transfers.run_queue(&active.server, &active.peers);
                }
                self.maybe_flush_pending_restart();
            }
        }
    }
}
