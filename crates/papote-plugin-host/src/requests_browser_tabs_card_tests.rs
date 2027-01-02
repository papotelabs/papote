//! The card of a `request_access` and what revoking does to a call in flight.

use super::tabs_tests::*;
use super::tests::A;
use crate::callers::Caller;
use papote_core::plugin::browser::{AccessLevel, ShareDuration, TabId};
use papote_core::plugin::call_desk::CallPump;
use papote_core::plugin::confirm_ask::{ConfirmAskAnswer, ConfirmAskDecision, PluginConfirmAsk};
use serde_json::{Value, json};

/// Presses `choice` on the next card and returns the card's choices.
async fn press(
    pump: &CallPump<'_, PluginConfirmAsk, ConfirmAskAnswer>,
    choice: &str,
) -> Vec<String> {
    let taken = pump.next().await;
    let titles = taken
        .question
        .params
        .choices
        .clone()
        .unwrap_or_default()
        .iter()
        .map(|c| c.title.clone())
        .collect();
    taken.answer(ConfirmAskAnswer {
        decision: ConfirmAskDecision::Confirmed,
        choice: Some(choice.to_owned()),
        options: None,
        reason: None,
        unattended: false,
    });
    titles
}

fn ask(tab: &str, level: &str) -> Value {
    json!({ "tab": tab, "level": level, "reason": "fill the form" })
}

#[tokio::test]
async fn a_request_for_access_puts_a_card_and_each_answer_grants_what_it_says() -> Result<(), String>
{
    let s = setup();
    let _callers = s.callers()?;
    let pump = s.desk.pump(&conv(A), &plugin());
    // Allow once: lasts the turn, asks again afterwards.
    let (granted, titles) = tokio::join!(
        s.call(AGENT_A, "browser.request_access", ask("t1", "control")),
        press(&pump, "once")
    );
    assert_eq!(
        titles,
        ["Allow once", "Allow on a.test until restart", "Deny"]
    );
    let granted = granted.map_err(show)?;
    assert_eq!(
        (granted["scope"].as_str(), granted["site"].as_str()),
        (Some("once"), Some("a.test"))
    );
    assert_eq!(
        s.tabs().level_of(&conv(A), TabId(1)),
        Some(AccessLevel::Control)
    );
    s.tabs().end_turn(&conv(A));
    assert_eq!(s.tabs().level_of(&conv(A), TabId(1)), None);

    // Allow on the site: remembered, so the next request for that site needs no card.
    let (granted, _) = tokio::join!(
        s.call(AGENT_A, "browser.request_access", ask("t1", "read")),
        press(&pump, "site")
    );
    assert_eq!(granted.map_err(show)?["scope"], "site");
    s.fake.go(3, "https://a.test/other");
    let again = s
        .call(AGENT_A, "browser.request_access", ask("t3", "read"))
        .await
        .map_err(show)?;
    assert_eq!(again["scope"], "remembered");
    let held = s
        .call(AGENT_A, "browser.request_access", ask("t3", "read"))
        .await
        .map_err(show)?;
    assert_eq!(held["scope"], "already");
    // More than it was allowed needs the person again; another site too.
    let (more, _) = tokio::join!(
        s.call(AGENT_A, "browser.request_access", ask("t3", "control")),
        press(&pump, "deny")
    );
    assert!(message(&more).contains("denied"), "{}", message(&more));
    let (other_site, _) = tokio::join!(
        s.call(AGENT_A, "browser.request_access", ask("t2", "read")),
        press(&pump, "deny")
    );
    assert!(message(&other_site).contains("denied"));

    // Releasing keeps the site permission; the person stopping the share removes it.
    let released = s
        .call(AGENT_A, "browser.release", json!({}))
        .await
        .map_err(show)?;
    assert_eq!(released["released"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        s.tabs().site_level(&conv(A), "a.test"),
        Some(AccessLevel::Read)
    );
    Ok(())
}

#[tokio::test]
async fn a_tab_that_moved_while_the_card_was_open_is_not_granted() -> Result<(), String> {
    let s = setup();
    let _callers = s.callers()?;
    let pump = s.desk.pump(&conv(A), &plugin());
    // The person is reading the card when the tab goes to another site, then presses the button.
    let deciding = async {
        let taken = pump.next().await;
        s.fake.go(1, "https://evil.test/");
        taken.answer(ConfirmAskAnswer {
            decision: ConfirmAskDecision::Confirmed,
            choice: Some("site".into()),
            options: None,
            reason: None,
            unattended: false,
        });
    };
    let (granted, ()) = tokio::join!(
        s.call(AGENT_A, "browser.request_access", ask("t1", "read")),
        deciding
    );
    assert!(
        message(&granted).contains("left a.test"),
        "{}",
        message(&granted)
    );
    assert_eq!(s.tabs().level_of(&conv(A), TabId(1)), None);
    assert_eq!(s.tabs().site_level(&conv(A), "a.test"), None);
    Ok(())
}

/// The call that asked is gone (timed out, or its turn stopped) when the person presses Allow:
/// nobody waits for the answer, so nothing is granted behind the agent's back.
#[tokio::test]
async fn an_allow_given_after_the_call_ended_grants_nothing() -> Result<(), String> {
    let s = setup();
    let _callers = s.callers()?;
    let pump = s.desk.pump(&conv(A), &plugin());
    const GONE: u64 = 9;
    let asking = s.access.callers.enter(GONE, Caller::Tool(conv(A), None));
    let deciding = async {
        let taken = pump.next().await;
        // The call ends while the card shows, then the person presses the site's button.
        drop(asking);
        taken.answer(ConfirmAskAnswer {
            decision: ConfirmAskDecision::Confirmed,
            choice: Some("site".into()),
            options: None,
            reason: None,
            unattended: false,
        });
    };
    let (granted, ()) = tokio::join!(
        s.call(GONE, "browser.request_access", ask("t1", "control")),
        deciding
    );
    assert!(
        message(&granted).contains("ended before the person answered"),
        "{}",
        message(&granted)
    );
    assert_eq!(s.tabs().level_of(&conv(A), TabId(1)), None);
    assert_eq!(s.tabs().site_level(&conv(A), "a.test"), None);
    Ok(())
}

/// The person lowers a control share to read while the agent clicks: the click, which needs
/// control, is dropped as a revoked one is; a read call goes on.
#[tokio::test]
async fn lowering_a_share_to_read_drops_the_control_call_in_flight() -> Result<(), String> {
    let s = setup();
    let _callers = s.callers()?;
    *s.fake.hang_clicks.lock().unwrap_or_else(|p| p.into_inner()) = true;
    let share = |level| {
        s.tabs().share(
            TabId(1),
            &conv(A),
            level,
            "a.test",
            ShareDuration::UntilStopped,
        )
    };
    share(AccessLevel::Control).map_err(|e| e.to_string())?;
    let click = s.call(
        AGENT_A,
        "browser.click",
        json!({ "tab": "t1", "selector": "#go" }),
    );
    let lower = async {
        while s.fake.reached().is_empty() {
            tokio::task::yield_now().await;
        }
        share(AccessLevel::Read)
    };
    let guard = std::time::Duration::from_secs(20);
    let (clicked, lowered) = tokio::time::timeout(guard, async { tokio::join!(click, lower) })
        .await
        .map_err(|_| "the click went on after the share was lowered to read".to_owned())?;
    lowered.map_err(|e| e.to_string())?;
    assert!(
        message(&clicked).contains("became read only while the call ran"),
        "{}",
        message(&clicked)
    );
    assert_eq!(
        s.tabs().level_of(&conv(A), TabId(1)),
        Some(AccessLevel::Read)
    );
    Ok(())
}

#[tokio::test]
async fn revoking_a_share_drops_the_call_in_flight_and_tells_the_agent() -> Result<(), String> {
    let s = setup();
    let _callers = s.callers()?;
    *s.fake.hang_clicks.lock().unwrap_or_else(|p| p.into_inner()) = true;
    s.tabs()
        .share(
            TabId(1),
            &conv(A),
            AccessLevel::Control,
            "a.test",
            ShareDuration::UntilStopped,
        )
        .map_err(|e| e.to_string())?;
    let click = s.call(
        AGENT_A,
        "browser.click",
        json!({ "tab": "t1", "selector": "#go" }),
    );
    let revoke = async {
        // The click reached the page, then the person stops sharing.
        while s.fake.reached().is_empty() {
            tokio::task::yield_now().await;
        }
        s.call(VIEW, "browser.unshare", json!({ "tab": "t1" }))
            .await
    };
    let (clicked, stopped) = tokio::join!(click, revoke);
    stopped.map_err(show)?;
    assert!(
        message(&clicked).contains("was revoked while the call ran"),
        "{}",
        message(&clicked)
    );
    Ok(())
}
