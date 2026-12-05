//! The `providers.*` methods (Settings › Providers & models): `providers.list` runs nothing,
//! `providers.detect` runs the checks and replaces the engine's set, `providers.setDefault`
//! saves the person's default. Each answers a [`ProvidersView`]; the shell then reloads
//! `conversation.choices`, since nothing is pushed. `providers.tiers` and `providers.setTier`
//! read and set the tier mapping (wiki: Providers › Tiers) and answer a [`papote_core::tiers::TiersView`], pulled
//! the same way: no topic.

use crate::methods::App;
use crate::provider_admin::AdminError;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::agent_file::Tier;
use papote_core::provider_list::ProvidersView;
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

impl From<AdminError> for RpcError {
    fn from(e: AdminError) -> Self {
        let code = match e {
            AdminError::Refused(_) => codes::INVALID_PARAMS,
            AdminError::Build(_) | AdminError::Store(_) => codes::INTERNAL,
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
        match method {
            "providers.tiers" => return Some(to_json(self.providers.tiers())),
            "providers.setTier" => {
                let set = match parse_params::<ProvidersSetTierParams>(params) {
                    Ok(p) => self
                        .providers
                        .set_tier(&p.provider, p.tier, p.model.as_deref())
                        .await
                        .map_err(RpcError::from),
                    Err(e) => Err(e),
                };
                return Some(set.and_then(to_json));
            }
            _ => {}
        }
        let result: Result<ProvidersView, RpcError> = match method {
            "providers.list" => Ok(self.providers.list().await),
            "providers.detect" => self.providers.detect().await.map_err(RpcError::from),
            "providers.setDefault" => match parse_params::<ProvidersSetDefaultParams>(params) {
                Ok(p) => self
                    .providers
                    .set_default(p.provider.as_deref())
                    .await
                    .map_err(RpcError::from),
                Err(e) => Err(e),
            },
            _ => return None,
        };
        Some(result.and_then(to_json))
    }
}
