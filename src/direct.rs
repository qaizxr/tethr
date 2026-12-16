//! Keep the Windows Wi-Fi Direct session alive while Tethr uses its IPv4 adapter.
use anyhow::{Context, Result, bail};
use std::{
    net::Ipv4Addr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use tethr::adapters::{self, Adapter, LinkKind};
use windows::{
    Devices::{Enumeration::DeviceInformation, WiFiDirect::WiFiDirectDevice},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

const DIRECT_TIMEOUT: Duration = Duration::from_secs(45);
const CANCEL_POLL_STEP: Duration = Duration::from_millis(50);
const SESSION_DROP_TIMEOUT: Duration = Duration::from_secs(3);

pub struct Device {
    pub id: String,
    pub name: String,
}

/// RAII guard keeping the WinRT `WiFiDirectDevice` open. Dropping signals the
/// owner thread to close the device and waits for `Close()` + `RoUninitialize()`.
pub struct Session {
    hold: Option<mpsc::Sender<()>>,
    closed: Option<mpsc::Receiver<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    fn disarm(&mut self) {
        self.hold.take();
        self.closed.take();
        self.thread.take();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Signal the WinRT owner thread to close WiFiDirectDevice and uninitialize WinRT.
        self.hold.take();
        // Wait with a bounded timeout for Close() + RoUninitialize() to finish,
        // then join the worker thread deterministically without hanging the UI.
        if let Some(closed) = self.closed.take() {
            let finished = matches!(
                closed.recv_timeout(SESSION_DROP_TIMEOUT),
                Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected)
            );
            if finished && let Some(handle) = self.thread.take() {
                let _ = handle.join();
            }
        } else if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

pub enum DirectEvent {
    DevicesUpdated,
    Connected(Adapter, Session),
    Failed(anyhow::Error),
}

#[derive(Default)]
pub enum DirectPicker {
    #[default]
    Closed,
    Searching {
        started: Instant,
        rx: mpsc::Receiver<Result<Vec<Device>>>,
        cancel: Arc<AtomicBool>,
    },
    Picking(Vec<Device>),
    Connecting {
        started: Instant,
        rx: mpsc::Receiver<Result<(Adapter, Session)>>,
        cancel: Arc<AtomicBool>,
    },
}

impl Drop for DirectPicker {
    fn drop(&mut self) {
        self.cancel_active();
    }
}

impl DirectPicker {
    fn cancel_active(&self) {
        match self {
            Self::Searching { cancel, .. } | Self::Connecting { cancel, .. } => {
                cancel.store(true, Ordering::Release);
            }
            Self::Closed | Self::Picking(_) => {}
        }
    }

    pub fn is_open(&self) -> bool {
        !matches!(self, Self::Closed)
    }

    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Searching { .. } | Self::Connecting { .. })
    }

    pub fn devices(&self) -> Option<&[Device]> {
        match self {
            Self::Picking(list) => Some(list),
            _ => None,
        }
    }

    pub fn close(&mut self) {
        self.cancel_active();
        *self = Self::Closed;
    }

    pub fn search(&mut self) {
        if matches!(self, Self::Searching { .. }) {
            return;
        }
        self.cancel_active();
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let started = Instant::now();
        let deadline = started + DIRECT_TIMEOUT;
        *self = Self::Searching {
            started,
            rx,
            cancel,
        };
        spawn_winrt(tx, move |tx, _, _| {
            discover_devices(tx, &worker_cancel, deadline)
        });
    }

    pub fn connect(&mut self, id: String) {
        if matches!(self, Self::Connecting { .. }) {
            return;
        }
        self.cancel_active();
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let started = Instant::now();
        let deadline = started + DIRECT_TIMEOUT;
        *self = Self::Connecting {
            started,
            rx,
            cancel,
        };
        spawn_winrt(tx, move |tx, closed_rx, handle_rx| {
            connect_device(id, tx, &worker_cancel, deadline, closed_rx, handle_rx)
        });
    }

    pub fn poll(&mut self) -> Option<DirectEvent> {
        match self {
            Self::Closed | Self::Picking(_) => None,
            Self::Searching {
                started,
                rx,
                cancel,
            } => match rx.try_recv() {
                Ok(Ok(devices)) => {
                    *self = Self::Picking(devices);
                    Some(DirectEvent::DevicesUpdated)
                }
                Ok(Err(err)) => {
                    *self = Self::Closed;
                    Some(DirectEvent::Failed(err))
                }
                Err(mpsc::TryRecvError::Empty) if started.elapsed() < DIRECT_TIMEOUT => None,
                Err(_) => {
                    cancel.store(true, Ordering::Release);
                    *self = Self::Closed;
                    Some(DirectEvent::Failed(anyhow::anyhow!(
                        "Wi-Fi Direct did not respond. Check pairing in Windows Settings."
                    )))
                }
            },
            Self::Connecting {
                started,
                rx,
                cancel,
            } => match rx.try_recv() {
                Ok(Ok((adapter, session))) => {
                    *self = Self::Closed;
                    Some(DirectEvent::Connected(adapter, session))
                }
                Ok(Err(err)) => {
                    *self = Self::Closed;
                    Some(DirectEvent::Failed(err))
                }
                Err(mpsc::TryRecvError::Empty) if started.elapsed() < DIRECT_TIMEOUT => None,
                Err(_) => {
                    cancel.store(true, Ordering::Release);
                    *self = Self::Closed;
                    Some(DirectEvent::Failed(anyhow::anyhow!(
                        "Wi-Fi Direct did not respond. Check pairing in Windows Settings."
                    )))
                }
            },
        }
    }
}

/// Convert a WinRT `windows::core::Error` into a plain `String`-backed `anyhow::Error`
/// on the WinRT thread so its `IRestrictedErrorInfo` COM reference is released before
/// crossing threads or calling `RoUninitialize()`.
fn winrt_err(err: windows::core::Error) -> anyhow::Error {
    let msg = err.to_string();
    drop(err);
    anyhow::anyhow!(msg)
}

macro_rules! await_winrt {
    ($op:expr, $cancel:expr, $deadline:expr, $on_abandoned:expr) => {{
        let op = $op.map_err(winrt_err)?;
        let (done_tx, done_rx) = mpsc::channel();
        op.when(move |res| {
            let mapped = res.map_err(winrt_err);
            if let Err(mpsc::SendError(Ok(val))) = done_tx.send(mapped) {
                ($on_abandoned)(val);
            }
        })
        .map_err(winrt_err)?;
        loop {
            if $cancel.load(Ordering::Acquire) {
                let _ = op.Cancel();
                if let Ok(Ok(val)) = done_rx.recv_timeout(Duration::from_millis(200)) {
                    ($on_abandoned)(val);
                }
                bail!("Wi-Fi Direct operation cancelled.");
            }
            let remaining = $deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                let _ = op.Cancel();
                if let Ok(Ok(val)) = done_rx.recv_timeout(Duration::from_millis(200)) {
                    ($on_abandoned)(val);
                }
                bail!("Wi-Fi Direct did not respond. Check pairing in Windows Settings.");
            }
            let step = remaining.min(CANCEL_POLL_STEP);
            match done_rx.recv_timeout(step) {
                Ok(res) => break res?,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    bail!("Wi-Fi Direct operation stopped unexpectedly.");
                }
            }
        }
    }};
}

fn spawn_winrt<T: Send + 'static>(
    tx: mpsc::Sender<Result<T>>,
    work: impl FnOnce(
        &mpsc::Sender<Result<T>>,
        mpsc::Receiver<()>,
        mpsc::Receiver<JoinHandle<()>>,
    ) -> Result<()>
    + Send
    + 'static,
) {
    let (closed_tx, closed_rx) = mpsc::channel::<()>();
    let (handle_tx, handle_rx) = mpsc::channel::<JoinHandle<()>>();
    let handle = std::thread::spawn(move || {
        // Dropped strictly after RoUninitialize() so Session::drop knows teardown finished.
        let closed_signal = closed_tx;
        // All WinRT objects are created and released on this worker.
        if let Err(err) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
            let _ = tx.send(Err(winrt_err(err)));
            drop(closed_signal);
            return;
        }
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            work(&tx, closed_rx, handle_rx)
        }));
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                // Flatten to a String before crossing threads and calling RoUninitialize().
                let msg = format!("{err:#}");
                drop(err);
                let _ = tx.send(Err(anyhow::anyhow!(msg)));
            }
            Err(_) => {
                let _ = tx.send(Err(anyhow::anyhow!(
                    "Wi-Fi Direct encountered an unexpected Windows error."
                )));
            }
        }
        unsafe { RoUninitialize() };
        drop(closed_signal);
    });
    let _ = handle_tx.send(handle);
}

fn discover_devices(
    tx: &mpsc::Sender<Result<Vec<Device>>>,
    cancel: &AtomicBool,
    deadline: Instant,
) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        return Ok(());
    }
    let selector = WiFiDirectDevice::GetDeviceSelector().map_err(winrt_err)?;
    let list = await_winrt!(
        DeviceInformation::FindAllAsyncAqsFilter(&selector),
        cancel,
        deadline,
        |_| {}
    );
    let mut devices = Vec::new();
    let count = list.Size().map_err(winrt_err)?;
    for i in 0..count {
        if cancel.load(Ordering::Acquire) {
            return Ok(());
        }
        let info = list.GetAt(i).map_err(winrt_err)?;
        devices.push(Device {
            id: info.Id().map_err(winrt_err)?.to_string(),
            name: info.Name().map_err(winrt_err)?.to_string(),
        });
    }
    if !cancel.load(Ordering::Acquire) {
        let _ = tx.send(Ok(devices));
    }
    Ok(())
}

fn connect_device(
    id: String,
    tx: &mpsc::Sender<Result<(Adapter, Session)>>,
    cancel: &AtomicBool,
    deadline: Instant,
    closed_rx: mpsc::Receiver<()>,
    handle_rx: mpsc::Receiver<JoinHandle<()>>,
) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        return Ok(());
    }
    struct CloseOnDrop(WiFiDirectDevice);
    impl Drop for CloseOnDrop {
        fn drop(&mut self) {
            let _ = self.0.Close();
        }
    }
    let raw_device = (|| -> Result<WiFiDirectDevice> {
        let dev = await_winrt!(
            WiFiDirectDevice::FromIdAsync(&id.into()),
            cancel,
            deadline,
            |dev: WiFiDirectDevice| {
                let _ = dev.Close();
            }
        );
        Ok(dev)
    })()
    .context("Could not connect. Check Wi-Fi Direct pairing on both PCs")?;
    let device = CloseOnDrop(raw_device);
    if cancel.load(Ordering::Acquire) {
        return Ok(());
    }
    let endpoints = device.0.GetConnectionEndpointPairs().map_err(winrt_err)?;
    let mut pairs = Vec::new();
    let count = endpoints.Size().map_err(winrt_err)?;
    for i in 0..count {
        if cancel.load(Ordering::Acquire) {
            return Ok(());
        }
        let pair = endpoints.GetAt(i).map_err(winrt_err)?;
        let local = pair
            .LocalHostName()
            .map_err(winrt_err)?
            .CanonicalName()
            .map_err(winrt_err)?
            .to_string();
        let remote = pair
            .RemoteHostName()
            .map_err(winrt_err)?
            .CanonicalName()
            .map_err(winrt_err)?
            .to_string();
        if let (Ok(local), Ok(remote)) = (local.parse::<Ipv4Addr>(), remote.parse::<Ipv4Addr>()) {
            pairs.push((local, remote));
        }
    }
    if pairs.is_empty() {
        bail!("Couldn’t create a direct wireless link. Try using the same Wi-Fi network instead.");
    }
    for attempt in 0..20 {
        if cancel.load(Ordering::Acquire) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            bail!("Wi-Fi Direct did not respond. Check pairing in Windows Settings.");
        }
        if let Some(mut adapter) = adapters::list()?.into_iter().find(|a| {
            pairs
                .iter()
                .any(|&(local, remote)| local == a.ip && a.contains(remote))
        }) {
            if cancel.load(Ordering::Acquire) {
                return Ok(());
            }
            adapter.kind = LinkKind::Wifi;
            let thread = handle_rx.recv_timeout(Duration::from_secs(1)).ok();
            let (hold, release) = mpsc::channel();
            let session = Session {
                hold: Some(hold),
                closed: Some(closed_rx),
                thread,
            };
            match tx.send(Ok((adapter, session))) {
                Ok(()) => {
                    let _ = release.recv();
                }
                Err(mpsc::SendError(Ok((_, mut session)))) => {
                    // Caller closed before receiving; disarm so we never wait on ourselves.
                    session.disarm();
                }
                Err(_) => {}
            }
            return Ok(());
        }
        if attempt + 1 < 20 {
            for _ in 0..5 {
                if cancel.load(Ordering::Acquire) {
                    return Ok(());
                }
                if Instant::now() >= deadline {
                    bail!("Wi-Fi Direct did not respond. Check pairing in Windows Settings.");
                }
                std::thread::sleep(CANCEL_POLL_STEP);
            }
        }
    }
    bail!("Couldn’t create a direct wireless link. Try using the same Wi-Fi network instead.")
}
