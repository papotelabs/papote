//! Settings › Providers & models on the sidecar's side (wiki: Providers › Settings › Providers
//! & models): it runs Detect, keeps the last detection, chooses the default
//! ([`papote_core::provider_list::decide`]) and replaces the engine's provider set whole, live.
//! The sidecar owns this choice; the app only passes a force (`--provider`).

use papote_core::agent_file::Tier;
use papote_core::choice::ModelOption;
use papote_core::provider_list::{
    ApiKeyCheck, ApiKeyFound, ClaudeCheck, Decision, Detection, Force, ForcedBy, KeyedCheck,
    Listing, ProviderDefaultStore, ProviderStatus, ProvidersView, can_be_default, decide, view,
};
use papote_core::provider_pick::{BadProvider, Picked};
use papote_core::providers::{ProviderSet, Providers};
use papote_core::store::StoreError;
use papote_core::tiers::{SavedTier, TiersView, check_tier, tiers_view, with_tier};
use papote_core::time::{Clock, Timestamp};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::Mutex;

/// Runs the checks of one Detect, in parallel, each with its own timeout. A check that fails
/// is part of the [`Detection`], never an error.
#[async_trait::async_trait]
pub trait Detector: Send + Sync {
    /// What is found now.
    async fn detect(&self) -> Detection;

    /// Where the Anthropic API key is now, alone: the store's names and the environment, no
    /// program run, nothing decrypted. `None`: this detector cannot check it apart (the
    /// detection held stands).
    async fn anthropic_key(&self) -> Option<ApiKeyFound> {
        None
    }
}

/// Makes the engine's providers for a decision: the default first, on its model, then the
/// others offered. May reuse a provider it made before (Claude Code keeps its tool endpoint).
pub trait ProviderFactory: Send + Sync {
    /// The set for `decision`, made from `detection` (where `claude` is).
    fn build(&self, decision: &Decision, detection: &Detection) -> Result<Providers, BuildError>;

    /// The models to show on the row of `provider` while it is not offered (no key, not found):
    /// its built-in list, or what a Detect listed. Empty for a provider with none to show.
    fn unoffered_models(&self, _provider: Picked, _detection: &Detection) -> Vec<ModelOption> {
        Vec::new()
    }
}

/// A provider could not be made (the Anthropic client failed to build).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct BuildError(pub String);

/// Why a `providers.*` call failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AdminError {
    /// The request cannot be honoured (unknown or unavailable provider, a force in effect):
    /// `-32602`, nothing changed.
    #[error("{0}")]
    Refused(String),
    /// The providers could not be made.
    #[error(transparent)]
    Build(#[from] BuildError),
    /// The saved default could not be read or written.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// The force of a start: `--provider` when given, else `PAPOTE_PROVIDER`. The force is said to
/// come from the variable whenever the variable names the same provider, since the app passes
/// the variable on as the flag.
pub fn force_of(
    flag: Option<Picked>,
    flag_reason: Option<String>,
    papote_provider: Option<&str>,
) -> Result<Option<Force>, BadProvider> {
    let from_var = papote_core::provider_pick::forced(papote_provider)?;
    Ok(match (flag, from_var) {
        (Some(provider), var) => Some(Force {
            provider,
            by: if var == Some(provider) {
                ForcedBy::PapoteProvider
            } else {
                ForcedBy::ProviderFlag
            },
            reason: flag_reason,
        }),
        (None, Some(provider)) => Some(Force {
            provider,
            by: ForcedBy::PapoteProvider,
            reason: None,
        }),
        (None, None) => None,
    })
}

/// What the admin is configured with at the sidecar's start.
pub struct AdminConfig {
    /// The force in effect for the whole run, if any.
    pub force: Option<Force>,
    /// The demo is offered whatever the default (a debug build).
    pub debug_demo: bool,
}

/// One key-based provider as the last detection left it ([`ProviderAdmin::keyed`]). Holds no
/// key: a [`KeyedCheck`] never does.
#[derive(Debug, Clone)]
pub struct KeyedState {
    /// What the last Detect found of it.
    pub check: KeyedCheck,
    /// Its row of `providers.list`.
    pub row: ProviderStatus,
    /// Every tier choice saved, every provider's.
    pub saved: Vec<SavedTier>,
    /// When the last detection finished.
    pub detected_at: Option<Timestamp>,
}

struct State {
    detection: Detection,
    decision: Decision,
    detected_at: Option<Timestamp>,
    saved: Option<String>,
}

/// The provider list, Detect and the default. Shared by every connection.
pub struct ProviderAdmin {
    set: ProviderSet,
    config: AdminConfig,
    detector: Arc<dyn Detector>,
    factory: Arc<dyn ProviderFactory>,
    store: Arc<dyn ProviderDefaultStore>,
    clock: Arc<dyn Clock>,
    /// The last detection and what was made of it; held while a change is applied, so a
    /// Detect and a `setDefault` never interleave.
    state: Mutex<State>,
    /// Held while the checks run: a second Detect waits, then joins the first's result.
    detecting: Mutex<()>,
    /// Detections finished so far.
    finished: AtomicU64,
}

impl ProviderAdmin {
    /// Runs the first detection and makes the first set: the sidecar's boot step "the
    /// providers". `said` is the log line (`provider <id> (<why>)`).
    pub async fn start(
        config: AdminConfig,
        detector: Arc<dyn Detector>,
        factory: Arc<dyn ProviderFactory>,
        store: Arc<dyn ProviderDefaultStore>,
        clock: Arc<dyn Clock>,
    ) -> Result<(Self, String), AdminError> {
        let detection = detector.detect().await;
        let detected_at = Some(clock.now());
        let saved = store.provider_default().await?;
        let chosen = choose(&config, factory.as_ref(), saved.as_deref(), &detection);
        // A saved default that cannot be made must not stop the sidecar from starting: the
        // automatic choice stands in until it can, and the saved one is kept.
        let (decision, providers) = match (chosen, &saved) {
            (Ok(made), _) => made,
            (Err(e), Some(id)) => {
                eprintln!(
                    "papote-server: the saved default provider {id} could not be made ({e}): automatic instead"
                );
                choose(&config, factory.as_ref(), None, &detection)?
            }
            (Err(e), None) => return Err(e.into()),
        };
        let set = ProviderSet::new(providers);
        set.replace_saved_tiers(store.tier_models().await?);
        let said = format!("provider {} ({})", decision.default, decision.reason);
        let state = State {
            detection,
            decision,
            detected_at,
            saved,
        };
        let admin = Self {
            set,
            config,
            detector,
            factory,
            store,
            clock,
            state: Mutex::new(state),
            detecting: Mutex::new(()),
            finished: AtomicU64::new(1),
        };
        Ok((admin, said))
    }

    /// An admin over a set that never changes, for tests and embedders: Detect finds nothing
    /// and keeps `providers`, and the saved default lives in memory only.
    pub async fn fixed(providers: Providers, clock: Arc<dyn Clock>) -> Result<Self, AdminError> {
        let config = AdminConfig {
            force: None,
            debug_demo: false,
        };
        let fixed = Arc::new(Fixed {
            providers,
            saved: Mutex::default(),
            tiers: Mutex::default(),
        });
        let (admin, _) = Self::start(config, fixed.clone(), fixed.clone(), fixed, clock).await?;
        Ok(admin)
    }

    /// The handle the engine holds; replaced whole by [`ProviderAdmin::detect`] and
    /// [`ProviderAdmin::set_default`].
    pub fn set(&self) -> ProviderSet {
        self.set.clone()
    }

    /// `providers.list`: the last detection's rows. Runs nothing.
    pub async fn list(&self) -> ProvidersView {
        let state = self.state.lock().await;
        self.view(&state)
    }

    /// The last check of `claude` and when its detection finished, for `claude.status`. Runs
    /// nothing.
    pub async fn claude(&self) -> (ClaudeCheck, Option<Timestamp>) {
        let state = self.state.lock().await;
        (state.detection.claude.clone(), state.detected_at)
    }

    /// What `provider.status` reads of the key-based `provider`, under one lock: the last
    /// detection's check of it, its row of `providers.list`, the tier choices saved and when the
    /// detection finished. Runs nothing. `None` for a provider that is not key-based.
    pub async fn keyed(&self, provider: Picked) -> Option<KeyedState> {
        let state = self.state.lock().await;
        let check = state.detection.keyed(provider)?.clone();
        let row = self
            .view(&state)
            .providers
            .into_iter()
            .find(|r| r.id == provider.id())?;
        Some(KeyedState {
            check,
            row,
            saved: self.saved_tiers(),
            detected_at: state.detected_at,
        })
    }

    /// `providers.detect`: runs the checks, then chooses again and replaces the engine's set.
    /// A Detect already running is joined: this one waits for it and answers its result.
    pub async fn detect(&self) -> Result<ProvidersView, AdminError> {
        let seen = self.finished.load(Ordering::Acquire);
        let _running = self.detecting.lock().await;
        if self.finished.load(Ordering::Acquire) != seen {
            return Ok(self.list().await);
        }
        let detection = self.detector.detect().await;
        let detected_at = Some(self.clock.now());
        let mut state = self.state.lock().await;
        let saved = self.store.provider_default().await?;
        let applied = self.apply(&mut state, detection, detected_at, saved);
        self.finished.fetch_add(1, Ordering::AcqRel);
        applied?;
        Ok(self.view(&state))
    }

    /// Checks where the Anthropic API key is again, alone, and when its place changed (a key
    /// saved or removed in the secret store, the store locked or unlocked), chooses again and
    /// replaces the engine's set as a Detect does, the rest of the last detection kept. Waits
    /// for a Detect under way, so its older reading never lands after this one. Answers the
    /// place now and whether it changed; a detector that cannot check it apart answers the
    /// place held, unchanged.
    pub async fn refresh_anthropic_key(&self) -> Result<(ApiKeyFound, bool), AdminError> {
        let _running = self.detecting.lock().await;
        let found = self.detector.anthropic_key().await;
        let mut state = self.state.lock().await;
        let held = state.detection.anthropic_key;
        let Some(found) = found.filter(|f| *f != held) else {
            return Ok((held, false));
        };
        // A key in another place is a key the API has not been asked about.
        let detection = Detection {
            anthropic_key: found,
            anthropic_check: ApiKeyCheck::NotChecked,
            ..state.detection.clone()
        };
        let saved = self.store.provider_default().await?;
        let detected_at = state.detected_at;
        self.apply(&mut state, detection, detected_at, saved)?;
        Ok((found, true))
    }

    /// `providers.setDefault`: saves `provider` as the person's default (`None`: automatic)
    /// and applies it to new conversations at once. Refused while a force is in effect, and
    /// for a provider that is unknown or not available now.
    pub async fn set_default(&self, provider: Option<&str>) -> Result<ProvidersView, AdminError> {
        if let Some(force) = &self.config.force {
            let by = match force.by {
                ForcedBy::PapoteProvider => "PAPOTE_PROVIDER",
                ForcedBy::ProviderFlag => "--provider",
            };
            return Err(AdminError::Refused(format!(
                "the default provider is set by {by}; unset it and start Papote again to choose"
            )));
        }
        let mut state = self.state.lock().await;
        if let Some(id) = provider {
            let picked = Picked::parse(id)
                .ok_or_else(|| AdminError::Refused(format!("unknown provider {id:?}")))?;
            if !can_be_default(picked, &state.detection, self.config.debug_demo) {
                return Err(AdminError::Refused(format!(
                    "provider {id:?} is not available now"
                )));
            }
        }
        let saved = provider.map(str::to_owned);
        // Made before it is saved: a default that cannot be made is neither saved nor applied.
        let detection = state.detection.clone();
        let made = choose(&self.config, self.factory.as_ref(), provider, &detection)?;
        self.store.set_provider_default(saved.clone()).await?;
        let detected_at = state.detected_at;
        self.put(&mut state, made, detection, detected_at, saved);
        Ok(self.view(&state))
    }

    /// `providers.tiers`: the tier maps of the providers offered now. Runs nothing.
    pub fn tiers(&self) -> TiersView {
        tiers_view(&self.set.options(), &self.set.saved_tiers())
    }

    /// `providers.setTier`: maps `tier` to `model` on `provider` (`None`: back to Papote's
    /// default), saved per computer and applied to new conversations at once. Refused for a
    /// provider not offered now or a model it does not offer; clearing is always allowed.
    pub async fn set_tier(
        &self,
        provider: &str,
        tier: Tier,
        model: Option<&str>,
    ) -> Result<TiersView, AdminError> {
        // Held so a Detect never builds its view between the write and the replacement.
        let _state = self.state.lock().await;
        check_tier(&self.set.options(), provider, model)
            .map_err(|e| AdminError::Refused(e.to_string()))?;
        self.store
            .set_tier_model(provider, tier, model.map(str::to_owned))
            .await?;
        // Applied from what was written rather than read back: once the write is saved, no
        // later failure may answer the call as refused while the choice stays saved.
        let saved = with_tier(&self.set.saved_tiers(), provider, tier, model);
        self.set.replace_saved_tiers(saved);
        Ok(self.tiers())
    }

    /// Every tier choice saved, those of providers not offered now included.
    pub fn saved_tiers(&self) -> Vec<SavedTier> {
        self.set.saved_tiers().as_ref().clone()
    }

    /// Chooses from `detection` and `saved`, makes the set and replaces the engine's.
    fn apply(
        &self,
        state: &mut State,
        detection: Detection,
        detected_at: Option<Timestamp>,
        saved: Option<String>,
    ) -> Result<(), AdminError> {
        let made = choose(
            &self.config,
            self.factory.as_ref(),
            saved.as_deref(),
            &detection,
        )?;
        self.put(state, made, detection, detected_at, saved);
        Ok(())
    }

    /// Replaces the engine's set with what was `made`, and the state with what it was made of.
    fn put(
        &self,
        state: &mut State,
        (decision, providers): (Decision, Providers),
        detection: Detection,
        detected_at: Option<Timestamp>,
        saved: Option<String>,
    ) {
        self.set.replace(providers);
        *state = State {
            detection,
            decision,
            detected_at,
            saved,
        };
    }

    fn view(&self, state: &State) -> ProvidersView {
        let mut listed = view(&Listing {
            detection: &state.detection,
            decision: &state.decision,
            options: &self.set.options(),
            detected_at: state.detected_at,
            force: self.config.force.as_ref(),
            saved: state.saved.as_deref(),
        });
        // A provider not offered has no models in the engine's set: its row shows the built-in
        // list all the same, so the person sees what a key or a sign-in would give.
        for row in listed.providers.iter_mut().filter(|r| r.models.is_empty()) {
            if let Some(provider) = Picked::parse(&row.id) {
                row.models = self.factory.unoffered_models(provider, &state.detection);
            }
        }
        listed
    }
}

/// The default chosen from `detection` and the `saved` one, and the providers made for it.
fn choose(
    config: &AdminConfig,
    factory: &dyn ProviderFactory,
    saved: Option<&str>,
    detection: &Detection,
) -> Result<(Decision, Providers), BuildError> {
    let decision = decide(
        config.force.as_ref(),
        saved.and_then(Picked::parse),
        detection,
        config.debug_demo,
    );
    let providers = factory.build(&decision, detection)?;
    Ok((decision, providers))
}

/// The detector, factory and store of [`ProviderAdmin::fixed`].
struct Fixed {
    providers: Providers,
    saved: Mutex<Option<String>>,
    tiers: Mutex<Vec<SavedTier>>,
}

#[async_trait::async_trait]
impl Detector for Fixed {
    async fn detect(&self) -> Detection {
        Detection::default()
    }
}

impl ProviderFactory for Fixed {
    fn build(&self, _: &Decision, _: &Detection) -> Result<Providers, BuildError> {
        Ok(self.providers.clone())
    }
}

#[async_trait::async_trait]
impl ProviderDefaultStore for Fixed {
    async fn provider_default(&self) -> Result<Option<String>, StoreError> {
        Ok(self.saved.lock().await.clone())
    }

    async fn set_provider_default(&self, provider: Option<String>) -> Result<(), StoreError> {
        *self.saved.lock().await = provider;
        Ok(())
    }

    async fn tier_models(&self) -> Result<Vec<SavedTier>, StoreError> {
        Ok(self.tiers.lock().await.clone())
    }

    async fn set_tier_model(
        &self,
        provider: &str,
        tier: Tier,
        model: Option<String>,
    ) -> Result<(), StoreError> {
        let mut tiers = self.tiers.lock().await;
        tiers.retain(|s| !(s.provider == provider && s.tier == tier));
        if let Some(model) = model {
            tiers.push(SavedTier {
                provider: provider.to_owned(),
                tier,
                model,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "provider_admin_tests.rs"]
mod tests;
