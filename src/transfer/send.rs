use super::{
    ABORT_DIGEST, Batch, MAX_CHUNK, MAX_MESSAGE, MIN_CHUNK, Meter, Reply, Resume, SKIP_OFFSET,
    SMALL_FILE_MAX,
    fs::stamp,
    hash::{file_workers, hash_prefix, hash_prefix_cancel},
    meter::Delivery,
    read_msg, write_msg,
};
use anyhow::{Result, bail, ensure};
use rayon::prelude::*;
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{Read, Seek},
    os::windows::fs::MetadataExt,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

// On fast links the extra compression/decompression path cost more than a raw
// transfer in the 256 MiB loopback audit. Prefer a recent measurement over
// the adapter's advertised speed. Unknown and slower paths still sample data.
const FAST_RATE: f64 = (350 << 20) as f64;

// Queue pressure reflects how fast the encrypted sockets can drain. Leave
// congestion control to TCP and adjust only application frame size.
struct ChunkSize {
    target: Arc<AtomicUsize>,
    fast: usize,
}

impl ChunkSize {
    fn new() -> Self {
        Self {
            target: Arc::new(AtomicUsize::new(MAX_CHUNK)),
            fast: 0,
        }
    }

    fn observe(&mut self, wait: Duration, bytes: usize) {
        let size = self.target.load(Ordering::Relaxed);
        if bytes != size {
            return;
        }
        // Wait for two full rotations of the four lanes before growing again.
        self.fast = if wait < Duration::from_millis(10) {
            self.fast + 1
        } else {
            0
        };
        let next = if wait >= Duration::from_millis(120) {
            (size / 2).max(MIN_CHUNK)
        } else if self.fast >= 8 {
            self.fast = 0;
            (size * 2).min(MAX_CHUNK)
        } else {
            size
        };
        self.target.store(next, Ordering::Relaxed);
    }
}

fn try_compression(data: &[u8]) -> bool {
    // Sample across the frame before spending CPU on a full multi-MiB frame.
    if data.len() < 128 << 10 {
        return true;
    }
    let mut sample = [0u8; 16 << 10];
    for (i, part) in sample.chunks_mut(4096).enumerate() {
        let start = (data.len() - 4096) * i / 3;
        part.copy_from_slice(&data[start..start + 4096]);
    }
    zstd::bulk::compress(&sample, 1).is_ok_and(|v| v.len() < sample.len() * 98 / 100)
}

fn compression_candidate(size: u64, bytes_per_second: Option<f64>) -> bool {
    size >= SMALL_FILE_MAX && bytes_per_second.is_none_or(|r| r < FAST_RATE)
}

struct SmallFile {
    file: File,
    before: fs::Metadata,
    bytes: Vec<u8>,
    digest: blake3::Hash,
}

fn read_small(path: &Path, size: u64, modified: i64) -> Option<SmallFile> {
    let mut file = File::open(path).ok()?;
    let before = file.metadata().ok()?;
    if before.len() != size || stamp(&before) != modified {
        return None;
    }
    let mut bytes = vec![0; size as usize];
    file.read_exact(&mut bytes).ok()?;
    let digest = blake3::hash(&bytes);
    Some(SmallFile {
        file,
        before,
        bytes,
        digest,
    })
}

// The worker owns the sequential file cursor after resume negotiation. A bounded
// queue overlaps disk reads and chunk checksums with the ordered file hash.
fn read_ahead(
    mut file: File,
    mut remaining: u64,
    buffers: crate::lanes::Buffers,
    chunk: Arc<AtomicUsize>,
) -> tokio::sync::mpsc::Receiver<(Vec<u8>, blake3::Hash)> {
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    tokio::task::spawn_blocking(move || {
        while remaining > 0 && !tx.is_closed() {
            let len = remaining.min(chunk.load(Ordering::Relaxed) as u64) as usize;
            let mut data = buffers.take(len);
            if file.read_exact(&mut data).is_err() {
                break;
            }
            let digest = blake3::hash(&data);
            if tx.blocking_send((data, digest)).is_err() {
                break;
            }
            remaining -= len as u64;
        }
    });
    rx
}

async fn negotiate_resumes<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    batch: &Batch,
    control: &super::Control,
) -> Result<Vec<Resume>> {
    write_msg(s, &batch.manifest).await?;
    let mut inspected = false;
    loop {
        match read_msg(s, MAX_MESSAGE).await? {
            Reply::Decline(reason) => bail!("{reason}"),
            Reply::Accept(v) => return Ok(v),
            Reply::Inspect(ids) => {
                ensure!(
                    !inspected && ids.len() <= batch.paths.len(),
                    "Invalid comparison request"
                );
                inspected = true;
                let mut prev = None;
                let mut targets = Vec::with_capacity(ids.len());
                for idx in ids {
                    ensure!(
                        idx < batch.paths.len() && prev.is_none_or(|p| idx > p),
                        "Invalid file index"
                    );
                    prev = Some(idx);
                    targets.push((batch.paths[idx].clone(), batch.manifest.items[idx].size));
                }
                let cancel = control.cancel_flag();
                let values = tokio::task::spawn_blocking(move || -> Result<Vec<String>> {
                    let mut values = Vec::with_capacity(targets.len());
                    for (path, size) in targets {
                        if cancel.load(Ordering::Relaxed) {
                            bail!("Cancelled");
                        }
                        let hash = File::open(&path)
                            .ok()
                            .and_then(|mut file| {
                                hash_prefix_cancel(&mut file, size, Some(&cancel)).ok()
                            })
                            .map(|h| h.finalize().to_hex().to_string())
                            .unwrap_or_default();
                        values.push(hash);
                    }
                    Ok(values)
                })
                .await??;
                write_msg(s, &values).await?;
            }
        }
    }
}

pub(crate) async fn send_parallel<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    batch: Batch,
    meter: &mut Meter,
    lanes: Vec<crate::identity::Wire>,
    recent_rate: Option<f64>,
) -> Result<Option<f64>> {
    let mut delivery = Delivery::default();
    let mut writers = crate::lanes::Senders::writers(lanes, &delivery.lanes);
    let resumes = negotiate_resumes(s, &batch, &meter.control).await?;
    meter.begin(&batch.manifest, &resumes)?;
    let mut buf = Vec::new();
    let buffers = writers.buffers();
    let mut chunk = ChunkSize::new();
    let mut small = VecDeque::<Option<SmallFile>>::new();
    let mut compressor = zstd::bulk::Compressor::new(1)?;
    'files: for (idx, ((item, path), resume)) in batch
        .manifest
        .items
        .iter()
        .zip(&batch.paths)
        .zip(&resumes)
        .enumerate()
    {
        meter.control.check().await?;
        if item.dir || resume.skip {
            continue;
        }
        delivery.last_item = idx;
        if small.is_empty() && item.size <= SMALL_FILE_MAX && resume.offset == 0 {
            let jobs: Vec<_> = (idx..batch.paths.len())
                .take(32)
                .take_while(|&i| {
                    let it = &batch.manifest.items[i];
                    !it.dir
                        && it.size <= SMALL_FILE_MAX
                        && !resumes[i].skip
                        && resumes[i].offset == 0
                })
                .map(|i| {
                    let it = &batch.manifest.items[i];
                    (batch.paths[i].clone(), it.size, it.modified)
                })
                .collect();
            if jobs.len() >= 4 {
                small = tokio::task::spawn_blocking(move || {
                    file_workers().install(|| {
                        jobs.par_iter()
                            .map(|(p, n, t)| read_small(p, *n, *t))
                            .collect()
                    })
                })
                .await?;
            }
        }
        if let Some(Some(prepared)) = small.pop_front() {
            let after = prepared.file.metadata()?;
            if prepared.before.last_write_time() != after.last_write_time()
                || after.len() != item.size
            {
                s.write_u64(SKIP_OFFSET).await?;
                continue;
            }
            s.write_u64(0).await?;
            if item.size != 0 {
                s.write_u32(item.size as u32).await?;
                s.write_u32(item.size as u32).await?;
                s.write_all(prepared.digest.as_bytes()).await?;
                s.write_all(&prepared.bytes).await?;
            }
            s.write_all(prepared.digest.as_bytes()).await?;
            delivery.inline(prepared.bytes.len(), prepared.bytes.len());
            if delivery.buffered >= 128 << 10 {
                s.flush().await?;
                delivery.record(meter, &batch.manifest, true);
            }
            continue;
        }
        // A source may disappear or change while the receiver reviews the offer.
        // Reserve SKIP_OFFSET as a skip marker, outside the valid offset range.
        let Ok(mut src) = File::open(path) else {
            s.write_u64(SKIP_OFFSET).await?;
            continue;
        };
        let before = src.metadata()?;
        if before.len() != item.size || stamp(&before) != item.modified {
            s.write_u64(SKIP_OFFSET).await?;
            continue;
        }
        ensure!(resume.offset <= item.size, "Invalid resume position");
        let mut hash = hash_prefix(&mut src, resume.offset)?;
        let mut pos = resume.offset;
        if pos > 0 && resume.prefix != Some(*hash.finalize().as_bytes()) {
            meter.restart_prefix(pos, &item.path, idx);
            pos = 0;
            src.rewind()?;
            hash.reset();
        }
        s.write_u64(pos).await?;
        let rate = delivery.rate(meter).or(recent_rate);
        let mut compress = compression_candidate(item.size, rate);
        let remaining = item.size - pos;
        let mut ahead = if remaining > MAX_CHUNK as u64 {
            Some(read_ahead(
                src.try_clone()?,
                remaining,
                buffers.clone(),
                chunk.target.clone(),
            ))
        } else {
            None
        };
        while pos < item.size {
            meter.control.check().await?;
            let mut n = (item.size - pos).min(MAX_CHUNK as u64) as usize;
            let digest = if let Some(rx) = &mut ahead {
                let Some((data, digest)) = rx.recv().await else {
                    s.write_u32(0).await?;
                    continue 'files;
                };
                n = data.len();
                buf = data;
                hash.update(&buf);
                digest
            } else {
                if buf.is_empty() {
                    buf = buffers.take(n);
                } else if buf.len() < n {
                    buf.resize(n, 0);
                }
                if src.read_exact(&mut buf[..n]).is_err() {
                    s.write_u32(0).await?;
                    continue 'files;
                }
                hash.update(&buf[..n]);
                if pos == 0 {
                    hash.finalize()
                } else {
                    blake3::hash(&buf[..n])
                }
            };
            let raw = &buf[..n];
            if compress && pos == item.size - remaining {
                compress = try_compression(raw);
            }
            let packed = if compress {
                compressor.compress(raw)?
            } else {
                vec![]
            };
            compress &= packed.len() < n * 9 / 10;
            let data = if compress { packed.as_slice() } else { raw };
            s.write_u32(n as u32).await?;
            s.write_u32(data.len() as u32).await?;
            s.write_all(digest.as_bytes()).await?;
            let flushed = if writers.striped(data.len()) {
                s.flush().await?;
                let payload = if compress {
                    packed
                } else {
                    buf.truncate(n);
                    std::mem::take(&mut buf)
                };
                let started = Instant::now();
                writers.send(payload, n).await?;
                chunk.observe(started.elapsed(), n);
                true
            } else {
                s.write_all(data).await?;
                delivery.inline(n, data.len());
                let flush = delivery.buffered >= 128 << 10;
                if flush {
                    s.flush().await?;
                }
                flush
            };
            delivery.record(meter, &batch.manifest, flushed);
            if ahead.is_some() && !buf.is_empty() {
                buffers.recycle(std::mem::take(&mut buf));
            }
            pos += n as u64;
        }
        let after = src.metadata()?;
        if before.last_write_time() != after.last_write_time() || before.len() != after.len() {
            s.write_all(&ABORT_DIGEST).await?;
            continue;
        }
        s.write_all(hash.finalize().as_bytes()).await?;
    }
    s.flush().await?;
    writers.finish().await?;
    delivery.record(meter, &batch.manifest, true);
    let measured = delivery.rate(meter);
    let receipt: String = read_msg(s, 4096).await?;
    ensure!(receipt == "verified", "{}", receipt);
    Ok(measured)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_size_backs_off_and_recovers_gradually() {
        let mut size = ChunkSize::new();
        for _ in 0..5 {
            size.observe(
                Duration::from_millis(150),
                size.target.load(Ordering::Relaxed),
            );
        }
        assert_eq!(size.target.load(Ordering::Relaxed), MIN_CHUNK);
        for _ in 0..7 {
            size.observe(Duration::ZERO, MIN_CHUNK);
        }
        assert_eq!(size.target.load(Ordering::Relaxed), MIN_CHUNK);
        size.observe(Duration::ZERO, MIN_CHUNK);
        assert_eq!(size.target.load(Ordering::Relaxed), 1 << 20);
        for _ in 0..32 {
            size.observe(Duration::ZERO, size.target.load(Ordering::Relaxed));
        }
        assert_eq!(size.target.load(Ordering::Relaxed), MAX_CHUNK);
    }

    #[test]
    fn compression_sample_distinguishes_noise_and_repetition() {
        let mut data = vec![0; 256 << 10];
        assert!(try_compression(&data));
        let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(7);
        rand::RngCore::fill_bytes(&mut rng, &mut data);
        assert!(!try_compression(&data));
    }

    #[test]
    fn measured_rate_controls_compression() {
        assert!(compression_candidate(1 << 20, None));
        assert!(compression_candidate(1 << 20, Some(100. * 1048576.)));
        assert!(!compression_candidate(1 << 20, Some(500. * 1048576.)));
        assert!(!compression_candidate(4096, None));
    }
}
