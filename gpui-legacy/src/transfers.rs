use crate::prefs::{COMPLETE_STATUS, JobKind, Record};
use tethr::{
    network::{FinishOutcome, Peer, Server},
    transfer::Control,
};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    time::{Instant, SystemTime},
};

#[derive(Clone)]
pub struct QueuedSend {
    pub peer: Peer,
    pub paths: Vec<PathBuf>,
}

pub struct Job {
    pub id: u64,
    pub peer: Peer,
    pub kind: JobKind,
    pub control: Control,
    pub started: Instant,
    pub done: u64,
    pub total: u64,
    pub count: usize,
    pub index: usize,
    pub current: String,
    pub speed: f64,
    pub samples: Vec<f64>,
    pub destination: Option<PathBuf>,
    pub paths: Vec<PathBuf>,
    pub result: Option<String>,
    pub elapsed: f64,
    pub expanded: bool,
}

impl Job {
    pub fn new(id: u64, peer: Peer, kind: JobKind, control: Control) -> Self {
        Self {
            id,
            peer,
            kind,
            control,
            started: Instant::now(),
            done: 0,
            total: 0,
            count: 0,
            index: 0,
            current: "Preparing…".into(),
            speed: 0.,
            samples: vec![],
            destination: None,
            paths: vec![],
            result: None,
            elapsed: 0.,
            expanded: false,
        }
    }

    pub fn is_active(&self) -> bool {
        self.result.is_none()
    }

    pub fn is_complete(&self) -> bool {
        self.result.as_deref() == Some(COMPLETE_STATUS)
    }

    pub fn paused(&self) -> bool {
        self.control.is_paused()
    }
}

#[derive(Default)]
pub enum DiskBench {
    #[default]
    Idle,
    Running { dir: PathBuf },
    Finished(Result<String, String>),
}

impl DiskBench {
    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }

    pub fn result(&self) -> Option<&Result<String, String>> {
        match self {
            Self::Finished(res) => Some(res),
            _ => None,
        }
    }
}

pub struct TransferManager {
    pub jobs: Vec<Job>,
    pub queue: VecDeque<QueuedSend>,
}

impl TransferManager {
    pub fn new(pending: Vec<(Peer, Vec<PathBuf>)>) -> Self {
        Self {
            jobs: Vec::new(),
            queue: pending
                .into_iter()
                .map(|(peer, paths)| QueuedSend { peer, paths })
                .collect(),
        }
    }

    pub fn has_active(&self) -> bool {
        self.jobs.iter().any(Job::is_active)
    }

    pub fn has_active_or_queued(&self) -> bool {
        self.has_active() || !self.queue.is_empty()
    }

    pub fn badge_count(&self) -> usize {
        self.jobs.iter().filter(|j| j.is_active()).count() + self.queue.len()
    }

    pub fn pending_for_save(&self) -> Vec<(Peer, Vec<PathBuf>)> {
        self.queue
            .iter()
            .map(|q| (q.peer.clone(), q.paths.clone()))
            .chain(
                self.jobs
                    .iter()
                    .filter(|j| j.kind == JobKind::Send && j.is_active())
                    .map(|j| (j.peer.clone(), j.paths.clone())),
            )
            .collect()
    }

    pub fn requeue_active_sends(&mut self) {
        for j in self
            .jobs
            .iter()
            .filter(|j| j.kind == JobKind::Send && j.is_active())
        {
            self.queue.push_back(QueuedSend {
                peer: j.peer.clone(),
                paths: j.paths.clone(),
            });
        }
    }

    pub fn cancel_all(&self) {
        for j in &self.jobs {
            j.control.cancel();
        }
    }

    pub fn interrupt_active(&mut self, link_name: &str) -> Vec<Record> {
        let ids: Vec<u64> = self
            .jobs
            .iter()
            .filter(|j| j.is_active())
            .map(|j| j.id)
            .collect();
        let mut records = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some((record, _)) =
                self.finish(id, FinishOutcome::Failed("Interrupted".into()), link_name)
            {
                records.push(record);
            }
        }
        records
    }

    pub fn on_progress(&mut self, id: u64, done: u64, total: u64, speed: f64, name: String, index: usize) {
        if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
            j.total = total;
            j.done = done;
            if speed > 0. {
                j.speed = if j.samples.is_empty() || j.kind == JobKind::SpeedTest {
                    speed
                } else {
                    j.speed * 0.72 + speed * 0.28
                };
                if j.samples.len() == 64 {
                    j.samples.remove(0);
                }
                j.samples.push(j.speed);
            }
            j.current = name;
            j.index = if done == 0 { 0 } else { index + 1 };
        }
    }

    /// Finalize an active job and return `(Record, notification)` if it was active.
    pub fn finish(
        &mut self,
        id: u64,
        outcome: FinishOutcome,
        link_name: &str,
    ) -> Option<(Record, Notification)> {
        let j = self.jobs.iter_mut().find(|j| j.id == id && j.is_active())?;
        let status = match outcome {
            FinishOutcome::Completed => COMPLETE_STATUS.to_owned(),
            FinishOutcome::Cancelled => "Cancelled".to_owned(),
            FinishOutcome::Retryable(msg) | FinishOutcome::Failed(msg) => msg,
        };
        let complete = status == COMPLETE_STATUS;
        if complete {
            j.index = j.count;
        }
        j.elapsed = j
            .control
            .active_time()
            .unwrap_or_else(|| j.started.elapsed())
            .as_secs_f64();
        j.result = Some(status.clone());
        let note = if complete {
            if let Some(path) = &j.destination {
                Notification::Folder(path.clone())
            } else if j.kind == JobKind::SpeedTest {
                Notification::Message("Speed test complete")
            } else {
                Notification::Message("Transfer complete")
            }
        } else if j.kind == JobKind::SpeedTest {
            Notification::Message("Speed test interrupted. Open Tethr for details.")
        } else {
            Notification::Message("Transfer interrupted. Open Tethr for details.")
        };
        let record = Record {
            link: link_name.to_owned(),
            file: j.current.clone(),
            peer: j.peer.name.clone(),
            kind: j.kind,
            bytes: j.done,
            elapsed: j.elapsed,
            status,
            destination: j.destination.clone(),
            paths: j.paths.clone(),
            when: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        };
        Some((record, note))
    }

    pub fn run_queue(&mut self, server: &Server, peers: &[Peer]) {
        let mut i = 0;
        while i < self.queue.len() {
            let peer_id = &self.queue[i].peer.id;
            let busy = self
                .jobs
                .iter()
                .any(|j| j.kind == JobKind::Send && j.peer.id == *peer_id && j.is_active());
            if busy {
                i += 1;
                continue;
            }
            let Some(online) = peers.iter().find(|p| p.id == *peer_id) else {
                i += 1;
                continue;
            };
            let item = self.queue.remove(i).unwrap();
            let (id, ctrl) = server.send(online.clone(), item.paths.clone());
            let mut job = Job::new(id, online.clone(), JobKind::Send, ctrl);
            job.paths = item.paths;
            self.jobs.push(job);
        }
    }

    pub fn taskbar_progress(&self) -> (u64, u64, bool) {
        let mut done = 0u64;
        let mut total = 0u64;
        let mut any_active = false;
        let mut all_paused = true;
        for j in self.jobs.iter().filter(|j| j.is_active()) {
            any_active = true;
            done = done.saturating_add(j.done);
            total = total.saturating_add(j.total);
            if !j.paused() {
                all_paused = false;
            }
        }
        if any_active && total > 0 {
            (done.min(total.saturating_sub(1)), total, all_paused)
        } else {
            (0, 0, false)
        }
    }
}

pub enum Notification {
    Message(&'static str),
    Folder(PathBuf),
}

pub fn disk_test(dir: &Path) -> anyhow::Result<String> {
    use std::io::{Read, Seek, Write};
    fs::create_dir_all(dir)?;
    let mut f = tempfile::tempfile_in(dir)?;
    let mut block = vec![0u8; 1024 * 1024];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut block);
    let now = Instant::now();
    for _ in 0..128 {
        f.write_all(&block)?
    }
    f.sync_all()?;
    let write = 128. / now.elapsed().as_secs_f64().max(0.001);
    f.rewind()?;
    let now = Instant::now();
    for _ in 0..128 {
        f.read_exact(&mut block)?
    }
    Ok(format!(
        "Write {write:.0} MiB/s   ·   Cached read {:.0} MiB/s",
        128. / now.elapsed().as_secs_f64().max(0.001)
    ))
}
