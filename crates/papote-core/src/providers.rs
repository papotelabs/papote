//! The providers the engine offers, each with the model a conversation gets on it by default.
//! The first is the default provider of new conversations. [`ProviderSet`] is the handle the
//! engine holds, replaced whole when the person presses Detect or changes the default.

use crate::choice::{ModelOption, ProviderOption};
use crate::provider::Provider;
use crate::tiers::{SavedTier, TierTable};
use std::sync::{Arc, PoisonError, RwLock};

#[derive(Clone)]
struct Entry {
    provider: Arc<dyn Provider>,
    default_model: String,
    /// Why it is offered first, for the shell; on the default only.
    reason: Option<String>,
}

/// The configured providers, by id ([`Provider::name`]); never empty.
#[derive(Clone)]
pub struct Providers {
    entries: Vec<Entry>,
}

impl Providers {
    /// The default provider and the model of new conversations on it.
    pub fn new(default: Arc<dyn Provider>, default_model: impl Into<String>) -> Self {
        Self {
            entries: vec![Entry {
                provider: default,
                default_model: default_model.into(),
                reason: None,
            }],
        }
    }

    /// Adds another provider; one whose id is already configured is ignored, so the default
    /// keeps its place.
    pub fn with(mut self, provider: Arc<dyn Provider>, default_model: impl Into<String>) -> Self {
        if self.get(provider.name()).is_none() {
            self.entries.push(Entry {
                provider,
                default_model: default_model.into(),
                reason: None,
            });
        }
        self
    }

    /// Says why the default provider is the default (the line the app logged), for the shell's
    /// notice of the demo.
    pub fn with_reason(mut self, reason: impl Into<String>) -> Self {
        if let Some(first) = self.entries.first_mut() {
            first.reason = Some(reason.into());
        }
        self
    }

    /// A provider by id.
    pub fn get(&self, id: &str) -> Option<&Arc<dyn Provider>> {
        self.entries
            .iter()
            .map(|e| &e.provider)
            .find(|p| p.name() == id)
    }

    /// Every provider, the default first: what the engine tells of a purge.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<dyn Provider>> {
        self.entries.iter().map(|e| &e.provider)
    }

    /// Each provider with its models, the default first. A default model the provider does not
    /// list (a `--model` it does not know) is added to its models, named by its id, taking no effort: its
    /// support is unknown, and an effort it refuses would fail every turn.
    pub fn options(&self) -> Vec<ProviderOption> {
        self.entries
            .iter()
            .map(|e| {
                let mut models = e.provider.models();
                if !models.iter().any(|m| m.id == e.default_model) {
                    models.insert(0, ModelOption::unnamed(e.default_model.clone(), false));
                }
                ProviderOption {
                    id: e.provider.name().to_owned(),
                    label: e.provider.label().to_owned(),
                    kind: e.provider.kind(),
                    reason: e.reason.clone(),
                    default_model: e.default_model.clone(),
                    models,
                    tier_defaults: e.provider.tier_defaults(),
                }
            })
            .collect()
    }
}

/// The engine's providers as a replaceable handle: Detect and `providers.setDefault` replace
/// the whole set at once, without a restart. Cheap to clone; clones share the set.
///
/// Readers take the set as it is now ([`ProviderSet::current`]); a turn resolves its provider
/// once when it starts, so a replacement never changes a turn already running.
///
/// It also holds the person's tier choices ([`SavedTier`]), replaced whole by
/// `providers.setTier`, so the engine maps a tier with the providers it offers now.
#[derive(Clone)]
pub struct ProviderSet {
    current: Arc<RwLock<Arc<Providers>>>,
    saved_tiers: Arc<RwLock<Arc<Vec<SavedTier>>>>,
}

impl ProviderSet {
    /// A handle over `providers`, with no tier choice saved (Papote's defaults apply).
    pub fn new(providers: Providers) -> Self {
        Self {
            current: Arc::new(RwLock::new(Arc::new(providers))),
            saved_tiers: Arc::default(),
        }
    }

    /// The person's tier choices as they are now.
    pub fn saved_tiers(&self) -> Arc<Vec<SavedTier>> {
        self.saved_tiers
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Replaces the person's tier choices for every reader from now on.
    pub fn replace_saved_tiers(&self, saved: Vec<SavedTier>) {
        *self
            .saved_tiers
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(saved);
    }

    /// The tier maps of the providers offered now, with the person's choices.
    pub fn tiers(&self) -> TierTable {
        TierTable::new(&self.options(), &self.saved_tiers())
    }

    /// The set as it is now.
    pub fn current(&self) -> Arc<Providers> {
        // A writer that panicked left a whole set behind (the swap is one assignment).
        self.current
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Replaces the set for every reader from now on.
    pub fn replace(&self, providers: Providers) {
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(providers);
    }

    /// A provider of the current set, by id.
    pub fn get(&self, id: &str) -> Option<Arc<dyn Provider>> {
        self.current().get(id).cloned()
    }

    /// The current set's options, the default first ([`Providers::options`]).
    pub fn options(&self) -> Vec<ProviderOption> {
        self.current().options()
    }
}

impl From<Providers> for ProviderSet {
    fn from(providers: Providers) -> Self {
        Self::new(providers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::ScriptedProvider;

    #[test]
    fn a_replacement_reaches_every_clone_and_spares_a_set_already_taken() {
        let set = ProviderSet::new(Providers::new(
            Arc::new(ScriptedProvider::named("one")),
            "m",
        ));
        let clone = set.clone();
        let taken = set.current();
        set.replace(Providers::new(
            Arc::new(ScriptedProvider::named("two")),
            "m",
        ));
        assert!(clone.get("two").is_some());
        assert!(clone.get("one").is_none());
        assert!(
            taken.get("one").is_some(),
            "a set taken before is unchanged"
        );
        assert_eq!(clone.options()[0].id, "two");
    }
}
