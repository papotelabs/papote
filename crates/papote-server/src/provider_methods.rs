//! The `providers.*` methods (Settings › Providers & models): `providers.list` runs nothing,
//! `providers.detect` runs the checks and replaces the engine's set, `providers.setDefault`
//! saves the person's default, `providers.setKey` saves (or removes) an API key in the secret
//! store. Each answers a [`ProvidersView`]; the shell then reloads
//! `conversation.choices`, since nothing is pushed. `providers.tiers` and `providers.setTier`
//! read and set the tier mapping (wiki: Providers › Tiers) and answer a [`papote_core::tiers::TiersView`], pulled
//! the same way: no topic.

use crate::methods::App;
use crate::provider_admin::AdminError;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::agent_file::Tier;
use papote_core::secret_store::SecretText;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `providers.setDefault` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ProvidersSetDefaultParams {
    /// The provider's id (`claude-code`); `null`: automatic, the saved default cleared.
    pub provider: Option<String>,
}

/// `providers.setTier` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ProvidersSetTierParams {
    /// The provider's id (`anthropic`); one offered now, unless `model` is `null`.
    pub provider: String,
    /// The tier mapped.
    pub tier: Tier,
    /// One of the provider's models; `null`: the person's choice removed, Papote's default
    /// applies again.
    pub model: Option<String>,
}

/// `providers.setKey` params. Its `Debug` never prints the key.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ProvidersSetKeyParams {
    /// The provider whose key it is: `anthropic` or `openai`.
    pub provider: String,
    /// The API key, saved in Papote's secret store (its variable, when set, still wins);
    /// `null`: the key saved is removed.
    pub key: Option<SecretText>,
}

impl From<AdminError> for RpcError {
    fn from(e: AdminError) -> Self {
        let code = match e {
            AdminError::Refused(_) => codes::INVALID_PARAMS,
            AdminError::Build(_) | AdminError::Store(_) | AdminError::Secrets(_) => codes::INTERNAL,
        };
        RpcError::new(code, e.to_string())
    }
}

impl App {
    /// `providers.*` methods; `None` for another method.
    pub(crate) async fn call_provider_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "providers.tiers" => to_json(self.providers.tiers()),
            "providers.setTier" => self.provider_set_tier(params).await,
            "providers.list" => to_json(self.providers.list().await),
            "providers.detect" => {
                let detected = self.providers.detect().await;
                // The providers offered may have changed: the automations' "Cannot run" follows.
                self.automation_scheduler.facts_moved();
                detected.map_err(RpcError::from).and_then(to_json)
            }
            "providers.setDefault" => self.provider_set_default(params).await,
            "providers.setKey" => self.provider_set_key(params).await,
            _ => return None,
        })
    }

    async fn provider_set_key(&self, params: Value) -> Result<Value, RpcError> {
        let p: ProvidersSetKeyParams = parse_params(params)?;
        let view = self.providers.set_key(&p.provider, p.key.as_ref()).await;
        // The providers offered may have changed, as after a Detect.
        self.automation_scheduler.facts_moved();
        to_json(view?)
    }

    async fn provider_set_tier(&self, params: Value) -> Result<Value, RpcError> {
        let p: ProvidersSetTierParams = parse_params(params)?;
        let tiers = self
            .providers
            .set_tier(&p.provider, p.tier, p.model.as_deref())
            .await?;
        to_json(tiers)
    }

    async fn provider_set_default(&self, params: Value) -> Result<Value, RpcError> {
        let p: ProvidersSetDefaultParams = parse_params(params)?;
        to_json(self.providers.set_default(p.provider.as_deref()).await?)
    }
}
