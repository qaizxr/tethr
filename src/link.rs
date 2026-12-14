use crate::direct;
use tethr::{
    adapters::{Adapter, LinkKind},
    identity::Identity,
    network::{ComparedDecision, OfferDecision, Peer, Server},
    transfer::{self, Conflict, Manifest},
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    net::SocketAddrV4,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

pub struct DiscoveredPeer {
    pub name: String,
    pub addr: SocketAddrV4,
    pub seen: Instant,
}

pub struct PairingRequest {
    pub peer: Peer,
    pub code: String,
    pub reply: oneshot::Sender<bool>,
}

pub enum OfferChannel {
    Initial(oneshot::Sender<OfferDecision>),
    Compared(oneshot::Sender<ComparedDecision>),
}

impl OfferChannel {
    pub fn is_closed(&self) -> bool {
        match self {
            Self::Initial(tx) => tx.is_closed(),
            Self::Compared(tx) => tx.is_closed(),
        }
    }
}

pub struct Offer {
    pub peer: Peer,
    pub manifest: Manifest,
    pub channel: OfferChannel,
    pub policy: Conflict,
    pub overrides: transfer::Overrides,
    pub review_page: usize,
    pub compared: Option<transfer::Comparison>,
}

impl Offer {
    pub fn respond(self, accept: bool, dir: PathBuf) {
        match self.channel {
            OfferChannel::Initial(tx) => {
                let decision = if accept {
                    OfferDecision::Accept {
                        dir,
                        policy: self.policy,
                        overrides: self.overrides,
                    }
                } else {
                    OfferDecision::Decline
                };
                let _ = tx.send(decision);
            }
            OfferChannel::Compared(tx) => {
                let decision = if accept {
                    ComparedDecision::Accept {
                        dir,
                        policy: self.policy,
                        overrides: self.overrides,
                    }
                } else {
                    ComparedDecision::Decline
                };
                let _ = tx.send(decision);
            }
        }
    }

    pub fn request_compare(self, dir: PathBuf) {
        if let OfferChannel::Initial(tx) = self.channel {
            let _ = tx.send(OfferDecision::Compare { dir });
        }
    }
}

/// All live state tied to a single running server instance.
/// Dropping `ActiveServer` atomically tears down the server, its Tokio runtime,
/// its optional WinRT Wi-Fi Direct session, and every peer/offer/pairing handle.
pub struct ActiveServer {
    pub server: Server,
    pub adapter: Adapter,
    pub port: u16,
    pub ready: bool,
    pub started_at: Instant,
    pub _direct_session: Option<direct::Session>,
    pub pending_restart: bool,
    pub found: Vec<DiscoveredPeer>,
    pub peers: Vec<Peer>,
    pub selected_peer: usize,
    pub pair_attempt: Option<Instant>,
    pub last_auto_attempted: Option<SocketAddrV4>,
    pub pairing: VecDeque<PairingRequest>,
    pub offers: VecDeque<Offer>,
}

impl ActiveServer {
    pub fn start(
        adapter: Adapter,
        port: u16,
        name: String,
        storage_dir: &Path,
        trusted: HashSet<String>,
        direct_session: Option<direct::Session>,
    ) -> anyhow::Result<(Self, Option<String>)> {
        let id = Identity::load(storage_dir)?;
        let warning = id.session_only().then(|| {
            "Windows profile unavailable. This key expires at sign-out. Confirm each pairing and transfer."
                .to_owned()
        });
        let server = Server::start(adapter.clone(), port, name, id, trusted)?;
        Ok((
            Self {
                server,
                adapter,
                port,
                ready: false,
                started_at: Instant::now(),
                _direct_session: direct_session,
                pending_restart: false,
                found: Vec::new(),
                peers: Vec::new(),
                selected_peer: 0,
                pair_attempt: None,
                last_auto_attempted: None,
                pairing: VecDeque::new(),
                offers: VecDeque::new(),
            },
            warning,
        ))
    }

    pub fn connect(&mut self, addr: SocketAddrV4) {
        self.pair_attempt = Some(Instant::now());
        self.server.pair(addr);
    }

    pub fn current_peer(&self) -> Option<&Peer> {
        self.peers.get(self.selected_peer)
    }

    pub fn record_found(&mut self, name: String, addr: SocketAddrV4, trusted: &HashMap<String, String>) {
        if let Some(existing) = self.found.iter_mut().find(|p| p.addr == addr) {
            existing.name = name;
            existing.seen = Instant::now();
        } else if self.found.len() < 64 {
            self.found.push(DiscoveredPeer {
                name,
                addr,
                seen: Instant::now(),
            });
            // Discovery names only affect ordering. TLS establishes identity.
            self.found
                .sort_by_key(|p| !trusted.values().any(|known| known == &p.name));
        }
    }

    /// Prune expired prompts/discoveries and trigger symmetric auto-connect when
    /// a single peer is visible. Returns `true` if visible state changed.
    pub fn tick(&mut self) -> bool {
        let mut dirty = false;
        if self.pairing.front().is_some_and(|p| p.reply.is_closed()) {
            self.pairing.pop_front();
            dirty = true;
        }
        if self.offers.front().is_some_and(|o| o.channel.is_closed()) {
            self.offers.pop_front();
            dirty = true;
        }
        let prev = self.found.len();
        self.found.retain(|p| p.seen.elapsed().as_secs() < 7);
        dirty |= self.found.len() != prev;
        if self
            .pair_attempt
            .is_some_and(|started| started.elapsed().as_secs() > 15)
        {
            self.pair_attempt = None;
            self.last_auto_attempted = None;
            dirty = true;
        }
        if self.ready
            && self.peers.is_empty()
            && self.found.len() == 1
            && self.pair_attempt.is_none()
            && self.pairing.is_empty()
        {
            let first = &self.found[0];
            let addr = first.addr;
            if first.seen.elapsed().as_millis() > 950
                && self.last_auto_attempted != Some(addr)
                && self.adapter.ip < *addr.ip()
            {
                self.last_auto_attempted = Some(addr);
                self.connect(addr);
                dirty = true;
            }
        }
        dirty
    }
}

pub enum LinkState {
    Offline {
        preferred_wired: Option<String>,
        retry_after: Option<Instant>,
    },
    Running(Box<ActiveServer>),
}

impl Default for LinkState {
    fn default() -> Self {
        Self::Offline {
            preferred_wired: None,
            retry_after: None,
        }
    }
}

impl LinkState {
    pub fn running(&self) -> Option<&ActiveServer> {
        match self {
            Self::Running(s) => Some(s),
            Self::Offline { .. } => None,
        }
    }

    pub fn running_mut(&mut self) -> Option<&mut ActiveServer> {
        match self {
            Self::Running(s) => Some(s),
            Self::Offline { .. } => None,
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running(_))
    }

    pub fn active_adapter(&self) -> Option<&Adapter> {
        self.running().map(|s| &s.adapter)
    }

    pub fn peers(&self) -> &[Peer] {
        self.running().map_or(&[], |s| s.peers.as_slice())
    }

    pub fn current_peer(&self) -> Option<&Peer> {
        self.running().and_then(ActiveServer::current_peer)
    }

    pub fn has_modal(&self) -> bool {
        self.running()
            .is_some_and(|s| !s.pairing.is_empty() || !s.offers.is_empty())
    }

    pub fn go_offline(&mut self, preferred_wired: Option<String>, backoff: Option<Duration>) {
        *self = Self::Offline {
            preferred_wired,
            retry_after: backoff.map(|d| Instant::now() + d),
        };
    }

    pub fn clear_backoff(&mut self) {
        if let Self::Offline { retry_after, .. } = self {
            *retry_after = None;
        }
    }

    pub fn can_auto_start(&self) -> bool {
        match self {
            Self::Offline { retry_after, .. } => {
                retry_after.is_none_or(|until| Instant::now() >= until)
            }
            Self::Running(_) => false,
        }
    }

    pub fn pick_auto_adapter(&self, adapters: &[Adapter]) -> Option<Adapter> {
        let Self::Offline {
            preferred_wired, ..
        } = self
        else {
            return None;
        };
        preferred_wired
            .as_ref()
            .and_then(|name| adapters.iter().find(|a| !a.is_wifi() && a.name == *name))
            .or_else(|| LinkKind::best(adapters))
            .cloned()
    }
}
