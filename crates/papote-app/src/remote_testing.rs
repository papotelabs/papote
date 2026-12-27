//! What the remote backend's tests share: folders, the experimental flag, keys, and keychains that
//! can be watched or made to fail. Secrets are never formatted into a message: tests assert on
//! booleans and lengths.

use crate::remote_address::AccessKey;
use crate::remote_keys::{KeyStore, MemoryKeys, Stored};
use papote_core::experimental::{ExperimentalFlag, ExperimentalFlags, FILE_NAME, to_text};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A key as the server makes them, put together at run time.
pub fn hex_key(seed: u8) -> String {
    (0..32u8)
        .map(|i| format!("{:02x}", seed.wrapping_add(i)))
        .collect()
}

/// The access key of `seed`.
pub fn key(seed: u8) -> AccessKey {
    AccessKey::parse(&hex_key(seed)).unwrap_or_else(|e| panic!("{e}"))
}

/// A new empty folder of this test, named `name`.
pub fn folder(name: &str) -> PathBuf {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("papote-remote-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    dir
}

/// Sets the `remoteBackend` experimental flag in `dir`, as the server saves it.
pub fn set_flag(dir: &Path, on: bool) {
    let flags = ExperimentalFlags::default().with(ExperimentalFlag::RemoteBackend, on);
    std::fs::write(dir.join(FILE_NAME), to_text(flags)).unwrap_or_else(|e| panic!("{e}"));
}

/// A keychain that remembers what was asked of it and can refuse reads.
#[derive(Default)]
pub struct Spy {
    pub inner: MemoryKeys,
    pub calls: Mutex<Vec<&'static str>>,
    /// How many of the next reads fail.
    pub failing_reads: AtomicUsize,
}

impl Spy {
    /// How many times `call` was made.
    pub fn count(&self, call: &str) -> usize {
        let calls = self.calls.lock().unwrap_or_else(|e| e.into_inner());
        calls.iter().filter(|c| **c == call).count()
    }

    fn note(&self, call: &'static str) {
        self.calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(call);
    }
}

impl KeyStore for Spy {
    fn get(&self) -> Result<Option<Stored>, String> {
        self.note("get");
        let failing = self.failing_reads.load(Ordering::SeqCst);
        if failing > 0 {
            self.failing_reads.store(failing - 1, Ordering::SeqCst);
            return Err("The OS keychain refused: locked.".into());
        }
        self.inner.get()
    }

    fn set(&self, entry: &Stored) -> Result<(), String> {
        self.note("set");
        self.inner.set(entry)
    }

    fn delete(&self) -> Result<(), String> {
        self.note("delete");
        self.inner.delete()
    }
}
