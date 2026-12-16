use crate::direct;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    net::SocketAddrV4,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use tethr::{
    adapters::{Adapter, LinkKind},
    identity::Identity,
    network::{ComparedDecision, OfferDecision, Peer, Server},
    transfer::{self, Conflict, Manifest},
};
use tokio::sync::oneshot;

static NEXT_SERVER_GEN: AtomicU64 = AtomicU64::new(1);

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
    Comparing { dir: PathBuf, started: Instant },
    Compared(oneshot::Sender<ComparedDecision>),
}

impl OfferChannel {
    pub fn is_closed(&self) -> bool {
        match self {
            Self::Initial(tx) => tx.is_closed(),
            Self::Comparing { started, .. } => started.elapsed() > Duration::from_secs(120),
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
    pub compared_dir: Option<PathBuf>,
}

impl Offer {
    pub fn respond(self, accept: bool, dir: PathBuf) {
        let overrides = if self.compared_dir.as_ref() == Some(&dir) {
            self.overrides
        } else {
            HashMap::new()
        };
        match self.channel {
            OfferChannel::Initial(tx) => {
                let decision = if accept {
                    OfferDecision::Accept {
                        dir,
                        policy: self.policy,
                        overrides,
                    }
                } else {
                    OfferDecision::Decline
                };
                let _ = tx.send(decision);
            }
            OfferChannel::Comparing { .. } => {}
            OfferChannel::Compared(tx) => {
                let decision = if accept {
                    ComparedDecision::Accept {
                        dir,
                        policy: self.policy,
                        overrides,
                    }
                } else {
                    ComparedDecision::Decline
                };
                let _ = tx.send(decision);
            }
        }
    }

    pub fn decline(self) {
        match self.channel {
            OfferChannel::Initial(tx) => {
                let _ = tx.send(OfferDecision::Decline);
            }
            OfferChannel::Comparing { .. } => {}
            OfferChannel::Compared(tx) => {
                let _ = tx.send(ComparedDecision::Decline);
            }
        }
    }

    /// Transition an initial offer into `Comparing` in place and notify the network task.
    pub fn begin_compare(&mut self, dir: PathBuf) -> bool {
        if !matches!(self.channel, OfferChannel::Initial(_)) {
            return false;
        }
        let prev = std::mem::replace(
            &mut self.channel,
            OfferChannel::Comparing {
                dir: dir.clone(),
                started: Instant::now(),
            },
        );
        if let OfferChannel::Initial(tx) = prev {
            let _ = tx.send(OfferDecision::Compare { dir });
            true
        } else {
            false
        }
    }
}

/// All live state tied to a single running server instance.
/// Dropping `ActiveServer` atomically tears down the server, its Tokio runtime,
/// its optional WinRT Wi-Fi Direct session, and every peer/offer/pairing handle.
pub struct ActiveServer {
    pub generation: u64,
    pub server: Server,
    pub adapter: Adapter,
    pub port: u16,
    pub name: String,
    pub ready: bool,
    pub started_at: Instant,
    pub _direct_session: Option<direct::Session>,
    pub pending_restart: bool,
    pub found: Vec<DiscoveredPeer>,
    pub peers: Vec<Peer>,
    pub selected_peer: usize,
    pub pair_attempt: Option<Instant>,
    pub last_auto_attempted: Option<SocketAddrV4>,
    pub declined_peers: HashSet<SocketAddrV4>,
    pub forgotten_peers: HashSet<String>,
    pub declined_compares: Vec<(String, usize, u64)>,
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
            "Temporary session — you’ll be asked to confirm connections again next time.".to_owned()
        });
        let server = Server::start(adapter.clone(), port, name.clone(), id, trusted)?;
        Ok((
            Self {
                generation: NEXT_SERVER_GEN.fetch_add(1, Ordering::Relaxed),
                server,
                adapter,
                port,
                name,
                ready: false,
                started_at: Instant::now(),
                _direct_session: direct_session,
                pending_restart: false,
                found: Vec::new(),
                peers: Vec::new(),
                selected_peer: 0,
                pair_attempt: None,
                last_auto_attempted: None,
                declined_peers: HashSet::new(),
                forgotten_peers: HashSet::new(),
                declined_compares: Vec::new(),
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

    pub fn decline_offers_for(&mut self, peer_id: &str) {
        let mut i = 0;
        while i < self.offers.len() {
            if self.offers[i].peer.id == peer_id {
                if let Some(offer) = self.offers.remove(i) {
                    if matches!(offer.channel, OfferChannel::Comparing { .. }) {
                        self.declined_compares.push((
                            offer.peer.id,
                            offer.manifest.items.len(),
                            offer.manifest.total(),
                        ));
                    } else {
                        offer.decline();
                    }
                }
            } else {
                i += 1;
            }
        }
    }

    pub fn record_found(
        &mut self,
        name: String,
        addr: SocketAddrV4,
        trusted: &HashMap<String, String>,
    ) {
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
        let prev_pairing = self.pairing.len();
        self.pairing.retain(|p| !p.reply.is_closed());
        dirty |= self.pairing.len() != prev_pairing;

        let prev_offers = self.offers.len();
        self.offers.retain(|o| !o.channel.is_closed());
        dirty |= self.offers.len() != prev_offers;

        let prev = self.found.len();
        self.found.retain(|p| p.seen.elapsed().as_secs() < 7);
        if self.found.len() != prev {
            dirty = true;
            self.declined_peers
                .retain(|addr| self.found.iter().any(|p| p.addr == *addr));
            if let Some(last) = self.last_auto_attempted
                && !self.found.iter().any(|p| p.addr == last)
            {
                self.last_auto_attempted = None;
            }
        }
        if self
            .pair_attempt
            .is_some_and(|started| started.elapsed().as_secs() > 15)
        {
            self.pair_attempt = None;
            if self
                .last_auto_attempted
                .is_some_and(|addr| !self.declined_peers.contains(&addr))
            {
                self.last_auto_attempted = None;
            }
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
                && !self.declined_peers.contains(&addr)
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

    pub fn pairing(&self) -> Option<&PairingRequest> {
        self.running().and_then(|s| s.pairing.front())
    }

    pub fn has_modal(&self) -> bool {
        self.pairing().is_some()
    }

    pub fn has_pending_interaction(&self) -> bool {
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
            // Wi-Fi is never selected automatically: it must be chosen manually.
            .or_else(|| LinkKind::Ethernet.adapter(adapters))
            .or_else(|| LinkKind::Usb.adapter(adapters))
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn adapter(kind: LinkKind) -> Adapter {
        Adapter {
            name: "test".into(),
            ip: Ipv4Addr::new(192, 168, 1, 10),
            prefix: 24,
            speed: 1_000_000_000,
            kind,
        }
    }

    #[test]
    fn auto_start_only_uses_wired_adapters() {
        let link = LinkState::default();
        assert!(link.pick_auto_adapter(&[adapter(LinkKind::Wifi)]).is_none());
        let picked = link
            .pick_auto_adapter(&[adapter(LinkKind::Wifi), adapter(LinkKind::Ethernet)])
            .unwrap();
        assert_eq!(picked.kind, LinkKind::Ethernet);
        let picked = link
            .pick_auto_adapter(&[adapter(LinkKind::Wifi), adapter(LinkKind::Usb)])
            .unwrap();
        assert_eq!(picked.kind, LinkKind::Usb);
    }
}
