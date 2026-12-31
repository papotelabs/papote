//! The graceful stop (wiki: Updates and distribution › Stopping the server), fired by a test
//! rather than a signal: a turn streaming over the socket is left interrupted, no connection
//! or turn starts after, and the next server over the same database resumes the turn.

use crate::common::*;
use papote_core::fakes::Script;
use papote_core::provider::ProviderEvent;
use papote_plugin_host::Catalog;
use papote_server::shutdown::{self, Outcome, StopReason, Trigger};
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn streams(op: &Value) -> bool {
    op["text"] == "Half an ans" || op["value"]["text"] == "Half an ans"
}

#[tokio::test]
async fn a_stop_mid_turn_leaves_it_resumable_and_takes_nothing_new() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");

    // First life: a turn streams when the stop is fired.
    let first = start_on(
        Arc::new(SqliteStore::open(&path).unwrap()),
        Catalog::default(),
    )
    .await;
    let mut a = Client::connect(first.port).await;
    a.hello().await;
    let conv = a.create().await;
    let topic = format!("conversation/{conv}");
    a.call("sub", json!({ "topic": topic })).await;
    first
        .provider
        .push(Script::Hang(vec![Ok(ProviderEvent::TextDelta(
            "Half an ans".into(),
        ))]));
    let sent = a
        .call(
            "conversation.send",
            json!({ "conversation": conv, "text": "Write it" }),
        )
        .await;
    let turn = sent["result"]["turn"].clone();
    let mut seq = 0;
    a.patches_until(&topic, &mut seq, streams).await;

    let trigger = Trigger::default();
    trigger.fire(StopReason::clean("test"));
    let reason = trigger.fired().await;
    let began = Instant::now();
    let outcome = shutdown::stop(&first.app, first.accept, &reason, shutdown::LIMIT).await;
    assert_eq!(outcome, Outcome::Clean { interrupted: 1 });
    assert_eq!(outcome.exit_code(&reason), 0);
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "{:?}",
        began.elapsed()
    );

    // The open connection saw the turn left for the person, and is refused a new one.
    a.patches_until(&topic, &mut seq, |op| sets_state(op, "interrupted"))
        .await;
    let refused = a
        .call(
            "conversation.send",
            json!({ "conversation": conv, "text": "Again" }),
        )
        .await;
    assert_eq!(refused["error"]["code"], -32002, "{refused}");
    // No new connection.
    assert!(open(first.port, None, ORIGIN, TOKEN).await.is_err());
    drop(a);

    // Second life over the same file: the turn waits on Resume, which finishes it.
    let second = start_on(
        Arc::new(SqliteStore::open(&path).unwrap()),
        Catalog::default(),
    )
    .await;
    let mut b = Client::connect(second.port).await;
    b.hello().await;
    let snap = b.resub(&topic).await;
    seq = snap["seq"].as_u64().unwrap();
    let s = &snap["snapshot"];
    assert_eq!(s["conversation"]["state"], "interrupted", "{s}");
    assert_eq!(
        s["turns"][turn.as_str().unwrap()]["interrupted"],
        true,
        "{s}"
    );
    let cards: Vec<&Value> = s["cards"].as_object().unwrap().values().collect();
    assert_eq!(cards.len(), 1, "{cards:?}");
    assert_eq!(cards[0]["kind"], "turn-failed");
    assert_eq!(cards[0]["data"]["reason"], "interrupted");
    assert!(
        !s.to_string().contains("Half an ans"),
        "no partial text: {s}"
    );

    // Resume by conversation, without the card's id.
    second.provider.push_text("Whole answer.");
    let resumed = b
        .call("conversation.resume", json!({ "conversation": conv }))
        .await;
    assert_eq!(resumed["result"], json!({}), "{resumed}");
    b.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;
    // Nothing is interrupted any more: refused (conflict).
    let again = b
        .call("conversation.resume", json!({ "conversation": conv }))
        .await;
    assert_eq!(again["error"]["code"], -32002, "{again}");
    second.accept.abort();
}
