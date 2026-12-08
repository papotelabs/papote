//! The programs started in the background, kept by handle: what each printed (bounded), polled
//! until it ends, killed and forgotten. The component keeps the SDK's `process::Child` here
//! (`lib.rs`); the tests a stand-in, so the bookkeeping is tested natively.

use std::collections::HashMap;

use crate::host::Ended;

/// Kept at most of each stream of a background program.
pub const MAX_OUTPUT: usize = 8 * 1024 * 1024;
/// Read at most at once from a stream.
const READ_CHUNK: u32 = 1024 * 1024;

/// How a program ended: its code (`None` when killed), whether at its timeout, whether killed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub killed: bool,
}

/// What the bookkeeping needs of a started program.
pub trait Child {
    /// At most `max` bytes it printed, without waiting; `None` or empty when nothing more is there.
    fn read_stdout(&self, max: u32) -> Option<Vec<u8>>;
    fn read_stderr(&self, max: u32) -> Option<Vec<u8>>;
    /// `Some` once it has ended.
    fn status(&self) -> Option<Status>;
    fn kill(&self);
}

struct Kept<C> {
    child: C,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl<C: Child> Kept<C> {
    fn drain(&mut self) {
        drain(|max| self.child.read_stdout(max), &mut self.stdout);
        drain(|max| self.child.read_stderr(max), &mut self.stderr);
    }
}

/// Reads what is there into `kept`, keeping at most [`MAX_OUTPUT`] bytes (the first ones).
fn drain(read: impl Fn(u32) -> Option<Vec<u8>>, kept: &mut Vec<u8>) {
    while let Some(bytes) = read(READ_CHUNK) {
        if bytes.is_empty() {
            break;
        }
        let room = MAX_OUTPUT.saturating_sub(kept.len());
        kept.extend_from_slice(&bytes[..bytes.len().min(room)]);
    }
}

/// The last `max` bytes of `bytes`.
fn tail(bytes: &[u8], max: usize) -> Vec<u8> {
    bytes[bytes.len().saturating_sub(max)..].to_vec()
}

/// The background programs by handle.
pub struct Children<C> {
    next: u64,
    kept: HashMap<u64, Kept<C>>,
}

impl<C> Default for Children<C> {
    fn default() -> Self {
        Self { next: 0, kept: HashMap::new() }
    }
}

impl<C: Child> Children<C> {
    /// Keeps `child`; its handle.
    pub fn add(&mut self, child: C) -> u64 {
        self.next += 1;
        self.kept.insert(self.next, Kept { child, stdout: Vec::new(), stderr: Vec::new() });
        self.next
    }

    /// How many are kept.
    pub fn len(&self) -> usize {
        self.kept.len()
    }

    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }

    /// The end of what it printed so far, at most `max` bytes of each stream: a copy of the tail
    /// only, however much is kept.
    pub fn output(&mut self, handle: u64, max: usize) -> (Vec<u8>, Vec<u8>) {
        let Some(kept) = self.kept.get_mut(&handle) else { return (Vec::new(), Vec::new()) };
        kept.drain();
        (tail(&kept.stdout, max), tail(&kept.stderr, max))
    }

    /// `Some` once it has ended, with all it printed (the handle is then forgotten); an unknown
    /// handle (killed, or polled to its end) answers killed.
    pub fn poll(&mut self, handle: u64) -> Option<Ended> {
        let Some(kept) = self.kept.get_mut(&handle) else {
            return Some(Ended { killed: true, ..Ended::default() });
        };
        kept.drain();
        let status = kept.child.status()?;
        kept.drain();
        let kept = self.kept.remove(&handle)?;
        Some(Ended { exit_code: status.exit_code, timed_out: status.timed_out, killed: status.killed, stdout: kept.stdout, stderr: kept.stderr })
    }

    /// Kills it and forgets it, with what it printed.
    pub fn kill(&mut self, handle: u64) {
        if let Some(kept) = self.kept.remove(&handle) {
            kept.child.kill();
        }
    }
}
