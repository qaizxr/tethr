//! Version 1 uses length-prefixed control records and a pipelined binary file stream.
mod fs;
mod hash;
mod meter;
mod receive;
mod send;

pub use fs::{discard_partials, scan};
pub(crate) use hash::compare;
pub use meter::{Control, Meter};
pub(crate) use receive::receive_parallel;
pub use receive::{ReceiveConfig, receive};
pub(crate) use send::send_parallel;

use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{HashMap, HashSet},
    future::Future,
    path::PathBuf,
    time::Duration,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub(crate) const MAX_MESSAGE: usize = 32 * 1024 * 1024;
pub(crate) const MAX_ITEMS: usize = 200_000;
pub(crate) const MAX_CHUNK: usize = 4 * 1024 * 1024;
pub(crate) const MIN_CHUNK: usize = 512 << 10;
pub(crate) const SMALL_FILE_MAX: u64 = 65_536;
pub(crate) const STAGE: &str = ".tethr-partials";
/// Pre-Tethr staging folder name, migrated on first use (see fs::stage_dir).
pub(crate) const LEGACY_STAGE: &str = ".kable-partials";
pub(crate) const SKIP_OFFSET: u64 = u64::MAX;
pub(crate) const ABORT_DIGEST: [u8; 32] = [0; 32];

pub(crate) async fn io_op<T>(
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

fn deserialize_bounded_vec<'de, D, T>(deserializer: D) -> std::result::Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct BoundedVisitor<T>(std::marker::PhantomData<T>);

    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for BoundedVisitor<T> {
        type Value = Vec<T>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "a sequence of at most {MAX_ITEMS} items")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let cap = seq.size_hint().unwrap_or(0).min(4096);
            let mut out = Vec::with_capacity(cap);
            while let Some(elem) = seq.next_element()? {
                if out.len() >= MAX_ITEMS {
                    return Err(serde::de::Error::custom(
                        "Too many items in control message",
                    ));
                }
                out.push(elem);
            }
            Ok(out)
        }
    }

    deserializer.deserialize_seq(BoundedVisitor(std::marker::PhantomData))
}

pub(crate) struct BoundedVec<T>(pub(crate) Vec<T>);

impl<T: Serialize> Serialize for BoundedVec<T> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for BoundedVec<T> {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        deserialize_bounded_vec(deserializer).map(Self)
    }
}

pub(crate) async fn write_msg<S: AsyncWrite + Unpin, T: Serialize>(s: &mut S, v: &T) -> Result<()> {
    let b = serde_json::to_vec(v)?;
    ensure!(b.len() <= MAX_MESSAGE, "Control message too large");
    s.write_all(&(b.len() as u32).to_be_bytes()).await?;
    s.write_all(&b).await?;
    s.flush().await?;
    Ok(())
}

pub(crate) async fn read_msg<S: AsyncRead + Unpin, T: DeserializeOwned>(
    s: &mut S,
    limit: usize,
) -> Result<T> {
    let len = s.read_u32().await? as usize;
    ensure!(len <= limit, "Oversized control message");
    // Grow incrementally so an unverified length prefix cannot pre-allocate 32 MiB.
    let mut b = Vec::with_capacity(len.min(64 * 1024));
    s.take(len as u64).read_to_end(&mut b).await?;
    ensure!(
        b.len() == len,
        std::io::Error::from(std::io::ErrorKind::UnexpectedEof)
    );
    Ok(serde_json::from_slice(&b)?)
}

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Conflict {
    #[default]
    KeepBoth,
    Replace,
    Skip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub path: String,
    pub size: u64,
    pub dir: bool,
    pub modified: i64,
    pub hidden: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(deserialize_with = "deserialize_bounded_vec")]
    pub items: Vec<Item>,
    pub skipped: usize,
}

pub struct Batch {
    pub manifest: Manifest,
    pub(crate) paths: Vec<PathBuf>,
}

impl Manifest {
    pub fn total(&self) -> u64 {
        self.items
            .iter()
            .fold(0u64, |a, i| a.saturating_add(i.size))
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.items.is_empty() && self.items.len() <= MAX_ITEMS,
            "Select between 1 and 200,000 items"
        );
        ensure!(
            self.items
                .iter()
                .all(|i| (-11644473600..=253402300799).contains(&i.modified)),
            "Invalid file date"
        );
        ensure!(self.total() < i64::MAX as u64, "Invalid transfer size");
        let mut seen = HashSet::with_capacity(self.items.len().min(4096));
        let mut files = HashSet::new();
        let mut ancestors = HashSet::new();
        for i in &self.items {
            ensure!(
                i.path.encode_utf16().count() <= 32000
                    && i.path.split('/').all(fs::safe_name)
                    && (!i.dir || i.size == 0),
                "Unsafe file name"
            );
            let lower = i.path.to_lowercase();
            ensure!(
                seen.insert(lower.clone()),
                "Duplicate path in selection: {}",
                i.path
            );
            if !i.dir {
                ensure!(
                    !ancestors.contains(&lower),
                    "Path conflict in selection: {}",
                    i.path
                );
                files.insert(lower.clone());
            }
            let mut prefix = lower.as_str();
            while let Some((parent, _)) = prefix.rsplit_once('/') {
                ensure!(
                    !files.contains(parent),
                    "Path conflict in selection: {}",
                    i.path
                );
                if !ancestors.insert(parent.to_owned()) {
                    break;
                }
                prefix = parent;
            }
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Resume {
    pub(crate) skip: bool,
    pub(crate) offset: u64,
    pub(crate) prefix: Option<[u8; 32]>,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Reply {
    Decline(String),
    Accept(BoundedVec<Resume>),
    Inspect(BoundedVec<usize>),
}

#[derive(Serialize)]
pub(crate) enum BorrowedReply<'a> {
    Accept(&'a [Resume]),
}

pub type Overrides = HashMap<usize, Conflict>;
pub type Comparison = Vec<(usize, String)>;

pub(crate) async fn manifest<S: AsyncRead + Unpin>(s: &mut S) -> Result<Manifest> {
    let m: Manifest = read_msg(s, MAX_MESSAGE).await?;
    m.validate()?;
    Ok(m)
}

pub(crate) async fn decline<S: AsyncWrite + Unpin>(s: &mut S, why: String) -> Result<()> {
    write_msg(s, &Reply::Decline(why)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, dir: bool) -> Item {
        Item {
            path: path.into(),
            size: if dir { 0 } else { 1 },
            dir,
            modified: 0,
            hidden: false,
        }
    }

    #[test]
    fn rejects_file_dir_prefix_collisions() {
        let first = Manifest {
            items: vec![item("foo", false), item("foo/bar", false)],
            skipped: 0,
        };
        assert!(first.validate().is_err());

        let reverse = Manifest {
            items: vec![item("Foo/bar", false), item("foo", false)],
            skipped: 0,
        };
        assert!(reverse.validate().is_err());

        let valid = Manifest {
            items: vec![item("foo", true), item("foo/bar", false)],
            skipped: 0,
        };
        assert!(valid.validate().is_ok());
    }

    #[test]
    fn enforces_ntfs_utf16_component_limit() {
        let ok = Manifest {
            items: vec![item(&"a".repeat(255), false)],
            skipped: 0,
        };
        assert!(ok.validate().is_ok());

        let too_long = Manifest {
            items: vec![item(&"a".repeat(256), false)],
            skipped: 0,
        };
        assert!(too_long.validate().is_err());

        // 128 surrogate-pair emojis = 256 UTF-16 code units.
        let emoji_over = Manifest {
            items: vec![item(&"😀".repeat(128), false)],
            skipped: 0,
        };
        assert!(emoji_over.validate().is_err());
    }
}
