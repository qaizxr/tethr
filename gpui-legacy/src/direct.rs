//! Keep the Windows Wi-Fi Direct session alive while Tethr uses its IPv4 adapter.
use anyhow::{Context, Result, bail};
use tethr::adapters::{self, Adapter, LinkKind};
use std::{
    net::Ipv4Addr,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::{
    Devices::{Enumeration::DeviceInformation, WiFiDirect::WiFiDirectDevice},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

pub struct Device {
    pub id: String,
    pub name: String,
}

/// RAII guard keeping the WinRT `WiFiDirectDevice` open. Dropping closes it cleanly.
pub struct Session {
    _hold: mpsc::Sender<()>,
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
    },
    Picking(Vec<Device>),
    Connecting {
        started: Instant,
        rx: mpsc::Receiver<Result<(Adapter, Session)>>,
    },
}

impl DirectPicker {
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
        *self = Self::Closed;
    }

    pub fn search(&mut self) {
        let (tx, rx) = mpsc::channel();
        *self = Self::Searching {
            started: Instant::now(),
            rx,
        };
        spawn_winrt(tx, discover_devices);
    }

    pub fn connect(&mut self, id: String) {
        let (tx, rx) = mpsc::channel();
        *self = Self::Connecting {
            started: Instant::now(),
            rx,
        };
        spawn_winrt(tx, move |tx| connect_device(id, tx));
    }

    pub fn poll(&mut self) -> Option<DirectEvent> {
        let timeout = Duration::from_secs(45);
        match self {
            Self::Closed | Self::Picking(_) => None,
            Self::Searching { started, rx } => match rx.try_recv() {
                Ok(Ok(devices)) => {
                    *self = Self::Picking(devices);
                    Some(DirectEvent::DevicesUpdated)
                }
                Ok(Err(err)) => {
                    *self = Self::Closed;
                    Some(DirectEvent::Failed(err))
                }
                Err(mpsc::TryRecvError::Empty) if started.elapsed() < timeout => None,
                Err(_) => {
                    *self = Self::Closed;
                    Some(DirectEvent::Failed(anyhow::anyhow!(
                        "Wi-Fi Direct did not respond. Check pairing in Windows Settings."
                    )))
                }
            },
            Self::Connecting { started, rx } => match rx.try_recv() {
                Ok(Ok((adapter, session))) => {
                    *self = Self::Closed;
                    Some(DirectEvent::Connected(adapter, session))
                }
                Ok(Err(err)) => {
                    *self = Self::Closed;
                    Some(DirectEvent::Failed(err))
                }
                Err(mpsc::TryRecvError::Empty) if started.elapsed() < timeout => None,
                Err(_) => {
                    *self = Self::Closed;
                    Some(DirectEvent::Failed(anyhow::anyhow!(
                        "Wi-Fi Direct did not respond. Check pairing in Windows Settings."
                    )))
                }
            },
        }
    }
}

fn spawn_winrt<T: Send + 'static>(
    tx: mpsc::Sender<Result<T>>,
    work: impl FnOnce(&mpsc::Sender<Result<T>>) -> Result<()> + Send + 'static,
) {
    std::thread::spawn(move || {
        // All WinRT objects are created and released on this worker.
        if let Err(err) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
            let _ = tx.send(Err(err.into()));
            return;
        }
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&tx)));
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                let _ = tx.send(Err(err));
            }
            Err(_) => {
                let _ = tx.send(Err(anyhow::anyhow!(
                    "Wi-Fi Direct encountered an unexpected Windows error."
                )));
            }
        }
        unsafe { RoUninitialize() }
    });
}

fn discover_devices(tx: &mpsc::Sender<Result<Vec<Device>>>) -> Result<()> {
    let selector = WiFiDirectDevice::GetDeviceSelector()?;
    let list = DeviceInformation::FindAllAsyncAqsFilter(&selector)?.join()?;
    let mut devices = Vec::new();
    for i in 0..list.Size()? {
        let info = list.GetAt(i)?;
        devices.push(Device {
            id: info.Id()?.to_string(),
            name: info.Name()?.to_string(),
        });
    }
    let _ = tx.send(Ok(devices));
    Ok(())
}

fn connect_device(id: String, tx: &mpsc::Sender<Result<(Adapter, Session)>>) -> Result<()> {
    struct CloseOnDrop(WiFiDirectDevice);
    impl Drop for CloseOnDrop {
        fn drop(&mut self) {
            let _ = self.0.Close();
        }
    }
    let device = CloseOnDrop(
        WiFiDirectDevice::FromIdAsync(&id.into())?
            .join()
            .context("Could not connect. Check Wi-Fi Direct pairing on both PCs")?,
    );
    let endpoints = device.0.GetConnectionEndpointPairs()?;
    let mut pairs = Vec::new();
    for i in 0..endpoints.Size()? {
        let pair = endpoints.GetAt(i)?;
        let local = pair.LocalHostName()?.CanonicalName()?.to_string();
        let remote = pair.RemoteHostName()?.CanonicalName()?.to_string();
        if let (Ok(local), Ok(remote)) = (local.parse::<Ipv4Addr>(), remote.parse::<Ipv4Addr>()) {
            pairs.push((local, remote));
        }
    }
    for _ in 0..20 {
        if let Some(mut adapter) = adapters::list()?.into_iter().find(|a| {
            pairs
                .iter()
                .any(|&(local, remote)| local == a.ip && a.contains(remote))
        }) {
            adapter.kind = LinkKind::Wifi;
            let (hold, release) = mpsc::channel();
            if tx.send(Ok((adapter, Session { _hold: hold }))).is_ok() {
                let _ = release.recv();
            }
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    bail!("Windows did not provide a Wi-Fi Direct IPv4 connection. Try regular Wi-Fi.")
}
