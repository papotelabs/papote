//! The port through which the engine reads and changes Papote's own settings, those of this
//! computer that belong to no workspace (`papote.get_global_settings`,
//! `papote.set_global_settings`; [`crate::global_settings_tool`]): the experimental features
//! ([`crate::experimental`]), the default provider and the tier mapping
//! ([`crate::provider_list`], [`crate::tiers`]) and Settings › General ([`crate::general`]).
//!
//! The core does no IO: the server keeps these (two files and its store) and implements the
//! port over the same code as `experimental.set`, `providers.setDefault`, `providers.setTier`
//! and `general.set`, so a change an agent makes is saved, applied and told to every window
//! exactly as one the person makes in Settings.

use crate::agent_file::{AgentModel, Tier};
use crate::experimental::{ExperimentalFlag, ExperimentalFlags};
use crate::general::{GeneralSetParams, GeneralSettingsView};
use crate::provider_list::ProvidersView;
use crate::tiers::{SavedTier, TiersView};
use async_trait::async_trait;

/// Papote's own settings as they stand now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalSettingsNow {
    /// The experimental features.
    pub flags: ExperimentalFlags,
    /// Settings › Providers & models: the rows, the saved default and what forces it.
    pub providers: ProvidersView,
    /// The tier mapping of the providers offered now.
    pub tiers: TiersView,
    /// Every tier choice the person saved, those of providers not offered now included: a
    /// reset is planned only where one of them is ([`crate::global_settings_plan`]).
    pub saved_tiers: Vec<SavedTier>,
    /// Settings › General, with the defaults in force.
    pub general: GeneralSettingsView,
    /// The title model as saved; `None`: Papote's default. `general` shows the model in force
    /// only, so a reset could not tell a saved choice of the default from no choice.
    pub saved_title_model: Option<AgentModel>,
}

/// The server's side of the two tools. Every change is saved before it is answered and told
/// to every window as Settings tells it; an `Err` is the refusal's words, and nothing changed.
#[async_trait]
pub trait GlobalSettings: Send + Sync {
    /// The settings now.
    async fn read(&self) -> Result<GlobalSettingsNow, String>;

    /// `text` as "New workspaces go in" would be saved (trimmed), when it can be: an absolute
    /// local folder that is not a file. Read before a change is planned, so the person is
    /// never asked to confirm a folder that would be refused.
    async fn checked_folder(&self, text: &str) -> Result<String, String>;

    /// Turns one experimental feature on or off, as `experimental.set` does.
    async fn set_flag(&self, flag: ExperimentalFlag, enabled: bool) -> Result<(), String>;

    /// Saves the default provider (`None`: automatic), as `providers.setDefault` does.
    async fn set_default_provider(&self, provider: Option<&str>) -> Result<(), String>;

    /// Maps `tier` to `model` on `provider` (`None`: Papote's default), as
    /// `providers.setTier` does.
    async fn set_tier(&self, provider: &str, tier: Tier, model: Option<&str>)
    -> Result<(), String>;

    /// Patches Settings › General, as `general.set` does.
    async fn set_general(&self, patch: &GeneralSetParams) -> Result<(), String>;
}

/// Why every call of [`NoGlobalSettings`] is refused.
pub const NO_GLOBAL_SETTINGS: &str = "Papote's settings are not available here";

/// No settings at all (an engine not wired to a server, most tests): every call is refused.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoGlobalSettings;

#[async_trait]
impl GlobalSettings for NoGlobalSettings {
    async fn read(&self) -> Result<GlobalSettingsNow, String> {
        Err(NO_GLOBAL_SETTINGS.into())
    }

    async fn checked_folder(&self, _text: &str) -> Result<String, String> {
        Err(NO_GLOBAL_SETTINGS.into())
    }

    async fn set_flag(&self, _flag: ExperimentalFlag, _enabled: bool) -> Result<(), String> {
        Err(NO_GLOBAL_SETTINGS.into())
    }

    async fn set_default_provider(&self, _provider: Option<&str>) -> Result<(), String> {
        Err(NO_GLOBAL_SETTINGS.into())
    }

    async fn set_tier(
        &self,
        _provider: &str,
        _tier: Tier,
        _model: Option<&str>,
    ) -> Result<(), String> {
        Err(NO_GLOBAL_SETTINGS.into())
    }

    async fn set_general(&self, _patch: &GeneralSetParams) -> Result<(), String> {
        Err(NO_GLOBAL_SETTINGS.into())
    }
}

#[cfg(any(test, feature = "fakes"))]
pub use fake::FakeGlobalSettings;

#[cfg(any(test, feature = "fakes"))]
mod fake {
    use super::{GlobalSettings, GlobalSettingsNow};
    use crate::agent_file::Tier;
    use crate::experimental::{ExperimentalFlag, ExperimentalFlags};
    use crate::general::{GeneralSetParams, GeneralSettings};
    use crate::plugin::granted_roots::is_network_path;
    use crate::provider_list::{ForcedBy, ProviderState, ProviderStatus, ProvidersView};
    use crate::providers::ProviderSet;
    use crate::tiers::{check_tier, tiers_view, with_tier};
    use async_trait::async_trait;
    use std::sync::{Mutex, MutexGuard};

    /// The default "New workspaces go in" of the fake.
    const DEFAULT_FOLDER: &str = "/home/me/Papote";

    #[derive(Debug, Default)]
    struct State {
        flags: ExperimentalFlags,
        saved_default: Option<String>,
        forced_by: Option<ForcedBy>,
        general: GeneralSettings,
        /// A reason every `set_general` fails with, when set.
        fail_general: Option<String>,
        /// Each change applied, in order, in a few words.
        applied: Vec<String>,
    }

    /// Papote's settings in memory, over an engine's providers: every provider it offers is
    /// available, the saved default (else the first) runs new conversations, and a tier set
    /// here is the engine's from then on ([`ProviderSet::replace_saved_tiers`]).
    pub struct FakeGlobalSettings {
        set: ProviderSet,
        state: Mutex<State>,
    }

    impl FakeGlobalSettings {
        /// The defaults over `set` (give [`crate::engine::Engine::provider_set`]).
        pub fn new(set: ProviderSet) -> Self {
            Self {
                set,
                state: Mutex::default(),
            }
        }

        fn lock(&self) -> MutexGuard<'_, State> {
            self.state.lock().unwrap_or_else(|p| p.into_inner())
        }

        /// The flags now.
        pub fn flags(&self) -> ExperimentalFlags {
            self.lock().flags
        }

        /// The saved default provider.
        pub fn saved_default(&self) -> Option<String> {
            self.lock().saved_default.clone()
        }

        /// Settings › General as saved.
        pub fn general(&self) -> GeneralSettings {
            self.lock().general.clone()
        }

        /// Forces the default provider, as an environment variable would.
        pub fn force(&self, by: ForcedBy) {
            self.lock().forced_by = Some(by);
        }

        /// Makes every `set_general` fail with `why`.
        pub fn fail_general(&self, why: &str) {
            self.lock().fail_general = Some(why.to_owned());
        }

        /// Each change applied so far, in order (`flag mcpServers on`).
        pub fn applied(&self) -> Vec<String> {
            self.lock().applied.clone()
        }
    }

    #[async_trait]
    impl GlobalSettings for FakeGlobalSettings {
        async fn read(&self) -> Result<GlobalSettingsNow, String> {
            let state = self.lock();
            let options = self.set.options();
            let default = state
                .saved_default
                .clone()
                .or_else(|| options.first().map(|p| p.id.clone()));
            let providers = options
                .iter()
                .map(|p| ProviderStatus {
                    id: p.id.clone(),
                    label: p.label.clone(),
                    kind: p.kind,
                    state: ProviderState::Available,
                    detail: "a fake".to_owned(),
                    models: p.models.clone(),
                    detected_models: Vec::new(),
                    is_default: default.as_deref() == Some(p.id.as_str()),
                    default_reason: None,
                    problem: None,
                    key: None,
                })
                .collect();
            Ok(GlobalSettingsNow {
                flags: state.flags,
                providers: ProvidersView {
                    providers,
                    detected_at: None,
                    forced_by: state.forced_by,
                    saved_default: state.saved_default.clone(),
                },
                tiers: tiers_view(&options, &self.set.saved_tiers()),
                saved_tiers: self.set.saved_tiers().as_ref().clone(),
                general: state.general.view(Some(DEFAULT_FOLDER.to_owned())),
                saved_title_model: state.general.auto_title_model.clone(),
            })
        }

        async fn checked_folder(&self, text: &str) -> Result<String, String> {
            let text = text.trim();
            if text.is_empty() {
                return Err("newWorkspacesFolder must be a path, or null for the default".into());
            }
            if is_network_path(text) {
                return Err(format!(
                    "folder {text:?} is a network (UNC) path, which is not accepted"
                ));
            }
            Ok(text.to_owned())
        }

        async fn set_flag(&self, flag: ExperimentalFlag, enabled: bool) -> Result<(), String> {
            let mut state = self.lock();
            state.flags = state.flags.with(flag, enabled);
            let word = if enabled { "on" } else { "off" };
            state.applied.push(format!("flag {} {word}", flag.as_str()));
            Ok(())
        }

        async fn set_default_provider(&self, provider: Option<&str>) -> Result<(), String> {
            let mut state = self.lock();
            if state.forced_by.is_some() {
                return Err("the default provider is forced".into());
            }
            if let Some(id) = provider
                && !self.set.options().iter().any(|p| p.id == id)
            {
                return Err(format!("unknown provider {id:?}"));
            }
            state.saved_default = provider.map(str::to_owned);
            state
                .applied
                .push(format!("default {}", provider.unwrap_or("automatic")));
            Ok(())
        }

        async fn set_tier(
            &self,
            provider: &str,
            tier: Tier,
            model: Option<&str>,
        ) -> Result<(), String> {
            check_tier(&self.set.options(), provider, model).map_err(|e| e.to_string())?;
            let saved = with_tier(&self.set.saved_tiers(), provider, tier, model);
            self.set.replace_saved_tiers(saved);
            self.lock().applied.push(format!(
                "tier {provider} {} {}",
                tier.as_str(),
                model.unwrap_or("default")
            ));
            Ok(())
        }

        async fn set_general(&self, patch: &GeneralSetParams) -> Result<(), String> {
            let mut state = self.lock();
            if let Some(why) = &state.fail_general {
                return Err(why.clone());
            }
            state.general = state.general.patched(patch);
            state.applied.push("general".to_owned());
            Ok(())
        }
    }
}
