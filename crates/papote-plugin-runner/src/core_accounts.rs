//! The runner's account requests to the core (design: Connected accounts › 5.4, 5.5): a token
//! for a request header, the report of a `401`, and the plugin's own `account.*` relayed.

use super::{Core, GRANT_ASK_LIMIT, object};
use papote_core::plugin::accounts::{
    ACCOUNT_ENSURE, ACCOUNT_LIST, ACCOUNT_PREFIX, ACCOUNT_REJECTED, ACCOUNT_TOKEN,
    NO_TOKEN_FOR_COMPONENT,
};
use papote_core::plugin::browser::RelayedRequest;
use serde_json::{Value, json};

impl Core {
    /// The token of the account `target` (`<provider>/<key>`) for a request to `host`
    /// ([`ACCOUNT_TOKEN`]): the core checks the plugin's grant from its record and the host
    /// again. The token is never logged; the caller marks its header sensitive.
    pub async fn account_token(&self, target: &str, host: &str) -> Result<String, String> {
        let params = json!({ "account": target, "host": host });
        let answer = self.request(ACCOUNT_TOKEN, params).await?;
        answer
            .get("token")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| "the core's answer has no token".into())
    }

    /// Tells the core the provider answered `401` to a request that carried the account
    /// `target`'s token ([`ACCOUNT_REJECTED`]), so it renews the token before the next use.
    pub async fn account_rejected(&self, target: &str) -> Result<(), String> {
        let params = json!({ "account": target });
        self.request(ACCOUNT_REJECTED, params).await.map(|_| ())
    }

    /// Relays the plugin's `account.*` request `method` ([`ACCOUNT_PREFIX`]): `account.list`
    /// as it is, `account.ensure` with `serving` (filled by the runner, never the plugin),
    /// waiting as long as the person may take to answer its card. `account.token` is refused
    /// here: a component never holds a token.
    pub async fn accounts(
        &self,
        method: &str,
        serving: Option<u64>,
        params: &str,
    ) -> Result<Value, String> {
        match method {
            ACCOUNT_TOKEN => Err(NO_TOKEN_FOR_COMPONENT.into()),
            ACCOUNT_LIST => self.object_request(method, params).await,
            ACCOUNT_ENSURE => {
                let params = object(method, params)?;
                let relayed = serde_json::to_value(RelayedRequest { serving, params })
                    .map_err(|e| format!("{method}: {e}"))?;
                self.request_within(method, relayed, GRANT_ASK_LIMIT).await
            }
            _ if method.starts_with(ACCOUNT_PREFIX) => Err(format!(
                "{method:?} is not an account request a plugin makes"
            )),
            _ => Err(format!("{method:?} is not an account request")),
        }
    }
}
