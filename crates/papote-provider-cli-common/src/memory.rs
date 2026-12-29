//! A segment's memory cap (`claudeMaxMemoryMb`, wiki: Claude Code provider › Limits): the
//! memory of the tree of the CLI and everything it starts is read every [`POLL`]; past the cap
//! the segment kills the tree and the turn fails ([`over_cap`]). A Papote tool call in flight
//! does not exempt it. The reading over the cap is kept ([`Watch::tripped`]) and only tried
//! on the segment's bounded channel: a full channel (the engine behind) cannot hold it back,
//! as the segment looks at it before each read.
//!
//! On Windows the Job object also refuses an allocation past the cap
//! ([`papote_process::Spec::memory_limit`]), which stops a runaway between two readings: the
//! CLI then ends without a result, and [`Watch::reached`] tells that end from another.
//! `papote-process` measures; what a figure means is decided here.

use papote_core::provider::{ProviderError, ProviderErrorKind};
use papote_process::{MemoryMeter, ProcessError};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// How often the tree's memory is read.
pub const POLL: Duration = Duration::from_secs(2);

/// A peak within this share of the cap (a tenth) counts as having met it: the allocation the
/// Job object refused may have been a large one, so the peak before it stays below the cap.
const NEAR: u64 = 10;

const MIB: u64 = 1024 * 1024;

/// The cap of one segment and what was read of its tree. `I` is the segment's item type;
/// the watch wakes the segment with `over(used)` on its channel.
pub struct Watch<I> {
    cli: &'static str,
    cap: u64,
    over: fn(u64) -> I,
    meter: Option<MemoryMeter>,
    readings: Arc<Readings>,
}

/// What the watch read, shared with its task.
#[derive(Default)]
pub struct Readings {
    /// The highest reading.
    highest: AtomicU64,
    /// The first reading over the cap; 0 while none was.
    over: AtomicU64,
}

impl Readings {
    /// The highest reading so far.
    pub fn highest(&self) -> &AtomicU64 {
        &self.highest
    }

    /// The reading over the cap; 0 while none was.
    pub fn over(&self) -> &AtomicU64 {
        &self.over
    }
}

impl<I: Send + 'static> Watch<I> {
    /// The watch of a segment of the CLI named `cli` (in the failure's text) capped at `cap`
    /// bytes, reading nothing yet; `over` makes the item sent when the cap is passed.
    pub fn new(cli: &'static str, cap: u64, over: fn(u64) -> I) -> Self {
        Self {
            cli,
            cap,
            over,
            meter: None,
            readings: Arc::default(),
        }
    }

    /// Reads `meter` every [`POLL`] until the tree is over the cap, then keeps that reading
    /// and wakes the segment with the item `over` makes on `tx`.
    pub fn start(&mut self, meter: MemoryMeter, tx: mpsc::Sender<I>) -> JoinHandle<()> {
        self.meter = Some(meter.clone());
        tokio::spawn(watch(
            move || meter.used(),
            self.cap,
            POLL,
            self.readings.clone(),
            tx,
            self.over,
        ))
    }

    /// The reading over the cap, once there was one.
    pub fn tripped(&self) -> Option<u64> {
        Some(self.readings.over.load(Ordering::SeqCst)).filter(|used| *used > 0)
    }

    /// Whether the tree came within a tenth of the cap: by the highest reading, or by the peak
    /// the OS kept (a Job object on Windows), which sees what no reading caught.
    pub fn reached(&self) -> bool {
        let kept = self
            .meter
            .as_ref()
            .and_then(|m| m.peak().ok().flatten())
            .unwrap_or(0);
        let highest = self.readings.highest.load(Ordering::Relaxed);
        near(highest.max(kept), self.cap)
    }

    /// The failure of a segment whose tree passed the cap.
    pub fn failure(&self) -> ProviderError {
        over_cap(self.cli, self.cap)
    }

    /// What the watch read.
    pub fn readings(&self) -> &Arc<Readings> {
        &self.readings
    }
}

/// Whether `peak` is within a tenth of `cap`.
fn near(peak: u64, cap: u64) -> bool {
    peak >= cap - cap / NEAR
}

/// The failure of a segment of `cli` whose tree passed `cap` bytes: `Other`, so the
/// `turn-failed` card shows the text (no retry suggested, as `unavailable` would).
pub fn over_cap(cli: &str, cap: u64) -> ProviderError {
    over_cap_ending(cli, cap, "the turn failed")
}

/// The failure of a process of `cli` whose tree passed `cap` bytes: `Other`, its text naming
/// the cap and ending with what failed (`the turn failed`, `the compaction failed`).
pub fn over_cap_ending(cli: &str, cap: u64, ending: &str) -> ProviderError {
    ProviderError::new(
        ProviderErrorKind::Other,
        format!(
            "{cli}'s processes used more than {} MB (the workspace's claudeMaxMemoryMb \
             limit); {ending}",
            cap / MIB
        ),
    )
}

/// Every `every`, takes a reading of `read` off the async threads; the first over `cap` is kept
/// in `readings`, tried on `tx` as `over(used)` (a full channel drops it: the segment reads the
/// kept one first), and ends the watch. A failed reading is skipped (logged the first time):
/// the cap is then the Job object's alone, on Windows.
pub async fn watch<F, I>(
    read: F,
    cap: u64,
    every: Duration,
    readings: Arc<Readings>,
    tx: mpsc::Sender<I>,
    over: fn(u64) -> I,
) where
    F: Fn() -> Result<u64, ProcessError> + Send + Sync + 'static,
{
    let read = Arc::new(read);
    let mut logged = false;
    loop {
        tokio::time::sleep(every).await;
        let reader = read.clone();
        let Ok(reading) = tokio::task::spawn_blocking(move || reader()).await else {
            return;
        };
        let used = match reading {
            Ok(used) => used,
            Err(e) => {
                if !logged {
                    eprintln!("papote-server: the memory of a segment was not read: {e}");
                    logged = true;
                }
                continue;
            }
        };
        readings.highest.fetch_max(used, Ordering::Relaxed);
        if used > cap {
            readings.over.store(used, Ordering::SeqCst);
            let _ = tx.try_send(over(used));
            return;
        }
    }
}

#[cfg(test)]
#[path = "memory_tests.rs"]
mod tests;
