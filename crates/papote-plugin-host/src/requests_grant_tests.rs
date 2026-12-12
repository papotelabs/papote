//! `grant.ask`: the plugin's lists answer first, only an agent's tool call is asked, the call's
//! clock stops while the person decides.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::catalog::Catalog;
use crate::host::{Host, Timeouts};
use papote_core::fakes::RecordingSink;
use papote_core::ids::ConversationId;
use papote_core::permission_items::Item;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::grant_desk::GrantDesk;
use papote_core::time::Timestamp;
use serde_json::json;
use std::time::Duration;

const SERVING: u64 = 7;

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn conversation() -> ConversationId {
    ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap()
}

struct Setup {
    host: Host,
    access: GrantAccess,
    desk: Arc<GrantDesk>,
    _dir: tempfile::TempDir,
}

/// A host with the plugin `boxed` added to `dev`, granted `network:https://ghcr.io` and blocked
/// from `network:https://evil.example`.
fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("plugins/boxed");
    std::fs::create_dir_all(&folder).unwrap();
    let manifest = json!({ "id": "boxed", "name": "Boxed", "version": "1.0.0", "api": 1 });
    std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.path().join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let host = Host::with_timeouts(
        catalog,
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
        Timeouts::default(),
    );
    let mut grant = PluginGrant::of(&host.found().valid[0], Timestamp(0));
    grant.grant_item(Item::parse("network:https://ghcr.io").unwrap());
    grant.block_item(Item::parse("network:https://evil.example").unwrap());
    host.set_added(&ws(), vec![grant]);
    let desk = Arc::new(GrantDesk::default());
    host.set_grant_desk(desk.clone());
    let access = GrantAccess {
        inner: Arc::downgrade(&host.inner),
        callers: Callers::default(),
        ws: ws(),
        plugin: PluginId::parse("boxed").unwrap(),
    };
    Setup {
        host,
        access,
        desk,
        _dir: dir,
    }
}

fn ask(item: &str, serving: Option<u64>) -> Value {
    json!({ "serving": serving, "params": { "item": item } })
}

async fn answered(access: &GrantAccess, item: &str, serving: Option<u64>) -> GrantAskAnswer {
    let value = answer(access.clone(), ask(item, serving)).await.unwrap();
    serde_json::from_value(value).unwrap()
}

#[tokio::test]
async fn what_the_lists_cover_is_answered_without_asking() {
    let s = setup();
    assert_eq!(
        answered(&s.access, "network:https://ghcr.io", Some(SERVING)).await,
        GrantAskAnswer::Granted
    );
    let refused = answered(&s.access, "network:https://evil.example", Some(SERVING)).await;
    assert!(
        matches!(&refused, GrantAskAnswer::Refused { message } if message.contains("blocked by the person"))
    );
    drop(s.host);
}

#[tokio::test]
async fn only_an_agents_tool_call_is_asked() {
    let s = setup();
    // No message served (a timer).
    assert_eq!(
        answered(&s.access, "network:https://quay.io", None).await,
        GrantAskAnswer::Unavailable
    );
    // The person's own click.
    let _person = s.access.callers.enter(SERVING, Caller::Person);
    assert_eq!(
        answered(&s.access, "network:https://quay.io", Some(SERVING)).await,
        GrantAskAnswer::Unavailable
    );
}

#[tokio::test]
async fn a_tool_call_without_a_pump_is_unavailable() {
    let s = setup();
    let _call = s
        .access
        .callers
        .enter(SERVING, Caller::Tool(conversation(), None));
    assert_eq!(
        answered(&s.access, "network:https://quay.io", Some(SERVING)).await,
        GrantAskAnswer::Unavailable
    );
}

#[tokio::test]
async fn an_agents_call_waits_for_the_answer_and_its_clock_stops() {
    let s = setup();
    let _call = s
        .access
        .callers
        .enter(SERVING, Caller::Tool(conversation(), None));
    let plugin = PluginId::parse("boxed").unwrap();
    let pump = s.desk.pump(&conversation(), &plugin);
    let callers = s.access.callers.clone();
    let asking = tokio::spawn({
        let access = s.access.clone();
        async move { answered(&access, "network:https://quay.io", Some(SERVING)).await }
    });
    let question = pump.next().await;
    assert_eq!(question.ask.act.to_string(), "network:https://quay.io");
    assert!(callers.is_held(SERVING), "the call's timeout is paused");
    assert!(!asking.is_finished());
    question.answer(papote_core::plugin::grant_desk::GrantAnswer::Refused(
        "no".into(),
    ));
    assert_eq!(
        asking.await.unwrap(),
        GrantAskAnswer::Refused {
            message: "no".into()
        }
    );
    assert!(!callers.is_held(SERVING), "and runs again");
}

#[tokio::test]
async fn a_malformed_question_is_invalid_params() {
    let s = setup();
    let bad = answer(s.access.clone(), json!({ "params": { "item": "bogus" } })).await;
    assert!(matches!(bad, Err((INVALID_PARAMS, _))));
    let extra = answer(
        s.access.clone(),
        json!({ "params": { "item": "program:git", "plugin": "other" } }),
    )
    .await;
    assert!(matches!(extra, Err((INVALID_PARAMS, _))));
    let glob = answer(s.access.clone(), ask("network:*", Some(SERVING))).await;
    assert!(
        matches!(glob, Err((INVALID_PARAMS, _))),
        "an act is a value"
    );
}

#[tokio::test]
async fn a_call_times_out_only_while_it_is_not_held() {
    use crate::client::answered_within;
    let callers = Callers::default();
    let (tx, mut rx) = tokio::sync::oneshot::channel::<u8>();
    let held = callers.hold(3);
    let waiting = {
        let callers = callers.clone();
        tokio::spawn(async move {
            let got = answered_within(&callers, 3, Duration::from_millis(400), &mut rx).await;
            (got, rx)
        })
    };
    // Twice its timeout while held: no timeout.
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(!waiting.is_finished());
    // Released: the 400 ms run from here.
    drop(held);
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(!waiting.is_finished());
    tokio::time::sleep(Duration::from_millis(500)).await;
    let (got, _rx) = waiting.await.unwrap();
    assert!(got.is_none(), "timed out");
    drop(tx);
}

#[tokio::test]
async fn an_answer_that_comes_while_held_is_taken() {
    use crate::client::answered_within;
    let callers = Callers::default();
    let (tx, mut rx) = tokio::sync::oneshot::channel::<u8>();
    let _held = callers.hold(3);
    let waiting = {
        let callers = callers.clone();
        tokio::spawn(async move {
            answered_within(&callers, 3, Duration::from_millis(100), &mut rx).await
        })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    tx.send(9).unwrap();
    assert_eq!(waiting.await.unwrap().unwrap().unwrap(), 9);
}
