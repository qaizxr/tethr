use super::{
    ABORT_DIGEST, BorrowedReply, Conflict, Item, MAX_CHUNK, MIN_CHUNK, Manifest, Meter, Overrides,
    Resume, SKIP_OFFSET, SMALL_FILE_MAX, decline,
    fs::{
        attributes, clean_dir, is_symlink, open_partial, partial, publish, set_hidden,
        set_modified, stage_dir, target,
    },
    hash::{file_workers, hash_prefix, hash_prefix_cancel},
    write_msg,
};
use anyhow::{Result, bail, ensure};
use rayon::prelude::*;
use std::{
    collections::{HashSet, VecDeque},
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};

pub struct ReceiveConfig<'a> {
    pub dir: &'a Path,
    pub peer: &'a str,
    pub manifest: &'a Manifest,
    pub policy: Conflict,
    pub overrides: &'a Overrides,
}

fn prepare(cfg: &ReceiveConfig<'_>, dir: &Path) -> Result<Vec<Resume>> {
    clean_dir(dir)?;
    clean_dir(&stage_dir(dir))?;
    let mut required = 0;
    let mut list = Vec::with_capacity(cfg.manifest.items.len());
    for (idx, item) in cfg.manifest.items.iter().enumerate() {
        let policy = cfg.overrides.get(&idx).copied().unwrap_or(cfg.policy);
        let (_, exists) = target(dir, item)?;
        let skip = item.dir || (policy == Conflict::Skip && exists);
        let temp = partial(dir, cfg.peer, item);
        let mut pos = 0;
        let mut prefix = None;
        if !skip {
            if let Ok(m) = fs::symlink_metadata(&temp) {
                ensure!(m.is_file() && !is_symlink(&m), "Unsafe staging path");
                if m.len() <= item.size && m.len() > 0 {
                    pos = m.len();
                    prefix = Some(
                        *hash_prefix(&mut File::open(&temp)?, pos)?
                            .finalize()
                            .as_bytes(),
                    );
                }
            }
            required += item.size - pos;
        }
        list.push(Resume {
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
    Ok(list)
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
    temp: &Path,
    expected: [u8; 32],
    readback: Option<Box<Readback>>,
    cancel: Option<&AtomicBool>,
) -> Result<()> {
    file.flush()?;
    let actual = if let Some(mut state) = readback {
        ensure!(
            file.metadata()?.len() == item.size && state.checked <= item.size,
            "File size changed during verification"
        );
        file.seek(SeekFrom::Start(state.checked))?;
        let tail = item.size - state.checked;
        if tail != 0 {
            ensure!(
                std::io::copy(&mut (&mut file).take(tail), &mut state.hash)? == tail,
                "Short verification read"
            );
        }
        state.hash.finalize()
    } else {
        file.rewind()?;
        hash_prefix_cancel(&mut file, item.size, cancel)?.finalize()
    };
    ensure!(actual.as_bytes() == &expected, "File verification failed");
    set_modified(&file, item)?;
    drop(file);
    set_hidden(temp, item)
}

struct PendingWrite {
    idx: usize,
    item: Item,
    temp: PathBuf,
    data: Vec<u8>,
    expected: [u8; 32],
}

type Verification = tokio::task::JoinHandle<Result<Vec<(usize, PathBuf)>>>;

fn stage_small(writes: Vec<PendingWrite>, cancel: Arc<AtomicBool>) -> Verification {
    tokio::task::spawn_blocking(move || {
        file_workers().install(|| {
            writes
                .into_par_iter()
                .map(|job| {
                    if cancel.load(Ordering::Relaxed) {
                        bail!("Cancelled");
                    }
                    let mut file = open_partial(&job.temp, 0)?;
                    file.write_all(&job.data)?;
                    verify_saved(
                        file,
                        &job.item,
                        &job.temp,
                        job.expected,
                        None,
                        Some(&cancel),
                    )?;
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

    fn flush_small(&mut self, cancel: &Arc<AtomicBool>) {
        if !self.pending.is_empty() {
            self.checking
                .push_back(stage_small(std::mem::take(&mut self.pending), cancel.clone()));
        }
    }

    fn push_small(&mut self, job: PendingWrite) {
        self.pending.push(job);
    }

    fn push_disk(
        &mut self,
        idx: usize,
        file: File,
        item: Item,
        temp: PathBuf,
        expected: [u8; 32],
        readback: Option<Box<Readback>>,
        cancel: Arc<AtomicBool>,
    ) {
        self.checking.push_back(tokio::task::spawn_blocking(move || {
            verify_saved(file, &item, &temp, expected, readback, Some(&cancel))?;
            Ok(vec![(idx, temp)])
        }));
    }

    async fn publish_ready(
        &mut self,
        dir: &Path,
        cfg: &ReceiveConfig<'_>,
        control: &super::Control,
        drain_all: bool,
    ) -> Result<()> {
        let cancel = control.cancel_flag();
        if drain_all {
            self.flush_small(&cancel);
        }
        // One group can verify while the next arrives. Only the receiver may
        // publish, so cancellation can never publish a detached worker's files.
        while self.checking.len() >= 2 || (drain_all && !self.checking.is_empty()) {
            let oldest = self.checking.pop_front().unwrap();
            for (i, temp) in oldest.await?? {
                control.check().await?;
                let item = &cfg.manifest.items[i];
                let (dest, _) = target(dir, item)?;
                publish(
                    &temp,
                    &dest,
                    cfg.overrides.get(&i).copied().unwrap_or(cfg.policy),
                )?;
            }
        }
        Ok(())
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
    let mut readers = crate::lanes::Receivers::readers(lanes);
    cfg.manifest.validate()?;
    // Canonical Windows paths carry the extended prefix for long names.
    // Establish it before prepare() creates nested directories.
    let root = match fs::create_dir_all(cfg.dir).and_then(|_| cfg.dir.canonicalize()) {
        Ok(root) => root,
        Err(e) => {
            decline(s, e.to_string()).await?;
            return Err(e.into());
        }
    };
    let dir = root.as_path();
    let existing: HashSet<_> = cfg
        .manifest
        .items
        .iter()
        .filter(|i| i.dir && dir.join(&i.path).exists())
        .map(|i| i.path.as_str())
        .collect();
    let plans = match prepare(&cfg, dir) {
        Ok(v) => v,
        Err(e) => {
            decline(s, e.to_string()).await?;
            return Err(e);
        }
    };
    write_msg(s, &BorrowedReply::Accept(&plans)).await?;
    meter.begin(cfg.manifest, &plans)?;
    let mut buffer = Vec::new();
    let mut decompressor = zstd::bulk::Decompressor::new()?;
    let mut changed = Vec::new();
    let mut verifier = VerifyQueue::new();
    let cancel = meter.control.cancel_flag();

    'files: for (idx, (item, plan)) in cfg.manifest.items.iter().zip(&plans).enumerate() {
        meter.control.check().await?;
        let batch_small = item.size <= SMALL_FILE_MAX && !plan.skip && plan.offset == 0;
        if !batch_small || verifier.pending.len() >= 32 {
            verifier.flush_small(&cancel);
        }
        verifier.publish_ready(dir, &cfg, &meter.control, false).await?;
        if plan.skip {
            continue;
        }
        let temp = partial(dir, cfg.peer, item);
        let mut pos = s.read_u64().await?;
        if pos == SKIP_OFFSET {
            changed.push(&item.path);
            continue;
        }
        ensure!(pos == 0 || pos == plan.offset, "Invalid resume position");
        let mut output = if batch_small {
            Output::Small(Vec::with_capacity(item.size as usize))
        } else {
            let readback = (pos == 0 && item.size >= 16 << 20).then(Box::<Readback>::default);
            Output::Disk(open_partial(&temp, pos)?, readback)
        };
        if pos == 0 && plan.offset > 0 {
            meter.restart_prefix(plan.offset, &item.path, idx);
        }
        while pos < item.size {
            meter.control.check().await?;
            let n = s.read_u32().await? as usize;
            if n == 0 {
                changed.push(&item.path);
                continue 'files;
            }
            let len = s.read_u32().await? as usize;
            ensure!(
                n > 0 && n <= MAX_CHUNK && len > 0 && len <= n && pos + n as u64 <= item.size,
                "Invalid chunk"
            );
            let mut digest = [0; 32];
            s.read_exact(&mut digest).await?;
            let striped = if readers.striped(len) {
                Some(readers.recv(len).await?)
            } else {
                if buffer.len() < len {
                    buffer.resize(len, 0);
                }
                s.read_exact(&mut buffer[..len]).await?;
                None
            };
            let encoded = striped
                .as_ref()
                .map_or_else(|| &buffer[..len], |frame| frame.bytes.as_slice());
            let decoded = (len != n)
                .then(|| decompressor.decompress(encoded, n))
                .transpose()?;
            let data = decoded.as_deref().unwrap_or(encoded);
            let actual = striped
                .as_ref()
                .and_then(|frame| frame.digest)
                .unwrap_or_else(|| blake3::hash(data));
            ensure!(
                data.len() == n && actual.as_bytes() == &digest,
                "Corrupt chunk, retry to resume"
            );
            if n >= MIN_CHUNK {
                // The lane tasks keep reading while the blocking pool writes.
                // Transfer ownership of the open handle to preserve write order.
                let mut bytes = if let Some(decoded) = decoded {
                    decoded
                } else if let Some(frame) = striped {
                    frame.bytes
                } else {
                    std::mem::take(&mut buffer)
                };
                let (file, bytes) = tokio::task::spawn_blocking(move || {
                    output.write_block(&mut bytes[..n], pos)?;
                    Ok::<_, std::io::Error>((output, bytes))
                })
                .await??;
                output = file;
                if len == n {
                    if readers.striped(len) {
                        readers.recycle(bytes);
                    } else {
                        buffer = bytes;
                    }
                }
            } else {
                output.write(data)?;
                if let Some(frame) = striped {
                    readers.recycle(frame.bytes);
                }
            }
            pos += n as u64;
            meter.tick(n as u64, &item.path, idx);
        }
        let mut expected = [0; 32];
        s.read_exact(&mut expected).await?;
        if expected == ABORT_DIGEST {
            changed.push(&item.path);
            continue;
        }
        match output {
            Output::Small(data) => verifier.push_small(PendingWrite {
                idx,
                item: item.clone(),
                temp,
                data,
                expected,
            }),
            Output::Disk(file, readback) => {
                verifier.push_disk(idx, file, item.clone(), temp, expected, readback, cancel.clone())
            }
        }
    }
    verifier.publish_ready(dir, &cfg, &meter.control, true).await?;
    for item in cfg
        .manifest
        .items
        .iter()
        .rev()
        .filter(|i| i.dir && !existing.contains(i.path.as_str()))
    {
        let (path, _) = target(dir, item)?;
        attributes(&path, item)?;
    }
    if let Some(path) = changed.first() {
        let message = format!(
            "{} source file(s) changed or became unavailable, including {}. Retry with Skip for completed files.",
            changed.len(),
            path.chars().take(140).collect::<String>()
        );
        write_msg(s, &message).await?;
        bail!("{message}");
    }
    write_msg(s, &"verified").await?;
    Ok(())
}
