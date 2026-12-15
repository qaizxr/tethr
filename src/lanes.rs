//! Bounded, ordered data lanes. Only large payloads are striped. All decisions,
//! headers, checksums and small files remain on the authenticated control stream.
use crate::identity::Wire;
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, BufWriter},
    sync::mpsc,
    task::{JoinHandle, JoinSet},
    time::{Instant, timeout, timeout_at},
};

const MIN_PAYLOAD: usize = 64 * 1024;
const MAX_LANES: u8 = 4;
pub(crate) const LANE_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const LANE_IO_TIMEOUT: Duration = Duration::from_secs(60);
const LANE_FRAME_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) fn count(manifest: &crate::transfer::Manifest) -> u8 {
    // Each extra TLS connection costs a handshake. Count only eligible files.
    let mut bytes = 0u64;
    let mut chunks = 0u64;
    for item in &manifest.items {
        if !item.dir && item.size >= MIN_PAYLOAD as u64 {
            bytes = bytes.saturating_add(item.size);
            chunks += item.size.div_ceil(crate::transfer::MAX_CHUNK as u64);
            if bytes >= 8 << 20 && chunks >= MAX_LANES as u64 {
                return MAX_LANES;
            }
        }
    }
    if bytes >= 8 << 20 { chunks as u8 } else { 0 }
}

/// Sender-side lane handshake: advertise lane count on `stream`, dial all TLS
/// lanes concurrently, and bind each lane in control-key order.
pub(crate) async fn dial<S, F, Fut>(
    stream: &mut S,
    n: u8,
    expected_peer_id: &str,
    dial_one: F,
) -> Result<Vec<Wire>>
where
    S: AsyncReadExt + AsyncWriteExt + Unpin,
    F: Fn() -> Fut,
    Fut: Future<Output = Result<(Wire, String)>> + Send + 'static,
{
    timeout(LANE_HANDSHAKE_TIMEOUT, async {
        stream.write_u8(n).await?;
        stream.flush().await
    })
    .await??;
    if n == 0 {
        return Ok(Vec::new());
    }
    let mut pending = JoinSet::new();
    for _ in 0..n {
        pending.spawn(dial_one());
    }
    let mut lanes = Vec::with_capacity(n as usize);
    let deadline = Instant::now() + LANE_HANDSHAKE_TIMEOUT;
    while let Some(result) = timeout_at(deadline, pending.join_next()).await? {
        let (mut lane, id) = result??;
        ensure!(id == expected_peer_id, "Lane identity mismatch");
        let key = timeout_at(deadline, stream.read_u64()).await??;
        timeout_at(deadline, async {
            lane.write_all(&key.to_be_bytes()).await?;
            lane.flush().await
        })
        .await??;
        lanes.push(lane);
    }
    Ok(lanes)
}

type Key = (String, u64);

#[derive(Default)]
pub(crate) struct Waiting(Mutex<HashMap<Key, oneshot::Sender<Wire>>>);

struct WaitingGuard<'a> {
    map: &'a Mutex<HashMap<Key, oneshot::Sender<Wire>>>,
    keys: Vec<Key>,
}

impl Drop for WaitingGuard<'_> {
    fn drop(&mut self) {
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        for key in &self.keys {
            map.remove(key);
        }
    }
}

impl Waiting {
    pub(crate) fn deliver(&self, id: String, key: u64, wire: Wire) -> Result<()> {
        let tx = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(id, key))
            .context("Unexpected data lane")?;
        tx.send(wire)
            .map_err(|_| anyhow::anyhow!("Transfer expired"))
    }

    pub(crate) async fn accept<S>(&self, s: &mut S, peer: &str) -> Result<Vec<Wire>>
    where
        S: AsyncReadExt + AsyncWriteExt + Unpin,
    {
        let n = timeout(LANE_HANDSHAKE_TIMEOUT, s.read_u8()).await??;
        ensure!(n <= MAX_LANES, "Invalid number of data lanes");
        if n == 0 {
            return Ok(Vec::new());
        }
        let mut keys = Vec::with_capacity(n as usize);
        let mut receivers = Vec::with_capacity(n as usize);
        let mut wire_keys = Vec::with_capacity(n as usize * 8);
        {
            let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
            for _ in 0..n {
                let mut key = rand::random();
                while map.contains_key(&(peer.to_owned(), key)) {
                    key = rand::random();
                }
                let (tx, rx) = oneshot::channel();
                let entry = (peer.to_owned(), key);
                map.insert(entry.clone(), tx);
                keys.push(entry);
                receivers.push(rx);
                wire_keys.extend_from_slice(&key.to_be_bytes());
            }
        }
        let _guard = WaitingGuard { map: &self.0, keys };
        let deadline = Instant::now() + LANE_HANDSHAKE_TIMEOUT;
        timeout_at(deadline, async {
            s.write_all(&wire_keys).await?;
            s.flush().await
        })
        .await??;
        let mut streams = Vec::with_capacity(n as usize);
        for rx in receivers {
            let stream = timeout_at(deadline, rx).await??;
            streams.push(stream);
        }
        Ok(streams)
    }
}

// Reuse storage across lanes without adding another wait to the data path.
#[derive(Clone, Default)]
pub(crate) struct Buffers(Arc<Mutex<Vec<Vec<u8>>>>);

impl Buffers {
    pub fn take(&self, size: usize) -> Vec<u8> {
        let mut bytes = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop()
            .unwrap_or_default();
        bytes.resize(size, 0);
        bytes
    }

    pub fn recycle(&self, bytes: Vec<u8>) {
        let mut free = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if free.len() < 4 {
            free.push(bytes);
        }
    }
}

type LaneError = Arc<Mutex<Option<String>>>;

pub(crate) struct Pool<T> {
    buffers: Buffers,
    channels: Vec<T>,
    next: usize,
    workers: Vec<JoinHandle<()>>,
    error: LaneError,
}

impl<T> Drop for Pool<T> {
    fn drop(&mut self) {
        for task in &self.workers {
            task.abort()
        }
    }
}

impl<T> Pool<T> {
    fn next(&mut self) -> &mut T {
        let i = self.next;
        self.next = (i + 1) % self.channels.len();
        &mut self.channels[i]
    }

    pub fn striped(&self, n: usize) -> bool {
        !self.channels.is_empty() && n >= MIN_PAYLOAD
    }

    fn disconnect_error(&self) -> anyhow::Error {
        if let Some(msg) = self
            .error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            anyhow::anyhow!("Data lane failed: {msg}")
        } else {
            anyhow::anyhow!("Data lane disconnected")
        }
    }
}

pub(crate) enum WriteRequest {
    Frame(Vec<u8>, usize),
    Drained(oneshot::Sender<()>),
}

pub(crate) type Senders = Pool<mpsc::Sender<WriteRequest>>;

#[derive(Clone, Default)]
pub(crate) struct Flushed(Arc<Mutex<(u64, u64)>>);

impl Flushed {
    pub fn take(&self) -> (u64, u64) {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

pub(crate) struct Frame {
    pub bytes: Vec<u8>,
    pub digest: Option<blake3::Hash>,
}

pub(crate) type Receivers = Pool<mpsc::Receiver<Frame>>;

fn record_error(slot: &LaneError, err: anyhow::Error) {
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(format!("{err:#}"));
    }
}

impl Senders {
    pub fn writers(streams: Vec<Wire>, flushed: &Flushed) -> Self {
        let buffers = Buffers::default();
        let error = LaneError::default();
        let mut channels = Vec::with_capacity(streams.len());
        let mut workers = Vec::with_capacity(streams.len());
        for stream in streams {
            let buffers = buffers.clone();
            let flushed = flushed.clone();
            let error = error.clone();
            let (tx, mut rx) = mpsc::channel(1);
            channels.push(tx);
            workers.push(tokio::spawn(async move {
                let mut stream = BufWriter::with_capacity(64 * 1024, stream);
                let run: Result<()> = async {
                    while let Some(request) = rx.recv().await {
                        let (data, logical) = match request {
                            WriteRequest::Frame(data, logical) => (data, logical),
                            WriteRequest::Drained(reply) => {
                                let _ = reply.send(());
                                continue;
                            }
                        };
                        timeout(LANE_IO_TIMEOUT, async {
                            stream.write_all(&(data.len() as u32).to_be_bytes()).await?;
                            stream.write_all(&data).await?;
                            stream.flush().await
                        })
                        .await??;
                        {
                            let mut counts = flushed.0.lock().unwrap_or_else(|e| e.into_inner());
                            counts.0 += logical as u64;
                            counts.1 += data.len() as u64;
                        }
                        buffers.recycle(data);
                    }
                    Ok(())
                }
                .await;
                if let Err(err) = run {
                    record_error(&error, err);
                }
            }));
        }
        Self {
            buffers,
            channels,
            next: 0,
            workers,
            error,
        }
    }

    pub fn buffers(&self) -> Buffers {
        self.buffers.clone()
    }

    pub async fn send(&mut self, data: Vec<u8>, logical: usize) -> Result<()> {
        if self
            .next()
            .send(WriteRequest::Frame(data, logical))
            .await
            .is_err()
        {
            return Err(self.disconnect_error());
        }
        Ok(())
    }

    pub async fn finish(&mut self) -> Result<()> {
        // Keep the TLS connections alive until the peer confirms verification.
        for channel in &self.channels {
            let (tx, rx) = oneshot::channel();
            if channel.send(WriteRequest::Drained(tx)).await.is_err() || rx.await.is_err() {
                return Err(self.disconnect_error());
            }
        }
        Ok(())
    }
}

impl Receivers {
    pub fn readers(streams: Vec<Wire>) -> Self {
        let buffers = Buffers::default();
        let error = LaneError::default();
        let mut channels = Vec::with_capacity(streams.len());
        let mut workers = Vec::with_capacity(streams.len());
        for mut stream in streams {
            let buffers = buffers.clone();
            let error = error.clone();
            let (tx, rx) = mpsc::channel(1);
            channels.push(rx);
            workers.push(tokio::spawn(async move {
                let run: Result<()> = async {
                    loop {
                        let n = timeout(LANE_IO_TIMEOUT, stream.read_u32()).await?? as usize;
                        ensure!(
                            (MIN_PAYLOAD..=crate::transfer::MAX_CHUNK).contains(&n),
                            "Invalid lane frame"
                        );
                        let mut data = buffers.take(n);
                        timeout(LANE_FRAME_TIMEOUT, stream.read_exact(&mut data)).await??;
                        // Full-size frames cannot be compressed. Hash them off the
                        // Tokio worker threads so the ordered writer keeps draining.
                        let (data, digest) = if n == crate::transfer::MAX_CHUNK {
                            tokio::task::spawn_blocking(move || {
                                let digest = blake3::hash(&data);
                                (data, Some(digest))
                            })
                            .await?
                        } else {
                            (data, None)
                        };
                        if tx
                            .send(Frame {
                                bytes: data,
                                digest,
                            })
                            .await
                            .is_err()
                        {
                            return Ok(());
                        }
                    }
                }
                .await;
                if let Err(err) = run {
                    record_error(&error, err);
                }
            }));
        }
        Self {
            buffers,
            channels,
            next: 0,
            workers,
            error,
        }
    }

    pub fn recycle(&self, data: Vec<u8>) {
        self.buffers.recycle(data);
    }

    pub async fn recv(&mut self, n: usize) -> Result<Frame> {
        let Some(frame) = self.next().recv().await else {
            return Err(self.disconnect_error());
        };
        ensure!(frame.bytes.len() == n, "Invalid payload size");
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transfer::{Item, Manifest};

    #[test]
    fn lanes_follow_eligible_bytes() {
        let mut batch = Manifest {
            items: vec![Item {
                path: "test".into(),
                size: 8 << 20,
                dir: false,
                modified: 0,
                hidden: false,
            }],
            skipped: 0,
        };
        assert_eq!(count(&batch), 2);
        batch.items[0].size = 12 << 20;
        assert_eq!(count(&batch), 3);
        batch.items[0].size = 128 << 20;
        assert_eq!(count(&batch), 4);
        batch.items[0].size = (8 << 20) - 1;
        let mut small = batch.items[0].clone();
        small.size = 1024;
        batch.items.push(small);
        assert_eq!(count(&batch), 0);
    }
}
