use super::{
    ABORT_DIGEST, BorrowedReply, Conflict, Control, Item, MAX_CHUNK, MIN_CHUNK, Manifest, Meter,
    Overrides, Resume, SKIP_OFFSET, SMALL_FILE_MAX, decline,
    fs::{
        attributes, clean_dir, inspect_target, is_reparse_link, join_rel, open_partial,
        open_safe_readonly, partial_in, publish, set_hidden_handle, set_modified, stage_dir,
        target,
    },
    hash::{file_workers, hash_prefix_while},
    write_msg,
};
use anyhow::{Result, bail, ensure};
use rayon::prelude::*;
use std::{
    collections::{HashSet, VecDeque},
    fs::{self, File},
    future::Future,
    io::{ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};

const IO_TIMEOUT: Duration = Duration::from_secs(60);
const MID_FRAME_TIMEOUT: Duration = Duration::from_secs(30);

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

pub struct ReceiveConfig<'a> {
    pub dir: &'a Path,
    pub peer: &'a str,
    pub manifest: &'a Manifest,
    pub policy: Conflict,
    pub overrides: &'a Overrides,
}

struct PreparedTransfer {
    root: PathBuf,
    stage: PathBuf,
    existing_dirs: HashSet<usize>,
    plans: Vec<Resume>,
}

fn prepare_transfer(
    raw_dir: &Path,
    peer: &str,
    items: &[Item],
    policy: Conflict,
    overrides: &Overrides,
    cancel: &AtomicBool,
    abort: &AtomicBool,
) -> Result<PreparedTransfer> {
    let should_stop = || cancel.load(Ordering::Acquire) || abort.load(Ordering::Acquire);
    if should_stop() {
        bail!("Cancelled");
    }
    fs::create_dir_all(raw_dir)?;
    let raw_meta = fs::symlink_metadata(raw_dir)?;
    ensure!(
        raw_meta.is_dir() && !is_reparse_link(raw_dir, &raw_meta),
        "Unsafe destination directory"
    );
    // Canonical Windows paths carry the extended prefix for long names.
    // Establish it before creating nested directories.
    let root = raw_dir.canonicalize()?;
    let dir = root.as_path();
    clean_dir(dir)?;
    let stage = stage_dir(dir)?;

    // Phase 1: Read-only inspection and disk-space verification BEFORE
    // creating any destination directories (up to 200k items).
    let mut required = 0u64;
    let mut plans = Vec::with_capacity(items.len());
    let mut existing_dirs = HashSet::new();
    for (idx, item) in items.iter().enumerate() {
        if should_stop() {
            bail!("Cancelled");
        }
        let item_policy = overrides.get(&idx).copied().unwrap_or(policy);
        let (_, exists) = inspect_target(dir, item)?;
        if item.dir && exists {
            existing_dirs.insert(idx);
        }
        let skip = item.dir || (item_policy == Conflict::Skip && exists);
        let mut pos = 0;
        let mut prefix = None;
        if !skip {
            let temp = partial_in(&stage, peer, item);
            match open_safe_readonly(&temp, true) {
                Ok((mut file, len)) => {
                    if len <= item.size && len > 0 {
                        pos = len;
                        prefix = Some(
                            *hash_prefix_while(&mut file, pos, &should_stop)?
                                .finalize()
                                .as_bytes(),
                        );
                    }
                }
                Err(_) => match fs::symlink_metadata(&temp) {
                    Err(e) if e.kind() == ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                    Ok(_) => bail!("Unsafe staging path"),
                },
            }
            required = required.saturating_add(item.size - pos);
        }
        plans.push(Resume {
            skip,
            offset: pos,
            prefix,
        });
    }
    let free = fs2::available_space(dir)?;
    ensure!(
        required <= free,
        "Need {} more bytes on the destination drive",
        required.saturating_sub(free)
    );

    // Phase 2: Create staging directory and destination directory hierarchy.
    clean_dir(&stage)?;
    for item in items {
        if should_stop() {
            bail!("Cancelled");
        }
        target(dir, item)?;
    }

    Ok(PreparedTransfer {
        root,
        stage,
        existing_dirs,
        plans,
    })
}

enum Output {
    Small(Vec<u8>),
    Disk(File, Option<Box<Readback>>),
}

// The partial is opened with share_mode(0). Its cursor advances only through
// append and readback on the same handle until the final digest check.
#[derive(Default)]
struct Readback {
    hash: blake3::Hasher,
    checked: u64,
}

impl Output {
    fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
        match self {
            Self::Small(bytes) => Write::write_all(bytes, data),
            Self::Disk(file, _) => file.write_all(data),
        }
    }

    fn write_block(&mut self, data: &mut [u8], pos: u64) -> std::io::Result<()> {
        self.write(data)?;
        if let Self::Disk(file, Some(state)) = self
            && state.checked == pos
        {
            // Reuse the payload storage. Hash the bytes read from the file,
            // never the original network buffer.
            file.flush()?;
            file.seek(SeekFrom::Start(pos))?;
            file.read_exact(data)?;
            state.hash.update(data);
            state.checked += data.len() as u64;
        }
        Ok(())
    }
}

fn verify_saved(
    mut file: File,
    item: &Item,
    expected: [u8; 32],
    readback: Option<Box<Readback>>,
    cancel: &AtomicBool,
    abort: &AtomicBool,
) -> Result<()> {
    let should_stop = || cancel.load(Ordering::Acquire) || abort.load(Ordering::Acquire);
    if should_stop() {
        bail!("Cancelled");
    }
    file.flush()?;
    let actual = if let Some(mut state) = readback {
        ensure!(
            file.metadata()?.len() == item.size && state.checked <= item.size,
            "File size changed during verification"
        );
        file.seek(SeekFrom::Start(state.checked))?;
        let mut left = item.size - state.checked;
        if left != 0 {
            let mut buf = vec![0u8; 256 * 1024];
            while left > 0 {
                if should_stop() {
                    bail!("Cancelled");
                }
                let len = left.min(buf.len() as u64) as usize;
                file.read_exact(&mut buf[..len])?;
                state.hash.update(&buf[..len]);
                left -= len as u64;
            }
        }
        state.hash.finalize()
    } else {
        file.rewind()?;
        hash_prefix_while(&mut file, item.size, &should_stop)?.finalize()
    };
    ensure!(actual.as_bytes() == &expected, "File verification failed");
    set_modified(&file, item)?;
    set_hidden_handle(&file, item)?;
    file.sync_data()?;
    Ok(())
}

struct PendingWrite {
    idx: usize,
    item: Item,
    temp: PathBuf,
    data: Vec<u8>,
    expected: [u8; 32],
}

type Verification = tokio::task::JoinHandle<Result<Vec<(usize, PathBuf)>>>;

fn stage_small(
    writes: Vec<PendingWrite>,
    cancel: Arc<AtomicBool>,
    abort: Arc<AtomicBool>,
) -> Verification {
    tokio::task::spawn_blocking(move || {
        file_workers().install(|| {
            writes
                .into_par_iter()
                .map(|job| {
                    if cancel.load(Ordering::Acquire) || abort.load(Ordering::Acquire) {
                        bail!("Cancelled");
                    }
                    let mut file = open_partial(&job.temp, 0)?;
                    file.write_all(&job.data)?;
                    verify_saved(file, &job.item, job.expected, None, &cancel, &abort)?;
                    Ok((job.idx, job.temp))
                })
                .collect()
        })
    })
}

/// Pipelined staging verification & ordered destination publishing.
struct VerifyQueue {
    pending: Vec<PendingWrite>,
    checking: VecDeque<Verification>,
}

impl VerifyQueue {
    fn new() -> Self {
        Self {
            pending: Vec::new(),
            checking: VecDeque::new(),
        }
    }

    fn flush_small(&mut self, cancel: &Arc<AtomicBool>, abort: &Arc<AtomicBool>) {
        if !self.pending.is_empty() {
            self.checking.push_back(stage_small(
                std::mem::take(&mut self.pending),
                cancel.clone(),
                abort.clone(),
            ));
        }
    }

    fn push_small(&mut self, job: PendingWrite) {
        self.pending.push(job);
    }

    #[allow(clippy::too_many_arguments)]
    fn push_disk(
        &mut self,
        idx: usize,
        file: File,
        item: Item,
        temp: PathBuf,
        expected: [u8; 32],
        readback: Option<Box<Readback>>,
        cancel: Arc<AtomicBool>,
        abort: Arc<AtomicBool>,
    ) {
        self.checking
            .push_back(tokio::task::spawn_blocking(move || {
                verify_saved(file, &item, expected, readback, &cancel, &abort)?;
                Ok(vec![(idx, temp)])
            }));
    }

    async fn publish_ready(
        &mut self,
        dir: &Path,
        cfg: &ReceiveConfig<'_>,
        control: &Control,
        abort: &Arc<AtomicBool>,
        drain_all: bool,
    ) -> Result<()> {
        let cancel = control.cancel_flag();
        if drain_all {
            self.flush_small(&cancel, abort);
        }
        // One group can verify while the next arrives. Only the receiver may
        // publish, so cancellation can never publish a detached worker's files.
        while self.checking.len() >= 2 || (drain_all && !self.checking.is_empty()) {
            let oldest = self.checking.pop_front().unwrap();
            let verified = oldest.await??;
            for (i, temp) in verified {
                control.check().await?;
                let dir_owned = dir.to_owned();
                let item = cfg.manifest.items[i].clone();
                let policy = cfg.overrides.get(&i).copied().unwrap_or(cfg.policy);
                tokio::task::spawn_blocking(move || -> Result<()> {
                    let (dest, _) = target(&dir_owned, &item)?;
                    publish(&temp, &dest, policy)
                })
                .await??;
            }
        }
        Ok(())
    }

    /// Awaits all in-flight verification blocking tasks so every exclusive
    /// `share_mode(0)` partial file handle is guaranteed closed before return.
    async fn drain_for_cleanup(&mut self) {
        self.pending.clear();
        while let Some(handle) = self.checking.pop_front() {
            let _ = handle.await;
        }
    }
}

pub async fn receive<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    cfg: ReceiveConfig<'_>,
    meter: &mut Meter,
) -> Result<()> {
    receive_parallel(s, cfg, meter, vec![]).await
}

pub(crate) async fn receive_parallel<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    cfg: ReceiveConfig<'_>,
    meter: &mut Meter,
    lanes: Vec<crate::identity::Wire>,
) -> Result<()> {
    let mut verifier = VerifyQueue::new();
    let local_abort = Arc::new(AtomicBool::new(false));
    let result = receive_parallel_inner(s, cfg, meter, lanes, &mut verifier, &local_abort).await;
    if result.is_err() {
        local_abort.store(true, Ordering::Release);
        verifier.drain_for_cleanup().await;
    }
    result
}

async fn receive_parallel_inner<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    cfg: ReceiveConfig<'_>,
    meter: &mut Meter,
    lanes: Vec<crate::identity::Wire>,
    verifier: &mut VerifyQueue,
    local_abort: &Arc<AtomicBool>,
) -> Result<()> {
    let mut readers = crate::lanes::Receivers::readers(lanes);
    cfg.manifest.validate()?;
    let cancel = meter.control.cancel_flag();

    let prepared = {
        let dir_owned = cfg.dir.to_owned();
        let peer_owned = cfg.peer.to_owned();
        let items = cfg.manifest.items.clone();
        let policy = cfg.policy;
        let overrides = cfg.overrides.clone();
        let c = cancel.clone();
        let a = local_abort.clone();
        tokio::task::spawn_blocking(move || {
            prepare_transfer(&dir_owned, &peer_owned, &items, policy, &overrides, &c, &a)
        })
        .await?
    };
    let PreparedTransfer {
        root,
        stage,
        existing_dirs,
        plans,
    } = match prepared {
        Ok(v) => v,
        Err(e) => {
            if !meter.control.is_cancelled() {
                let _ =
                    tokio::time::timeout(Duration::from_secs(10), decline(s, e.to_string())).await;
            }
            return Err(e);
        }
    };
    let dir = root.as_path();

    io_op(
        &meter.control,
        IO_TIMEOUT,
        write_msg(s, &BorrowedReply::Accept(&plans)),
    )
    .await?;
    meter.begin(cfg.manifest, &plans)?;
    let mut buffer = Vec::new();
    let mut decompressor = Some(zstd::bulk::Decompressor::new()?);
    let mut changed = Vec::new();

    'files: for (idx, (item, plan)) in cfg.manifest.items.iter().zip(&plans).enumerate() {
        meter.control.check().await?;
        let batch_small = item.size <= SMALL_FILE_MAX && !plan.skip && plan.offset == 0;
        if !batch_small || verifier.pending.len() >= 32 {
            verifier.flush_small(&cancel, local_abort);
        }
        verifier
            .publish_ready(dir, &cfg, &meter.control, local_abort, false)
            .await?;
        if plan.skip {
            continue;
        }
        let temp = partial_in(&stage, cfg.peer, item);
        let mut pos = io_op(&meter.control, IO_TIMEOUT, async {
            Ok(s.read_u64().await?)
        })
        .await?;
        if pos == SKIP_OFFSET {
            changed.push(&item.path);
            continue;
        }
        ensure!(pos == 0 || pos == plan.offset, "Invalid resume position");
        let mut output = Some(if batch_small {
            Output::Small(Vec::with_capacity(item.size as usize))
        } else {
            let temp_open = temp.clone();
            let file = tokio::task::spawn_blocking(move || open_partial(&temp_open, pos)).await??;
            let readback = (pos == 0 && item.size >= 16 << 20).then(Box::<Readback>::default);
            Output::Disk(file, readback)
        });
        if pos == 0 && plan.offset > 0 {
            meter.restart_prefix(plan.offset, &item.path, idx);
        }
        while pos < item.size {
            meter.control.check().await?;
            let n = io_op(&meter.control, IO_TIMEOUT, async {
                Ok(s.read_u32().await?)
            })
            .await? as usize;
            if n == 0 {
                // Source changed mid-file; close and remove orphaned partial.
                let out = output.take();
                if matches!(out, Some(Output::Disk(..))) {
                    let temp_rm = temp.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        drop(out);
                        let _ = fs::remove_file(temp_rm);
                    })
                    .await;
                }
                changed.push(&item.path);
                continue 'files;
            }
            let (len, digest) = io_op(&meter.control, MID_FRAME_TIMEOUT, async {
                let len = s.read_u32().await? as usize;
                ensure!(
                    n > 0 && n <= MAX_CHUNK && len > 0 && len <= n && pos + n as u64 <= item.size,
                    "Invalid chunk"
                );
                let mut digest = [0; 32];
                s.read_exact(&mut digest).await?;
                Ok((len, digest))
            })
            .await?;
            let is_striped = readers.striped(len);
            let striped = if is_striped {
                Some(io_op(&meter.control, IO_TIMEOUT, readers.recv(len)).await?)
            } else {
                if buffer.len() < len {
                    buffer.resize(len, 0);
                }
                io_op(&meter.control, MID_FRAME_TIMEOUT, async {
                    s.read_exact(&mut buffer[..len]).await?;
                    Ok(())
                })
                .await?;
                None
            };

            let small_uncompressed_in_mem =
                len == n && n < 64 * 1024 && matches!(output.as_ref(), Some(Output::Small(_)));
            if small_uncompressed_in_mem {
                let encoded = striped
                    .as_ref()
                    .map_or_else(|| &buffer[..len], |frame| frame.bytes.as_slice());
                let actual = striped
                    .as_ref()
                    .and_then(|frame| frame.digest)
                    .unwrap_or_else(|| blake3::hash(encoded));
                ensure!(
                    encoded.len() == n && actual.as_bytes() == &digest,
                    "Corrupt chunk, retry to resume"
                );
                output.as_mut().unwrap().write(encoded)?;
                if let Some(frame) = striped {
                    readers.recycle(frame.bytes);
                }
            } else {
                // Offload decompression, BLAKE3 verification, and disk writes
                // off the Tokio runtime. Always await this blocking task so its
                // exclusive `share_mode(0)` handle is never detached on error.
                let mut out = output.take().unwrap();
                let mut decomp = decompressor.take().unwrap();
                let (mut payload, striped_digest) = if let Some(frame) = striped {
                    (frame.bytes, frame.digest)
                } else {
                    (std::mem::take(&mut buffer), None)
                };
                let (out, decomp, payload) = tokio::task::spawn_blocking(move || -> Result<_> {
                    let encoded = &payload[..len];
                    let mut decoded = (len != n)
                        .then(|| decomp.decompress(encoded, n))
                        .transpose()?;
                    let data = decoded.as_deref().unwrap_or(encoded);
                    let actual = striped_digest.unwrap_or_else(|| blake3::hash(data));
                    ensure!(
                        data.len() == n && actual.as_bytes() == &digest,
                        "Corrupt chunk, retry to resume"
                    );
                    if n >= MIN_CHUNK {
                        if let Some(ref mut dec) = decoded {
                            out.write_block(&mut dec[..n], pos)?;
                        } else {
                            out.write_block(&mut payload[..n], pos)?;
                        }
                    } else {
                        out.write(data)?;
                    }
                    Ok((out, decomp, payload))
                })
                .await??;
                output = Some(out);
                decompressor = Some(decomp);
                if is_striped {
                    readers.recycle(payload);
                } else {
                    buffer = payload;
                }
            }
            pos += n as u64;
            meter.tick(n as u64, &item.path, idx);
        }
        let expected = io_op(&meter.control, MID_FRAME_TIMEOUT, async {
            let mut expected = [0; 32];
            s.read_exact(&mut expected).await?;
            Ok(expected)
        })
        .await?;
        if expected == ABORT_DIGEST {
            let out = output.take();
            if matches!(out, Some(Output::Disk(..))) {
                let temp_rm = temp.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    drop(out);
                    let _ = fs::remove_file(temp_rm);
                })
                .await;
            }
            changed.push(&item.path);
            continue;
        }
        match output.take().unwrap() {
            Output::Small(data) => verifier.push_small(PendingWrite {
                idx,
                item: item.clone(),
                temp,
                data,
                expected,
            }),
            Output::Disk(file, readback) => verifier.push_disk(
                idx,
                file,
                item.clone(),
                temp,
                expected,
                readback,
                cancel.clone(),
                local_abort.clone(),
            ),
        }
    }
    verifier
        .publish_ready(dir, &cfg, &meter.control, local_abort, true)
        .await?;

    let new_dirs: Vec<Item> = cfg
        .manifest
        .items
        .iter()
        .enumerate()
        .rev()
        .filter(|(idx, i)| i.dir && !existing_dirs.contains(idx))
        .map(|(_, i)| i.clone())
        .collect();
    if !new_dirs.is_empty() {
        let dir_owned = root.clone();
        tokio::task::spawn_blocking(move || -> Result<()> {
            for item in &new_dirs {
                let path = join_rel(&dir_owned, &item.path);
                let _ = target(&dir_owned, item)?;
                attributes(&path, item)?;
            }
            Ok(())
        })
        .await??;
    }

    if let Some(path) = changed.first() {
        let message = format!(
            "{} source file(s) changed or became unavailable, including {}. Retry with Skip for completed files.",
            changed.len(),
            path.chars().take(140).collect::<String>()
        );
        io_op(&meter.control, IO_TIMEOUT, write_msg(s, &message)).await?;
        bail!("{message}");
    }
    io_op(&meter.control, IO_TIMEOUT, write_msg(s, &"verified")).await?;
    Ok(())
}
