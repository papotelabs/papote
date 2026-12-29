//! The local store against a real file in a temporary folder and a vault in memory (the OS
//! vault is never touched by these tests).

use super::*;
use crate::envelope::{
    CryptoError, Envelope, Values, open_values, seal_values, unwrap_key, wrap_key,
};
use crate::vault::MemoryVault;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use papote_core::plugin::names::PluginId;

const VALUE: &str = "ghp_PLAINTEXT_VALUE_1234";
const PASSWORD: &str = "correct horse battery";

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

async fn store(dir: &tempfile::TempDir, vault: &Arc<MemoryVault>) -> FileSecretStore {
    FileSecretStore::open(dir.path().join(FILE_NAME), vault.clone(), fast()).await
}

/// The file's bytes: they must never hold a value, a name or the password.
fn assert_no_plaintext(dir: &tempfile::TempDir) {
    let raw = std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap();
    for clear in [VALUE, "github", "token", PASSWORD] {
        assert!(!raw.contains(clear), "{clear:?} found in the file:\n{raw}");
    }
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|n| n != FILE_NAME)
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[tokio::test]
async fn a_vault_store_round_trips_and_opens_by_itself() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::new());
    let s = store(&dir, &vault).await;
    let fresh = s.status().await;
    assert_eq!(
        (fresh.mode, fresh.locked, fresh.created),
        (KeyMode::Vault, false, false)
    );
    assert_eq!(s.get(&key("token")).await, Ok(None));
    s.put(&key("token"), Some(&text(VALUE))).await.unwrap();
    s.put(&key("other"), Some(&text("x"))).await.unwrap();
    s.put(&key("other"), None).await.unwrap();
    assert_eq!(vault.len(), 1);
    assert_no_plaintext(&dir);

    let again = store(&dir, &vault).await;
    let status = again.status().await;
    assert_eq!(
        (status.mode, status.locked, status.created),
        (KeyMode::Vault, false, true)
    );
    assert_eq!(again.get(&key("token")).await, Ok(Some(text(VALUE))));
    assert_eq!(again.keys().await, Ok(vec![key("token")]));
    assert_eq!(again.lock().await, Err(SecretStoreError::NotPasswordMode));
}

#[tokio::test]
async fn a_password_store_is_locked_at_start_and_refuses_a_wrong_password() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::missing());
    let s = store(&dir, &vault).await;
    let fresh = s.status().await;
    assert_eq!(
        (fresh.mode, fresh.locked, fresh.vault_available),
        (KeyMode::Password, true, false)
    );
    // Nothing is set, so nothing is locked yet; but nothing can be saved either.
    assert_eq!(s.get(&key("token")).await, Ok(None));
    assert_eq!(
        s.put(&key("token"), Some(&text(VALUE))).await,
        Err(SecretStoreError::NoPassword)
    );
    s.set_password(None, &text(PASSWORD)).await.unwrap();
    s.put(&key("token"), Some(&text(VALUE))).await.unwrap();
    assert_no_plaintext(&dir);

    let again = store(&dir, &vault).await;
    assert!(again.status().await.locked);
    assert_eq!(
        again.get(&key("token")).await,
        Err(SecretStoreError::Locked)
    );
    assert_eq!(again.keys().await, Err(SecretStoreError::Locked));
    assert_eq!(
        again.put(&key("token"), None).await,
        Err(SecretStoreError::Locked)
    );
    assert_eq!(
        again.unlock(&text("not the password")).await,
        Err(SecretStoreError::WrongPassword)
    );
    again.unlock(&text(PASSWORD)).await.unwrap();
    assert_eq!(again.get(&key("token")).await, Ok(Some(text(VALUE))));
    again.lock().await.unwrap();
    assert_eq!(
        again.get(&key("token")).await,
        Err(SecretStoreError::Locked)
    );
}

#[tokio::test]
async fn switching_modes_keeps_the_values_and_moves_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::new());
    let s = store(&dir, &vault).await;
    s.put(&key("token"), Some(&text(VALUE))).await.unwrap();

    // Vault → password: the key leaves the vault.
    s.set_password(None, &text(PASSWORD)).await.unwrap();
    assert!(vault.is_empty());
    assert_eq!(s.status().await.mode, KeyMode::Password);
    assert_no_plaintext(&dir);
    let locked = store(&dir, &vault).await;
    assert_eq!(
        locked.get(&key("token")).await,
        Err(SecretStoreError::Locked)
    );

    // Changing it needs the current one.
    assert_eq!(
        locked.set_password(None, &text("another password")).await,
        Err(SecretStoreError::WrongPassword)
    );
    assert_eq!(
        locked
            .set_password(Some(&text("wrong one")), &text("another password"))
            .await,
        Err(SecretStoreError::WrongPassword)
    );
    locked
        .set_password(Some(&text(PASSWORD)), &text("another password"))
        .await
        .unwrap();
    let changed = store(&dir, &vault).await;
    assert_eq!(
        changed.unlock(&text(PASSWORD)).await,
        Err(SecretStoreError::WrongPassword)
    );

    // Password → vault, from locked, with the password: opens by itself afterwards.
    assert_eq!(changed.use_vault(None).await, Err(SecretStoreError::Locked));
    changed
        .use_vault(Some(&text("another password")))
        .await
        .unwrap();
    assert_eq!(vault.len(), 1);
    let opened = store(&dir, &vault).await;
    let status = opened.status().await;
    assert_eq!((status.mode, status.locked), (KeyMode::Vault, false));
    assert_eq!(opened.get(&key("token")).await, Ok(Some(text(VALUE))));
    assert_no_plaintext(&dir);
}

#[tokio::test]
async fn a_missing_vault_key_or_a_damaged_file_is_a_problem_not_an_empty_store() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::new());
    let s = store(&dir, &vault).await;
    s.put(&key("token"), Some(&text(VALUE))).await.unwrap();
    vault.clear();
    let lost = store(&dir, &vault).await;
    let status = lost.status().await;
    assert_eq!(status.problem, Some(StoreProblem::VaultKeyMissing));
    assert!(status.locked);
    assert!(matches!(
        lost.get(&key("token")).await,
        Err(SecretStoreError::NoVault(_))
    ));

    // A changed ciphertext: the seal no longer opens with the right key.
    let dir = tempfile::tempdir().unwrap();
    let s = store(&dir, &vault).await;
    s.put(&key("token"), Some(&text(VALUE))).await.unwrap();
    let path = dir.path().join(FILE_NAME);
    let mut env: Envelope = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut bytes = B64.decode(&env.data.ciphertext).unwrap();
    bytes[0] ^= 1;
    env.data.ciphertext = B64.encode(bytes);
    std::fs::write(&path, serde_json::to_string(&env).unwrap()).unwrap();
    let tampered = store(&dir, &vault).await;
    assert_eq!(
        tampered.status().await.problem,
        Some(StoreProblem::Unreadable)
    );

    // Not a store file at all.
    std::fs::write(&path, b"{ not json").unwrap();
    let damaged = store(&dir, &vault).await;
    assert_eq!(
        damaged.status().await.problem,
        Some(StoreProblem::Unreadable)
    );
    // Nothing overwrites a file the store cannot read.
    assert!(matches!(
        damaged.put(&key("token"), Some(&text("new"))).await,
        Err(SecretStoreError::Unreadable(_))
    ));
    assert_eq!(std::fs::read(&path).unwrap(), b"{ not json");
}

#[test]
fn a_wrapped_key_opens_only_with_its_password_and_never_as_data() {
    let file_key = envelope::new_key().unwrap();
    let (kdf, wrapped) = wrap_key(&file_key, PASSWORD, fast()).unwrap();
    assert_eq!(*unwrap_key(&kdf, &wrapped, PASSWORD).unwrap(), *file_key);
    assert_eq!(
        unwrap_key(&kdf, &wrapped, "nope").map(|_| ()),
        Err(CryptoError::Mismatch)
    );
    // The same key cannot open the wrapped key as values (associated texts differ).
    let derived = kdf.derive(PASSWORD).unwrap();
    assert!(open_values(&derived, &wrapped).is_err());
    // Two seals of the same values differ (fresh nonces).
    let values = Values::from([("secret:a/b".to_owned(), Zeroizing::new(VALUE.to_owned()))]);
    assert_ne!(
        seal_values(&file_key, &values).unwrap(),
        seal_values(&file_key, &values).unwrap()
    );
}

#[test]
fn errors_never_print_a_value() {
    let errors = [
        SecretStoreError::Locked,
        SecretStoreError::WrongPassword,
        SecretStoreError::Unreadable("the file does not match its key".into()),
    ];
    for e in errors {
        assert!(!format!("{e} {e:?}").contains(VALUE));
    }
    assert!(!format!("{:?}", text(VALUE)).contains(VALUE));
}

/// The real OS vault: sets, reads and removes one entry of its own. Ignored by default, since
/// it writes to the person's vault; run with `--ignored` on a computer that has one.
#[test]
#[ignore = "writes to the OS vault"]
fn the_os_vault_keeps_and_forgets_a_key() {
    use crate::vault::{KeyVault, OsVault};
    let vault = OsVault;
    assert!(vault.available());
    let account = envelope::new_account().unwrap();
    let file_key = envelope::new_key().unwrap();
    vault.set(&account, file_key.as_ref()).unwrap();
    assert_eq!(
        vault.get(&account).unwrap().map(|k| k.to_vec()),
        Some(file_key.to_vec())
    );
    vault.delete(&account).unwrap();
    assert_eq!(vault.get(&account).unwrap(), None);
}

#[tokio::test]
async fn a_file_asking_argon2_for_too_much_is_unreadable_not_an_abort() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::missing());
    let s = store(&dir, &vault).await;
    s.set_password(None, &text(PASSWORD)).await.unwrap();
    let path = dir.path().join(FILE_NAME);
    let pristine: Envelope =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let costs = [(u32::MAX, 1, 1), (64, 11, 1), (64, 1, 17)];
    for (memory_kib, iterations, parallelism) in costs {
        let mut env = pristine.clone();
        let kdf = env.kdf.as_mut().unwrap();
        (kdf.memory_kib, kdf.iterations, kdf.parallelism) = (memory_kib, iterations, parallelism);
        std::fs::write(&path, serde_json::to_string(&env).unwrap()).unwrap();
        let planted = store(&dir, &vault).await;
        assert!(
            matches!(
                planted.unlock(&text(PASSWORD)).await,
                Err(SecretStoreError::Unreadable(_))
            ),
            "{memory_kib} KiB, {iterations} passes, {parallelism} lanes"
        );
    }
}
