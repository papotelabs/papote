//! The real providers for a decision: Anthropic with the key of the environment, Claude Code on
//! the `claude` Detect found, Mistral and Mammouth with the models Detect listed (their key read
//! at each turn), the demo. A provider made before is reused while it would be made the same:
//! Claude Code keeps its process slots and its tool endpoint across Detects.

use crate::config::default_model;
use crate::demo::DemoProvider;
use crate::provider_admin::{BuildError, ProviderFactory};
use crate::provider_keyed::{KeyedApi, KeyedProvider};
use papote_core::choice::ModelOption;
use papote_core::process_owners::ProcessOwners;
use papote_core::provider::Provider;
use papote_core::provider_list::{Decision, Detection};
use papote_core::provider_pick::Picked;
use papote_core::providers::Providers;
use papote_core::secret_store::SecretStore;
use papote_provider_claude_code::{ClaudeCodeProvider, Config};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

/// Makes the sidecar's providers.
pub struct RealFactory {
    /// The model of new conversations on the default provider (`--model`, `PAPOTE_MODEL`);
    /// `None`: its own default.
    pub model: Option<String>,
    /// The Anthropic API's address.
    pub anthropic_base_url: String,
    /// The app's data folder, absolute: Claude Code's configs and scratch folder go in it.
    pub data_dir: PathBuf,
    /// Mistral, at its address.
    pub mistral: KeyedApi,
    /// Mammouth, at its address.
    pub mammouth: KeyedApi,
    /// Where Mistral's and Mammouth's plugin secrets are read at each turn.
    secrets: Arc<dyn SecretStore>,
    /// Where Claude Code's processes are registered as their conversations'.
    owners: Arc<ProcessOwners>,
    made: Mutex<Made>,
}

#[derive(Default)]
struct Made {
    anthropic: Option<Arc<dyn Provider>>,
    claude: Option<(Option<PathBuf>, Arc<dyn Provider>)>,
    /// Mistral and Mammouth by id, with the models each was made with.
    keyed: BTreeMap<&'static str, (Vec<ModelOption>, Arc<dyn Provider>)>,
}

impl RealFactory {
    /// A factory with nothing made yet and no secret store (Mistral's and Mammouth's keys from
    /// the environment only).
    pub fn new(model: Option<String>, anthropic_base_url: String, data_dir: PathBuf) -> Self {
        Self {
            model,
            anthropic_base_url,
            data_dir,
            mistral: KeyedApi::mistral(papote_provider_mistral::DEFAULT_BASE_URL),
            mammouth: KeyedApi::mammouth(papote_provider_mammouth::DEFAULT_BASE_URL),
            secrets: Arc::new(papote_core::secret_store::NoStore),
            owners: ProcessOwners::detached(),
            made: Mutex::default(),
        }
    }

    /// The same, Claude Code's processes registered in `owners` (the server's).
    pub fn with_owners(mut self, owners: Arc<ProcessOwners>) -> Self {
        self.owners = owners;
        self
    }

    /// The same, Mistral's and Mammouth's keys read from `secrets` when their variable is not
    /// set.
    pub fn with_secrets(mut self, secrets: Arc<dyn SecretStore>) -> Self {
        self.secrets = secrets;
        self
    }

    fn anthropic(&self, made: &mut Made) -> Result<Arc<dyn Provider>, BuildError> {
        if let Some(made) = &made.anthropic {
            return Ok(made.clone());
        }
        // The environment does not change while the sidecar runs: one client serves.
        let key = std::env::var("ANTHROPIC_API_KEY")
            .ok()
            .filter(|k| !k.trim().is_empty());
        if key.is_none() {
            eprintln!(
                "papote-server: ANTHROPIC_API_KEY is not set; Anthropic turns will fail with `authentication`"
            );
        }
        let provider: Arc<dyn Provider> = Arc::new(
            papote_provider_anthropic::provider(key, &self.anthropic_base_url)
                .map_err(|e| BuildError(e.to_string()))?,
        );
        made.anthropic = Some(provider.clone());
        Ok(provider)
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

    /// Mistral or Mammouth offering what `detection` listed (else its built-in models), and
    /// the model of new conversations on it.
    fn keyed(
        &self,
        made: &mut Made,
        api: &KeyedApi,
        detection: &Detection,
    ) -> Result<(Arc<dyn Provider>, String), BuildError> {
        let models = detection
            .keyed(api.picked)
            .map(|check| api.offered(check))
            .unwrap_or_else(|| (api.builtin)());
        let model = api.default_model_of(&models);
        if let Some((held, provider)) = made.keyed.get(api.picked.id())
            && *held == models
        {
            return Ok((provider.clone(), model));
        }
        let provider: Arc<dyn Provider> = Arc::new(
            KeyedProvider::new(api.clone(), models.clone(), self.secrets.clone())
                .map_err(|e| BuildError(e.to_string()))?,
        );
        made.keyed
            .insert(api.picked.id(), (models, provider.clone()));
        Ok((provider, model))
    }
}

impl ProviderFactory for RealFactory {
    fn build(&self, decision: &Decision, detection: &Detection) -> Result<Providers, BuildError> {
        let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        let mut make = |p: Picked| -> Result<(Arc<dyn Provider>, String), BuildError> {
            let provider: Arc<dyn Provider> = match p {
                Picked::Mistral => return self.keyed(&mut made, &self.mistral, detection),
                Picked::Mammouth => return self.keyed(&mut made, &self.mammouth, detection),
                Picked::Anthropic => self.anthropic(&mut made)?,
                Picked::ClaudeCode => self.claude(&mut made, detection.claude.path.clone()),
                Picked::Demo => Arc::new(DemoProvider),
            };
            Ok((provider, default_model(p).to_owned()))
        };
        let (first, its_model) = make(decision.default)?;
        let first_model = self.model.clone().unwrap_or(its_model);
        let mut set = Providers::new(first, first_model).with_reason(decision.reason.clone());
        for other in decision.offered.iter().filter(|p| **p != decision.default) {
            let (provider, model) = make(*other)?;
            set = set.with(provider, model);
        }
        Ok(set)
    }
}

#[cfg(test)]
#[path = "provider_factory_tests.rs"]
mod tests;
