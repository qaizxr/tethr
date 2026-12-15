use super::{
    ABORT_DIGEST, Batch, Control, MAX_CHUNK, MAX_MESSAGE, Meter, Reply, Resume, SKIP_OFFSET,
    SMALL_FILE_MAX,
    fs::{open_safe_readonly, stamp},
    hash::{file_workers, hash_prefix_cancel},
    meter::Delivery,
    read_msg, write_msg,
};
use anyhow::{Result, bail, ensure};
use rayon::prelude::*;
use std::{
    collections::VecDeque,
    fs::{self, File},
    future::Future,
    io::{Read, Seek},
    os::windows::fs::MetadataExt,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

// On fast links the extra compression/decompression path cost more than a raw
// transfer in the 256 MiB loopback audit. Prefer a recent measurement over
// the adapter's advertised speed. Unknown and slower paths still sample data.
const FAST_RATE: f64 = (350 << 20) as f64;
const IO_TIMEOUT: Duration = Duration::from_secs(60);
const OFFER_REPLY_TIMEOUT: Duration = Duration::from_secs(330);
const RECEIPT_TIMEOUT: Duration = Duration::from_secs(120);

async fn io_op<T>(
    control: &Control,
    dur: Duration,
    fut: impl Future<Output = Result<T>>,
) -> Result<T> {
    tokio::select! {
        biased;
        _ = control.cancelled() => bail!("Cancelled"),
        res = tokio::time::timeout(dur, fut) => res?,
    }
}

// Frames are always MAX_CHUNK except for a file's tail. Shrinking frames
// when the lane queue waits is counterproductive: that wait is expected
// whenever the link (not the CPU) is the bottleneck, and smaller frames
// only multiply per-chunk hashing, spawn, flush and header overheads.
// TCP congestion control handles slow links; cancellation stays responsive
// because every write runs under io_op's cancel select.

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
    let (mut file, len) = open_safe_readonly(path, false).ok()?;
    let before = file.metadata().ok()?;
    if len != size || before.len() != size || stamp(&before) != modified {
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
    cancel: Arc<AtomicBool>,
) -> tokio::sync::mpsc::Receiver<(Vec<u8>, blake3::Hash)> {
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    tokio::task::spawn_blocking(move || {
        while remaining > 0 && !tx.is_closed() && !cancel.load(Ordering::Acquire) {
            let len = remaining.min(MAX_CHUNK as u64) as usize;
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
    control: &Control,
) -> Result<Vec<Resume>> {
    io_op(control, IO_TIMEOUT, write_msg(s, &batch.manifest)).await?;
    let mut inspected = false;
    loop {
        match io_op(control, OFFER_REPLY_TIMEOUT, read_msg(s, MAX_MESSAGE)).await? {
            Reply::Decline(reason) => bail!("{reason}"),
            Reply::Accept(v) => return Ok(v.0),
            Reply::Inspect(ids) => {
                let ids = ids.0;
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
                    targets.push(batch.paths[idx].clone());
                }
                let cancel = control.cancel_flag();
                let values = tokio::task::spawn_blocking(move || -> Result<Vec<String>> {
                    let mut values = Vec::with_capacity(targets.len());
                    for path in targets {
                        if cancel.load(Ordering::Acquire) {
                            bail!("Cancelled");
                        }
                        // Hash the file's current length so grown files are never
                        // truncated to the older manifest size during comparison.
                        let hash = match open_safe_readonly(&path, false) {
                            Ok((mut file, len)) => {
                                match hash_prefix_cancel(&mut file, len, Some(&cancel)) {
                                    Ok(h) => h.finalize().to_hex().to_string(),
                                    Err(_) if cancel.load(Ordering::Acquire) => bail!("Cancelled"),
                                    Err(_) => String::new(),
                                }
                            }
                            Err(_) => String::new(),
                        };
                        values.push(hash);
                    }
                    Ok(values)
                })
                .await??;
                io_op(control, IO_TIMEOUT, write_msg(s, &values)).await?;
            }
        }
    }
}

struct ReadySource {
    file: File,
    before: fs::Metadata,
    hash: blake3::Hasher,
    pos: u64,
    restarted: bool,
}

enum OpenSource {
    Skip,
    Ready(Box<ReadySource>),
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
    let mut small = VecDeque::<Option<SmallFile>>::new();
    let mut compressor = zstd::bulk::Compressor::new(1)?;
    let cancel = meter.control.cancel_flag();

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
                let c = cancel.clone();
                small = tokio::task::spawn_blocking(move || {
                    file_workers().install(|| {
                        jobs.par_iter()
                            .map(|(p, n, t)| {
                                if c.load(Ordering::Acquire) {
                                    return None;
                                }
                                read_small(p, *n, *t)
                            })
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
                io_op(&meter.control, IO_TIMEOUT, async {
                    s.write_u64(SKIP_OFFSET).await?;
                    Ok(())
                })
                .await?;
                continue;
            }
            io_op(&meter.control, IO_TIMEOUT, async {
                s.write_u64(0).await?;
                if item.size != 0 {
                    s.write_u32(item.size as u32).await?;
                    s.write_u32(item.size as u32).await?;
                    s.write_all(prepared.digest.as_bytes()).await?;
                    s.write_all(&prepared.bytes).await?;
                }
                s.write_all(prepared.digest.as_bytes()).await?;
                Ok(())
            })
            .await?;
            delivery.inline(prepared.bytes.len(), prepared.bytes.len());
            if delivery.buffered >= 128 << 10 {
                io_op(&meter.control, IO_TIMEOUT, async {
                    s.flush().await?;
                    Ok(())
                })
                .await?;
                delivery.record(meter, &batch.manifest, true);
            }
            continue;
        }
        // A source may disappear or change while the receiver reviews the offer.
        // Reserve SKIP_OFFSET as a skip marker, outside the valid offset range.
        ensure!(resume.offset <= item.size, "Invalid resume position");
        let path_owned = path.clone();
        let item_size = item.size;
        let item_modified = item.modified;
        let resume_offset = resume.offset;
        let resume_prefix = resume.prefix;
        let c = cancel.clone();
        let opened = tokio::task::spawn_blocking(move || -> Result<OpenSource> {
            let Ok((mut src, len)) = open_safe_readonly(&path_owned, false) else {
                return Ok(OpenSource::Skip);
            };
            let before = src.metadata()?;
            if len != item_size || before.len() != item_size || stamp(&before) != item_modified {
                return Ok(OpenSource::Skip);
            }
            let mut hash = hash_prefix_cancel(&mut src, resume_offset, Some(&c))?;
            let mut pos = resume_offset;
            let mut restarted = false;
            if pos > 0 && resume_prefix != Some(*hash.finalize().as_bytes()) {
                restarted = true;
                pos = 0;
                src.rewind()?;
                hash.reset();
            }
            Ok(OpenSource::Ready(Box::new(ReadySource {
                file: src,
                before,
                hash,
                pos,
                restarted,
            })))
        })
        .await??;
        let OpenSource::Ready(ready) = opened else {
            io_op(&meter.control, IO_TIMEOUT, async {
                s.write_u64(SKIP_OFFSET).await?;
                Ok(())
            })
            .await?;
            continue;
        };
        let ReadySource {
            file: src,
            before,
            mut hash,
            mut pos,
            restarted,
        } = *ready;
        if restarted {
            meter.restart_prefix(resume.offset, &item.path, idx);
        }
        io_op(&meter.control, IO_TIMEOUT, async {
            s.write_u64(pos).await?;
            Ok(())
        })
        .await?;
        let rate = delivery.rate(meter).or(recent_rate);
        let mut compress = compression_candidate(item.size, rate);
        let remaining = item.size - pos;
        let mut ahead = if remaining > MAX_CHUNK as u64 {
            Some(read_ahead(
                src.try_clone()?,
                remaining,
                buffers.clone(),
                cancel.clone(),
            ))
        } else {
            None
        };
        let mut src = Some(src);
        while pos < item.size {
            meter.control.check().await?;
            let first_chunk = pos == item.size - remaining;
            let (n, digest, packed) = if let Some(rx) = &mut ahead {
                let recv_res =
                    io_op(&meter.control, IO_TIMEOUT, async { Ok(rx.recv().await) }).await?;
                let Some((data, digest)) = recv_res else {
                    io_op(&meter.control, IO_TIMEOUT, async {
                        s.write_u32(0).await?;
                        Ok(())
                    })
                    .await?;
                    continue 'files;
                };
                let n = data.len();
                let (h, comp, data, packed, next_compress) =
                    tokio::task::spawn_blocking(move || -> Result<_> {
                        let mut hash = hash;
                        let mut compressor = compressor;
                        hash.update(&data);
                        let mut do_compress = compress;
                        if do_compress && first_chunk {
                            do_compress = try_compression(&data);
                        }
                        let packed = if do_compress {
                            compressor.compress(&data)?
                        } else {
                            Vec::new()
                        };
                        do_compress &= packed.len() < n * 9 / 10;
                        Ok((hash, compressor, data, packed, do_compress))
                    })
                    .await??;
                hash = h;
                compressor = comp;
                buf = data;
                compress = next_compress;
                (n, digest, packed)
            } else {
                let n = (item.size - pos).min(MAX_CHUNK as u64) as usize;
                let file = src.take().unwrap();
                let cur_buf = std::mem::take(&mut buf);
                let bufs = buffers.clone();
                let (file, h, comp, out_buf, outcome) =
                    tokio::task::spawn_blocking(move || -> Result<_> {
                        let mut file = file;
                        let mut hash = hash;
                        let mut compressor = compressor;
                        let mut out_buf = if cur_buf.is_empty() {
                            bufs.take(n)
                        } else {
                            let mut b = cur_buf;
                            if b.len() < n {
                                b.resize(n, 0);
                            }
                            b
                        };
                        if file.read_exact(&mut out_buf[..n]).is_err() {
                            return Ok((file, hash, compressor, out_buf, None));
                        }
                        let raw = &out_buf[..n];
                        hash.update(raw);
                        let digest = if pos == 0 {
                            hash.finalize()
                        } else {
                            blake3::hash(raw)
                        };
                        let mut do_compress = compress;
                        if do_compress && first_chunk {
                            do_compress = try_compression(raw);
                        }
                        let packed = if do_compress {
                            compressor.compress(raw)?
                        } else {
                            Vec::new()
                        };
                        do_compress &= packed.len() < n * 9 / 10;
                        Ok((
                            file,
                            hash,
                            compressor,
                            out_buf,
                            Some((digest, packed, do_compress)),
                        ))
                    })
                    .await??;
                src = Some(file);
                hash = h;
                compressor = comp;
                buf = out_buf;
                let Some((digest, packed, next_compress)) = outcome else {
                    io_op(&meter.control, IO_TIMEOUT, async {
                        s.write_u32(0).await?;
                        Ok(())
                    })
                    .await?;
                    continue 'files;
                };
                compress = next_compress;
                (n, digest, packed)
            };
            let data_len = if compress { packed.len() } else { n };
            io_op(&meter.control, IO_TIMEOUT, async {
                s.write_u32(n as u32).await?;
                s.write_u32(data_len as u32).await?;
                s.write_all(digest.as_bytes()).await?;
                Ok(())
            })
            .await?;
            let flushed = if writers.striped(data_len) {
                io_op(&meter.control, IO_TIMEOUT, async {
                    s.flush().await?;
                    Ok(())
                })
                .await?;
                let payload = if compress {
                    packed
                } else {
                    buf.truncate(n);
                    std::mem::take(&mut buf)
                };
                io_op(&meter.control, IO_TIMEOUT, writers.send(payload, n)).await?;
                true
            } else {
                let data = if compress {
                    packed.as_slice()
                } else {
                    &buf[..n]
                };
                delivery.inline(n, data.len());
                let flush = delivery.buffered >= 128 << 10;
                io_op(&meter.control, IO_TIMEOUT, async {
                    s.write_all(data).await?;
                    if flush {
                        s.flush().await?;
                    }
                    Ok(())
                })
                .await?;
                flush
            };
            delivery.record(meter, &batch.manifest, flushed);
            if ahead.is_some() && !buf.is_empty() {
                buffers.recycle(std::mem::take(&mut buf));
            }
            pos += n as u64;
        }
        drop(ahead);
        let file = src.take().unwrap();
        let after = tokio::task::spawn_blocking(move || file.metadata()).await??;
        if before.last_write_time() != after.last_write_time() || before.len() != after.len() {
            io_op(&meter.control, IO_TIMEOUT, async {
                s.write_all(&ABORT_DIGEST).await?;
                Ok(())
            })
            .await?;
            continue;
        }
        io_op(&meter.control, IO_TIMEOUT, async {
            s.write_all(hash.finalize().as_bytes()).await?;
            Ok(())
        })
        .await?;
    }
    io_op(&meter.control, IO_TIMEOUT, async {
        s.flush().await?;
        Ok(())
    })
    .await?;
    io_op(&meter.control, IO_TIMEOUT, writers.finish()).await?;
    delivery.record(meter, &batch.manifest, true);
    let measured = delivery.rate(meter);
    let receipt: String = io_op(&meter.control, RECEIPT_TIMEOUT, read_msg(s, 4096)).await?;
    ensure!(receipt == "verified", "{}", receipt);
    Ok(measured)
}

#[cfg(test)]
mod tests {
    use super::*;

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
