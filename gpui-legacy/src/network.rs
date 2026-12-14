use crate::{
    adapters::Adapter,
    identity::{Identity, Wire, pairing_code},
    transfer::{
        self as files, Conflict, Control, Manifest, Meter, ReceiveConfig, read_msg, write_msg,
    },
};
use anyhow::{Context, Result, ensure};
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
    sync::{Semaphore, oneshot},
    time::{sleep, timeout},
};

// Legacy wire identifier (pre-Tethr name), kept so upgraded installs can
// still discover/pair with not-yet-upgraded ones during rollout.
const PROTOCOL_VERSION: &str = "Kable/1";
const KEEPALIVE_PING: u8 = 42;
const REUSE: u8 = 0xfe;
const IDLE: Duration = Duration::from_secs(15);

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
    Compared(Peer, Manifest, oneshot::Sender<ComparedDecision>, files::Comparison),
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

struct PeerRegistry {
    trusted: HashSet<String>,
    online: HashMap<String, Peer>,
    pending: HashMap<String, PendingPair>,
    busy: HashSet<String>,
    rates: HashMap<String, (Instant, f64)>,
    idle: HashMap<String, (SocketAddrV4, Instant, Stream)>,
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

    fn disconnect(&mut self, id: &str) {
        self.online.remove(id);
        self.rates.remove(id);
        self.idle.remove(id);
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
            .unwrap()
            .remove_pending(&self.id, self.token);
    }
}

struct OnlineGuard<'a> {
    state: &'a State,
    peer: Peer,
}

impl Drop for OnlineGuard<'_> {
    fn drop(&mut self) {
        self.state.peers.lock().unwrap().disconnect(&self.peer.id);
        self.state.emit(Event::Lost(self.peer.clone()));
    }
}

struct BusyGuard<'a> {
    registry: &'a Mutex<PeerRegistry>,
    id: String,
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.registry.lock().unwrap().busy.remove(&self.id);
    }
}

struct State {
    peers: Mutex<PeerRegistry>,
    idle_slots: Semaphore,
    lanes: crate::lanes::Waiting,
    adapter: Adapter,
    port: u16,
    name: String,
    identity: Identity,
    tx: Sender<Event>,
    slots: Arc<Semaphore>,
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
            idle_slots: Semaphore::new(3),
            lanes: Default::default(),
            adapter,
            port,
            name,
            identity,
            tx,
            slots: Arc::new(Semaphore::new(12)),
        });
        let s = state.clone();
        runtime.spawn(async move {
            if let Err(e) = s.clone().listen().await {
                s.emit(Event::Failure(format!("Could not start server: {e}")))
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
            let task = async {
                let batch = tokio::task::spawn_blocking(move || files::scan(&paths)).await??;
                s.emit(Event::Started {
                    job,
                    peer: peer.clone(),
                    sending: true,
                    count: batch.manifest.items.len(),
                    total: batch.manifest.total(),
                    control: c.clone(),
                    destination: None,
                });
                let mut stream = s.open(&peer, Kind::Send).await?;
                let mut meter = s.meter(job, c.clone());
                let n = crate::lanes::count(&batch.manifest);
                let lanes = crate::lanes::dial(&mut stream, n, &peer.id, || {
                    let state = s.clone();
                    let addr = peer.addr;
                    async move { state.dial(addr, Kind::Lane).await }
                })
                .await?;
                let rate = s
                    .peers
                    .lock()
                    .unwrap()
                    .rates
                    .get(&peer.id)
                    .filter(|(when, _)| when.elapsed() < Duration::from_secs(120))
                    .map(|(_, rate)| *rate);
                if let Some(measured) =
                    files::send_parallel(&mut stream, batch, &mut meter, lanes, rate).await?
                {
                    s.peers
                        .lock()
                        .unwrap()
                        .rates
                        .insert(peer.id.clone(), (Instant::now(), measured));
                }
                s.peers
                    .lock()
                    .unwrap()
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
            let task = async {
                let mut stream = s.open(&peer, Kind::Test).await?;
                let mut meter = s.meter(job, c.clone());
                let data = vec![0; 1024 * 1024];
                let start = Instant::now();
                loop {
                    meter.control.check().await?;
                    stream.write_u32(data.len() as u32).await?;
                    stream.write_all(&data).await?;
                    meter.tick(data.len() as u64, "Network benchmark", 0);
                    if start.elapsed().as_secs() >= 5 || meter.done >= 16 << 30 {
                        break;
                    }
                }
                stream.write_u32(0).await?;
                stream.flush().await?;
                ensure!(stream.read_u64().await? == meter.done, "Benchmark failed");
                let speed = meter.done as f64 / start.elapsed().as_secs_f64();
                s.peers
                    .lock()
                    .unwrap()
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
                    "Discovery unavailable. Connect by IP. {e}"
                )))
            }
        });
        loop {
            let (tcp, from) = listener.accept().await?;
            let std::net::IpAddr::V4(ip) = from.ip() else {
                continue;
            };
            if !self.adapter.contains(ip) {
                continue;
            }
            let Ok(permit) = self.slots.clone().try_acquire_owned() else {
                continue;
            };
            let state = self.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let _ = state.incoming(tcp, ip).await;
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
        loop {
            tokio::select! {
                _ = timer.tick() => {
                    let _ = send.send_to(&packet, (self.adapter.broadcast(), self.port)).await;
                },
                r = listen.recv_from(&mut buf) => {
                    let Ok((n, from)) = r else { continue };
                    let std::net::IpAddr::V4(ip) = from.ip() else { continue };
                    if ip == self.adapter.ip || !self.adapter.contains(ip) { continue }
                    if let Ok(h) = serde_json::from_slice::<Hello>(&buf[..n])
                        && h.validate().is_ok()
                        && h.port == self.port
                    {
                        self.emit(Event::Found(h.name, SocketAddrV4::new(ip, h.port)));
                    }
                }
            }
        }
    }

    async fn dial(&self, addr: SocketAddrV4, kind: Kind) -> Result<(Wire, String)> {
        ensure!(
            self.adapter.contains(*addr.ip()),
            "Use an address on the selected network"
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
        .context("Timed out. Check the cable, port and Windows Firewall.")?
    }

    async fn open(&self, peer: &Peer, kind: Kind) -> Result<Stream> {
        let cached = {
            let mut reg = self.peers.lock().unwrap();
            ensure!(
                reg.online.get(&peer.id).is_some_and(|p| p.addr == peer.addr),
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

    async fn incoming(&self, tcp: tokio::net::TcpStream, ip: Ipv4Addr) -> Result<()> {
        let (mut wire, id, hello) = timeout(Duration::from_secs(10), async {
            let (mut wire, id) = self.identity.handshake(tcp, false).await?;
            let hello: Hello = read_msg(&mut wire, 1024).await?;
            hello.validate()?;
            Ok::<_, anyhow::Error>((wire, id, hello))
        })
        .await??;
        if hello.kind == Kind::Pair {
            write_msg(&mut wire, &self.hello(Kind::Pair)).await?;
            let p = Peer {
                session_only: self.identity.session_only() || hello.session_only,
                id,
                name: hello.name,
                addr: SocketAddrV4::new(ip, hello.port),
            };
            return self.pair(wire, p, false).await;
        }
        let peer = self
            .peers
            .lock()
            .unwrap()
            .online
            .get(&id)
            .cloned()
            .context("Pair first")?;
        ensure!(*peer.addr.ip() == ip, "Reconnect to this device");
        match hello.kind {
            Kind::Pair => unreachable!(),
            Kind::Lane => {
                let key = timeout(Duration::from_secs(5), wire.read_u64()).await??;
                self.lanes.deliver(id, key, wire)
            }
            Kind::Test => self.serve_benchmark(wire).await,
            Kind::Send => self.serve_receive_loop(wire, peer, hello.reuse).await,
        }
    }

    async fn serve_benchmark(&self, wire: Wire) -> Result<()> {
        let mut stream = BufStream::with_capacity(128 * 1024, 128 * 1024, wire);
        timeout(Duration::from_secs(45), async {
            let mut buf = vec![0; 1024 * 1024];
            let mut total = 0;
            loop {
                let n = stream.read_u32().await? as usize;
                if n == 0 {
                    break;
                }
                total += n as u64;
                ensure!(
                    n <= buf.len() && total <= 16 << 30,
                    "Invalid benchmark block"
                );
                stream.read_exact(&mut buf[..n]).await?;
            }
            stream.write_u64(total).await?;
            stream.flush().await?;
            Ok(())
        })
        .await?
    }

    async fn serve_receive_loop(&self, mut wire: Wire, peer: Peer, reuse: bool) -> Result<()> {
        loop {
            let lanes =
                timeout(Duration::from_secs(75), self.lanes.accept(&mut wire, &peer.id)).await??;
            let mut stream = BufStream::with_capacity(128 * 1024, 128 * 1024, wire);
            if !self.receive_offer(&mut stream, &peer, lanes).await? || !reuse {
                return Ok(());
            }
            let Ok(_idle) = self.idle_slots.try_acquire() else {
                return Ok(());
            };
            wire = stream.into_inner();
            if !matches!(timeout(IDLE, wire.read_u8()).await, Ok(Ok(REUSE)))
                || !self
                    .peers
                    .lock()
                    .unwrap()
                    .online
                    .get(&peer.id)
                    .is_some_and(|p| p.addr == peer.addr)
            {
                return Ok(());
            }
            wire.write_u8(REUSE).await?;
            wire.flush().await?;
        }
    }

    async fn receive_offer(
        &self,
        stream: &mut Stream,
        peer: &Peer,
        lanes: Vec<Wire>,
    ) -> Result<bool> {
        let m = timeout(Duration::from_secs(60), files::manifest(stream)).await??;
        let (reply, decision) = oneshot::channel();
        self.emit(Event::Offer(peer.clone(), m.clone(), reply));
        let Ok(Ok(first)) = timeout(Duration::from_secs(300), decision).await else {
            return files::decline(stream, "Transfer declined or expired".into())
                .await
                .map(|_| false);
        };
        let (dir, policy, overrides) = match first {
            OfferDecision::Decline => {
                return files::decline(stream, "Transfer declined".into())
                    .await
                    .map(|_| false);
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
                        return files::decline(stream, "Transfer declined".into())
                            .await
                            .map(|_| false);
                    }
                }
            }
        };
        if !self.peers.lock().unwrap().busy.insert(peer.id.clone()) {
            return files::decline(stream, "Already receiving from this device".into())
                .await
                .map(|_| false);
        }
        let _busy = BusyGuard {
            registry: &self.peers,
            id: peer.id.clone(),
        };
        let job = rand::random();
        let c = Control::default();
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
            .finish(job, c, files::receive_parallel(stream, cfg, &mut meter, lanes))
            .await;
        Ok(success)
    }

    async fn pair(&self, mut wire: Wire, peer: Peer, outbound: bool) -> Result<()> {
        let id = peer.id.clone();
        let token: u64 = rand::random();
        let local_id = self.identity.id();
        let superseded = self
            .peers
            .lock()
            .unwrap()
            .begin_pair(&id, &local_id, outbound, token)?;
        let pending_guard = PendingGuard {
            registry: &self.peers,
            id: id.clone(),
            token,
        };
        let decision = async {
            let code =
                timeout(Duration::from_secs(10), pairing_code(&mut wire, outbound)).await??;
            let local_trusted =
                !peer.session_only && self.peers.lock().unwrap().trusted.contains(&id);
            wire.write_u8(local_trusted as u8).await?;
            let remote_trusted = wire.read_u8().await? == 1;
            let ok = if local_trusted && remote_trusted {
                true
            } else {
                let (reply, rx) = oneshot::channel();
                self.emit(Event::Pair(peer.clone(), code, reply));
                rx.await.unwrap_or(false)
            };
            wire.write_u8(ok as u8).await?;
            ensure!(ok && wire.read_u8().await? == 1, "Pairing declined");
            Ok::<_, anyhow::Error>(())
        };
        let result = if let Some(cancel_rx) = superseded {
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
        result?;
        // Promote atomically from pending -> online, then release pending_guard
        // immediately so `pending` is not held for the hours-long keepalive loop.
        self.peers.lock().unwrap().promote_online(&peer, token);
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
                .unwrap()
                .idle
                .retain(|_, (_, when, _)| when.elapsed() < IDLE);
            let ping = async {
                wire.write_u8(KEEPALIVE_PING).await?;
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
        let outcome = tokio::select! {
            r = task => match r {
                Ok(()) => FinishOutcome::Completed,
                Err(e) if c.is_cancelled() => {
                    let _ = e;
                    FinishOutcome::Cancelled
                }
                Err(e) if is_retryable(&e) => FinishOutcome::Retryable(format!("{e:#}")),
                Err(e) => FinishOutcome::Failed(format!("{e:#}")),
            },
            _ = c.cancelled() => FinishOutcome::Cancelled,
        };
        let success = outcome.is_ok();
        c.finish_clock();
        self.emit(Event::Finished(job, outcome));
        success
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
    !name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control)
}
