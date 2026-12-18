//! Tier mapping (wiki: Providers › Tiers): Settings › Providers & models maps each [`Tier`] to a
//! model **per provider**, so an agent file's `model: balanced` (or Claude Code's `sonnet`)
//! runs on whatever provider the conversation is on.
//!
//! The mapping is the person's own choices ([`SavedTier`], kept per computer beside the default
//! provider) over **Papote's defaults**, worked out from the provider's model list by family
//! name ([`suggested_model`]): `haiku` (OpenAI's `mini`, Gemini's `lite`) for [`Tier::Fast`],
//! `sonnet` (`codex`, `flash`) for [`Tier::Balanced`], `opus` (`max`, `pro`) for [`Tier::Best`],
//! the newest of each. A provider whose ids carry none of those names may name its defaults
//! itself ([`crate::provider::Provider::tier_defaults`]: Mistral's small, medium and large); one
//! that does not (Ollama, an OpenAI-compatible URL, the demo) has no default: its tiers are
//! unmapped
//! until the person maps them.
//!
//! An unmapped tier uses the **nearest mapped one**, the one above tried before the one below
//! ([`Tier::fallbacks`]). When no tier is mapped at all on that provider, the agent file's
//! tier is skipped and the next step of the choice order applies. Pure: the server keeps the
//! saved choices ([`crate::provider_list::ProviderDefaultStore`]) and the engine reads them
//! through [`crate::providers::ProviderSet::tiers`].

use crate::agent_file::Tier;
use crate::choice::{ModelOption, ProviderOption};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

impl Tier {
    /// Every tier, cheapest first: the order the page lists them in.
    pub const ALL: [Tier; 3] = [Tier::Fast, Tier::Balanced, Tier::Best];

    /// Its wire name (`fast`), also its key in the store.
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Fast => "fast",
            Tier::Balanced => "balanced",
            Tier::Best => "best",
        }
    }

    /// The tier named `name` (`fast`); `None` for another word.
    pub fn parse(name: &str) -> Option<Tier> {
        Tier::ALL.into_iter().find(|t| t.as_str() == name)
    }

    /// The tiers tried, in order, when this one is unmapped: the one above before the one
    /// below (wiki: Providers › Tiers).
    pub fn fallbacks(self) -> [Tier; 2] {
        match self {
            Tier::Fast => [Tier::Balanced, Tier::Best],
            Tier::Balanced => [Tier::Best, Tier::Fast],
            Tier::Best => [Tier::Balanced, Tier::Fast],
        }
    }

    /// The model families Papote maps it to by default: Claude's, OpenAI's, then Gemini's.
    fn families(self) -> &'static [&'static str] {
        match self {
            Tier::Fast => &["haiku", "mini", "lite"],
            Tier::Balanced => &["sonnet", "codex", "flash"],
            Tier::Best => &["opus", "max", "pro"],
        }
    }
}

/// The tier a model's id names by family. Fast and best are tried before balanced, so
/// `gpt-5.1-codex-mini` (both `codex` and `mini`) is [`Tier::Fast`], `gpt-5.1-codex-max` is
/// [`Tier::Best`] and `gemini-2.5-flash-lite` (both `flash` and `lite`) is [`Tier::Fast`];
/// `None` when no family is named.
fn tier_of(id: &str) -> Option<Tier> {
    [Tier::Fast, Tier::Best, Tier::Balanced]
        .into_iter()
        .find(|tier| words(id).any(|w| tier.families().contains(&w.as_str())))
}

/// One choice of the person: `tier` runs `model` on `provider`. Kept per computer, never in a
/// workspace folder; kept as given even while the provider or the model is gone, so it
/// applies again when it returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedTier {
    /// The provider's id (`anthropic`).
    pub provider: String,
    /// The tier mapped.
    pub tier: Tier,
    /// The model at that provider.
    pub model: String,
}

/// `saved` once `tier` of `provider` is mapped to `model` (`None`: the choice removed), as
/// the store keeps it after `providers.setTier`. Pure, so the engine's set can follow a write
/// that succeeded without reading the store back, a read whose failure would hide that the
/// choice was saved.
pub fn with_tier(
    saved: &[SavedTier],
    provider: &str,
    tier: Tier,
    model: Option<&str>,
) -> Vec<SavedTier> {
    let mut next: Vec<SavedTier> = saved
        .iter()
        .filter(|s| !(s.provider == provider && s.tier == tier))
        .cloned()
        .collect();
    if let Some(model) = model {
        next.push(SavedTier {
            provider: provider.to_owned(),
            tier,
            model: model.to_owned(),
        });
    }
    next
}

/// Papote's default model for `tier` among `models`: the models whose id names the tier's
/// family (`haiku`, `mini` or `lite`; `sonnet`, `codex` or `flash`; `opus`, `max` or `pro`) as one of its
/// `-`/`.`-separated words ([`tier_of`]), the newest of them. Newest is the highest version
/// read from the id's numbers (`claude-opus-4-6` is 4.6), an eight-digit date (`20250514`)
/// only breaking ties; the first listed wins a full tie. `None` when no model has the
/// family's name.
pub fn suggested_model(models: &[ModelOption], tier: Tier) -> Option<String> {
    models
        .iter()
        .enumerate()
        .filter(|(_, m)| tier_of(&m.id) == Some(tier))
        // `max_by_key` keeps the last of equals: the reversed index makes it the first listed.
        .max_by_key(|(i, m)| (version(&m.id), std::cmp::Reverse(*i)))
        .map(|(_, m)| m.id.clone())
}

/// Papote's default model for `tier` on `provider`: the model the provider names for it
/// ([`ProviderOption::tier_defaults`]) while it offers that model, else [`suggested_model`].
pub fn provider_default(provider: &ProviderOption, tier: Tier) -> Option<String> {
    provider
        .tier_defaults
        .get(&tier)
        .filter(|id| provider.models.iter().any(|m| &m.id == *id))
        .cloned()
        .or_else(|| suggested_model(&provider.models, tier))
}

fn words(id: &str) -> impl Iterator<Item = String> + '_ {
    id.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
}

/// The version numbers of an id, then its date: `claude-opus-4-1-20250805` is `([4, 1],
/// 20250805)`.
fn version(id: &str) -> (Vec<u64>, u64) {
    let mut numbers = Vec::new();
    let mut date = 0;
    for word in words(id) {
        let Ok(n) = word.parse::<u64>() else { continue };
        if word.len() >= 8 {
            date = date.max(n);
        } else {
            numbers.push(n);
        }
    }
    (numbers, date)
}

/// The tiers of one provider: for each, the model it runs, if any.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProviderTierMap {
    models: BTreeMap<Tier, String>,
}

impl ProviderTierMap {
    /// `provider`'s map: each tier's saved model when the provider still offers it, else
    /// Papote's default ([`provider_default`]).
    pub fn new(provider: &ProviderOption, saved: &[SavedTier]) -> Self {
        let offered = |id: &str| provider.models.iter().any(|m| m.id == id);
        let models = Tier::ALL
            .into_iter()
            .filter_map(|tier| {
                saved
                    .iter()
                    .find(|s| s.provider == provider.id && s.tier == tier && offered(&s.model))
                    .map(|s| s.model.clone())
                    .or_else(|| provider_default(provider, tier))
                    .map(|model| (tier, model))
            })
            .collect();
        Self { models }
    }

    /// The model mapped to `tier` itself, with no fallback.
    pub fn mapped(&self, tier: Tier) -> Option<&str> {
        self.models.get(&tier).map(String::as_str)
    }

    /// What `tier` runs: its own model, else the nearest mapped tier's, with the tier used.
    /// `None` when no tier is mapped on this provider.
    pub fn resolve(&self, tier: Tier) -> Option<(Tier, &str)> {
        std::iter::once(tier)
            .chain(tier.fallbacks())
            .find_map(|t| self.mapped(t).map(|m| (t, m)))
    }
}

/// The tier maps of every offered provider, by provider id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TierTable {
    providers: BTreeMap<String, ProviderTierMap>,
}

impl TierTable {
    /// The maps of `providers` (the offered ones) with the person's `saved` choices.
    pub fn new(providers: &[ProviderOption], saved: &[SavedTier]) -> Self {
        Self {
            providers: providers
                .iter()
                .map(|p| (p.id.clone(), ProviderTierMap::new(p, saved)))
                .collect(),
        }
    }

    /// `provider`'s map; an empty one for a provider not offered.
    pub fn provider(&self, provider: &str) -> ProviderTierMap {
        self.providers.get(provider).cloned().unwrap_or_default()
    }
}

/// How an agent file's tier was applied to what a new conversation of it runs on, so
/// Settings › Agents can warn: on `provider`, `asked` ran as `used`. `used` differs from
/// `asked` when that tier is unmapped there and the nearest mapped one stood in; `null` when
/// no tier is mapped on that provider, so the file's model was skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TierUse {
    /// The tier the file asks for.
    pub asked: Tier,
    /// The provider it was mapped on.
    pub provider: String,
    /// The tier whose model runs; `null`: none is mapped there.
    pub used: Option<Tier>,
}

/// One tier of one provider on Settings › Providers & models.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TierRow {
    /// Which tier.
    pub tier: Tier,
    /// The model it runs: `saved` while the provider offers it, else `suggested`; `null`:
    /// unmapped (the page flags it).
    pub model: Option<String>,
    /// The person's own choice, kept as given even when the provider no longer offers it
    /// (then `model` is not it); `null`: Papote's default applies.
    pub saved: Option<String>,
    /// Papote's default for it ([`provider_default`]); `null`: none.
    pub suggested: Option<String>,
    /// While unmapped, the tier that runs in its place; `null` when mapped, or when no tier
    /// of this provider is.
    pub stands_in: Option<Tier>,
}

/// The tiers of one offered provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProviderTiers {
    /// The provider's id (`anthropic`).
    pub provider: String,
    /// Its display name.
    pub label: String,
    /// Fast, balanced and best, in that order.
    pub tiers: Vec<TierRow>,
    /// No tier is mapped: an agent asking for one runs on the next step's model.
    pub none_mapped: bool,
}

/// The Tiers card of Settings › Providers & models: the answer of `providers.tiers` and
/// `providers.setTier`. One entry per offered provider, the default first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TiersView {
    /// The providers offered now.
    pub providers: Vec<ProviderTiers>,
}

/// The view of `providers` (the offered ones, the default first) with `saved`.
pub fn tiers_view(providers: &[ProviderOption], saved: &[SavedTier]) -> TiersView {
    TiersView {
        providers: providers
            .iter()
            .map(|p| {
                let map = ProviderTierMap::new(p, saved);
                let tiers = Tier::ALL
                    .into_iter()
                    .map(|tier| {
                        let model = map.mapped(tier).map(str::to_owned);
                        TierRow {
                            tier,
                            stands_in: match model {
                                Some(_) => None,
                                None => map.resolve(tier).map(|(t, _)| t),
                            },
                            model,
                            saved: saved
                                .iter()
                                .find(|s| s.provider == p.id && s.tier == tier)
                                .map(|s| s.model.clone()),
                            suggested: provider_default(p, tier),
                        }
                    })
                    .collect::<Vec<_>>();
                ProviderTiers {
                    provider: p.id.clone(),
                    label: p.label.clone(),
                    none_mapped: tiers.iter().all(|t| t.model.is_none()),
                    tiers,
                }
            })
            .collect(),
    }
}

/// Why `providers.setTier` was refused; nothing saved. The text is for the person.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TierError {
    /// The provider is not offered now.
    #[error("provider {0:?} is not available now")]
    UnknownProvider(String),
    /// The provider does not offer the model.
    #[error("provider {provider:?} has no model {model:?}")]
    UnknownModel {
        /// The provider.
        provider: String,
        /// The model asked for.
        model: String,
    },
}

/// Checks a `providers.setTier` against the offered `providers`: a `model` must be one of the
/// models of an offered provider. Clearing (`None`, back to Papote's default) is always
/// allowed, so a choice left on a provider gone since can be removed.
pub fn check_tier(
    providers: &[ProviderOption],
    provider: &str,
    model: Option<&str>,
) -> Result<(), TierError> {
    let Some(model) = model else {
        return Ok(());
    };
    let p = providers
        .iter()
        .find(|p| p.id == provider)
        .ok_or_else(|| TierError::UnknownProvider(provider.to_owned()))?;
    if p.models.iter().any(|o| o.id == model) {
        Ok(())
    } else {
        Err(TierError::UnknownModel {
            provider: provider.to_owned(),
            model: model.to_owned(),
        })
    }
}

#[cfg(test)]
#[path = "tiers_tests.rs"]
mod tests;
