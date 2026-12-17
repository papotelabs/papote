//! The real providers for a decision: Anthropic and OpenAI with the keys of the environment,
//! Claude Code on the `claude` Detect found, the demo. A provider made before is reused while it
//! would be made the same: Claude Code keeps its process slots and its tool endpoint across
//! Detects, OpenAI the model list it read.

use crate::config::default_model;
use crate::demo::DemoProvider;
use crate::provider_admin::{BuildError, ProviderFactory};
use crate::provider_keys::SavedKey;
use papote_core::process_owners::ProcessOwners;
use papote_core::provider::{Provider, StoredKey};
use papote_core::provider_list::{Decision, Detection};
use papote_core::provider_pick::Picked;
use papote_core::providers::Providers;
use papote_core::secret_store::SecretStore;
use papote_provider_claude_code::{ClaudeCodeProvider, Config};
use papote_provider_openai_compat::{CompatProvider, openai};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Makes the sidecar's providers.
pub struct RealFactory {
    /// The model of new conversations on the default provider (`--model`, `PAPOTE_MODEL`);
    /// `None`: its own default.
    pub model: Option<String>,
    /// The Anthropic API's address.
    pub anthropic_base_url: String,
    /// The OpenAI API's address, `/v1` included.
    pub openai_base_url: String,
    /// The app's data folder, absolute: Claude Code's configs and scratch folder go in it.
    pub data_dir: PathBuf,
    /// Where Claude Code's processes are registered as their conversations'.
    owners: Arc<ProcessOwners>,
    /// Where the keys saved for Anthropic and OpenAI are read, at each call, when their
    /// variable is unset; `None`: from the variables only.
    secrets: Option<Arc<dyn SecretStore>>,
    made: Mutex<Made>,
}

#[derive(Default)]
struct Made {
    anthropic: Option<Arc<dyn Provider>>,
    /// OpenAI, and the reads of its model list.
    openai: Option<(Arc<CompatProvider>, Arc<ModelList>)>,
    claude: Option<(Option<PathBuf>, Arc<dyn Provider>)>,
}

/// The reads of OpenAI's model list: whether one succeeded, and whether one is under way.
#[derive(Default)]
struct ModelList {
    listed: AtomicBool,
    /// Set while a read runs: the builds asked meanwhile (Detects, keys saved in a row) start
    /// none, so at most one request for the list is in flight.
    reading: AtomicBool,
}

impl ModelList {
    /// A read to start now, unless the list was read or a read is under way. The flag is
    /// cleared when the [`Reading`] is dropped, however the read ends.
    fn start(self: &Arc<Self>) -> Option<Reading> {
        if self.listed.load(Ordering::Acquire) {
            return None;
        }
        self.reading
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()?;
        Some(Reading(self.clone()))
    }
}

/// A read of the model list under way; dropping it ends it.
struct Reading(Arc<ModelList>);

impl Reading {
    /// The list was read: no build starts a read again.
    fn succeeded(&self) {
        self.0.listed.store(true, Ordering::Release);
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.0.reading.store(false, Ordering::Release);
    }
}

/// A key of the sidecar's environment, set and not blank. The environment does not change
/// while the sidecar runs; without it, a key saved in Papote is read at each call.
fn env_key(variable: &str) -> Option<String> {
    std::env::var(variable)
        .ok()
        .filter(|k| !k.trim().is_empty())
}

impl RealFactory {
    /// A factory with nothing made yet; OpenAI at its own address.
    pub fn new(model: Option<String>, anthropic_base_url: String, data_dir: PathBuf) -> Self {
        Self {
            model,
            anthropic_base_url,
            openai_base_url: openai::DEFAULT_BASE_URL.to_owned(),
            data_dir,
            owners: ProcessOwners::detached(),
            secrets: None,
            made: Mutex::default(),
        }
    }

    /// The same, the keys saved in `store` read when a variable is unset.
    pub fn with_secret_store(mut self, store: Arc<dyn SecretStore>) -> Self {
        self.secrets = Some(store);
        self
    }

    /// The reader of `provider`'s saved key, when there is a store and no variable: the
    /// variable wins, so with it the store is never read.
    fn saved_key(
        &self,
        variable: &Option<String>,
        provider: Picked,
        label: &'static str,
    ) -> Option<Arc<dyn StoredKey>> {
        if variable.is_some() {
            return None;
        }
        let store = self.secrets.clone()?;
        SavedKey::new(store, provider, label).map(|k| Arc::new(k) as Arc<dyn StoredKey>)
    }

    /// The same, Claude Code's processes registered in `owners` (the server's).
    pub fn with_owners(mut self, owners: Arc<ProcessOwners>) -> Self {
        self.owners = owners;
        self
    }

    /// The same, OpenAI at `base_url` (`--openai-base-url`, debug builds).
    pub fn with_openai_base_url(mut self, base_url: String) -> Self {
        self.openai_base_url = base_url;
        self
    }

    fn anthropic(&self, made: &mut Made) -> Result<Arc<dyn Provider>, BuildError> {
        if let Some(made) = &made.anthropic {
            return Ok(made.clone());
        }
        // One client serves while the sidecar runs.
        let key = env_key("ANTHROPIC_API_KEY");
        let saved = self.saved_key(&key, Picked::Anthropic, "Anthropic");
        if key.is_none() && saved.is_none() {
            eprintln!(
                "papote-server: ANTHROPIC_API_KEY is not set; Anthropic turns will fail with `authentication`"
            );
        }
        let provider: Arc<dyn Provider> = Arc::new(
            papote_provider_anthropic::provider_with_saved_key(
                key,
                saved,
                &self.anthropic_base_url,
            )
            .map_err(|e| BuildError(e.to_string()))?,
        );
        made.anthropic = Some(provider.clone());
        Ok(provider)
    }

    /// OpenAI, made once. Inside the server's runtime, its model list is read in the
    /// background at each build (a start, a Detect, a key saved) until one read succeeds, one
    /// read at a time: the models it adds are offered from the next read of the options (the
    /// chip, Settings); until then, and when the list fails, the curated ones are.
    fn openai(&self, made: &mut Made) -> Result<Arc<dyn Provider>, BuildError> {
        let (provider, listed) = match &made.openai {
            Some(made) => made.clone(),
            None => {
                let key = env_key(openai::KEY_VARIABLE);
                let saved = self.saved_key(&key, Picked::OpenAi, openai::LABEL);
                if key.is_none() && saved.is_none() {
                    eprintln!(
                        "papote-server: OPENAI_API_KEY is not set; OpenAI turns will fail with `authentication`"
                    );
                }
                let mut config = openai::config(key, &self.openai_base_url);
                config.network.stored_key = saved;
                let provider =
                    Arc::new(CompatProvider::new(config).map_err(|e| BuildError(e.to_string()))?);
                let made_now = (provider, Arc::new(ModelList::default()));
                made.openai = Some(made_now.clone());
                made_now
            }
        };
        if let Ok(runtime) = tokio::runtime::Handle::try_current()
            && let Some(reading) = listed.start()
        {
            let listing = provider.clone();
            runtime.spawn(async move {
                match listing.refresh_models().await {
                    Ok(n) => {
                        reading.succeeded();
                        eprintln!("papote-server: OpenAI offers {n} models");
                    }
                    // The error's text has the key removed.
                    Err(e) => eprintln!("papote-server: OpenAI's model list: {e}"),
                }
            });
        }
        Ok(provider as Arc<dyn Provider>)
    }

    fn claude(&self, made: &mut Made, program: Option<PathBuf>) -> Arc<dyn Provider> {
        if let Some((path, provider)) = &made.claude
            && *path == program
        {
            return provider.clone();
        }
        if program.is_none() {
            eprintln!("papote-server: claude was not found; Claude Code turns will fail");
        }
        // Claude Code reports the model that ran by id: priced on Anthropic's list.
        let config = Config::new(
            program.clone(),
            self.data_dir.clone(),
            papote_provider_anthropic::prices(),
        )
        .with_owners(self.owners.clone());
        let provider: Arc<dyn Provider> = Arc::new(ClaudeCodeProvider::new(config));
        made.claude = Some((program, provider.clone()));
        provider
    }
}

impl ProviderFactory for RealFactory {
    fn build(&self, decision: &Decision, detection: &Detection) -> Result<Providers, BuildError> {
        let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        let mut make = |p: Picked| -> Result<Arc<dyn Provider>, BuildError> {
            Ok(match p {
                Picked::Anthropic => self.anthropic(&mut made)?,
                Picked::ClaudeCode => self.claude(&mut made, detection.claude.path.clone()),
                Picked::OpenAi => self.openai(&mut made)?,
                Picked::Demo => Arc::new(DemoProvider),
            })
        };
        let first_model = self
            .model
            .clone()
            .unwrap_or_else(|| default_model(decision.default).to_owned());
        let mut set = Providers::new(make(decision.default)?, first_model)
            .with_reason(decision.reason.clone());
        for other in decision.offered.iter().filter(|p| **p != decision.default) {
            set = set.with(make(*other)?, default_model(*other));
        }
        Ok(set)
    }
}

#[cfg(test)]
#[path = "provider_factory_tests.rs"]
mod tests;
