//! `conversation.promptText` over the socket: the exact system prompt a reply's call sent and
//! each file that went into it, read by the fingerprints its `promptSources` names; `null` for
//! a text not stored or not given to the conversation asked through; hostile params refused.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::{Client, sets_state, start_on};
use papote_core::ids::{ConversationId, MessageId};
use papote_core::prompt_sources::{PromptSources, RULES_FILE};
use papote_core::store::{ChangeSet, Store};
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::sync::Arc;

/// Runs one turn of conversation `id` to its end; returns its reply as the snapshot has it.
async fn reply_of_a_turn(c: &mut Client, id: &str) -> Value {
    let topic = format!("conversation/{id}");
    c.call("sub", json!({ "topic": topic })).await;
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": "Hello." }),
    )
    .await;
    let mut seq = 0;
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;
    let snapshot = c.resub(&topic).await["snapshot"].clone();
    let messages = snapshot["messages"].as_object().unwrap();
    let reply = messages.values().find(|m| m["role"] == "assistant");
    reply.unwrap_or_else(|| panic!("{snapshot}")).clone()
}

async fn prompt_text(c: &mut Client, conversation: &str, fingerprint: &Value) -> Value {
    let params = json!({ "conversation": conversation, "fingerprint": fingerprint });
    c.call("conversation.promptText", params).await
}

#[tokio::test]
async fn a_replys_prompt_and_files_are_read_by_their_fingerprints() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let server = start_on(store.clone(), papote_plugin_host::Catalog::default()).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let id = c.create().await;
    server.provider.push_text("Hi.");
    let reply = reply_of_a_turn(&mut c, &id).await;
    let record = &reply["promptSources"];
    let system = server.provider.requests().pop().unwrap().system;

    let whole = prompt_text(&mut c, &id, &record["fingerprint"]).await;
    assert_eq!(whole["result"], json!({ "text": system }), "{whole}");
    let sources = record["sources"].as_array().unwrap();
    assert!(sources.len() >= 2, "{record}");
    for source in sources {
        let read = prompt_text(&mut c, &id, &source["fingerprint"]).await;
        let text = read["result"]["text"].as_str();
        let text = text.unwrap_or_else(|| panic!("{source}: {read}"));
        assert!(!text.is_empty(), "{source}");
        if source["kind"] == "rules" {
            assert_eq!(text, RULES_FILE);
        }
    }

    // Another conversation, which no call was made in yet: the same fingerprints are not its.
    let other = c.create().await;
    let elsewhere = prompt_text(&mut c, &other, &record["fingerprint"]).await;
    assert_eq!(elsewhere["result"], json!({ "text": null }), "{elsewhere}");

    // A reply recorded before texts were kept: its record names a text that never was.
    let conv = ConversationId::parse(&id).unwrap();
    let mut older = store.messages(&conv).await.unwrap().pop().unwrap();
    older.id = MessageId::parse(&format!("m_{:026}", 1)).unwrap();
    let old = PromptSources::new("A prompt sent before texts were kept.", Vec::new());
    older.prompt_sources = Some(old.clone());
    let saved = ChangeSet {
        messages: vec![older],
        ..Default::default()
    };
    store.commit(saved).await.unwrap();
    let not_stored = prompt_text(&mut c, &id, &json!(old.fingerprint)).await;
    assert_eq!(
        not_stored["result"],
        json!({ "text": null }),
        "{not_stored}"
    );

    // Deleted: nothing of it is read any more.
    let deleted = c
        .call("conversation.delete", json!({ "conversation": id }))
        .await;
    assert!(deleted["result"].is_object(), "{deleted}");
    let gone = prompt_text(&mut c, &id, &record["fingerprint"]).await;
    assert_eq!(gone["error"]["code"], -32001, "{gone}");
}

#[tokio::test]
async fn hostile_params_are_refused() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let server = start_on(store, papote_plugin_host::Catalog::default()).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let id = c.create().await;
    let fingerprint = "ce013625030ba8dba906f756967f9e9ca394464a";

    let unnamed = prompt_text(&mut c, &id, &json!(fingerprint)).await;
    assert_eq!(unnamed["result"], json!({ "text": null }), "{unnamed}");
    let unknown = format!("c_{:026}", 999);
    let missing = prompt_text(&mut c, &unknown, &json!(fingerprint)).await;
    assert_eq!(missing["error"]["code"], -32001, "{missing}");
    assert_eq!(missing["error"]["data"]["reason"], "unknown-conversation");

    for bad in [
        json!(""),
        json!("ce013625030b"),
        json!(fingerprint.to_uppercase()),
        json!(format!("{fingerprint}0")),
        json!("' OR 1=1 --"),
        json!("%"),
        json!(7),
        json!(null),
        json!([fingerprint]),
    ] {
        let refused = prompt_text(&mut c, &id, &bad).await;
        assert_eq!(refused["error"]["code"], -32602, "{bad}: {refused}");
    }
    for params in [
        json!({ "conversation": id }),
        json!({ "fingerprint": fingerprint }),
        json!({ "conversation": "nope", "fingerprint": fingerprint }),
        json!({ "conversation": id, "fingerprint": fingerprint, "workspace": "default" }),
    ] {
        let refused = c.call("conversation.promptText", params.clone()).await;
        assert_eq!(refused["error"]["code"], -32602, "{params}: {refused}");
    }
}
