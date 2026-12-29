//! The server's VAPID key: made once, kept in the secret store under `secret:papote/push.vapid`
//! (an owner no plugin may take), read at the first use and held in memory after.
//!
//! Only a read that answers "not set" makes a new key. A locked store, one that cannot be read,
//! or a kept value that does not read leave push unavailable with the reason: a new key in their
//! stead would orphan every browser's subscription, signed for the old one. Two first uses at
//! once make one key (the cell is held across the read and the write).
//!
//! Each read and write of the store waits [`KEY_WAIT`] at most, so the cell is never held
//! longer, and a sender's deadline covers the read. A write that did not answer in time may still
//! land: the key it carried is the one written at the next try, never a new one, so the kept key
//! and the one in use cannot differ.

use super::crypto::VapidKey;
use super::wire::PushRefusal;
use papote_core::secret_store::{SecretKey, SecretStore, SecretStoreError, SecretText};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::timeout;

/// The id of the key under [`papote_core::secret_store::SERVER_OWNER`].
pub const KEY_ID: &str = "push.vapid";

/// The longest wait on the secret store for one read or one write of the key.
pub const KEY_WAIT: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Held {
    /// The key, once read or made and kept.
    key: Option<Arc<VapidKey>>,
    /// A key made whose write did not answer: written again, never replaced.
    made: Option<(Arc<VapidKey>, SecretText)>,
}

/// The key, once read or made.
pub struct KeyCell {
    secrets: Arc<dyn SecretStore>,
    held: Mutex<Held>,
}

impl KeyCell {
    /// Reads from and keeps in `secrets`.
    pub fn new(secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            secrets,
            held: Mutex::new(Held::default()),
        }
    }

    /// The key, read or made now if not yet; why push is unavailable when it cannot be.
    pub async fn get(&self) -> Result<Arc<VapidKey>, PushRefusal> {
        let mut held = self.held.lock().await;
        if let Some(key) = held.key.as_ref() {
            return Ok(key.clone());
        }
        let name = SecretKey::server(KEY_ID).ok_or(PushRefusal::SecretStoreUnavailable)?;
        let read = timeout(KEY_WAIT, self.secrets.get(&name))
            .await
            .map_err(|_| slow("read"))?;
        let key = match read {
            Ok(Some(kept)) => Arc::new(VapidKey::from_kept(&kept).map_err(|e| {
                eprintln!("papote-server: push: {e}; push stays unavailable");
                PushRefusal::SecretStoreUnavailable
            })?),
            Ok(None) => {
                let (key, kept) = match held.made.clone() {
                    Some(made) => made,
                    None => {
                        let (key, kept) = VapidKey::generate().map_err(|e| {
                            eprintln!("papote-server: push: no signing key could be made: {e}");
                            PushRefusal::SecretStoreUnavailable
                        })?;
                        let made = (Arc::new(key), kept);
                        held.made = Some(made.clone());
                        made
                    }
                };
                let wrote = timeout(KEY_WAIT, self.secrets.put(&name, Some(&kept)))
                    .await
                    .map_err(|_| slow("write"))?;
                match wrote {
                    Ok(()) => eprintln!("papote-server: push: a signing key was made and kept"),
                    // The store holds it now: it is the key, never replaced by another. Constant
                    // words: the store's error is not formatted into the log.
                    Err(e) if e.was_saved() => eprintln!(
                        "papote-server: push: a signing key was made and saved, but it may not \
                         survive a power cut: the secret store's folder could not be flushed \
                         to disk"
                    ),
                    Err(e) => return Err(refusal(&e)),
                }
                key
            }
            Err(e) => return Err(refusal(&e)),
        };
        held.made = None;
        held.key = Some(key.clone());
        Ok(key)
    }
}

/// The store did not answer in time.
fn slow(what: &str) -> PushRefusal {
    eprintln!(
        "papote-server: push: the secret store did not answer a {what} of the signing key in \
         {}s; push is unavailable for now",
        KEY_WAIT.as_secs()
    );
    PushRefusal::SecretStoreUnavailable
}

fn refusal(e: &SecretStoreError) -> PushRefusal {
    match e {
        SecretStoreError::Locked => PushRefusal::SecretStoreLocked,
        _ => PushRefusal::SecretStoreUnavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::push::test_rig::HangingSecrets as Hanging;
    use papote_core::secret_store::SecretStoreStatus;
    use papote_core::secret_store::fake::MemorySecretStore;

    #[tokio::test]
    async fn made_once_then_read_back() {
        let store = Arc::new(MemorySecretStore::new(true));
        let first = KeyCell::new(store.clone()).get().await.unwrap();
        let again = KeyCell::new(store.clone()).get().await.unwrap();
        assert_eq!(
            first.public_key(),
            again.public_key(),
            "a restart reads it back"
        );
    }

    #[tokio::test]
    async fn a_key_saved_but_not_flushed_is_used_and_never_replaced() {
        let store = Arc::new(MemorySecretStore::new(true));
        store.set_unsure(true);
        let made = KeyCell::new(store.clone()).get().await;
        let Ok(made) = made else {
            panic!("the saved key is used");
        };
        let again = KeyCell::new(store.clone()).get().await.unwrap();
        assert_eq!(made.public_key(), again.public_key());
    }

    /// A store whose every read and write fails the same way.
    struct Failing(SecretStoreError);

    #[async_trait::async_trait]
    impl SecretStore for Failing {
        async fn status(&self) -> SecretStoreStatus {
            papote_core::secret_store::NoStore.status().await
        }
        async fn get(&self, _: &SecretKey) -> Result<Option<SecretText>, SecretStoreError> {
            Err(self.0.clone())
        }
        async fn put(&self, _: &SecretKey, _: Option<&SecretText>) -> Result<(), SecretStoreError> {
            panic!("nothing is written after a failed read")
        }
        async fn keys(&self) -> Result<Vec<SecretKey>, SecretStoreError> {
            Err(self.0.clone())
        }
        async fn unlock(&self, _: &SecretText) -> Result<(), SecretStoreError> {
            Err(self.0.clone())
        }
        async fn lock(&self) -> Result<(), SecretStoreError> {
            Err(self.0.clone())
        }
        async fn set_password(
            &self,
            _: Option<&SecretText>,
            _: &SecretText,
        ) -> Result<(), SecretStoreError> {
            Err(self.0.clone())
        }
        async fn use_vault(&self, _: Option<&SecretText>) -> Result<(), SecretStoreError> {
            Err(self.0.clone())
        }
    }

    #[tokio::test]
    async fn a_failed_read_is_never_taken_for_missing() {
        let locked = KeyCell::new(Arc::new(Failing(SecretStoreError::Locked)));
        assert_eq!(
            locked.get().await.err(),
            Some(PushRefusal::SecretStoreLocked)
        );
        let broken = KeyCell::new(Arc::new(Failing(SecretStoreError::Io("disk".into()))));
        assert_eq!(
            broken.get().await.err(),
            Some(PushRefusal::SecretStoreUnavailable)
        );
    }

    #[tokio::test]
    async fn a_kept_value_that_does_not_read_is_kept_and_refused() {
        let store = Arc::new(MemorySecretStore::new(true));
        let name = SecretKey::server(KEY_ID).unwrap();
        store
            .put(&name, Some(&SecretText::new("garbled")))
            .await
            .unwrap();
        let cell = KeyCell::new(store.clone());
        assert_eq!(
            cell.get().await.err(),
            Some(PushRefusal::SecretStoreUnavailable)
        );
        let still = store.get(&name).await.unwrap().unwrap();
        assert_eq!(still.expose().len(), "garbled".len(), "not replaced");
    }

    #[tokio::test(start_paused = true)]
    async fn a_store_that_does_not_answer_frees_the_cell_in_time() {
        let cell = Arc::new(KeyCell::new(Arc::new(Hanging::new(1, 0))));
        let began = tokio::time::Instant::now();
        let (first, second) = tokio::join!(cell.get(), cell.get());
        assert_eq!(first.err(), Some(PushRefusal::SecretStoreUnavailable));
        assert!(
            second.is_ok(),
            "the next one waited for the cell, then read"
        );
        assert_eq!(began.elapsed(), KEY_WAIT, "one wait, not an endless one");
    }

    #[tokio::test(start_paused = true)]
    async fn a_write_that_did_not_answer_is_written_again_with_the_same_key() {
        let store = Arc::new(Hanging::new(0, 1));
        let cell = KeyCell::new(store.clone());
        assert_eq!(
            cell.get().await.err(),
            Some(PushRefusal::SecretStoreUnavailable)
        );
        let key = cell.get().await.unwrap();
        let written = store.written.lock().unwrap().clone();
        assert_eq!(written.len(), 2);
        assert!(written[0] == written[1], "no second key was made");
        let kept = VapidKey::from_kept(&written[1]).unwrap();
        assert!(kept.public_key() == key.public_key());
    }

    #[tokio::test]
    async fn a_store_that_cannot_keep_it_leaves_push_unavailable() {
        let cell = KeyCell::new(Arc::new(papote_core::secret_store::NoStore));
        assert_eq!(
            cell.get().await.err(),
            Some(PushRefusal::SecretStoreUnavailable)
        );
    }
}
