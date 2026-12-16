use crate::{
    adapters::Adapter,
    identity::{Identity, Wire, pairing_code},
    transfer::{
        self as files, Conflict, Control, Manifest, Meter, ReceiveConfig, read_msg, write_msg,
    },
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    future::Future,
    net::{Ipv4Addr, SocketAddrV4},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, BufStream},
    net::{TcpListener, TcpSocket, UdpSocket},
    runtime::{Builder, Runtime},
    sync::{Mutex as AsyncMutex, OwnedSemaphorePermit, Semaphore, oneshot},
    time::{sleep, timeout},
};

// Legacy wire identifier (pre-Tethr name), kept so upgraded installs can
// still discover/pair with not-yet-upgraded ones during rollout.
const PROTOCOL_VERSION: &str = "Kable/1";
const KEEPALIVE_PING: u8 = 42;
const REUSE: u8 = 0xfe;
const IDLE: Duration = Duration::from_secs(15);
const MAX_DISCOVERED_PEERS: usize = 64;
const MAX_TRACKED_PAIR_IPS: usize = 256;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Peer {
    pub session_only: bool,
    pub id: String,
    pub name: String,
    pub addr: SocketAddrV4,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Hello {
    #[serde(default)]
    session_only: bool,
    version: String,
    name: String,
    port: u16,
    kind: Kind,
    #[serde(default)]
    reuse: bool,
}

impl Hello {
    fn validate(&self) -> Result<()> {
        ensure!(
            self.version == PROTOCOL_VERSION && valid_name(&self.name) && self.port > 0,
            "Invalid device"
        );
        Ok(())
    }
}

#[derive(Debug, Copy, Clone, Serialize, Deserialize, PartialEq, Eq)]
enum Kind {
    Pair,
    Send,
    Test,
    Lane,
}

#[derive(Debug)]
pub enum OfferDecision {
    Decline,
    Compare {
        dir: PathBuf,
    },
    Accept {
        dir: PathBuf,
        policy: Conflict,
        overrides: files::Overrides,
    },
}

#[derive(Debug)]
pub enum ComparedDecision {
    Decline,
    Accept {
        dir: PathBuf,
        policy: Conflict,
        overrides: files::Overrides,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinishOutcome {
    Completed,
    Cancelled,
    Retryable(String),
    Failed(String),
}

impl FinishOutcome {
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Completed)
    }
}

#[derive(Debug)]
pub enum Event {
    Ready,
    Found(String, SocketAddrV4),
    Pair(Peer, String, oneshot::Sender<bool>),
    Connected(Peer),
    Lost(Peer),
    Compared(
        Peer,
        Manifest,
        oneshot::Sender<ComparedDecision>,
        files::Comparison,
    ),
    Offer(Peer, Manifest, oneshot::Sender<OfferDecision>),
    Started {
        job: u64,
        peer: Peer,
        sending: bool,
        count: usize,
        total: u64,
        control: Control,
        destination: Option<PathBuf>,
    },
    Progress {
        job: u64,
        done: u64,
        total: u64,
        speed: f64,
        file: String,
        index: usize,
    },
    Finished(u64, FinishOutcome),
    Warning(String),
    Failure(String),
}

type Stream = BufStream<Wire>;
type PendingPair = (u64, Option<oneshot::Sender<()>>);

struct PairWindow {
    attempts: u32,
    failures: u32,
    window_start: Instant,
    blocked_until: Option<Instant>,
}

impl PairWindow {
    fn new(now: Instant) -> Self {
        Self {
            attempts: 0,
            failures: 0,
            window_start: now,
            blocked_until: None,
        }
    }

    fn refresh(&mut self, now: Instant) {
        if now.duration_since(self.window_start) >= Duration::from_secs(60)
            && self.blocked_until.is_none_or(|until| until <= now)
        {
            self.attempts = 0;
            self.failures = 0;
            self.window_start = now;
            self.blocked_until = None;
        }
    }
}

/// Rate-limits and exponentially backs off untrusted inbound `Kind::Pair`
/// attempts (per-IP and globally) to defeat online SAS grinding attacks.
struct PairLimiter {
    per_ip: HashMap<Ipv4Addr, PairWindow>,
    global: PairWindow,
    last_warning: Option<Instant>,
}

impl Default for PairLimiter {
    fn default() -> Self {
        Self {
            per_ip: HashMap::new(),
            global: PairWindow::new(Instant::now()),
            last_warning: None,
        }
    }
}

impl PairLimiter {
    fn maybe_warn(&mut self, now: Instant, msg: String) -> Option<String> {
        if self
            .last_warning
            .is_some_and(|w| now.duration_since(w) < Duration::from_secs(10))
        {
            return None;
        }
        self.last_warning = Some(now);
        Some(msg)
    }

    fn check_and_record(&mut self, ip: Ipv4Addr) -> std::result::Result<(), Option<String>> {
        let now = Instant::now();
        self.global.refresh(now);
        if self.per_ip.len() >= MAX_TRACKED_PAIR_IPS && !self.per_ip.contains_key(&ip) {
            self.per_ip
                .retain(|_, w| now.duration_since(w.window_start) < Duration::from_secs(120));
            if self.per_ip.len() >= MAX_TRACKED_PAIR_IPS {
                let warn = self.maybe_warn(
                    now,
                    "Blocked excessive pairing attempts from multiple addresses.".into(),
                );
                return Err(warn);
            }
        }
        let entry = self
            .per_ip
            .entry(ip)
            .or_insert_with(|| PairWindow::new(now));
        entry.refresh(now);

        if entry.blocked_until.is_some_and(|until| until > now)
            || self.global.blocked_until.is_some_and(|until| until > now)
        {
            let warn =
                self.maybe_warn(now, format!("Blocked repeated pairing attempts from {ip}."));
            return Err(warn);
        }

        entry.attempts = entry.attempts.saturating_add(1);
        self.global.attempts = self.global.attempts.saturating_add(1);

        let ip_excess = entry.attempts.saturating_sub(3);
        let global_excess = self.global.attempts.saturating_sub(6);
        if ip_excess > 0 || global_excess > 0 {
            let excess = ip_excess.max(global_excess).min(6);
            let backoff = Duration::from_secs((1u64 << excess).min(60));
            if ip_excess > 0 {
                entry.blocked_until = Some(now + backoff);
            }
            if global_excess > 0 {
                self.global.blocked_until = Some(now + backoff);
            }
            let warn =
                self.maybe_warn(now, format!("Blocked repeated pairing attempts from {ip}."));
            return Err(warn);
        }
        Ok(())
    }

    fn record_pre_prompt_failure(&mut self, ip: Ipv4Addr) -> Option<String> {
        let now = Instant::now();
        self.global.refresh(now);
        let entry = self
            .per_ip
            .entry(ip)
            .or_insert_with(|| PairWindow::new(now));
        entry.refresh(now);
        entry.failures = entry.failures.saturating_add(1);
        self.global.failures = self.global.failures.saturating_add(1);

        let ip_excess = entry.failures.saturating_sub(1);
        let global_excess = self.global.failures.saturating_sub(3);
        if ip_excess > 0 || global_excess > 0 {
            let excess = ip_excess.max(global_excess).min(6);
            let backoff = Duration::from_secs((1u64 << excess).min(60));
            if ip_excess > 0 {
                entry.blocked_until = Some(now + backoff);
            }
            if global_excess > 0 {
                self.global.blocked_until = Some(now + backoff);
            }
        }
        if entry.failures >= 3 || self.global.failures >= 5 {
            self.maybe_warn(
                now,
                format!("Repeated failed pairing attempts detected from {ip}."),
            )
        } else {
            None
        }
    }

    fn record_success(&mut self, ip: Ipv4Addr) {
        self.per_ip.remove(&ip);
    }
}

struct PeerRegistry {
    trusted: HashSet<String>,
    online: HashMap<String, Peer>,
    pending: HashMap<String, PendingPair>,
    busy: HashSet<String>,
    rates: HashMap<String, (Instant, f64)>,
    idle: HashMap<String, (SocketAddrV4, Instant, Stream)>,
    active_jobs: HashMap<String, Vec<(u64, Control)>>,
}

impl PeerRegistry {
    fn new(trusted: HashSet<String>) -> Self {
        Self {
            trusted,
            online: HashMap::new(),
            pending: HashMap::new(),
            busy: HashSet::new(),
            rates: HashMap::new(),
            idle: HashMap::new(),
            active_jobs: HashMap::new(),
        }
    }

    fn begin_pair(
        &mut self,
        id: &str,
        local_id: &str,
        outbound: bool,
        token: u64,
    ) -> Result<Option<oneshot::Receiver<()>>> {
        ensure!(!self.online.contains_key(id), "Device already connected");
        if let Some((_, cancel)) = self.pending.get_mut(id) {
            if !outbound && local_id > id && cancel.is_some() {
                // Both laptops dialed simultaneously; let the smaller device ID win.
                if let Some(tx) = cancel.take() {
                    let _ = tx.send(());
                }
                self.pending.insert(id.to_owned(), (token, None));
                return Ok(None);
            }
            anyhow::bail!("Device already connected or pairing");
        }
        let (cancel_tx, superseded) = if outbound && local_id > id {
            let (tx, rx) = oneshot::channel();
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };
        self.pending.insert(id.to_owned(), (token, cancel_tx));
        Ok(superseded)
    }

    fn remove_pending(&mut self, id: &str, token: u64) {
        if self.pending.get(id).is_some_and(|(t, _)| *t == token) {
            self.pending.remove(id);
        }
    }

    fn promote_online(&mut self, peer: &Peer, token: u64) {
        self.remove_pending(&peer.id, token);
        if !peer.session_only {
            self.trusted.insert(peer.id.clone());
        }
        self.online.insert(peer.id.clone(), peer.clone());
    }

    fn register_job(&mut self, peer_id: &str, job: u64, control: Control) {
        self.active_jobs
            .entry(peer_id.to_owned())
            .or_default()
            .push((job, control));
    }

    fn unregister_job(&mut self, peer_id: &str, job: u64) {
        if let Some(list) = self.active_jobs.get_mut(peer_id) {
            list.retain(|(id, _)| *id != job);
            if list.is_empty() {
                self.active_jobs.remove(peer_id);
            }
        }
    }

    fn disconnect(&mut self, id: &str) -> Vec<Control> {
        self.online.remove(id);
        self.rates.remove(id);
        self.idle.remove(id);
        self.active_jobs
            .remove(id)
            .map(|jobs| jobs.into_iter().map(|(_, c)| c).collect())
            .unwrap_or_default()
    }
}

struct PendingGuard<'a> {
    registry: &'a Mutex<PeerRegistry>,
    id: String,
    token: u64,
}

impl Drop for PendingGuard<'_> {
    fn drop(&mut self) {
        self.registry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove_pending(&self.id, self.token);
    }
}

struct OnlineGuard<'a> {
    state: &'a State,
    peer: Peer,
}

impl Drop for OnlineGuard<'_> {
    fn drop(&mut self) {
        let jobs = self
            .state
            .peers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .disconnect(&self.peer.id);
        for ctrl in jobs {
            ctrl.disconnect();
        }
        self.state.emit(Event::Lost(self.peer.clone()));
    }
}

struct BusyGuard<'a> {
    registry: &'a Mutex<PeerRegistry>,
    id: String,
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.registry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .busy
            .remove(&self.id);
    }
}

struct JobGuard<'a> {
    registry: &'a Mutex<PeerRegistry>,
    peer_id: String,
    job: u64,
}

impl<'a> JobGuard<'a> {
    fn new(registry: &'a Mutex<PeerRegistry>, peer_id: String, job: u64, control: Control) -> Self {
        registry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .register_job(&peer_id, job, control);
        Self {
            registry,
            peer_id,
            job,
        }
    }
}

impl Drop for JobGuard<'_> {
    fn drop(&mut self) {
        self.registry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .unregister_job(&self.peer_id, self.job);
    }
}

async fn cancellable<T>(control: &Control, fut: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::select! {
        biased;
        _ = control.cancelled() => bail!("Cancelled"),
        res = fut => res,
    }
}

struct State {
    peers: Mutex<PeerRegistry>,
    pair_limiter: Mutex<PairLimiter>,
    pair_prompt: AsyncMutex<()>,
    idle_slots: Semaphore,
    lanes: crate::lanes::Waiting,
    adapter: Adapter,
    port: u16,
    name: String,
    identity: Identity,
    tx: Sender<Event>,
    pre_auth_slots: Arc<Semaphore>,
    untrusted_pair_slots: Arc<Semaphore>,
    pair_slots: Arc<Semaphore>,
    transfer_slots: Arc<Semaphore>,
}

pub struct Server {
    runtime: Option<Runtime>,
    state: Arc<State>,
    pub events: Receiver<Event>,
}

impl Drop for Server {
    fn drop(&mut self) {
        // Give listeners a brief deterministic shutdown window so immediate
        // in-place restarts do not race on the same (ip, port).
        if let Some(rt) = self.runtime.take() {
            rt.shutdown_timeout(Duration::from_millis(250));
        }
    }
}

impl Server {
    pub fn start(
        adapter: Adapter,
        port: u16,
        name: String,
        identity: Identity,
        trusted: HashSet<String>,
    ) -> Result<Self> {
        ensure!(port > 0, "Invalid port");
        let runtime = Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()?;
        let (tx, events) = channel();
        let state = Arc::new(State {
            peers: Mutex::new(PeerRegistry::new(trusted)),
            pair_limiter: Mutex::new(PairLimiter::default()),
            pair_prompt: AsyncMutex::new(()),
            idle_slots: Semaphore::new(3),
            lanes: Default::default(),
            adapter,
            port,
            name,
            identity,
            tx,
            pre_auth_slots: Arc::new(Semaphore::new(16)),
            untrusted_pair_slots: Arc::new(Semaphore::new(4)),
            pair_slots: Arc::new(Semaphore::new(16)),
            transfer_slots: Arc::new(Semaphore::new(16)),
        });
        let s = state.clone();
        runtime.spawn(async move {
            if let Err(e) = s.clone().listen().await {
                s.emit(Event::Failure(format!("Could not start connection: {e}")))
            }
        });
        Ok(Self {
            runtime: Some(runtime),
            state,
            events,
        })
    }

    pub fn pair(&self, addr: SocketAddrV4) {
        let s = self.state.clone();
        self.runtime.as_ref().unwrap().spawn(async move {
            let result: Result<()> = async {
                let (mut wire, id) = s.dial(addr, Kind::Pair).await?;
                let hello: Hello =
                    timeout(Duration::from_secs(10), read_msg(&mut wire, 1024)).await??;
                hello.validate()?;
                s.pair(
                    wire,
                    Peer {
                        session_only: s.identity.session_only() || hello.session_only,
                        id,
                        name: hello.name,
                        addr,
                    },
                    true,
                )
                .await
            }
            .await;
            if let Err(e) = result {
                s.emit(Event::Warning(format!("Connection failed: {e}")))
            }
        });
    }

    pub fn send(&self, peer: Peer, paths: Vec<PathBuf>) -> (u64, Control) {
        let job = rand::random();
        let ctrl = Control::default();
        let s = self.state.clone();
        let c = ctrl.clone();
        self.runtime.as_ref().unwrap().spawn(async move {
            let _job = JobGuard::new(&s.peers, peer.id.clone(), job, c.clone());
            let task = async {
                let batch = cancellable(&c, async {
                    tokio::task::spawn_blocking(move || files::scan(&paths)).await?
                })
                .await?;
                s.emit(Event::Started {
                    job,
                    peer: peer.clone(),
                    sending: true,
                    count: batch.manifest.items.len(),
                    total: batch.manifest.total(),
                    control: c.clone(),
                    destination: None,
                });
                let mut stream = cancellable(&c, s.open(&peer, Kind::Send)).await?;
                let mut meter = s.meter(job, c.clone());
                let n = crate::lanes::count(&batch.manifest);
                let lanes = cancellable(
                    &c,
                    crate::lanes::dial(&mut stream, n, &peer.id, || {
                        let state = s.clone();
                        let addr = peer.addr;
                        async move { state.dial(addr, Kind::Lane).await }
                    }),
                )
                .await?;
                let rate = s
                    .peers
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .rates
                    .get(&peer.id)
                    .filter(|(when, _)| when.elapsed() < Duration::from_secs(120))
                    .map(|(_, rate)| *rate);
                if let Some(measured) =
                    files::send_parallel(&mut stream, batch, &mut meter, lanes, rate).await?
                {
                    s.peers
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .rates
                        .insert(peer.id.clone(), (Instant::now(), measured));
                }
                s.peers
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .idle
                    .insert(peer.id.clone(), (peer.addr, Instant::now(), stream));
                Ok(())
            };
            s.finish(job, c.clone(), task).await;
        });
        (job, ctrl)
    }

    pub fn test(&self, peer: Peer) -> (u64, Control) {
        let job = rand::random();
        let ctrl = Control::default();
        let s = self.state.clone();
        let c = ctrl.clone();
        self.runtime.as_ref().unwrap().spawn(async move {
            let _job = JobGuard::new(&s.peers, peer.id.clone(), job, c.clone());
            let task = async {
                let mut stream = cancellable(&c, s.open(&peer, Kind::Test)).await?;
                let mut meter = s.meter(job, c.clone());
                c.start_clock();
                let data = vec![0; 1024 * 1024];
                let start = Instant::now();
                loop {
                    meter.control.check().await?;
                    cancellable(&c, async {
                        timeout(Duration::from_secs(15), async {
                            stream.write_u32(data.len() as u32).await?;
                            stream.write_all(&data).await
                        })
                        .await??;
                        Ok(())
                    })
                    .await?;
                    meter.tick(data.len() as u64, "Network benchmark", 0);
                    if start.elapsed().as_secs() >= 5 || meter.done >= 16 << 30 {
                        break;
                    }
                }
                let ack = cancellable(&c, async {
                    timeout(Duration::from_secs(15), async {
                        stream.write_u32(0).await?;
                        stream.flush().await?;
                        stream.read_u64().await
                    })
                    .await?
                    .map_err(anyhow::Error::from)
                })
                .await?;
                ensure!(ack == meter.done, "Benchmark failed");
                let speed = meter.done as f64 / start.elapsed().as_secs_f64().max(0.001);
                s.peers
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .rates
                    .insert(peer.id.clone(), (Instant::now(), speed));
                s.emit(Event::Progress {
                    job,
                    done: meter.done,
                    total: meter.done,
                    speed,
                    file: "Network benchmark".into(),
                    index: 0,
                });
                Ok(())
            };
            s.finish(job, c.clone(), task).await;
        });
        (job, ctrl)
    }
}

impl State {
    fn emit(&self, ev: Event) {
        let _ = self.tx.send(ev);
    }

    fn hello(&self, kind: Kind) -> Hello {
        Hello {
            session_only: self.identity.session_only(),
            version: PROTOCOL_VERSION.into(),
            name: self.name.clone(),
            port: self.port,
            kind,
            reuse: kind == Kind::Send,
        }
    }

    async fn listen(self: Arc<Self>) -> Result<()> {
        let listener = TcpListener::bind((self.adapter.ip, self.port)).await?;
        self.emit(Event::Ready);
        let s = self.clone();
        tokio::spawn(async move {
            if let Err(e) = s.discover().await {
                s.emit(Event::Warning(format!(
                    "Automatic search is unavailable. Connect by address instead. {e}"
                )))
            }
        });
        loop {
            let (tcp, from) = match listener.accept().await {
                Ok(pair) => pair,
                Err(_) => {
                    // Transient accept errors (e.g. WSAECONNRESET, resource pressure)
                    // must not permanently kill the listener.
                    sleep(Duration::from_millis(50)).await;
                    continue;
                }
            };
            let std::net::IpAddr::V4(ip) = from.ip() else {
                continue;
            };
            if !self.adapter.contains(ip) {
                continue;
            }
            let Ok(pre_auth) = self.pre_auth_slots.clone().try_acquire_owned() else {
                continue;
            };
            let state = self.clone();
            tokio::spawn(async move {
                let _ = state.incoming(tcp, ip, pre_auth).await;
            });
        }
    }

    async fn discover(&self) -> Result<()> {
        let listen = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, self.port)).await?;
        let send = UdpSocket::bind((self.adapter.ip, 0)).await?;
        send.set_broadcast(true)?;
        let packet = serde_json::to_vec(&self.hello(Kind::Pair))?;
        let mut buf = [0; 1024];
        let mut timer = tokio::time::interval(Duration::from_secs(2));
        let mut seen: HashMap<Ipv4Addr, (String, Instant)> = HashMap::new();
        let mut global_window = Instant::now();
        let mut global_emits = 0u32;
        loop {
            tokio::select! {
                _ = timer.tick() => {
                    let _ = send.send_to(&packet, (self.adapter.broadcast(), self.port)).await;
                },
                r = listen.recv_from(&mut buf) => {
                    let Ok((n, from)) = r else { continue };
                    let std::net::IpAddr::V4(ip) = from.ip() else { continue };
                    if ip == self.adapter.ip || !self.adapter.contains(ip) { continue }
                    let Ok(h) = serde_json::from_slice::<Hello>(&buf[..n]) else { continue };
                    if h.validate().is_err() || h.port != self.port { continue }
                    let now = Instant::now();
                    if now.duration_since(global_window) >= Duration::from_secs(1) {
                        global_window = now;
                        global_emits = 0;
                    }
                    if global_emits >= 32 {
                        continue;
                    }
                    if seen.len() >= MAX_DISCOVERED_PEERS && !seen.contains_key(&ip) {
                        seen.retain(|_, (_, when)| now.duration_since(*when) < Duration::from_secs(30));
                        if seen.len() >= MAX_DISCOVERED_PEERS {
                            continue;
                        }
                    }
                    if let Some((last_name, last_when)) = seen.get(&ip) {
                        let min_gap = if *last_name == h.name {
                            Duration::from_millis(1500)
                        } else {
                            Duration::from_secs(1)
                        };
                        if now.duration_since(*last_when) < min_gap {
                            continue;
                        }
                    }
                    seen.insert(ip, (h.name.clone(), now));
                    global_emits += 1;
                    self.emit(Event::Found(h.name, SocketAddrV4::new(ip, h.port)));
                }
            }
        }
    }

    async fn dial(&self, addr: SocketAddrV4, kind: Kind) -> Result<(Wire, String)> {
        ensure!(
            self.adapter.contains(*addr.ip()),
            "That address isn’t on your current network."
        );
        timeout(Duration::from_secs(10), async {
            let socket = TcpSocket::new_v4()?;
            socket.bind(SocketAddrV4::new(self.adapter.ip, 0).into())?;
            let tcp = socket.connect(addr.into()).await?;
            let (mut wire, id) = self.identity.handshake(tcp, true).await?;
            write_msg(&mut wire, &self.hello(kind)).await?;
            Ok((wire, id))
        })
        .await
        .context(
            "Could not reach the other laptop. Check the cable, Wi-Fi, and Windows Firewall.",
        )?
    }

    async fn open(&self, peer: &Peer, kind: Kind) -> Result<Stream> {
        let cached = {
            let mut reg = self.peers.lock().unwrap_or_else(|e| e.into_inner());
            ensure!(
                reg.online
                    .get(&peer.id)
                    .is_some_and(|p| p.addr == peer.addr),
                "Reconnect to this device first"
            );
            if kind == Kind::Send {
                reg.idle.remove(&peer.id)
            } else {
                None
            }
        };
        if let Some((addr, when, mut stream)) = cached
            && addr == peer.addr
            && when.elapsed() < IDLE
        {
            // Probe before sending any manifest. A closed or older peer
            // falls back to a new authenticated connection without replay.
            let probe = async {
                stream.write_u8(REUSE).await?;
                stream.flush().await?;
                stream.read_u8().await
            };
            if matches!(timeout(Duration::from_secs(1), probe).await, Ok(Ok(REUSE))) {
                return Ok(stream);
            }
        }
        let (wire, id) = self.dial(peer.addr, kind).await?;
        ensure!(id == peer.id, "Device identity changed. Pair again.");
        Ok(BufStream::with_capacity(128 * 1024, 128 * 1024, wire))
    }

    async fn incoming(
        &self,
        tcp: tokio::net::TcpStream,
        ip: Ipv4Addr,
        pre_auth: OwnedSemaphorePermit,
    ) -> Result<()> {
        let (mut wire, id, hello) = timeout(Duration::from_secs(10), async {
            let (mut wire, id) = self.identity.handshake(tcp, false).await?;
            let hello: Hello = read_msg(&mut wire, 1024).await?;
            hello.validate()?;
            Ok::<_, anyhow::Error>((wire, id, hello))
        })
        .await??;
        // Release the pre-auth slot immediately once TLS + Hello finish so
        // long-lived sessions never block new handshakes.
        drop(pre_auth);

        if hello.kind == Kind::Pair {
            let session_only = self.identity.session_only() || hello.session_only;
            let trusted = !session_only
                && self
                    .peers
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .trusted
                    .contains(&id);
            let untrusted_slot = if !trusted {
                if let Err(warn) = self
                    .pair_limiter
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .check_and_record(ip)
                {
                    if let Some(msg) = warn {
                        self.emit(Event::Warning(msg));
                    }
                    bail!("Pairing rate limited");
                }
                Some(
                    self.untrusted_pair_slots
                        .clone()
                        .try_acquire_owned()
                        .map_err(|_| anyhow::anyhow!("Too many concurrent pairing requests"))?,
                )
            } else {
                None
            };
            timeout(
                Duration::from_secs(10),
                write_msg(&mut wire, &self.hello(Kind::Pair)),
            )
            .await??;
            let p = Peer {
                session_only,
                id,
                name: hello.name,
                addr: SocketAddrV4::new(ip, hello.port),
            };
            return self.pair_with_guard(wire, p, false, untrusted_slot).await;
        }
        let peer = self
            .peers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .online
            .get(&id)
            .cloned()
            .context("Pair first")?;
        ensure!(*peer.addr.ip() == ip, "Reconnect to this device");
        match hello.kind {
            Kind::Pair => unreachable!(),
            Kind::Lane => {
                let key = timeout(crate::lanes::LANE_HANDSHAKE_TIMEOUT, wire.read_u64()).await??;
                self.lanes.deliver(id, key, wire)
            }
            Kind::Test => {
                let _transfer = self
                    .transfer_slots
                    .clone()
                    .try_acquire_owned()
                    .map_err(|_| anyhow::anyhow!("Server busy"))?;
                self.serve_benchmark(wire).await
            }
            Kind::Send => {
                let _transfer = self
                    .transfer_slots
                    .clone()
                    .try_acquire_owned()
                    .map_err(|_| anyhow::anyhow!("Server busy"))?;
                self.serve_receive_loop(wire, peer, hello.reuse).await
            }
        }
    }

    async fn serve_benchmark(&self, wire: Wire) -> Result<()> {
        let mut stream = BufStream::with_capacity(128 * 1024, 128 * 1024, wire);
        timeout(Duration::from_secs(45), async {
            let mut buf = vec![0; 1024 * 1024];
            let mut total = 0;
            loop {
                let n = timeout(Duration::from_secs(15), stream.read_u32()).await?? as usize;
                if n == 0 {
                    break;
                }
                total += n as u64;
                ensure!(
                    n <= buf.len() && total <= 16 << 30,
                    "Invalid benchmark block"
                );
                timeout(Duration::from_secs(15), stream.read_exact(&mut buf[..n])).await??;
            }
            timeout(Duration::from_secs(15), async {
                stream.write_u64(total).await?;
                stream.flush().await
            })
            .await??;
            Ok(())
        })
        .await?
    }

    async fn serve_receive_loop(&self, wire: Wire, peer: Peer, reuse: bool) -> Result<()> {
        // Keep the BufStream across REUSE iterations so buffered bytes are never discarded.
        let mut stream = BufStream::with_capacity(128 * 1024, 128 * 1024, wire);
        loop {
            let lanes = timeout(
                Duration::from_secs(30),
                self.lanes.accept(&mut stream, &peer.id),
            )
            .await??;
            if !self.receive_offer(&mut stream, &peer, lanes).await? || !reuse {
                return Ok(());
            }
            let Ok(_idle) = self.idle_slots.try_acquire() else {
                return Ok(());
            };
            if !matches!(timeout(IDLE, stream.read_u8()).await, Ok(Ok(REUSE)))
                || !self
                    .peers
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .online
                    .get(&peer.id)
                    .is_some_and(|p| p.addr == peer.addr)
            {
                return Ok(());
            }
            timeout(Duration::from_secs(10), async {
                stream.write_u8(REUSE).await?;
                stream.flush().await
            })
            .await??;
        }
    }

    async fn receive_offer(
        &self,
        stream: &mut Stream,
        peer: &Peer,
        lanes: Vec<Wire>,
    ) -> Result<bool> {
        let m = timeout(Duration::from_secs(60), files::manifest(stream)).await??;
        if self
            .peers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .busy
            .contains(&peer.id)
        {
            return timeout(
                Duration::from_secs(10),
                files::decline(stream, "Already receiving from this device".into()),
            )
            .await??
            .pipe_false();
        }
        let (reply, decision) = oneshot::channel();
        self.emit(Event::Offer(peer.clone(), m.clone(), reply));
        let Ok(Ok(first)) = timeout(Duration::from_secs(300), decision).await else {
            return timeout(
                Duration::from_secs(10),
                files::decline(stream, "Transfer declined or expired".into()),
            )
            .await??
            .pipe_false();
        };
        let (dir, policy, overrides) = match first {
            OfferDecision::Decline => {
                return timeout(
                    Duration::from_secs(10),
                    files::decline(stream, "Transfer declined".into()),
                )
                .await??
                .pipe_false();
            }
            OfferDecision::Accept {
                dir,
                policy,
                overrides,
            } => (dir, policy, overrides),
            OfferDecision::Compare { dir } => {
                let comparison = match files::compare(stream, &dir, &m).await {
                    Ok(c) => c,
                    Err(e) => {
                        self.emit(Event::Warning(e.to_string()));
                        return Err(e);
                    }
                };
                let (tx, rx) = oneshot::channel();
                self.emit(Event::Compared(peer.clone(), m.clone(), tx, comparison));
                match timeout(Duration::from_secs(300), rx).await {
                    Ok(Ok(ComparedDecision::Accept {
                        dir,
                        policy,
                        overrides,
                    })) => (dir, policy, overrides),
                    _ => {
                        return timeout(
                            Duration::from_secs(10),
                            files::decline(stream, "Transfer declined".into()),
                        )
                        .await??
                        .pipe_false();
                    }
                }
            }
        };
        if !self
            .peers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .busy
            .insert(peer.id.clone())
        {
            return timeout(
                Duration::from_secs(10),
                files::decline(stream, "Already receiving from this device".into()),
            )
            .await??
            .pipe_false();
        }
        let _busy = BusyGuard {
            registry: &self.peers,
            id: peer.id.clone(),
        };
        let job = rand::random();
        let c = Control::default();
        let _job = JobGuard::new(&self.peers, peer.id.clone(), job, c.clone());
        self.emit(Event::Started {
            job,
            peer: peer.clone(),
            sending: false,
            count: m.items.len(),
            total: m.total(),
            control: c.clone(),
            destination: Some(dir.clone()),
        });
        let mut meter = self.meter(job, c.clone());
        let cfg = ReceiveConfig {
            dir: &dir,
            peer: &peer.id,
            manifest: &m,
            policy,
            overrides: &overrides,
        };
        let success = self
            .finish(
                job,
                c,
                files::receive_parallel(stream, cfg, &mut meter, lanes),
            )
            .await;
        Ok(success)
    }

    async fn pair(&self, wire: Wire, peer: Peer, outbound: bool) -> Result<()> {
        self.pair_with_guard(wire, peer, outbound, None).await
    }

    async fn pair_with_guard(
        &self,
        mut wire: Wire,
        peer: Peer,
        outbound: bool,
        untrusted_slot: Option<OwnedSemaphorePermit>,
    ) -> Result<()> {
        let id = peer.id.clone();
        let token: u64 = rand::random();
        let local_id = self.identity.id();
        let mut superseded = self
            .peers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .begin_pair(&id, &local_id, outbound, token)?;
        let pending_guard = PendingGuard {
            registry: &self.peers,
            id: id.clone(),
            token,
        };
        let local_trusted = !peer.session_only
            && self
                .peers
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .trusted
                .contains(&id);

        // Phase 1: Cap the wire SAS + trust-byte exchange to 10s, strictly
        // separate from the 120s user-prompt timeout (prevents SAS grinding).
        let wire_handshake = async {
            let code = pairing_code(&mut wire, outbound).await?;
            wire.write_u8(local_trusted as u8).await?;
            wire.flush().await?;
            let remote_trusted = wire.read_u8().await? == 1;
            Ok::<_, anyhow::Error>((code, remote_trusted))
        };
        let phase1 = if let Some(cancel_rx) = superseded.as_mut() {
            tokio::select! {
                r = timeout(Duration::from_secs(10), wire_handshake) => {
                    r.context("Pairing handshake timed out").and_then(|r| r)
                }
                _ = cancel_rx => return Ok(()),
            }
        } else {
            timeout(Duration::from_secs(10), wire_handshake)
                .await
                .context("Pairing handshake timed out")
                .and_then(|r| r)
        };
        let (code, remote_trusted) = match phase1 {
            Ok(v) => v,
            Err(err) => {
                if !outbound
                    && !local_trusted
                    && let Some(warn) = self
                        .pair_limiter
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .record_pre_prompt_failure(*peer.addr.ip())
                {
                    self.emit(Event::Warning(warn));
                }
                return Err(err);
            }
        };

        // Phase 2: User confirmation (serialized across concurrent peers) + final ok byte.
        let decision = async {
            let ok = if local_trusted && remote_trusted {
                true
            } else {
                let _prompt_lock = self.pair_prompt.lock().await;
                let (reply, rx) = oneshot::channel();
                self.emit(Event::Pair(peer.clone(), code, reply));
                rx.await.unwrap_or(false)
            };
            wire.write_u8(ok as u8).await?;
            wire.flush().await?;
            ensure!(ok && wire.read_u8().await? == 1, "Pairing declined");
            Ok::<_, anyhow::Error>(())
        };
        let phase2 = if let Some(cancel_rx) = superseded {
            tokio::select! {
                r = timeout(Duration::from_secs(120), decision) => {
                    r.context("Pairing expired").and_then(|r| r)
                }
                _ = cancel_rx => {
                    // Superseded by the winning inbound connection.
                    return Ok(());
                }
            }
        } else {
            timeout(Duration::from_secs(120), decision)
                .await
                .context("Pairing expired")
                .and_then(|r| r)
        };
        phase2?;

        // Release untrusted pairing slot and acquire a dedicated keepalive pair slot.
        drop(untrusted_slot);
        let _pair_slot = self
            .pair_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| anyhow::anyhow!("Too many connected devices"))?;
        if !outbound {
            self.pair_limiter
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .record_success(*peer.addr.ip());
        }

        // Promote atomically from pending -> online, then release pending_guard
        // immediately so `pending` is not held for the hours-long keepalive loop.
        self.peers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .promote_online(&peer, token);
        drop(pending_guard);
        let _online = OnlineGuard {
            state: self,
            peer: peer.clone(),
        };
        self.emit(Event::Connected(peer));
        loop {
            sleep(Duration::from_secs(2)).await;
            self.peers
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .idle
                .retain(|_, (_, when, _)| when.elapsed() < IDLE);
            let ping = async {
                wire.write_u8(KEEPALIVE_PING).await?;
                wire.flush().await?;
                wire.read_u8().await
            };
            if !matches!(
                timeout(Duration::from_secs(8), ping).await,
                Ok(Ok(KEEPALIVE_PING))
            ) {
                break;
            }
        }
        Ok(())
    }

    fn meter(&self, job: u64, c: Control) -> Meter {
        let tx = self.tx.clone();
        Meter::new(c, move |done, total, speed, file, index| {
            let _ = tx.send(Event::Progress {
                job,
                done,
                total,
                speed,
                file: file.into(),
                index,
            });
        })
    }

    async fn finish(&self, job: u64, c: Control, task: impl Future<Output = Result<()>>) -> bool {
        // Always await `task` to completion so cooperative cleanup (such as
        // draining in-flight verification workers holding `share_mode(0)` file
        // handles) completes before `Event::Finished` is emitted.
        let outcome = match task.await {
            Ok(()) => FinishOutcome::Completed,
            Err(_) if c.is_disconnected() => FinishOutcome::Retryable("Connection lost".into()),
            Err(_) if c.is_cancelled() => FinishOutcome::Cancelled,
            Err(e) if is_retryable(&e) => FinishOutcome::Retryable(format!("{e:#}")),
            Err(e) => FinishOutcome::Failed(format!("{e:#}")),
        };
        let success = outcome.is_ok();
        c.finish_clock();
        self.emit(Event::Finished(job, outcome));
        success
    }
}

trait PipeFalse {
    fn pipe_false(self) -> Result<bool>;
}

impl PipeFalse for () {
    fn pipe_false(self) -> Result<bool> {
        Ok(false)
    }
}

fn is_retryable(err: &anyhow::Error) -> bool {
    err.chain().any(|cause| {
        if cause.is::<tokio::time::error::Elapsed>() {
            return true;
        }
        cause.downcast_ref::<std::io::Error>().is_some_and(|io| {
            matches!(
                io.kind(),
                std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::BrokenPipe
                    | std::io::ErrorKind::UnexpectedEof
                    | std::io::ErrorKind::TimedOut
                    | std::io::ErrorKind::NotConnected
            )
        })
    })
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.chars().any(|c| {
            c.is_control()
                || matches!(
                    c,
                    '\u{202a}'..='\u{202e}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{200e}'
                        | '\u{200f}'
                        | '\u{061c}'
                )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_name_rejects_bidi_overrides() {
        assert!(valid_name("Work Laptop"));
        assert!(!valid_name("foo\u{202e}txt.exe"));
        assert!(!valid_name("foo\u{2066}bar"));
        assert!(!valid_name("foo\u{200e}bar"));
        assert!(!valid_name("foo\u{200f}bar"));
        assert!(!valid_name("foo\u{061c}bar"));
    }

    #[test]
    fn pair_limiter_backs_off_and_warns_on_burst() {
        let mut limiter = PairLimiter::default();
        let ip = Ipv4Addr::new(192, 168, 1, 50);
        for _ in 0..3 {
            assert!(limiter.check_and_record(ip).is_ok());
        }
        let blocked = limiter.check_and_record(ip);
        assert!(blocked.is_err());
        assert!(blocked.unwrap_err().is_some());
    }
}
