//! A write whose file is in place but whose folder could not be flushed (on macOS and Linux, a
//! failed `fsync` of the folder after the rename): the change is made, memory follows the file,
//! and the caller is told it may not survive a power cut. A write that fails before the rename
//! still changes nothing.

use super::*;
use crate::vault::MemoryVault;
use papote_core::plugin::names::PluginId;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

const VALUE: &str = "ghp_PLAINTEXT_VALUE_1234";
const PASSWORD: &str = "correct horse battery";
const NEW_PASSWORD: &str = "another password";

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

/// A clock that never moves: the delay after wrong passwords is seen whole.
struct Still(Instant);

impl Clock for Still {
    fn now(&self) -> Instant {
        self.0
    }
}

/// The store at `dir`'s file, with a folder flush that fails while the flag it answers is set.
async fn store(
    dir: &tempfile::TempDir,
    vault: &Arc<MemoryVault>,
) -> (FileSecretStore, Arc<AtomicBool>) {
    let failing = Arc::new(AtomicBool::new(false));
    let (flag, os) = (failing.clone(), file::os_folder_sync());
    let sync: file::FolderSync = Arc::new(move |folder: &Path| {
        if flag.load(Ordering::SeqCst) {
            return Err(std::io::Error::other("the folder could not be flushed"));
        }
        os(folder)
    });
    let path = dir.path().join(FILE_NAME);
    let clock = Arc::new(Still(Instant::now()));
    let s = FileSecretStore::open_with_sync(path, vault.clone(), fast(), clock, sync).await;
    (s, failing)
}

/// The store as the next start reads it from disk.
async fn reopened(dir: &tempfile::TempDir, vault: &Arc<MemoryVault>) -> FileSecretStore {
    FileSecretStore::open(dir.path().join(FILE_NAME), vault.clone(), fast()).await
}

#[track_caller]
fn assert_unsure(result: Result<(), SecretStoreError>) {
    assert!(
        matches!(&result, Err(e @ SecretStoreError::NotDurable(_)) if e.was_saved()),
        "{result:?}"
    );
}

#[tokio::test]
async fn password_to_vault_with_an_unsure_flush_keeps_the_new_key() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::new());
    let (s, failing) = store(&dir, &vault).await;
    s.set_password(None, &text(PASSWORD)).await.unwrap();
    s.put(&key("token"), Some(&text(VALUE))).await.unwrap();

    failing.store(true, Ordering::SeqCst);
    assert_unsure(s.use_vault(Some(&text(PASSWORD))).await);
    assert_eq!(s.status().await.mode, KeyMode::Vault);
    assert_eq!(vault.len(), 1, "the key of the file in place is kept");

    let again = reopened(&dir, &vault).await;
    let status = again.status().await;
    assert_eq!(
        (status.mode, status.locked, status.problem),
        (KeyMode::Vault, false, None)
    );
    assert_eq!(again.get(&key("token")).await, Ok(Some(text(VALUE))));
}

#[tokio::test]
async fn a_password_changed_with_an_unsure_flush_stays_changed() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::missing());
    let (s, failing) = store(&dir, &vault).await;
    s.set_password(None, &text(PASSWORD)).await.unwrap();
    s.put(&key("token"), Some(&text(VALUE))).await.unwrap();
    let (wrong, new) = (text("wrong one"), text(NEW_PASSWORD));
    for _ in 0..5 {
        let refused = s.set_password(Some(&wrong), &new).await;
        assert_eq!(refused, Err(SecretStoreError::WrongPassword));
    }

    failing.store(true, Ordering::SeqCst);
    assert_unsure(s.set_password(Some(&text(PASSWORD)), &new).await);
    // The right password, though the write is unsure: the wrong ones before it are forgotten,
    // so the next two wrong ones are not yet held back.
    for _ in 0..2 {
        let refused = s.set_password(Some(&wrong), &text(PASSWORD)).await;
        assert_eq!(refused, Err(SecretStoreError::WrongPassword));
    }
    failing.store(false, Ordering::SeqCst);
    // Sealed with the new key and the new password, not the old ones memory held before.
    s.put(&key("other"), Some(&text("x"))).await.unwrap();

    let again = reopened(&dir, &vault).await;
    assert_eq!(
        again.unlock(&text(PASSWORD)).await,
        Err(SecretStoreError::WrongPassword)
    );
    again.unlock(&text(NEW_PASSWORD)).await.unwrap();
    assert_eq!(again.get(&key("token")).await, Ok(Some(text(VALUE))));
    assert_eq!(again.get(&key("other")).await, Ok(Some(text("x"))));
}

#[tokio::test]
async fn a_secret_saved_with_an_unsure_flush_is_kept_and_told() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::new());
    let (s, failing) = store(&dir, &vault).await;
    s.put(&key("token"), Some(&text(VALUE))).await.unwrap();

    failing.store(true, Ordering::SeqCst);
    assert_unsure(s.put(&key("other"), Some(&text("x"))).await);
    assert_eq!(s.get(&key("other")).await, Ok(Some(text("x"))));

    let again = reopened(&dir, &vault).await;
    assert_eq!(again.get(&key("token")).await, Ok(Some(text(VALUE))));
    assert_eq!(again.get(&key("other")).await, Ok(Some(text("x"))));
}

#[tokio::test]
async fn a_removal_with_an_unsure_flush_is_kept_and_told() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::new());
    let (s, failing) = store(&dir, &vault).await;
    s.put(&key("token"), Some(&text(VALUE))).await.unwrap();
    s.put(&key("other"), Some(&text("x"))).await.unwrap();

    failing.store(true, Ordering::SeqCst);
    assert_unsure(s.put(&key("other"), None).await);
    assert_eq!(s.keys().await, Ok(vec![key("token")]));

    let again = reopened(&dir, &vault).await;
    assert_eq!(again.keys().await, Ok(vec![key("token")]));
}

#[tokio::test]
async fn vault_to_password_with_an_unsure_flush_keeps_the_old_vault_key() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::new());
    let (s, failing) = store(&dir, &vault).await;
    s.put(&key("token"), Some(&text(VALUE))).await.unwrap();
    let before = std::fs::read(dir.path().join(FILE_NAME)).unwrap();

    failing.store(true, Ordering::SeqCst);
    assert_unsure(s.set_password(None, &text(PASSWORD)).await);
    let status = s.status().await;
    assert_eq!((status.mode, status.locked), (KeyMode::Password, false));
    assert_eq!(s.get(&key("token")).await, Ok(Some(text(VALUE))));
    assert_eq!(vault.len(), 1, "the old file may come back: its key stays");

    let again = reopened(&dir, &vault).await;
    again.unlock(&text(PASSWORD)).await.unwrap();
    assert_eq!(again.get(&key("token")).await, Ok(Some(text(VALUE))));

    // A power cut brings the old file back: it still opens by itself.
    std::fs::write(dir.path().join(FILE_NAME), before).unwrap();
    let rolled_back = reopened(&dir, &vault).await;
    assert_eq!(rolled_back.status().await.problem, None);
    assert_eq!(rolled_back.get(&key("token")).await, Ok(Some(text(VALUE))));
}

#[tokio::test]
async fn a_new_store_made_with_an_unsure_flush_is_kept() {
    // The first secret of a store with a vault.
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::new());
    let (s, failing) = store(&dir, &vault).await;
    failing.store(true, Ordering::SeqCst);
    assert_unsure(s.put(&key("token"), Some(&text(VALUE))).await);
    assert_eq!(s.get(&key("token")).await, Ok(Some(text(VALUE))));
    assert_eq!(vault.len(), 1);
    let again = reopened(&dir, &vault).await;
    assert_eq!(again.get(&key("token")).await, Ok(Some(text(VALUE))));

    // The vault chosen before anything is saved.
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::new());
    let (s, failing) = store(&dir, &vault).await;
    failing.store(true, Ordering::SeqCst);
    assert_unsure(s.use_vault(None).await);
    assert!(s.status().await.created);
    let again = reopened(&dir, &vault).await;
    let status = again.status().await;
    assert_eq!((status.mode, status.problem), (KeyMode::Vault, None));

    // A master password set before anything is saved.
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::missing());
    let (s, failing) = store(&dir, &vault).await;
    failing.store(true, Ordering::SeqCst);
    assert_unsure(s.set_password(None, &text(PASSWORD)).await);
    assert!(!s.status().await.locked);
    let again = reopened(&dir, &vault).await;
    again.unlock(&text(PASSWORD)).await.unwrap();
}

#[tokio::test]
async fn a_write_that_fails_before_the_rename_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::new());
    let (s, _failing) = store(&dir, &vault).await;
    s.set_password(None, &text(PASSWORD)).await.unwrap();
    s.put(&key("token"), Some(&text(VALUE))).await.unwrap();
    // A folder where the file was: the rename over it fails on every OS.
    let path = dir.path().join(FILE_NAME);
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("in the way"), b"x").unwrap();

    let moved = s.use_vault(Some(&text(PASSWORD))).await;
    assert!(matches!(moved, Err(SecretStoreError::Io(_))), "{moved:?}");
    assert!(
        vault.is_empty(),
        "the key of a file never written is removed"
    );
    let status = s.status().await;
    assert_eq!((status.mode, status.locked), (KeyMode::Password, false));
    let put = s.put(&key("other"), Some(&text("x"))).await;
    assert!(matches!(put, Err(SecretStoreError::Io(_))), "{put:?}");
    assert_eq!(s.keys().await, Ok(vec![key("token")]));
    let leftovers = std::fs::read_dir(dir.path()).unwrap().count();
    assert_eq!(leftovers, 1, "no temporary file is left");
}
