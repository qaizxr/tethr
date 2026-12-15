use super::{
    BoundedVec, Comparison, MAX_CHUNK, MAX_MESSAGE, Manifest, Reply,
    fs::{is_reparse_link, open_safe_readonly, stamp},
    read_msg, write_msg,
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::io::{AsyncRead, AsyncWrite};

pub(crate) fn file_workers() -> &'static rayon::ThreadPool {
    static WORKERS: OnceLock<rayon::ThreadPool> = OnceLock::new();
    WORKERS.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .expect("file workers")
    })
}

pub(crate) fn hash_prefix(file: &mut File, n: u64) -> Result<blake3::Hasher> {
    hash_prefix_cancel(file, n, None)
}

pub(crate) fn hash_prefix_cancel(
    file: &mut File,
    n: u64,
    cancel: Option<&AtomicBool>,
) -> Result<blake3::Hasher> {
    hash_prefix_while(file, n, &|| {
        cancel.is_some_and(|c| c.load(Ordering::Acquire))
    })
}

pub(crate) fn hash_prefix_while(
    file: &mut File,
    n: u64,
    should_stop: &(dyn Fn() -> bool + Sync),
) -> Result<blake3::Hasher> {
    // Enter the pool once for the whole file. Re-entering for each block
    // makes the reader wait for a worker handoff on every 4 MiB.
    if n >= 16 << 20 {
        return file_workers().install(|| hash_blocks(file, n, true, should_stop));
    }
    hash_blocks(file, n, false, should_stop)
}

fn hash_blocks(
    file: &mut File,
    n: u64,
    parallel: bool,
    should_stop: &(dyn Fn() -> bool + Sync),
) -> Result<blake3::Hasher> {
    if should_stop() {
        bail!("Cancelled");
    }
    let mut h = blake3::Hasher::new();
    if n >= 256 * 1024 {
        let mut block = vec![0; if parallel { MAX_CHUNK } else { 256 * 1024 }];
        let mut left = n;
        while left > 0 {
            if should_stop() {
                bail!("Cancelled");
            }
            let len = left.min(block.len() as u64) as usize;
            file.read_exact(&mut block[..len])?;
            if parallel {
                h.update_rayon(&block[..len]);
            } else {
                h.update(&block[..len]);
            }
            left -= len as u64;
        }
        return Ok(h);
    }
    ensure!(
        std::io::copy(&mut file.take(n), &mut h)? == n,
        "File changed during transfer"
    );
    Ok(h)
}

pub(crate) async fn compare<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    base: &Path,
    m: &Manifest,
) -> Result<Comparison> {
    let base_owned = base.to_owned();
    let candidates: Vec<(usize, String)> = m
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| !i.dir)
        .map(|(idx, i)| (idx, i.path.clone()))
        .collect();
    let local = tokio::task::spawn_blocking(move || -> Result<Vec<(usize, u64, i64, String)>> {
        let base_meta = match fs::symlink_metadata(&base_owned) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        ensure!(
            base_meta.is_dir() && !is_reparse_link(&base_owned, &base_meta),
            "Unsafe destination directory"
        );
        let base = base_owned.canonicalize().unwrap_or(base_owned);
        let mut local = vec![];
        for (idx, rel) in candidates {
            let mut path = base.clone();
            let mut valid = true;
            for name in rel.split('/') {
                path.push(name);
                if !fs::symlink_metadata(&path).is_ok_and(|meta| !is_reparse_link(&path, &meta)) {
                    valid = false;
                    break;
                }
            }
            if !valid {
                continue;
            }
            let Ok((mut file, len)) = open_safe_readonly(&path, false) else {
                continue;
            };
            let meta = file.metadata()?;
            let digest = hash_prefix(&mut file, len)?.finalize().to_hex().to_string();
            local.push((idx, len, stamp(&meta), digest));
        }
        Ok(local)
    })
    .await??;
    tokio::time::timeout(
        Duration::from_secs(30),
        write_msg(
            s,
            &Reply::Inspect(BoundedVec(local.iter().map(|r| r.0).collect())),
        ),
    )
    .await
    .context("Comparison timed out")??;
    let remote: BoundedVec<String> =
        tokio::time::timeout(Duration::from_secs(300), read_msg(s, MAX_MESSAGE))
            .await
            .context("Comparison timed out")??;
    ensure!(remote.0.len() == local.len(), "Invalid checksum count");
    Ok(local
        .into_iter()
        .zip(remote.0)
        .map(|((idx, len, date, hash), other)| {
            let item = &m.items[idx];
            let changed = match item.modified.cmp(&date) {
                std::cmp::Ordering::Equal => "Same timestamp",
                std::cmp::Ordering::Greater => "Incoming file is newer",
                _ => "Local file is newer",
            };
            let content = if hash == other {
                "Identical BLAKE3"
            } else {
                "Different BLAKE3"
            };
            (
                idx,
                format!("{} bytes here · {} · {}", len, changed, content),
            )
        })
        .collect())
}
