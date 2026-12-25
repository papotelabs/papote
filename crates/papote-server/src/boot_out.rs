//! The server's start-up lines on stdout (`papote_core::boot`): the steps, the count of
//! plugins read, log lines and what it waits on, then `ready` or `failed`. The app reads them
//! to draw its boot screen; under `pnpm dev`, `shell/scripts/papote-dev.mjs` does.
//!
//! Stdout carries nothing else while starting: logs go to stderr. Every text is cleaned by
//! [`BootLine::to_line`], so a plugin folder's odd name cannot break a line.

use papote_core::API_VERSION;
use papote_core::boot::{BootLine, BootStep, FailureKind};
use papote_store_sqlite::OpenError;
use std::fmt;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Where the start-up lines go: stdout in the binary, a buffer in tests. Cloneable, so a
/// blocking task (reading the plugins) can write too; each line is written whole under a lock.
#[derive(Clone)]
pub struct BootOut {
    out: Arc<Mutex<Box<dyn Write + Send>>>,
    /// Set once the ready line is out: the start-up sequence is over, nothing more is told.
    over: Arc<AtomicBool>,
}

impl BootOut {
    /// Lines to `out`.
    pub fn new(out: Box<dyn Write + Send>) -> Self {
        Self {
            out: Arc::new(Mutex::new(out)),
            over: Arc::default(),
        }
    }

    /// Lines to this process's stdout.
    pub fn stdout() -> Self {
        Self::new(Box::new(std::io::stdout()))
    }

    /// Writes one line and flushes it. The app reads stdout until the ready line, so a write
    /// fails only once the app is gone; then nothing is left to tell.
    fn write(&self, line: &BootLine) -> std::io::Result<()> {
        let mut out = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        writeln!(out, "{}", line.to_line())?;
        out.flush()
    }

    fn tell(&self, line: BootLine) {
        if self.over.load(Ordering::SeqCst) {
            return;
        }
        let _ = self.write(&line);
    }

    /// The first line: the API the rest follows.
    pub fn begin(&self) {
        self.tell(BootLine::Boot {
            api: u64::from(API_VERSION),
        });
    }

    /// A step begins.
    pub fn step(&self, step: BootStep) {
        self.tell(BootLine::Step { step });
    }

    /// `done` of `total` in the current step (clamped to fit the protocol).
    pub fn progress(&self, done: usize, total: usize) {
        let total = u32::try_from(total)
            .unwrap_or(u32::MAX)
            .min(papote_core::boot::MAX_TOTAL);
        let done = u32::try_from(done).unwrap_or(u32::MAX).min(total);
        self.tell(BootLine::Progress { done, total });
    }

    /// A line for the details log.
    pub fn log(&self, text: impl fmt::Display) {
        self.tell(BootLine::Log {
            text: text.to_string(),
        });
    }

    /// What the current step waits on now.
    pub fn waiting(&self, text: impl fmt::Display) {
        self.tell(BootLine::Waiting {
            text: text.to_string(),
        });
    }

    /// The start failed; the caller exits next. Nothing is printed once ready: the app no
    /// longer reads start-up lines then.
    pub fn failed(&self, failure: &StartFailure) {
        self.tell(BootLine::Failed {
            kind: failure.kind,
            reason: failure.reason.clone(),
        });
    }

    /// Serving on `port`: the last line. Its error matters: without it the app never connects.
    pub fn ready(&self, port: u16) -> std::io::Result<()> {
        self.write(&BootLine::Ready {
            port: u64::from(port),
            api: u64::from(API_VERSION),
        })?;
        self.over.store(true, Ordering::SeqCst);
        Ok(())
    }
}

/// Why the server could not start, in words for the person. Attached to an error as its
/// context, so `main` finds it in the chain and prints it as the `failed` line.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{reason}")]
pub struct StartFailure {
    /// What kind of failure.
    pub kind: FailureKind,
    /// A clause read after "Papote couldn't start:".
    pub reason: String,
}

impl StartFailure {
    /// A failure of `kind` saying `reason`.
    pub fn new(kind: FailureKind, reason: impl Into<String>) -> Self {
        Self {
            kind,
            reason: reason.into(),
        }
    }

    /// Why the database at `shown` could not be opened: the store's own words when they are
    /// written for the person (data newer than this build, a failed migration and where the
    /// data was restored from), else that it cannot be opened, SQLite's words being for the log.
    pub fn of_open(error: &OpenError, shown: &str) -> Self {
        let reason = if error.for_the_person() {
            error.to_string()
        } else {
            format!("the database {shown} cannot be opened.")
        };
        Self::new(FailureKind::Database, reason)
    }

    /// Why binding 127.0.0.1:`port` failed. Port 0 (the OS chooses) cannot be in use.
    pub fn of_bind(port: u16, error: &std::io::Error) -> Self {
        Self::of_listen((std::net::Ipv4Addr::LOCALHOST, port).into(), error)
    }

    /// Why binding `addr` failed. Port 0 (the OS chooses) cannot be in use.
    pub fn of_listen(addr: std::net::SocketAddr, error: &std::io::Error) -> Self {
        use std::io::ErrorKind;
        let port = addr.port();
        match error.kind() {
            ErrorKind::AddrInUse => Self::new(
                FailureKind::PortInUse,
                format!("port {port} is already used by another program."),
            ),
            // Windows answers this for ports it keeps for itself (Hyper-V's excluded ranges).
            ErrorKind::PermissionDenied if port != 0 => Self::new(
                FailureKind::PortInUse,
                format!("port {port} is reserved by Windows or another program."),
            ),
            _ => Self::new(
                FailureKind::Other,
                format!("the server could not listen on {addr} ({error})."),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::boot::{Next, Sequence};

    /// A writer the test reads back.
    #[derive(Clone, Default)]
    struct Buffer(Arc<Mutex<Vec<u8>>>);

    impl Write for Buffer {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn what_the_server_prints_the_app_reads() {
        let buffer = Buffer::default();
        let out = BootOut::new(Box::new(buffer.clone()));
        out.begin();
        out.step(BootStep::Server);
        out.log("listening on 127.0.0.1:4317");
        out.step(BootStep::Plugins);
        out.progress(0, 17);
        out.waiting("plugin \u{202E}evil\nname");
        out.progress(99, 17);
        out.ready(4317).unwrap();

        let text = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
        let mut seq = Sequence::new(u64::from(API_VERSION));
        let mut last = None;
        for line in text.lines() {
            last = Some(seq.feed(line).unwrap());
        }
        assert_eq!(last, Some(Next::Ready(4317)));
        assert_eq!(text.lines().count(), 8);
        out.failed(&StartFailure::new(FailureKind::Other, "after ready"));
        out.log("after ready");
        assert_eq!(buffer.0.lock().unwrap().len(), text.len());
    }

    #[test]
    fn a_failure_reads_back_with_its_kind() {
        let buffer = Buffer::default();
        let out = BootOut::new(Box::new(buffer.clone()));
        out.begin();
        let busy = std::io::Error::from(std::io::ErrorKind::AddrInUse);
        out.failed(&StartFailure::of_bind(4317, &busy));
        let text = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
        let mut seq = Sequence::new(u64::from(API_VERSION));
        let lines: Vec<_> = text.lines().map(|l| seq.feed(l).unwrap()).collect();
        assert_eq!(
            lines[1],
            Next::Failed {
                kind: FailureKind::PortInUse,
                reason: "port 4317 is already used by another program.".into()
            }
        );
    }

    #[test]
    fn bind_failures_have_human_reasons() {
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert_eq!(
            StartFailure::of_bind(4317, &denied).kind,
            FailureKind::PortInUse
        );
        assert_eq!(StartFailure::of_bind(0, &denied).kind, FailureKind::Other);
    }

    #[test]
    fn a_newer_database_is_told_in_the_stores_words() {
        let newer = OpenError::NewerData {
            found: 18,
            known: 17,
        };
        assert_eq!(
            StartFailure::of_open(&newer, "/data/papote.db"),
            StartFailure::new(
                FailureKind::Database,
                "this data was written by a newer Papote (data version 18; this build knows up \
                 to 17). Run a newer Papote, or restore a backup made by this version."
            )
        );
        let locked = OpenError::Store(papote_core::store::StoreError::Backend("busy".into()));
        assert_eq!(
            StartFailure::of_open(&locked, "/data/papote.db").reason,
            "the database /data/papote.db cannot be opened."
        );
    }
}
