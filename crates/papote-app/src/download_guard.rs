//! Bounds on downloading an installer, which Tauri's updater does not set: its `Update`
//! carries no timeout (`Update.timeout` is `None` whatever the builder said) and it buffers
//! the whole body in memory before checking the signature. A host that never answers, sends
//! a byte a minute, or sends gigabytes would keep Papote `downloading` forever or exhaust its
//! memory.
//!
//! [`watch`] gives a [`Meter`], fed by the updater's progress callback, and a [`Watch`] that
//! runs the download and drops it (closing its connection) when:
//! - more than [`MAX_INSTALLER_BYTES`] arrive, or the server announces more;
//! - more bytes arrive than the server announced (`Content-Length`);
//! - no byte arrives for [`STALL_TIMEOUT`] (the connection included);
//! - the whole download takes longer than [`DOWNLOAD_TIMEOUT`].
//!
//! The callback cannot stop the updater itself, so a stop takes effect when the download
//! next yields, at most a few chunks later.

use std::future::Future;
use std::time::Duration;
use tokio::sync::watch as channel;

/// The largest installer accepted. Papote's installers are tens of MiB; this leaves room to
/// grow while keeping a hostile host from filling memory.
pub const MAX_INSTALLER_BYTES: u64 = 512 * 1024 * 1024;

/// How long the download may go without a byte before it is given up.
pub const STALL_TIMEOUT: Duration = Duration::from_secs(60);

/// The longest a whole download may take, however steadily the bytes trickle in.
pub const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// What the meter tells the watch: bytes so far, and why to stop, once there is a reason.
#[derive(Debug, Clone, Default)]
struct Signal {
    done: u64,
    stop: Option<String>,
}

/// Counts the bytes as the updater reports them. Lives in the progress callback.
#[derive(Debug)]
pub struct Meter {
    done: u64,
    cap: u64,
    tx: channel::Sender<Signal>,
}

impl Meter {
    /// The bytes received so far.
    pub fn done(&self) -> u64 {
        self.done
    }

    /// Counts a chunk of `len` bytes, `total` being what the server announced; returns the
    /// bytes received so far. Past a bound, tells the watch to stop the download.
    pub fn chunk(&mut self, len: usize, total: Option<u64>) -> u64 {
        self.done = self
            .done
            .saturating_add(u64::try_from(len).unwrap_or(u64::MAX));
        let stop = over(self.done, total, self.cap);
        self.tx.send_replace(Signal {
            done: self.done,
            stop,
        });
        self.done
    }
}

/// Why `done` bytes of an announced `total` are too many, under `cap`.
fn over(done: u64, total: Option<u64>, cap: u64) -> Option<String> {
    let mib = cap / (1024 * 1024);
    match total {
        Some(t) if t > cap => Some(format!(
            "the installer is announced at {t} bytes, more than the {mib} MiB accepted"
        )),
        _ if done > cap => Some(format!(
            "the installer is larger than the {mib} MiB accepted"
        )),
        Some(t) if done > t => Some(format!(
            "the server sent more than the {t} bytes it announced"
        )),
        _ => None,
    }
}

/// Runs a download within the bounds, fed by its [`Meter`].
#[derive(Debug)]
pub struct Watch {
    rx: channel::Receiver<Signal>,
    stall: Duration,
    overall: Duration,
}

/// A meter and its watch, with Papote's bounds.
pub fn watch() -> (Meter, Watch) {
    watch_with(MAX_INSTALLER_BYTES, STALL_TIMEOUT, DOWNLOAD_TIMEOUT)
}

/// [`watch`] with the bounds given, for tests.
pub fn watch_with(cap: u64, stall: Duration, overall: Duration) -> (Meter, Watch) {
    let (tx, rx) = channel::channel(Signal::default());
    (Meter { done: 0, cap, tx }, Watch { rx, stall, overall })
}

impl Watch {
    /// Runs `download` until it ends (its own result, in `Ok`) or a bound stops it: then the
    /// download is dropped and the reason is the `Err`, a phrase for the person.
    pub async fn run<F, T>(self, download: F) -> Result<T, String>
    where
        F: Future<Output = T>,
    {
        let Watch {
            mut rx,
            stall,
            overall,
        } = self;
        let deadline = tokio::time::sleep(overall);
        tokio::pin!(download, deadline);
        // Once the meter is gone (dropped with the download) only the download is awaited.
        let mut metered = true;
        loop {
            tokio::select! {
                biased;
                changed = rx.changed(), if metered => match changed {
                    Ok(()) => {
                        if let Some(why) = rx.borrow_and_update().stop.clone() {
                            return Err(why);
                        }
                    }
                    Err(_) => metered = false,
                },
                // A stop signalled in the download's last poll still wins: an installer past
                // a bound is never kept, even when its last chunk ended the download.
                result = &mut download => {
                    return match rx.borrow().stop.clone() {
                        Some(why) => Err(why),
                        None => Ok(result),
                    };
                }
                () = tokio::time::sleep(stall) => {
                    let done = rx.borrow().done;
                    return Err(format!(
                        "no data arrived for {} seconds ({done} bytes received)",
                        stall.as_secs()
                    ));
                }
                () = &mut deadline => {
                    return Err(format!(
                        "it took longer than {} minutes",
                        overall.as_secs() / 60
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "download_guard_tests.rs"]
mod tests;
