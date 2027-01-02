//! `provider.status`: what the core knows of one key-based provider (OpenAI, Mistral, Mammouth),
//! for the wasm plugin of the same id, so its tab and Dashboard panel can show the provider's row.
//! Ungated, as `claude.status` is, but narrow: a plugin reads only the provider whose id is its
//! own plugin id ([`own_provider`]), never another's. The answer says where the key was found
//! and never holds the key, nor any part of it: a [`crate::provider_list::KeyedCheck`] never
//! holds it either.
//!
//! The host reaches the data through a [`ProviderStatusSource`], which the server implements
//! over its provider admin; this module holds the answer's shape and the pure parts.

use crate::choice::ProviderOption;
use crate::provider::PriceTable;
use crate::provider_list::{KeyFound, KeyedCheck, ProviderProblem, ProviderState, ProviderStatus};
use crate::provider_pick::Picked;
use crate::tiers::{SavedTier, TierRow, tiers_view};
use crate::time::Timestamp;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The request a wasm plugin's runner relays from `papote:plugin/provider.status`: params
/// `{ "provider"?: string, "refresh"?: boolean }` ([`params`]), result a
/// [`ProviderPluginStatus`]. A native plugin is answered `-32601`.
pub const PROVIDER_STATUS: &str = "provider.status";

/// The answer of [`PROVIDER_STATUS`]: the provider's row of Settings › Providers & models, where
/// its key was found, its models and its tiers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProviderPluginStatus {
    /// Its id (`mistral`), the plugin's own.
    pub provider: String,
    /// Its name (`Mistral`).
    pub label: String,
    /// `available` with a key found that its API did not refuse; `not-configured` otherwise.
    pub state: ProviderState,
    /// The row's line: where the key was found (never the key) and what its model list said.
    pub detail: String,
    /// Why it is not usable (`no-key`; `locked` when its variable is not set and the secret store
    /// is locked; `bad-key` when its API refused the key); `null` when available.
    pub problem: Option<ProviderProblem>,
    /// It runs new conversations.
    pub is_default: bool,
    /// Where its key was found.
    pub key: ProviderKey,
    /// The models it offers: those its API listed at the last Detect, else its built-in list.
    pub models: Vec<ProviderModel>,
    /// Whether `models` came from its API or the built-in list.
    pub models_from: ModelsFrom,
    /// Why its model list could not be read at the last Detect, in words that hold no key;
    /// `null` when it was read, or not asked (no key).
    pub list_failed: Option<String>,
    /// Fast, balanced and best, in that order, on this provider: as `providers.tiers` says them.
    pub tiers: Vec<TierRow>,
    /// When the last Detect finished; `null` only for an embedder that never detected.
    pub detected_at: Option<Timestamp>,
}

/// Where a provider's key was found, and the names it is looked for under. Never the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProviderKey {
    /// `env`, `secret`, `none`, or `locked` (not in the variable, and the secret store is
    /// locked, so whether the secret is set is not known).
    pub found: KeyFound,
    /// The environment variable read first (`MISTRAL_API_KEY`).
    pub variable: String,
    /// The plugin's secret read otherwise (`apiKey`, as `secret:mistral/apiKey`).
    pub secret: String,
}

/// One model the provider offers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProviderModel {
    /// Its id at the provider (`mistral-large-latest`).
    pub id: String,
    /// Its display name; its id when the provider has none.
    pub label: String,
    /// Its price, when Papote's table names this model; `null` when it does not (the cost cap
    /// then counts it at the provider's dearest price, which is not its price).
    pub price: Option<ModelPriceUsd>,
}

/// A model's price in US dollars per million tokens.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ModelPriceUsd {
    /// Input tokens.
    pub input: f64,
    /// Output tokens.
    pub output: f64,
}

/// Where a provider's model list came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ModelsFrom {
    /// Its API listed them at the last Detect.
    Api,
    /// Papote's built-in list: no key, or the listing failed or was empty.
    BuiltIn,
}

/// What [`provider_status`] is made of; the server gathers it from its provider admin.
pub struct StatusParts<'a> {
    /// The provider's row of the last `providers.list`.
    pub row: &'a ProviderStatus,
    /// What the last Detect found of it.
    pub check: &'a KeyedCheck,
    /// The provider as offered (its models and tier defaults): the engine's when it offers it,
    /// else made from `check` the same way.
    pub option: &'a ProviderOption,
    /// The person's tier choices, every provider's.
    pub saved: &'a [SavedTier],
    /// Its price table.
    pub prices: &'a PriceTable,
    /// The environment variable its key is read from.
    pub variable: &'a str,
    /// Its plugin's secret holding the key otherwise.
    pub secret: &'a str,
    /// When the last Detect finished.
    pub detected_at: Option<Timestamp>,
}

/// The answer made of `parts`.
pub fn provider_status(parts: &StatusParts<'_>) -> ProviderPluginStatus {
    let StatusParts {
        row,
        check,
        option,
        saved,
        prices,
        variable,
        secret,
        detected_at,
    } = *parts;
    let price = |id: &str| {
        prices
            .models
            .iter()
            .find(|(m, _)| m == id)
            .map(|(_, p)| ModelPriceUsd {
                input: p.input,
                output: p.output,
            })
    };
    let models = option
        .models
        .iter()
        .map(|m| ProviderModel {
            id: m.id.clone(),
            label: m.label.clone(),
            price: price(&m.id),
        })
        .collect();
    let listed = check.listed.as_ref().is_some_and(|l| !l.is_empty());
    let tiers = tiers_view(std::slice::from_ref(option), saved)
        .providers
        .into_iter()
        .next()
        .map(|p| p.tiers)
        .unwrap_or_default();
    ProviderPluginStatus {
        provider: row.id.clone(),
        label: row.label.clone(),
        state: row.state,
        detail: row.detail.clone(),
        problem: row.problem,
        is_default: row.is_default,
        key: ProviderKey {
            found: check.key,
            variable: variable.to_owned(),
            secret: secret.to_owned(),
        },
        models,
        models_from: if listed {
            ModelsFrom::Api
        } else {
            ModelsFrom::BuiltIn
        },
        list_failed: check.list_failed.clone(),
        tiers,
        detected_at,
    }
}

/// The params of [`PROVIDER_STATUS`]: `provider` (absent: the caller's own) and `refresh`
/// (absent: `false`). An error, for `-32602`, when the params are not an object (or null), or a
/// field has the wrong type. Other keys are ignored.
pub fn params(params: &Value) -> Result<(Option<String>, bool), String> {
    let fields = match params {
        Value::Null => return Ok((None, false)),
        Value::Object(fields) => fields,
        _ => return Err(format!("{PROVIDER_STATUS}: the params must be an object")),
    };
    let provider = match fields.get("provider") {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) => Some(id.clone()),
        Some(_) => return Err(format!("{PROVIDER_STATUS}: provider must be a string")),
    };
    let refresh = match fields.get("refresh") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(format!("{PROVIDER_STATUS}: refresh must be a boolean")),
    };
    Ok((provider, refresh))
}

/// The provider `plugin` may read: its own id, whether `asked` is absent or names it. Any other
/// id is refused, with the words answered `-32001`: a plugin never reads another's provider.
pub fn own_provider(plugin: &str, asked: Option<&str>) -> Result<String, String> {
    match asked {
        None => Ok(plugin.to_owned()),
        Some(id) if id == plugin => Ok(plugin.to_owned()),
        Some(id) => Err(format!(
            "{PROVIDER_STATUS}: the plugin {plugin:?} reads only the provider {plugin:?}, not {id:?}"
        )),
    }
}

/// Why no [`ProviderPluginStatus`] could be given: answered `-32001` with this message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ProviderStatusUnavailable(pub String);

/// Where the host reads [`PROVIDER_STATUS`]'s answer: the server's provider admin;
/// [`NoProviderStatus`] where there is none.
#[async_trait]
pub trait ProviderStatusSource: Send + Sync {
    /// The status of `provider`, already checked to be the caller's own id. Refused for an id
    /// that is not a key-based provider. With `refresh`, first checks that provider again as
    /// [`ProviderStatusSource::detect`] does (merged and spaced the same way); without, runs
    /// nothing.
    async fn status(
        &self,
        provider: &str,
        refresh: bool,
    ) -> Result<ProviderPluginStatus, ProviderStatusUnavailable>;

    /// `provider.detect` ([`crate::plugin::provider_detect`]): checks `provider` again, alone,
    /// applies what it found and tells every window; the host has checked the grant and that
    /// `provider` is the caller's own. Requests while its check runs join it; one sooner than
    /// the gap after the last starts none and is answered pending. The default refuses: a host
    /// without a server.
    async fn detect(
        &self,
        provider: Picked,
    ) -> Result<crate::plugin::provider_detect::ProviderDetected, ProviderStatusUnavailable> {
        Err(ProviderStatusUnavailable(format!(
            "this Papote does not detect {provider} for plugins"
        )))
    }
}

/// No provider admin: every `provider.status` is refused. Tests and a host without a server.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoProviderStatus;

#[async_trait]
impl ProviderStatusSource for NoProviderStatus {
    async fn status(
        &self,
        _provider: &str,
        _refresh: bool,
    ) -> Result<ProviderPluginStatus, ProviderStatusUnavailable> {
        Err(ProviderStatusUnavailable(
            "this Papote does not hold the providers' status".into(),
        ))
    }
}

#[cfg(test)]
#[path = "provider_status_tests.rs"]
mod tests;
