//! The real providers for a decision: Anthropic with the key saved in Papote or the
//! environment's, Claude Code on the `claude` Detect found, Codex CLI on the `codex` it found,
//! Gemini CLI on the `gemini` it found, OpenAI, Mistral and Mammouth with the models Detect
//! listed (their key read at each turn), Ollama with the models it listed (no key), the demo. A provider made before is reused while it would be
//! made the same: Claude Code, Codex CLI and Gemini CLI keep their tool endpoints across
//! Detects.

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
use papote_provider_anthropic::{KeySource, key};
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
    /// OpenAI, at its address.
    pub openai: KeyedApi,
    /// Mistral, at its address.
    pub mistral: KeyedApi,
    /// Mammouth, at its address.
    pub mammouth: KeyedApi,
    /// Ollama's address (`http://127.0.0.1:11434`; one ending in `/v1` is read as the same).
    pub ollama_base_url: String,
    /// Where Claude Code's processes are registered as their conversations'.
    owners: Arc<ProcessOwners>,
    /// Where the Anthropic key, and OpenAI's, Mistral's and Mammouth's, may be saved; `None`:
    /// the environment's only.
    secrets: Option<Arc<dyn SecretStore>>,
    made: Mutex<Made>,
}

#[derive(Default)]
struct Made {
    anthropic: Option<Arc<dyn Provider>>,
    claude: Option<(Option<PathBuf>, Arc<dyn Provider>)>,
    /// OpenAI, Mistral and Mammouth by id, with the models each was made with.
    keyed: BTreeMap<&'static str, (Vec<ModelOption>, Arc<dyn Provider>)>,
    codex: Option<(Option<PathBuf>, Arc<dyn Provider>)>,
    gemini: Option<(Option<PathBuf>, Arc<dyn Provider>)>,
    /// Ollama, with the models it was made with.
    ollama: Option<(Vec<ModelOption>, Arc<dyn Provider>)>,
}

impl RealFactory {
    /// A factory with nothing made yet and no secret store (OpenAI's, Mistral's and Mammouth's
    /// keys from the environment only).
    pub fn new(model: Option<String>, anthropic_base_url: String, data_dir: PathBuf) -> Self {
        Self {
            model,
            anthropic_base_url,
            data_dir,
            openai: KeyedApi::openai(papote_provider_openai::DEFAULT_BASE_URL),
            mistral: KeyedApi::mistral(papote_provider_mistral::DEFAULT_BASE_URL),
            mammouth: KeyedApi::mammouth(papote_provider_mammouth::DEFAULT_BASE_URL),
            ollama_base_url: papote_provider_ollama::DEFAULT_BASE_URL.to_owned(),
            owners: ProcessOwners::detached(),
            secrets: None,
            made: Mutex::default(),
        }
    }

    /// The same, Claude Code's processes registered in `owners` (the server's).
    pub fn with_owners(mut self, owners: Arc<ProcessOwners>) -> Self {
        self.owners = owners;
        self
    }

    /// The same, the Anthropic key read from `secrets` first (`secret:anthropic/apiKey`), and
    /// OpenAI's, Mistral's and Mammouth's keys when their variable is not set.
    pub fn with_secrets(mut self, secrets: Arc<dyn SecretStore>) -> Self {
        self.secrets = Some(secrets);
        self
    }

    fn anthropic(&self, made: &mut Made) -> Result<Arc<dyn Provider>, BuildError> {
        if let Some(made) = &made.anthropic {
            return Ok(made.clone());
        }
        // The environment does not change while the sidecar runs, and the saved key is read
        // at each call: one client serves.
        let env = key::env_key();
        if env.is_none() {
            eprintln!(
                "papote-server: ANTHROPIC_API_KEY is not set; Anthropic turns use the key saved in Papote, or fail with `authentication`"
            );
        }
        let keys = KeySource::new(self.secrets.clone(), env);
        let provider: Arc<dyn Provider> = Arc::new(
            papote_provider_anthropic::provider(keys, &self.anthropic_base_url)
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

    /// The secret store the keyed providers read, or an empty one.
    fn keyed_secrets(&self) -> Arc<dyn SecretStore> {
        self.secrets
            .clone()
            .unwrap_or_else(|| Arc::new(papote_core::secret_store::NoStore))
    }

    /// OpenAI, Mistral or Mammouth offering what `detection` listed (else its built-in models),
    /// and the model of new conversations on it.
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
            KeyedProvider::new(api.clone(), models.clone(), self.keyed_secrets())
                .map_err(|e| BuildError(e.to_string()))?,
        );
        made.keyed
            .insert(api.picked.id(), (models, provider.clone()));
        Ok((provider, model))
    }

    /// Ollama offering the models it listed at Detect, and the first of them as the model of new
    /// conversations (none is the default: the person picks). No model listed (a forced
    /// `--provider ollama` while it is down): none offered, and the model is blank.
    fn ollama(
        &self,
        made: &mut Made,
        detection: &Detection,
    ) -> Result<(Arc<dyn Provider>, String), BuildError> {
        let names = detection.ollama.as_deref().unwrap_or_default();
        let models = papote_provider_ollama::models_from_names(names);
        let model = models.first().map(|m| m.id.clone()).unwrap_or_default();
        if let Some((held, provider)) = &made.ollama
            && *held == models
        {
            return Ok((provider.clone(), model));
        }
        let provider: Arc<dyn Provider> = Arc::new(
            papote_provider_ollama::provider(&self.ollama_base_url, models.clone())
                .map_err(|e| BuildError(e.to_string()))?,
        );
        made.ollama = Some((models, provider.clone()));
        Ok((provider, model))
    }

    fn codex(&self, made: &mut Made, program: Option<PathBuf>) -> Arc<dyn Provider> {
        if let Some((path, provider)) = &made.codex
            && *path == program
        {
            return provider.clone();
        }
        if program.is_none() {
            eprintln!("papote-server: codex was not found; Codex CLI turns will fail");
        }
        let config = papote_provider_codex::Config::new(program.clone(), self.data_dir.clone())
            .with_owners(self.owners.clone());
        let provider: Arc<dyn Provider> =
            Arc::new(papote_provider_codex::CodexProvider::new(config));
        made.codex = Some((program, provider.clone()));
        provider
    }

    fn gemini(&self, made: &mut Made, program: Option<PathBuf>) -> Arc<dyn Provider> {
        if let Some((path, provider)) = &made.gemini
            && *path == program
        {
            return provider.clone();
        }
        if program.is_none() {
            eprintln!("papote-server: gemini was not found; Gemini CLI turns will fail");
        }
        let config =
            papote_provider_gemini_cli::Config::new(program.clone(), self.data_dir.clone())
                .with_owners(self.owners.clone());
        let provider: Arc<dyn Provider> =
            Arc::new(papote_provider_gemini_cli::GeminiCliProvider::new(config));
        made.gemini = Some((program, provider.clone()));
        provider
    }
}

impl ProviderFactory for RealFactory {
    fn build(&self, decision: &Decision, detection: &Detection) -> Result<Providers, BuildError> {
        let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        let mut make = |p: Picked| -> Result<(Arc<dyn Provider>, String), BuildError> {
            let provider: Arc<dyn Provider> = match p {
                Picked::OpenAi => return self.keyed(&mut made, &self.openai, detection),
                Picked::Mistral => return self.keyed(&mut made, &self.mistral, detection),
                Picked::Mammouth => return self.keyed(&mut made, &self.mammouth, detection),
                Picked::Ollama => return self.ollama(&mut made, detection),
                Picked::Anthropic => self.anthropic(&mut made)?,
                Picked::ClaudeCode => self.claude(&mut made, detection.claude.path.clone()),
                Picked::Codex => self.codex(&mut made, detection.codex.path.clone()),
                Picked::GeminiCli => self.gemini(&mut made, detection.gemini.path.clone()),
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

    fn unoffered_models(&self, provider: Picked, detection: &Detection) -> Vec<ModelOption> {
        match provider {
            Picked::Anthropic => papote_provider_anthropic::models(),
            Picked::OpenAi => self.openai.offered(&detection.openai),
            Picked::Mistral => self.mistral.offered(&detection.mistral),
            Picked::Mammouth => self.mammouth.offered(&detection.mammouth),
            Picked::ClaudeCode
            | Picked::Codex
            | Picked::GeminiCli
            | Picked::Ollama
            | Picked::Demo => Vec::new(),
        }
    }
}

#[cfg(test)]
#[path = "provider_factory_tests.rs"]
mod tests;
