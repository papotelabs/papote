//! An agent's `request_access` to a person's tab (wiki: Browser plugin redesign): settled when
//! held already or remembered for the site, otherwise put to the person on a card of the
//! `confirm.ask` flow. Split from [`crate::requests_browser_tabs`], which answers the rest of the
//! tab family.

use crate::requests_browser::BrowserAccess;
use crate::requests_browser_tabs::{refused, shareable_site};
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{
    AccessGranted, AccessLevel, AccessRefusal, GrantScope, ShareDuration, TabId,
};
use papote_core::plugin::confirm_ask::ConfirmAskDecision;
use serde_json::{Value, json};
use std::time::Duration;

/// How long a request for control waits for another conversation to release the tab.
const CONTROL_WAIT: Duration = Duration::from_secs(30);
const CONTROL_POLL: Duration = Duration::from_millis(250);

/// `site` in at most `room` characters, cut from its left with "…": the end of a host is the
/// part that says whose it is (`…login.bank.example`), which a cut from the right would hide.
fn cut_left(site: &str, room: usize) -> String {
    let count = site.chars().count();
    if count <= room {
        return site.to_owned();
    }
    let tail: String = site.chars().skip(count - room.saturating_sub(1)).collect();
    format!("…{tail}")
}

/// The card's button for the site, cut to the 40 characters a button takes.
fn site_title(site: &str) -> String {
    const HEAD: &str = "Allow on ";
    const TAIL: &str = " until restart";
    let room = 40 - HEAD.len() - TAIL.len();
    format!("{HEAD}{}{TAIL}", cut_left(site, room))
}

/// The card of a `request_access`, as the `confirm.ask` params the host puts to the person.
fn card(site: &str, level: AccessLevel, tab: TabId, reason: &str) -> Value {
    let what = match level {
        AccessLevel::Read => "read",
        AccessLevel::Control => "control",
    };
    let site_short = cut_left(site, 60);
    let reason = reason.replace('`', "'");
    json!({
        "action": format!("Let an agent {what} your tab on {site_short}"),
        "target": site_short,
        "details": format!(
            "An agent asks to **{what}** your browser tab `{tab}` on **{site_short}**.\n\n\
             > {reason}\n\n\
             {}\n\n\
             It covers this site only: if the tab goes to another site, the agent asks again. \
             You can revoke it at any time from the tab.",
            match level {
                AccessLevel::Read => "It sees the page and its text, and cannot click or type.",
                AccessLevel::Control => {
                    "It can click, type and scroll in the tab while you keep using it; \
                     when you act on the same field, you win."
                }
            }
        ),
        "choices": [
            { "id": "once", "title": "Allow once" },
            { "id": "site", "title": site_title(site) },
            { "id": "deny", "title": "Deny", "danger": true },
        ],
    })
}

/// Waits for `tab` to have no other controller, up to [`CONTROL_WAIT`].
async fn free_for(
    access: &BrowserAccess,
    method: &str,
    conversation: &ConversationId,
    tab: TabId,
) -> Result<(), (i64, String)> {
    let tabs = &access.link.origins.tabs;
    let busy = || tabs.controller_of(tab).is_some_and(|c| &c != conversation);
    let deadline = tokio::time::Instant::now() + CONTROL_WAIT;
    while busy() {
        if tokio::time::Instant::now() >= deadline {
            return Err(refused(method, AccessRefusal::ControllerBusy { tab }));
        }
        tokio::time::sleep(CONTROL_POLL).await;
    }
    Ok(())
}

/// Settles an agent's request for `level` on `tab`: held already, remembered for the site, or
/// put to the person on a card.
pub(crate) async fn request_access(
    access: &BrowserAccess,
    method: &str,
    serving: Option<u64>,
    conversation: &ConversationId,
    tab: TabId,
    level: AccessLevel,
    reason: &str,
) -> Result<AccessGranted, (i64, String)> {
    let tabs = &access.link.origins.tabs;
    let site = shareable_site(access, method, tab).await?;
    let done = |scope| AccessGranted {
        tab: tab.to_string(),
        level,
        site: site.clone(),
        scope,
    };
    if tabs.check(conversation, tab, level, &site).is_ok() {
        return Ok(done(GrantScope::Already));
    }
    if level == AccessLevel::Control {
        free_for(access, method, conversation, tab).await?;
    }
    let share = |scope, duration| {
        tabs.share(tab, conversation, level, &site, duration)
            .map(|()| done(scope))
            .map_err(|why| refused(method, why))
    };
    if tabs
        .site_level(conversation, &site)
        .is_some_and(|l| l >= level)
    {
        return share(GrantScope::Remembered, ShareDuration::UntilStopped);
    }
    let confirm = access
        .confirm
        .clone()
        .ok_or_else(|| refused(method, "the person cannot be asked here"))?;
    let answer =
        crate::requests_confirm::ask(confirm, serving, card(&site, level, tab, reason)).await?;
    let (scope, duration) = match (answer.decision, answer.choice.as_deref()) {
        (ConfirmAskDecision::Confirmed, Some("once")) => (GrantScope::Once, ShareDuration::Turn),
        (ConfirmAskDecision::Confirmed, Some("site")) => {
            (GrantScope::Site, ShareDuration::UntilStopped)
        }
        _ => {
            return Err(refused(
                method,
                format!(
                    "the person denied access to {tab}; do not ask again unless they ask you to"
                ),
            ));
        }
    };
    // What the person confirmed is this tab on this site: the tab may have moved meanwhile.
    if shareable_site(access, method, tab).await.ok().as_deref() != Some(site.as_str()) {
        return Err(refused(
            method,
            format!("{tab} left {site} while the person decided: call request_access again"),
        ));
    }
    // Granted only to a call still waited for: once it ended (timed out, its turn stopped),
    // nobody would learn of the access, so none is given.
    let granted = serving.and_then(|id| {
        access.callers.while_waited(id, || {
            if scope == GrantScope::Site {
                tabs.allow_site(conversation, &site, level);
            }
            share(scope, duration)
        })
    });
    granted.unwrap_or_else(|| {
        Err(refused(
            method,
            format!("the call ended before the person answered: no access to {tab} was given"),
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_site_keeps_its_registrable_end_on_the_card() {
        let site = format!("{}.login.bank.example", "a".repeat(80));
        let button = site_title(&site);
        assert!(button.chars().count() <= 40, "{button}");
        assert!(button.ends_with("bank.example until restart"), "{button}");
        let shown = card(&site, AccessLevel::Read, TabId(1), "why");
        for key in ["action", "target", "details"] {
            let text = shown[key].as_str().unwrap_or_default();
            assert!(
                text.contains("…") && text.contains("login.bank.example"),
                "{key}: {text}"
            );
        }
        // A short one is whole.
        assert_eq!(site_title("docs.rs"), "Allow on docs.rs until restart");
        assert_eq!(
            card("docs.rs", AccessLevel::Read, TabId(1), "")["target"],
            "docs.rs"
        );
    }
}
