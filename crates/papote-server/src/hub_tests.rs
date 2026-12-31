//! The hub's topics: buffering during a load, a first `sub` mid-stream, events and the bell.

use super::*;
use crate::outbox::Outbox;
use papote_core::path;
use serde_json::json;

fn topic() -> Topic {
    Topic::parse("workspace/dev").unwrap()
}

#[test]
fn patches_during_a_load_are_applied_to_the_snapshot() {
    let hub = Hub::default();
    assert!(matches!(hub.prepare(&topic()), Prepared::Load));
    hub.publish(&topic(), vec![PatchOp::set(path!["a"], &1)]);
    hub.loaded(&topic(), Some(json!({ "a": 0, "b": 2 })));
    let (tx, mut rx) = Outbox::new(64);
    assert!(hub.attach(&topic(), 1, &tx, |seq, v| format!("{seq} {v}")));
    assert_eq!(rx.try_recv().unwrap(), r#"0 {"a":1,"b":2}"#);

    hub.publish(&topic(), vec![PatchOp::set(path!["b"], &3)]);
    let patch: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(patch["method"], "patch");
    assert_eq!(patch["params"]["seq"], 1);
    assert_eq!(patch["params"]["topic"], "workspace/dev");
    assert!(matches!(hub.prepare(&topic()), Prepared::Ready));
}

#[test]
fn a_first_sub_mid_stream_gets_the_streamed_text_and_the_next_appends_apply() {
    let conv = Topic::parse("conversation/c_01J00000000000000000000000").unwrap();
    let hub = Hub::default();
    assert!(matches!(hub.prepare(&conv), Prepared::Load));
    // Published while the store was read: already in the engine's copy.
    let text = path!["messages", "m_1", "blocks", 0usize, "text"];
    hub.publish(
        &conv,
        vec![PatchOp::Append {
            path: text.clone(),
            text: "an ".into(),
        }],
    );
    let saved = json!({ "messages": { "m_1": { "status": "streaming", "blocks": [] } } });
    let streaming =
        json!({ "status": "streaming", "blocks": [{ "type": "text", "text": "Half an " }] });
    hub.loaded_with(
        &conv,
        Some(saved),
        vec![(path!["messages", "m_1"], streaming)],
    );
    let (tx, mut rx) = Outbox::new(64);
    assert!(hub.attach(&conv, 1, &tx, |_, v| v.to_string()));
    let snapshot: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(snapshot["messages"]["m_1"]["blocks"][0]["text"], "Half an ");

    hub.publish(
        &conv,
        vec![PatchOp::Append {
            path: text,
            text: "answer".into(),
        }],
    );
    assert!(rx.try_recv().is_ok());
    assert!(
        matches!(hub.prepare(&conv), Prepared::Ready),
        "the view still applies"
    );
    let (tx2, mut rx2) = Outbox::new(64);
    hub.attach(&conv, 2, &tx2, |_, v| v.to_string());
    let view: Value = serde_json::from_str(&rx2.try_recv().unwrap()).unwrap();
    assert_eq!(
        view["messages"]["m_1"]["blocks"][0]["text"],
        "Half an answer"
    );
}

#[test]
fn appends_a_later_set_replaces_are_skipped_when_a_snapshot_loads() {
    let hub = Hub::default();
    assert!(matches!(hub.prepare(&topic()), Prepared::Load));
    // The store was read before the text streamed: an append to it fails, but the set
    // that saves the message whole comes after it.
    let text = path!["messages", "m_1", "blocks", 0usize, "text"];
    hub.publish(
        &topic(),
        vec![PatchOp::Append {
            path: text,
            text: "lo".into(),
        }],
    );
    let whole = json!({ "blocks": [{ "text": "Hello" }] });
    hub.publish(
        &topic(),
        vec![PatchOp::set(path!["messages", "m_1"], &whole)],
    );
    let saved = json!({ "messages": { "m_1": { "blocks": [] } } });
    hub.loaded(&topic(), Some(saved));
    let (tx, mut rx) = Outbox::new(64);
    assert!(hub.attach(&topic(), 1, &tx, |_, v| v.to_string()));
    let view: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(view["messages"]["m_1"]["blocks"][0]["text"], "Hello");
}

#[test]
fn plugin_events_reach_the_watchers_of_the_workspace_only() {
    let plugins = Topic::parse("workspace/dev/plugins").unwrap();
    let hub = Hub::default();
    assert!(matches!(hub.prepare(&plugins), Prepared::Load));
    hub.loaded(&plugins, Some(json!({ "plugins": {} })));
    let (watcher, mut seen) = Outbox::new(64);
    hub.attach(&plugins, 1, &watcher, |_, _| String::new());
    seen.try_recv().unwrap();
    let (other, mut unseen) = Outbox::new(64);
    assert!(matches!(hub.prepare(&topic()), Prepared::Load));
    hub.loaded(&topic(), Some(json!({})));
    hub.attach(&topic(), 2, &other, |_, _| String::new());
    unseen.try_recv().unwrap();

    let event = PluginEvent::from_plugin(
        &papote_core::ids::WorkspaceSlug::parse("dev").unwrap(),
        &papote_core::plugin::names::PluginId::parse("demo").unwrap(),
        json!({ "name": "rolled", "data": [1] }),
    )
    .unwrap();
    hub.plugin_event(event);
    let note: Value = serde_json::from_str(&seen.try_recv().unwrap()).unwrap();
    assert_eq!(
        note,
        json!({ "jsonrpc": "2.0", "method": "plugin.event", "params": {
            "workspace": "dev", "plugin": "demo", "name": "rolled", "data": [1] } })
    );
    assert!(unseen.try_recv().is_err());
    // Not a patch: the next patch still has seq 1.
    hub.publish(&plugins, vec![PatchOp::set(path!["plugins", "x"], &1)]);
    let patch: Value = serde_json::from_str(&seen.try_recv().unwrap()).unwrap();
    assert_eq!(patch["params"]["seq"], 1);
}

#[test]
fn links_changed_reaches_the_watchers_of_the_plugins_as_link_changed() {
    let plugins = Topic::parse("workspace/dev/plugins").unwrap();
    let hub = Hub::default();
    assert!(matches!(hub.prepare(&plugins), Prepared::Load));
    hub.loaded(&plugins, Some(json!({ "plugins": {} })));
    let (watcher, mut seen) = Outbox::new(64);
    hub.attach(&plugins, 1, &watcher, |_, _| String::new());
    seen.try_recv().unwrap();
    hub.links_changed(LinksChanged {
        workspace: papote_core::ids::WorkspaceSlug::parse("dev").unwrap(),
        plugin: papote_core::plugin::names::PluginId::parse("files").unwrap(),
        schemes: Some(vec!["file".into()]),
        links: None,
    });
    let note: Value = serde_json::from_str(&seen.try_recv().unwrap()).unwrap();
    assert_eq!(
        note,
        json!({ "jsonrpc": "2.0", "method": "link.changed", "params": {
            "workspace": "dev", "plugin": "files", "schemes": ["file"] } })
    );
}

#[test]
fn a_notice_reaches_the_watchers_of_the_workspace_and_is_no_patch() {
    let hub = Hub::default();
    assert!(matches!(hub.prepare(&topic()), Prepared::Load));
    hub.loaded(&topic(), Some(json!({})));
    let (watcher, mut seen) = Outbox::new(64);
    hub.attach(&topic(), 1, &watcher, |_, _| String::new());
    seen.try_recv().unwrap();
    hub.notice(Notice {
        workspace: papote_core::ids::WorkspaceSlug::parse("dev").unwrap(),
        title: "Git could not connect to https://h.org".into(),
        body: None,
        refused: None,
        secret_store_locked: false,
        program_missing: None,
    });
    let note: Value = serde_json::from_str(&seen.try_recv().unwrap()).unwrap();
    assert_eq!(
        note,
        json!({ "jsonrpc": "2.0", "method": "notice", "params": {
            "workspace": "dev", "title": "Git could not connect to https://h.org" } })
    );
    // Another workspace's notice does not reach it.
    hub.notice(Notice {
        workspace: papote_core::ids::WorkspaceSlug::parse("other").unwrap(),
        title: "x".into(),
        body: None,
        refused: None,
        secret_store_locked: false,
        program_missing: None,
    });
    assert!(seen.try_recv().is_err());
}

#[test]
fn the_bell_reaches_every_joined_connection_until_it_closes() {
    let hub = Hub::default();
    let (a, mut seen_a) = Outbox::new(64);
    let (b, mut seen_b) = Outbox::new(64);
    hub.join(1, &a);
    hub.join(2, &b);
    let (_, mut never) = Outbox::new(64);
    let read = NotificationsRead {
        ids: Vec::new(),
        unread: 3,
        needs_you: 1,
    };
    hub.notifications_read(read.clone());
    for seen in [&mut seen_a, &mut seen_b] {
        let note: Value = serde_json::from_str(&seen.try_recv().unwrap()).unwrap();
        assert_eq!(
            note,
            json!({ "jsonrpc": "2.0", "method": "notifications.read",
                "params": { "ids": [], "unread": 3, "needsYou": 1 } })
        );
    }
    assert!(never.try_recv().is_err());
    hub.detach_all(1);
    hub.notifications_read(read);
    assert!(seen_a.try_recv().is_err());
    assert!(seen_b.try_recv().is_ok());
}

#[test]
fn unwatched_topics_are_forgotten() {
    let hub = Hub::default();
    hub.publish(&topic(), vec![PatchOp::set(path!["a"], &1)]);
    assert!(matches!(hub.prepare(&topic()), Prepared::Load));
    hub.loaded(&topic(), Some(json!({})));
    let (tx, _rx) = Outbox::new(64);
    hub.attach(&topic(), 7, &tx, |_, _| String::new());
    hub.detach_all(7);
    assert!(matches!(hub.prepare(&topic()), Prepared::Load));
    hub.loaded(&topic(), None);
    assert!(!hub.attach(&topic(), 7, &tx, |_, _| String::new()));
}

#[tokio::test]
async fn a_second_sub_while_loading_waits_for_the_first_load() {
    let hub = Hub::default();
    assert!(matches!(hub.prepare(&topic()), Prepared::Load));
    let Prepared::Wait(mut done) = hub.prepare(&topic()) else {
        panic!("a second sub must wait rather than load again");
    };
    hub.loaded(&topic(), Some(json!({ "a": 1 })));
    assert!(done.changed().await.is_err(), "the load's end wakes it");
    assert!(matches!(hub.prepare(&topic()), Prepared::Ready));
}

#[tokio::test]
async fn a_failed_load_lets_the_waiting_sub_load_again() {
    let hub = Hub::default();
    assert!(matches!(hub.prepare(&topic()), Prepared::Load));
    let Prepared::Wait(mut done) = hub.prepare(&topic()) else {
        panic!("a second sub must wait");
    };
    hub.loaded(&topic(), None);
    assert!(done.changed().await.is_err());
    assert!(matches!(hub.prepare(&topic()), Prepared::Load));
}

#[test]
fn a_sub_after_the_last_unsub_loads_again_rather_than_fails() {
    let hub = Hub::default();
    let (tx, mut rx) = Outbox::new(64);
    assert!(matches!(
        hub.sub_step(&topic(), 1, &tx, |_, _| String::new()),
        SubStep::Load
    ));
    hub.loaded(&topic(), Some(json!({ "a": 1 })));
    assert!(matches!(
        hub.sub_step(&topic(), 1, &tx, |seq, v| format!("{seq} {v}")),
        SubStep::Attached
    ));
    assert_eq!(rx.try_recv().unwrap(), r#"0 {"a":1}"#);
    // The last watcher leaves: the value is forgotten, and the next `sub` loads it again
    // (with `prepare` then `attach`, it could be told Ready, then find nothing to attach to).
    hub.detach(&topic(), 1);
    let (other, _seen) = Outbox::new(64);
    assert!(matches!(
        hub.sub_step(&topic(), 2, &other, |_, _| String::new()),
        SubStep::Load
    ));
}

#[test]
fn a_patch_that_does_not_apply_reaches_the_subscribers_after_a_gap() {
    let hub = Hub::default();
    assert!(matches!(hub.prepare(&topic()), Prepared::Load));
    hub.loaded(&topic(), Some(json!({ "a": 1 })));
    let (tx, mut rx) = Outbox::new(64);
    assert!(hub.attach(&topic(), 1, &tx, |_, _| String::new()));
    rx.try_recv().unwrap();
    let missing = PatchOp::Append {
        path: path!["nowhere", "text"],
        text: "x".into(),
    };
    hub.publish(&topic(), vec![missing]);
    let patch: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(patch["params"]["seq"], 2, "seq 1 is skipped: {patch}");
    assert!(matches!(hub.prepare(&topic()), Prepared::Load));
}

#[test]
fn a_load_outrun_by_more_patches_than_kept_is_not_kept() {
    let hub = Hub::default();
    assert!(matches!(hub.prepare(&topic()), Prepared::Load));
    for i in 0..=MAX_BUFFERED {
        hub.publish(&topic(), vec![PatchOp::set(path!["a"], &i)]);
    }
    hub.loaded(&topic(), Some(json!({ "a": 0 })));
    assert!(
        matches!(hub.prepare(&topic()), Prepared::Load),
        "the stale snapshot is loaded again"
    );
    // The next load, not outrun, is kept.
    hub.publish(&topic(), vec![PatchOp::set(path!["a"], &7)]);
    hub.loaded(&topic(), Some(json!({ "a": 0 })));
    let (tx, mut rx) = Outbox::new(64);
    assert!(hub.attach(&topic(), 1, &tx, |_, v| v.to_string()));
    assert_eq!(rx.try_recv().unwrap(), r#"{"a":7}"#);
}

fn conversation() -> Topic {
    Topic::parse("conversation/c_01J00000000000000000000000").unwrap()
}

#[test]
fn gone_sends_the_subscribers_an_empty_patch_after_a_skipped_seq_and_drops_the_view() {
    let conv = conversation();
    let hub = Hub::default();
    let (tx, mut rx) = Outbox::new(64);
    assert!(matches!(
        hub.sub_step(&conv, 1, &tx, |_, _| String::new()),
        SubStep::Load
    ));
    hub.loaded(&conv, Some(json!({ "a": 1 })));
    assert!(matches!(
        hub.sub_step(&conv, 1, &tx, |_, _| String::new()),
        SubStep::Attached
    ));
    rx.try_recv().unwrap();

    hub.gone(&conv);
    let patch: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(patch["method"], "patch");
    assert_eq!(patch["params"]["topic"], conv.to_string());
    assert_eq!(patch["params"]["seq"], 2, "seq 1 is skipped: {patch}");
    assert_eq!(patch["params"]["ops"], json!([]));
    assert!(rx.try_recv().is_err(), "one notice only");

    // The cached view is gone: the next sub loads from the store.
    let (other, mut seen) = Outbox::new(64);
    assert!(matches!(
        hub.sub_step(&conv, 2, &other, |_, _| String::new()),
        SubStep::Load
    ));
    assert!(seen.try_recv().is_err(), "the old view is not served");
    // The subscriber is kept: it hears of the next patches once the topic loads again.
    hub.loaded(&conv, None);
    assert!(rx.try_recv().is_err());
}

#[test]
fn gone_with_nobody_subscribed_removes_the_topic_state() {
    let conv = conversation();
    let hub = Hub::default();
    assert!(matches!(hub.prepare(&conv), Prepared::Load));
    hub.loaded(&conv, Some(json!({ "a": 1 })));
    assert!(matches!(hub.prepare(&conv), Prepared::Ready));

    hub.gone(&conv);
    assert!(hub.lock().get(&conv).is_none(), "nothing is kept");
    assert!(matches!(hub.prepare(&conv), Prepared::Load));
}

#[test]
fn gone_on_an_unknown_topic_does_nothing() {
    let hub = Hub::default();
    hub.gone(&conversation());
    assert!(hub.lock().is_empty());
}

#[test]
fn a_snapshot_loaded_while_gone_is_not_kept() {
    let conv = conversation();
    let hub = Hub::default();
    assert!(matches!(hub.prepare(&conv), Prepared::Load));
    hub.publish(&conv, vec![PatchOp::set(path!["a"], &1)]);
    hub.gone(&conv);
    // The read began before the delete: what it found is stale.
    hub.loaded(&conv, Some(json!({ "a": 0 })));
    assert!(
        matches!(hub.prepare(&conv), Prepared::Load),
        "the stale snapshot is loaded again"
    );
    hub.loaded(&conv, Some(json!({ "a": 5 })));
    let (tx, mut rx) = Outbox::new(64);
    assert!(hub.attach(&conv, 1, &tx, |_, v| v.to_string()));
    assert_eq!(rx.try_recv().unwrap(), r#"{"a":5}"#);
}

#[test]
fn a_later_set_supersedes_every_buffered_patch_under_it() {
    let conv = Topic::parse("conversation/c_01J00000000000000000000000").unwrap();
    let hub = Hub::default();
    assert!(matches!(hub.prepare(&conv), Prepared::Load));
    let text = path!["messages", "m_1", "text"];
    for _ in 0..MAX_BUFFERED - 2 {
        let append = PatchOp::Append {
            path: text.clone(),
            text: "x".into(),
        };
        hub.publish(&conv, vec![append]);
    }
    hub.publish(
        &conv,
        vec![PatchOp::set(
            path!["messages", "m_1"],
            &json!({ "text": "whole" }),
        )],
    );
    hub.publish(&conv, vec![PatchOp::set(path!["other"], &1)]);
    // The store already holds the whole message: the appends before it would double it.
    let saved = json!({ "messages": { "m_1": { "text": "whole" } } });
    hub.loaded(&conv, Some(saved));
    let (tx, mut rx) = Outbox::new(64);
    assert!(hub.attach(&conv, 1, &tx, |_, v| v.to_string()));
    let view: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(view["messages"]["m_1"]["text"], "whole");
    assert_eq!(view["other"], 1);
}
