//! The real providers for a decision: Anthropic with the key saved in Papote or the
//! environment's, Claude Code on the `claude` Detect found, Codex CLI on the `codex` it found,
//! Gemini CLI on the `gemini` it found, the demo. A provider made before is reused while it
//! would be made the same: Claude Code, Codex CLI and Gemini CLI keep their tool endpoints
//! across Detects.

use crate::config::default_model;
use crate::demo::DemoProvider;
use crate::provider_admin::{BuildError, ProviderFactory};
use papote_core::process_owners::ProcessOwners;
use papote_core::provider::Provider;
use papote_core::provider_list::{Decision, Detection};
use papote_core::provider_pick::Picked;
use papote_core::providers::Providers;
use papote_core::secret_store::SecretStore;
use papote_provider_anthropic::{KeySource, key};
use papote_provider_claude_code::{ClaudeCodeProvider, Config};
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
    /// Where Claude Code's processes are registered as their conversations'.
    owners: Arc<ProcessOwners>,
    /// Where the Anthropic key is saved; `None`: the environment's only.
    secrets: Option<Arc<dyn SecretStore>>,
    made: Mutex<Made>,
}

#[derive(Default)]
struct Made {
    anthropic: Option<Arc<dyn Provider>>,
    claude: Option<(Option<PathBuf>, Arc<dyn Provider>)>,
    codex: Option<(Option<PathBuf>, Arc<dyn Provider>)>,
    gemini: Option<(Option<PathBuf>, Arc<dyn Provider>)>,
}

impl RealFactory {
    /// A factory with nothing made yet.
    pub fn new(model: Option<String>, anthropic_base_url: String, data_dir: PathBuf) -> Self {
        Self {
            model,
            anthropic_base_url,
            data_dir,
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

    /// The same, the Anthropic key read from `secrets` first (`secret:anthropic/apiKey`).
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
        let mut make = |p: Picked| -> Result<Arc<dyn Provider>, BuildError> {
            Ok(match p {
                Picked::Anthropic => self.anthropic(&mut made)?,
                Picked::ClaudeCode => self.claude(&mut made, detection.claude.path.clone()),
                Picked::Codex => self.codex(&mut made, detection.codex.path.clone()),
                Picked::GeminiCli => self.gemini(&mut made, detection.gemini.path.clone()),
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
