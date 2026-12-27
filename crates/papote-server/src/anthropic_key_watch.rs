//! Settings › Providers & models follows the Anthropic API key saved in Papote: after each
//! change of the secret store (`secret:anthropic/apiKey` saved or removed, the store locked or
//! unlocked), the provider admin checks where the key is again, alone
//! ([`ProviderAdmin::refresh_anthropic_key`]: the store's names and the environment, no
//! program run), and when its place moved it chooses again and replaces the engine's set, as a
//! Detect does; the automations' "Cannot run" follows. The shell's next `providers.list`
//! answers it, without a Detect by hand.

use crate::automation_scheduler::Scheduler;
use crate::provider_admin::ProviderAdmin;
use papote_core::secret_store::service::SecretsWatcher;
use std::sync::{Arc, OnceLock, Weak};

/// The [`SecretsWatcher`] of the server's secret service.
pub(crate) struct AnthropicKeyWatch {
    admin: Arc<ProviderAdmin>,
    /// Bound once the app exists; until then a change re-checks the key only.
    scheduler: OnceLock<Weak<Scheduler>>,
}

impl AnthropicKeyWatch {
    /// Over `admin`.
    pub(crate) fn new(admin: Arc<ProviderAdmin>) -> Self {
        Self {
            admin,
            scheduler: OnceLock::new(),
        }
    }

    /// The automations told when the providers offered moved; a second call changes nothing.
    pub(crate) fn bind(&self, scheduler: &Arc<Scheduler>) {
        let _ = self.scheduler.set(Arc::downgrade(scheduler));
    }

    /// Checks the key again and applies a move. Answers whether it moved.
    async fn refresh(admin: &ProviderAdmin, scheduler: Option<Weak<Scheduler>>) -> bool {
        match admin.refresh_anthropic_key_after_secret_change().await {
            Ok((_, moved)) => {
                if moved && let Some(scheduler) = scheduler.and_then(|s| s.upgrade()) {
                    scheduler.facts_moved();
                }
                moved
            }
            Err(e) => {
                eprintln!(
                    "papote-server: the Anthropic API key's place could not be applied after a secret change: {e}"
                );
                false
            }
        }
    }
}

impl SecretsWatcher for AnthropicKeyWatch {
    /// Off the change's task: the change answers at once, the check follows.
    fn secrets_changed(&self) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let admin = self.admin.clone();
        let scheduler = self.scheduler.get().cloned();
        runtime.spawn(async move {
            Self::refresh(&admin, scheduler).await;
        });
    }
}

#[cfg(test)]
#[path = "anthropic_key_watch_tests.rs"]
mod tests;
