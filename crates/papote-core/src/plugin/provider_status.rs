//! `providers.status`: one provider's row of Settings › Providers & models, for a wasm plugin
//! (a provider's own plugin: OpenAI's, later Ollama's or Mistral's). Read-only and ungated, as
//! `claude.status` is: the row ([`ProviderStatus`]) holds no credential, only whether a key is
//! set and where it would come from ([`crate::provider_list::ProviderKeyStatus`]).
//!
//! Generic over provider ids: the plugin names the provider, the answer is that provider's row
//! of `providers.list` or `null`, so a provider added later needs nothing new here. The host
//! reaches the rows through a [`ProvidersStatusSource`], which the server implements over its
//! provider admin; this module holds the request's shape and the pure parts.

use crate::provider_list::{ProviderStatus, ProvidersView};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The request a wasm plugin's runner relays from `papote:plugin/providers.status`: params
/// `{ "id": "<provider id>", "refresh"?: boolean }` ([`ProvidersStatusParams::parse`]), result a
/// [`ProvidersStatusAnswer`]. A native plugin is answered `-32601`.
pub const PROVIDERS_STATUS: &str = "providers.status";

/// The params of [`PROVIDERS_STATUS`], checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvidersStatusParams {
    /// The provider asked about (`openai`), as `providers.list` names it; any text, an unknown
    /// one answered `null`.
    pub id: String,
    /// Run the providers' Detect first. The host honours it only for the provider's own plugin
    /// (its plugin id equal to `id`); for any other it answers the current row.
    pub refresh: bool,
}

impl ProvidersStatusParams {
    /// `params` checked: an object with a non-empty string `id` and, when present, a boolean
    /// `refresh` (false when absent). Other keys are ignored. An error, for `-32602`, otherwise.
    pub fn parse(params: &Value) -> Result<Self, String> {
        let Value::Object(fields) = params else {
            return Err(format!("{PROVIDERS_STATUS}: the params must be an object"));
        };
        let id = match fields.get("id") {
            Some(Value::String(id)) if !id.is_empty() => id.clone(),
            _ => return Err(format!("{PROVIDERS_STATUS}: id must be a provider's id")),
        };
        let refresh = match fields.get("refresh") {
            None => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err(format!("{PROVIDERS_STATUS}: refresh must be a boolean")),
        };
        Ok(Self { id, refresh })
    }
}

/// The answer of [`PROVIDERS_STATUS`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProvidersStatusAnswer {
    /// The provider's row, as `providers.list` gives it; `null` when the list has no row of
    /// that id (an unknown id, or a provider Detect did not find, such as Ollama not running).
    pub provider: Option<ProviderStatus>,
}

impl ProvidersStatusAnswer {
    /// The row of `id` in `view`, the rest dropped: a plugin learns about its provider only.
    pub fn of(view: ProvidersView, id: &str) -> Self {
        Self {
            provider: view.providers.into_iter().find(|p| p.id == id),
        }
    }
}

/// Why no [`ProvidersStatusAnswer`] could be given: answered `-32001` with this message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ProvidersStatusUnavailable(pub String);

/// Where the host reads [`PROVIDERS_STATUS`]'s rows: the server's provider admin;
/// [`NoProvidersStatus`] where there is none.
#[async_trait]
pub trait ProvidersStatusSource: Send + Sync {
    /// The rows of `providers.list`. With `refresh`, runs the providers' Detect first (joining
    /// one already running) and answers its rows; that Detect also chooses the default provider
    /// again and replaces the engine's set, as Settings' Detect does. Without, runs nothing.
    async fn list(&self, refresh: bool) -> Result<ProvidersView, ProvidersStatusUnavailable>;
}

/// No provider admin: every `providers.status` is refused. Tests and a host without a server.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoProvidersStatus;

#[async_trait]
impl ProvidersStatusSource for NoProvidersStatus {
    async fn list(&self, _refresh: bool) -> Result<ProvidersView, ProvidersStatusUnavailable> {
        Err(ProvidersStatusUnavailable(
            "this Papote does not hold the providers' status".into(),
        ))
    }
}

#[cfg(test)]
#[path = "provider_status_tests.rs"]
mod tests;
