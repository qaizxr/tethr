use super::{MAX_CHUNK, Manifest, Resume};
use anyhow::{Result, ensure};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::Notify;

#[derive(Clone, Default, Debug)]
pub struct Control {
    pause: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    disconnected: Arc<AtomicBool>,
    notify: Arc<Notify>,
    clock: Arc<Mutex<ClockState>>,
}

#[derive(Clone, Copy, Default, Debug)]
enum ClockState {
    #[default]
    NotStarted,
    Running {
        since: Instant,
        accumulated: Duration,
    },
    Paused(Duration),
    Finished(Duration),
}

impl ClockState {
    fn elapsed(&self) -> Option<Duration> {
        match *self {
            Self::NotStarted => None,
            Self::Running { since, accumulated } => Some(accumulated + since.elapsed()),
            Self::Paused(total) | Self::Finished(total) => Some(total),
        }
    }
}

impl Control {
    pub fn is_paused(&self) -> bool {
        self.pause.load(Ordering::Acquire)
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }

    pub(crate) fn is_disconnected(&self) -> bool {
        self.disconnected.load(Ordering::Acquire)
    }

    pub(crate) fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    pub fn set_paused(&self, paused: bool) {
        let mut clock = self.clock.lock().unwrap_or_else(|e| e.into_inner());
        let was_paused = self.pause.swap(paused, Ordering::AcqRel);
        if was_paused == paused {
            return;
        }
        *clock = match *clock {
            ClockState::Running { since, accumulated } if paused => {
                ClockState::Paused(accumulated + since.elapsed())
            }
            ClockState::Paused(accumulated) if !paused => ClockState::Running {
                since: Instant::now(),
                accumulated,
            },
            other => other,
        };
        if !paused {
            self.notify.notify_waiters();
        }
    }

    pub fn toggle_pause(&self) {
        self.set_paused(!self.is_paused());
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
        self.notify.notify_waiters();
    }

    pub(crate) fn disconnect(&self) {
        self.disconnected.store(true, Ordering::Release);
        self.cancel();
    }

    pub(crate) async fn cancelled(&self) {
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.is_cancelled() {
                return;
            }
            notified.await;
        }
    }

    pub(crate) fn start_clock(&self) {
        let mut clock = self.clock.lock().unwrap_or_else(|e| e.into_inner());
        *clock = if self.is_paused() {
            ClockState::Paused(Duration::ZERO)
        } else {
            ClockState::Running {
                since: Instant::now(),
                accumulated: Duration::ZERO,
            }
        };
    }

    pub(crate) fn finish_clock(&self) {
        let mut clock = self.clock.lock().unwrap_or_else(|e| e.into_inner());
        *clock = match *clock {
            ClockState::NotStarted => ClockState::NotStarted,
            ClockState::Running { since, accumulated } => {
                ClockState::Finished(accumulated + since.elapsed())
            }
            ClockState::Paused(total) | ClockState::Finished(total) => ClockState::Finished(total),
        };
    }

    pub fn active_time(&self) -> Option<Duration> {
        self.clock
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .elapsed()
    }

    pub async fn check(&self) -> Result<()> {
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            ensure!(!self.is_cancelled(), "Cancelled");
            if !self.is_paused() {
                return Ok(());
            }
            notified.await;
        }
    }
}

type ProgressReport = Box<dyn FnMut(u64, u64, f64, &str, usize) + Send>;

pub struct Meter {
    pub control: Control,
    pub done: u64,
    pub total: u64,
    created: Instant,
    last: Duration,
    prev: u64,
    report: ProgressReport,
}

impl Meter {
    pub fn new(
        control: Control,
        report: impl FnMut(u64, u64, f64, &str, usize) + Send + 'static,
    ) -> Self {
        Self {
            control,
            done: 0,
            total: 0,
            created: Instant::now(),
            last: Duration::ZERO,
            prev: 0,
            report: Box::new(report),
        }
    }

    pub(crate) fn begin(&mut self, manifest: &Manifest, plans: &[Resume]) -> Result<()> {
        ensure!(plans.len() == manifest.items.len(), "Incomplete response");
        self.total = 0;
        for (item, plan) in manifest.items.iter().zip(plans) {
            if !item.dir && !plan.skip {
                ensure!(plan.offset <= item.size, "Invalid resume position");
                self.total += item.size - plan.offset;
            }
        }
        self.control.start_clock();
        if let Some(first) = manifest.items.first() {
            (self.report)(0, self.total, 0., &first.path, 0);
        }
        Ok(())
    }

    pub(crate) fn restart_prefix(&mut self, offset: u64, name: &str, index: usize) {
        self.total += offset;
        (self.report)(self.done, self.total, 0., name, index);
    }

    pub fn tick(&mut self, n: u64, name: &str, index: usize) {
        if n == 0 {
            return;
        }
        self.done += n;
        let elapsed = self
            .control
            .active_time()
            .unwrap_or_else(|| self.created.elapsed());
        let dt = elapsed.saturating_sub(self.last);
        if (self.prev == 0 && self.done >= MAX_CHUNK as u64)
            || dt.as_millis() >= 150
            || (self.done == self.total && self.done != self.prev)
        {
            let speed = if self.done == self.total {
                self.done as f64 / elapsed.as_secs_f64().max(0.001)
            } else {
                (self.done - self.prev) as f64 / dt.as_secs_f64().max(0.001)
            };
            (self.report)(self.done, self.total, speed, name, index);
            self.last = elapsed;
            self.prev = self.done;
        }
    }
}

#[derive(Default)]
pub(crate) struct Delivery {
    pub(crate) lanes: crate::lanes::Flushed,
    pub(crate) buffered: u64,
    encoded: u64,
    pub(crate) last_item: usize,
}

impl Delivery {
    pub(crate) fn inline(&mut self, logical: usize, encoded: usize) {
        self.buffered += logical as u64;
        self.encoded += encoded as u64;
    }

    pub(crate) fn record(&mut self, meter: &mut Meter, manifest: &Manifest, flushed: bool) {
        let (mut logical, encoded) = self.lanes.take();
        self.encoded += encoded;
        if flushed {
            logical += std::mem::take(&mut self.buffered);
        }
        if logical > 0 {
            meter.tick(
                logical,
                &manifest.items[self.last_item].path,
                self.last_item,
            );
        }
    }

    pub(crate) fn rate(&self, meter: &Meter) -> Option<f64> {
        if self.encoded < 32 << 20 {
            return None;
        }
        Some(self.encoded as f64 / meter.control.active_time()?.as_secs_f64().max(0.001))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transfer::Item;

    #[test]
    fn resume_fallback_and_pauses_use_only_active_payload() {
        let control = Control::default();
        let mut meter = Meter::new(control.clone(), |_, _, _, _, _| {});
        let manifest = Manifest {
            items: vec![Item {
                path: "test".into(),
                size: 100,
                modified: 0,
                dir: false,
                hidden: false,
            }],
            skipped: 0,
        };
        assert!(control.active_time().is_none());
        meter
            .begin(
                &manifest,
                &[Resume {
                    offset: 40,
                    prefix: None,
                    skip: false,
                }],
            )
            .unwrap();
        assert_eq!((meter.done, meter.total), (0, 60));
        meter.restart_prefix(40, "test", 0);
        assert_eq!((meter.done, meter.total), (0, 100));
        control.toggle_pause();
        let paused = control.active_time().unwrap();
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(control.active_time().unwrap(), paused);
        control.toggle_pause();
        meter.tick(100, "test", 0);
        control.finish_clock();
        assert_eq!((meter.done, meter.total), (100, 100));
    }

    #[test]
    fn finish_clock_on_unstarted_keeps_none() {
        let control = Control::default();
        assert!(control.active_time().is_none());
        control.finish_clock();
        assert!(control.active_time().is_none());
    }
}
