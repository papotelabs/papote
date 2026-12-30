//! `browser.check` as the host answers a runner: whether a URL answers, for one of the plugin's
//! views (its Dashboard's "URL check" panel), in a throwaway page of no owner. After the grant
//! ([`crate::requests_browser::answer`] checks it first):
//! 1. **The caller.** Any view of the plugin, whether its manifest marks it `actsForPerson` or
//!    not, and without `browser.person`: the check touches no page of the person's. An agent's
//!    tool call is refused (its page is `browser.open`'s), and so is a request made while
//!    serving nothing (a timer of the backend).
//! 2. **The params,** checked by the core ([`CheckParams::parse`]): `-32602` when bad.
//! 3. **The host,** judged at once by the workspace's `allowedHosts`, nothing lent
//!    ([`check_url`]): http or https, a local host or a listed one. Any other is refused
//!    (`-32001`) here, never held on the desk nor asked on a card.
//! 4. **One at a time** for the runner (one plugin in one workspace): a check asked while
//!    another runs is refused at once (`-32001`), so a panel's timer never piles them up.
//! 5. **The deadline** ([`CheckParams::timeout`], 15 s at most) covers the whole call, the
//!    engine's start included; the engine closes the page when the call is dropped.

use papote_core::plugin::browser::{BROWSER_CHECK, CheckParams, RelayedRequest, check_url};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::callers::Caller;
use crate::requests::Answer;
use crate::requests_browser::{BrowserAccess, code};
use crate::rpc_codes::REFUSED;

/// Whether a check of one runner runs now. Shared by the clones of its [`BrowserAccess`].
pub(crate) type Checking = Arc<AtomicBool>;

/// A check's turn: taken while none runs, given back when dropped (answered, failed, timed
/// out, or the request dropped).
struct Turn(Checking);

impl Turn {
    fn take(checking: &Checking) -> Option<Self> {
        checking
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self(checking.clone()))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn refused(why: impl std::fmt::Display) -> (i64, String) {
    (REFUSED, format!("{BROWSER_CHECK}: {why}"))
}

/// Answers `browser.check` with `relayed` for a runner granted the browser.
pub(crate) async fn answer(access: &BrowserAccess, relayed: RelayedRequest) -> Answer {
    match relayed.serving.and_then(|id| access.callers.of(id)) {
        Some(Caller::Person | Caller::View(_)) => {}
        Some(Caller::Tool(..)) => {
            return Err(refused(
                "answered for the plugin's views only; an agent opens its own page with \
                 browser.open",
            ));
        }
        Some(Caller::Ending(_)) | None => {
            return Err(refused(
                "answered only while the plugin serves a call of one of its views",
            ));
        }
    }
    let params = CheckParams::parse(&relayed.params).map_err(code)?;
    let rules = (access.rules)(None);
    check_url(&rules, &params.url).map_err(refused)?;
    let Some(_turn) = Turn::take(&access.checking) else {
        return Err(refused(
            "another check of this plugin runs now; try again once it ends",
        ));
    };
    // The engine is shared: this workspace's setting goes with the call, for a start it causes.
    let program = (access.program)();
    let timeout = params.timeout();
    let url = params.url.clone();
    // Not logged: the URL may carry a token.
    let check = access.link.source.check_for(program, rules, params);
    let checked = tokio::time::timeout(timeout, check)
        .await
        .map_err(|_| {
            refused(format!(
                "{url} did not answer within {} ms",
                timeout.as_millis()
            ))
        })?
        .map_err(|failure| {
            let (code, why) = code(failure);
            (code, format!("{BROWSER_CHECK}: {why}"))
        })?;
    serde_json::to_value(checked).map_err(refused)
}
