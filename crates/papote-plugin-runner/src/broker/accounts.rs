//! The broker's side of the person's connected accounts (design: Connected accounts › 5.4,
//! 5.5): a token for a request header, asked of the core, and the grant asked for when the core
//! says the plugin lacks it; the report of a `401`; the plugin's own `account.*` requests.

use super::Broker;
use papote_core::plugin::accounts::{ACCOUNT_ENSURE, AccountReference, refusal_code};
use papote_core::plugin::grant_desk::GrantAskAnswer;
use std::sync::Arc;

/// The code of a refusal a grant would cure.
const NOT_GRANTED: &str = "account-not-granted";

impl Broker {
    /// The token of `reference`'s account for a request to `host`, asked of the core, which
    /// checks the plugin's grant from its record. An account the grant lacks is asked for as
    /// any access its grant does not list ([`Broker::ask_grant`]), then asked of the core once
    /// more. The caller has checked the scheme and the host; the core checks the host again.
    /// The token is in no message and no report.
    pub async fn account_token(
        &self,
        reference: &AccountReference,
        host: &str,
    ) -> Result<String, String> {
        let target = reference.target();
        match self.core.account_token(target, host).await {
            Err(why) if refusal_code(&why) == Some(NOT_GRANTED) => {
                match self.ask_grant(&reference.item().to_string()).await {
                    GrantAskAnswer::Granted => self.core.account_token(target, host).await,
                    GrantAskAnswer::Refused { message } => Err(format!("{message}; {NOT_GRANTED}")),
                    GrantAskAnswer::Unavailable => Err(why),
                }
            }
            other => other,
        }
    }

    /// The provider answered `401` to a request that carried `target`'s token: the core is
    /// told, without the token, so it renews it before its next use. Not waited for.
    pub fn account_rejected(self: &Arc<Self>, target: &str) {
        let (broker, target) = (self.clone(), target.to_owned());
        tokio::spawn(async move {
            if let Err(e) = broker.core.account_rejected(&target).await {
                eprintln!("runner: the core was not told the token of {target} was rejected: {e}");
            }
        });
    }

    /// The plugin's `account.*` request `method` with `params` (JSON object text), for the
    /// message being served, as JSON text. `account.ensure` may wait for the person: the call's
    /// clocks stop meanwhile, as for `grant.ask`.
    pub async fn accounts(&self, method: &str, params: &str) -> Result<String, String> {
        let _paused = (method == ACCOUNT_ENSURE).then(|| self.held.hold());
        let answer = self.core.accounts(method, self.serving(), params).await?;
        Ok(answer.to_string())
    }
}
