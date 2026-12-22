//! A change whose caller stops waiting half-way (a request cancelled by a closed connection):
//! the file and memory must still move together, so the next change neither loses values nor
//! seals the file under a key that is gone.

use super::*;
use crate::vault::{KeyVault, MemoryVault, VaultError};
use papote_core::plugin::names::PluginId;
use std::sync::{Mutex, mpsc};
use std::time::Duration;
use tokio::sync::oneshot;

const VALUE: &str = "ghp_PLAINTEXT_VALUE_1234";
const PASSWORD: &str = "correct horse battery";

/// A vault in memory whose first `set` or `delete` (the `gated` one) says it has started,
/// then waits to be released: the change is then half-way, its file written or about to be.
struct GatedVault {
    keys: MemoryVault,
    gated: &'static str,
    started: Mutex<Option<oneshot::Sender<()>>>,
    release: Mutex<mpsc::Receiver<()>>,
}

impl GatedVault {
    fn new(gated: &'static str) -> (Arc<Self>, oneshot::Receiver<()>, mpsc::Sender<()>) {
        let (started, on_start) = oneshot::channel();
        let (release, on_release) = mpsc::channel();
        let vault = Arc::new(Self {
            keys: MemoryVault::new(),
            gated,
            started: Mutex::new(Some(started)),
            release: Mutex::new(on_release),
        });
        (vault, on_start, release)
    }

    fn pause(&self, call: &str) {
        if call != self.gated {
            return;
        }
        let Some(started) = self.started.lock().unwrap().take() else {
            return;
        };
        let _ = started.send(());
        let _ = self
            .release
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(10));
    }
}

impl KeyVault for GatedVault {
    fn available(&self) -> bool {
        self.keys.available()
    }

    fn get(&self, account: &str) -> Result<Option<Zeroizing<Vec<u8>>>, VaultError> {
        self.keys.get(account)
    }

    fn set(&self, account: &str, key: &[u8]) -> Result<(), VaultError> {
        self.pause("set");
        self.keys.set(account, key)
    }

    fn delete(&self, account: &str) -> Result<(), VaultError> {
        self.pause("delete");
        self.keys.delete(account)
    }
}

fn fast() -> KdfParams {
    KdfParams {
        memory_kib: crate::envelope::MIN_MEMORY_KIB,
        iterations: 1,
        parallelism: 1,
    }
}

fn key(id: &str) -> SecretKey {
    SecretKey::plugin(&PluginId::parse("github").unwrap(), id).unwrap()
}

fn text(s: &str) -> SecretText {
    SecretText::new(s)
}

/// Starts `change`, drops it once the vault says it is half-way, then lets the vault go on.
async fn cancel_half_way<F: Future>(
    change: F,
    started: oneshot::Receiver<()>,
    release: mpsc::Sender<()>,
) {
    let change = std::pin::pin!(change);
    tokio::select! {
        _ = change => panic!("the change ended before the vault paused it"),
        _ = started => {}
    }
    release.send(()).unwrap();
}

#[tokio::test]
async fn a_switch_to_a_password_cancelled_half_way_loses_no_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    let (vault, started, release) = GatedVault::new("delete");
    let s = FileSecretStore::open(path.clone(), vault.clone(), fast()).await;
    s.put(&key("token"), Some(&text(VALUE))).await.unwrap();

    // The file is rewritten in password mode and the old vault key is being deleted.
    cancel_half_way(s.set_password(None, &text(PASSWORD)), started, release).await;
    s.put(&key("other"), Some(&text("x"))).await.unwrap();

    let again = FileSecretStore::open(path, vault.clone(), fast()).await;
    let status = again.status().await;
    assert_eq!((status.mode, status.problem), (KeyMode::Password, None));
    again.unlock(&text(PASSWORD)).await.unwrap();
    assert_eq!(again.get(&key("token")).await, Ok(Some(text(VALUE))));
    assert_eq!(again.get(&key("other")).await, Ok(Some(text("x"))));
    assert!(vault.keys.is_empty());
}

#[tokio::test]
async fn a_first_value_cancelled_half_way_is_kept_with_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    let (vault, started, release) = GatedVault::new("set");
    let s = FileSecretStore::open(path.clone(), vault.clone(), fast()).await;

    // The store's first write: its key is going into the vault, its file not written yet.
    cancel_half_way(s.put(&key("token"), Some(&text(VALUE))), started, release).await;
    s.put(&key("other"), Some(&text("x"))).await.unwrap();

    let again = FileSecretStore::open(path, vault.clone(), fast()).await;
    assert_eq!(again.get(&key("token")).await, Ok(Some(text(VALUE))));
    assert_eq!(again.get(&key("other")).await, Ok(Some(text("x"))));
    assert_eq!(vault.keys.len(), 1);
}
