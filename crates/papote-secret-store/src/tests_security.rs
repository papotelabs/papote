//! The store's guards: the master password to leave `password` mode, the floor on a file's
//! key derivation, and the delay after wrong passwords (on a clock the test moves).

use super::*;
use crate::envelope::{Envelope, MIN_MEMORY_KIB};
use crate::vault::MemoryVault;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PASSWORD: &str = "correct horse battery";

fn fast() -> KdfParams {
    KdfParams {
        memory_kib: MIN_MEMORY_KIB,
        iterations: 1,
        parallelism: 1,
    }
}

fn text(s: &str) -> SecretText {
    SecretText::new(s)
}

/// A clock that moves only when the test says so.
struct TestClock {
    start: Instant,
    elapsed: Mutex<Duration>,
}

impl TestClock {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            start: Instant::now(),
            elapsed: Mutex::new(Duration::ZERO),
        })
    }

    fn advance(&self, by: Duration) {
        *self.elapsed.lock().unwrap() += by;
    }
}

impl Clock for TestClock {
    fn now(&self) -> Instant {
        self.start + *self.elapsed.lock().unwrap()
    }
}

/// A `password` store, unlocked, in a vault that is there.
async fn password_store(
    dir: &tempfile::TempDir,
    vault: &Arc<MemoryVault>,
    clock: Arc<TestClock>,
) -> FileSecretStore {
    let s =
        FileSecretStore::open_with_clock(dir.path().join(FILE_NAME), vault.clone(), fast(), clock)
            .await;
    s.set_password(None, &text(PASSWORD)).await.unwrap();
    s
}

#[tokio::test]
async fn leaving_password_mode_needs_the_master_password() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::new());
    let s = password_store(&dir, &vault, TestClock::new()).await;
    // Unlocked, yet the password is still asked.
    assert_eq!(
        s.use_vault(None).await,
        Err(SecretStoreError::WrongPassword)
    );
    assert_eq!(
        s.use_vault(Some(&text("not the password"))).await,
        Err(SecretStoreError::WrongPassword)
    );
    assert_eq!(s.status().await.mode, KeyMode::Password);
    assert_eq!(vault.len(), 0);

    s.use_vault(Some(&text(PASSWORD))).await.unwrap();
    assert_eq!(s.status().await.mode, KeyMode::Vault);
    assert_eq!(vault.len(), 1);
}

#[tokio::test]
async fn a_file_asking_argon2_for_too_little_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::missing());
    let s = password_store(&dir, &vault, TestClock::new()).await;
    drop(s);
    let path = dir.path().join(FILE_NAME);
    let pristine: Envelope = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for (memory_kib, iterations, parallelism) in [
        (MIN_MEMORY_KIB - 1, 1, 1),
        (64, 1, 1),
        (MIN_MEMORY_KIB, 0, 1),
    ] {
        let mut env = pristine.clone();
        let kdf = env.kdf.as_mut().unwrap();
        (kdf.memory_kib, kdf.iterations, kdf.parallelism) = (memory_kib, iterations, parallelism);
        std::fs::write(&path, serde_json::to_vec(&env).unwrap()).unwrap();
        let planted = FileSecretStore::open(path.clone(), vault.clone(), fast()).await;
        let refused = planted.unlock(&text(PASSWORD)).await;
        assert!(
            matches!(refused, Err(SecretStoreError::Unreadable(_))),
            "{memory_kib} KiB, {iterations} passes"
        );
    }
    // The floor itself is accepted.
    std::fs::write(&path, serde_json::to_vec(&pristine).unwrap()).unwrap();
    let ok = FileSecretStore::open(path, vault, fast()).await;
    assert_eq!(ok.unlock(&text(PASSWORD)).await, Ok(()));
}

#[tokio::test]
async fn repeated_wrong_passwords_are_delayed_until_the_clock_moves() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Arc::new(MemoryVault::missing());
    let clock = TestClock::new();
    let s = password_store(&dir, &vault, clock.clone()).await;
    s.lock().await.unwrap();
    // The first wrong ones are answered as wrong.
    for _ in 0..5 {
        assert_eq!(
            s.unlock(&text("wrong one")).await,
            Err(SecretStoreError::WrongPassword)
        );
    }
    // The next one is wrong too, and starts the delay: even the right password waits.
    assert_eq!(
        s.unlock(&text("wrong one")).await,
        Err(SecretStoreError::WrongPassword)
    );
    assert!(matches!(
        s.unlock(&text(PASSWORD)).await,
        Err(SecretStoreError::Io(_))
    ));
    assert!(s.status().await.locked);
    // The delay doubles with each failure; the right password opens once it has passed.
    clock.advance(Duration::from_millis(500));
    assert!(matches!(
        s.unlock(&text(PASSWORD)).await,
        Err(SecretStoreError::Io(_))
    ));
    clock.advance(Duration::from_secs(2));
    assert_eq!(s.unlock(&text(PASSWORD)).await, Ok(()));
    assert!(!s.status().await.locked);
}

#[test]
fn the_delay_grows_and_stops_at_a_cap() {
    let mut throttle = crate::throttle::Throttle::default();
    let now = Instant::now();
    for _ in 0..5 {
        throttle.failed(now);
        assert!(throttle.check(now).is_ok());
    }
    let mut last = Duration::ZERO;
    for _ in 0..40 {
        throttle.failed(now);
        let wait = (1..=400)
            .map(Duration::from_secs)
            .find(|d| throttle.check(now + *d).is_ok())
            .expect("the delay ends within the cap");
        assert!(wait >= last, "{wait:?} after {last:?}");
        assert!(wait <= Duration::from_secs(301));
        last = wait;
    }
    assert!(last >= Duration::from_secs(299));
    throttle.succeeded();
    assert!(throttle.check(now).is_ok());
}
