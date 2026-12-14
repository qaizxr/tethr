use super::{
    Comparison, MAX_CHUNK, MAX_MESSAGE, Manifest, Reply,
    fs::{is_symlink, stamp},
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
    // Enter the pool once for the whole file. Re-entering for each block
    // makes the reader wait for a worker handoff on every 4 MiB.
    if n >= 16 << 20 {
        return file_workers().install(|| hash_blocks(file, n, true, cancel));
    }
    hash_blocks(file, n, false, cancel)
}

fn hash_blocks(
    file: &mut File,
    n: u64,
    parallel: bool,
    cancel: Option<&AtomicBool>,
) -> Result<blake3::Hasher> {
    let mut h = blake3::Hasher::new();
    if n >= 256 * 1024 {
        let mut block = vec![0; if parallel { MAX_CHUNK } else { 256 * 1024 }];
        let mut left = n;
        while left > 0 {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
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
    let base = base.canonicalize().unwrap_or_else(|_| base.to_owned());
    let items = m.items.clone();
    let local = tokio::task::spawn_blocking(move || -> Result<Vec<(usize, u64, i64, String)>> {
        let mut local = vec![];
        for (idx, item) in items.iter().enumerate().filter(|(_, i)| !i.dir) {
            let mut path = base.clone();
            let mut valid = true;
            for name in item.path.split('/') {
                path.push(name);
                if !fs::symlink_metadata(&path).is_ok_and(|meta| !is_symlink(&meta)) {
                    valid = false;
                    break;
                }
            }
            if !valid || !path.is_file() {
                continue;
            }
            let mut file = File::open(path)?;
            let meta = file.metadata()?;
            let digest = hash_prefix(&mut file, meta.len())?
                .finalize()
                .to_hex()
                .to_string();
            local.push((idx, meta.len(), stamp(&meta), digest));
        }
        Ok(local)
    })
    .await??;
    write_msg(s, &Reply::Inspect(local.iter().map(|r| r.0).collect())).await?;
    let remote: Vec<String> =
        tokio::time::timeout(Duration::from_secs(300), read_msg(s, MAX_MESSAGE))
            .await
            .context("Comparison timed out")??;
    ensure!(remote.len() == local.len(), "Invalid checksum count");
    Ok(local
        .into_iter()
        .zip(remote)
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
