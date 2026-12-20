//! The broker's side of the person's connected accounts (design: Connected accounts › 5.4,
//! 5.5): a token for a request header, asked of the core, and the grant asked for when the core
//! says the plugin lacks it; the report of a `401`, at most one per account every
//! [`REPORT_INTERVAL`]; the plugin's own `account.*` requests.

use super::Broker;
use papote_core::plugin::accounts::{ACCOUNT_ENSURE, AccountReference, refusal_code};
use papote_core::plugin::grant_desk::GrantAskAnswer;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The code of a refusal a grant would cure.
const NOT_GRANTED: &str = "account-not-granted";

/// The shortest time between two `401` reports of one account to the core: a component that
/// keeps meeting `401`s starts no task per request, and makes the core renew no more often.
pub const REPORT_INTERVAL: Duration = Duration::from_secs(30);

/// Most accounts whose last report is remembered at once: a report past it waits until one of
/// them is older than [`REPORT_INTERVAL`].
const MAX_REMEMBERED: usize = 64;

/// When each account's last `401` was reported to the core.
#[derive(Debug, Default)]
pub struct RejectionGate {
    last: Mutex<HashMap<String, Instant>>,
}

impl RejectionGate {
    /// Whether a `401` of the account `target` seen at `now` is reported: not when one was
    /// less than [`REPORT_INTERVAL`] ago, nor while [`MAX_REMEMBERED`] accounts were reported
    /// that recently.
    pub fn admit(&self, target: &str, now: Instant) -> bool {
        let mut last = self.last.lock().unwrap_or_else(|p| p.into_inner());
        let recent = |at: &Instant| now.saturating_duration_since(*at) < REPORT_INTERVAL;
        if last.get(target).is_some_and(recent) {
            return false;
        }
        if last.len() >= MAX_REMEMBERED {
            last.retain(|_, at| recent(at));
            if last.len() >= MAX_REMEMBERED {
                return false;
            }
        }
        last.insert(target.to_owned(), now);
        true
    }
}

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
    /// told, without the token, so it renews it before its next use. Not waited for; at most
    /// one report per account every [`REPORT_INTERVAL`].
    pub fn account_rejected(self: &Arc<Self>, target: &str) {
        if !self.rejections.admit(target, Instant::now()) {
            return;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_401_report_per_account_per_interval() {
        let gate = RejectionGate::default();
        let start = Instant::now();
        assert!(gate.admit("google/me@gmail.com", start));
        for n in 0..100 {
            let at = start + Duration::from_millis(n * 100);
            assert!(!gate.admit("google/me@gmail.com", at), "{n}");
        }
        assert!(
            gate.admit("google/other@gmail.com", start),
            "another account"
        );
        assert!(gate.admit("google/me@gmail.com", start + REPORT_INTERVAL));
    }

    #[test]
    fn the_accounts_remembered_are_bounded() {
        let gate = RejectionGate::default();
        let start = Instant::now();
        for n in 0..MAX_REMEMBERED {
            assert!(gate.admit(&format!("google/a{n}@x.com"), start));
        }
        assert!(!gate.admit("google/late@x.com", start), "bounded");
        let later = start + REPORT_INTERVAL;
        assert!(
            gate.admit("google/late@x.com", later),
            "the old ones are dropped"
        );
        let kept = gate.last.lock().unwrap().len();
        assert_eq!(kept, 1);
    }
}
