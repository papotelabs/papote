//! `conversation.search` over the socket: conversations found by title and by message text,
//! in the workspace asked only, with their state, time and excerpt, and the refusals.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_core::fakes::ScriptedProvider;
use serde_json::{Value, json};

async fn search(c: &mut Client, workspace: &str, query: &str, limit: u32) -> Value {
    let params = json!({ "workspace": workspace, "query": query, "limit": limit });
    let answer = c.call("conversation.search", params).await;
    assert!(answer["error"].is_null(), "{query:?}: {answer}");
    answer["result"].clone()
}

fn titles(result: &Value) -> Vec<&str> {
    let hits = result["results"].as_array().unwrap();
    hits.iter().map(|h| h["title"].as_str().unwrap()).collect()
}

/// A conversation of `workspace` titled `title`, whose one turn said `said` and was answered
/// `answered`. Returns its id.
async fn conversation(
    c: &mut Client,
    provider: &ScriptedProvider,
    workspace: &str,
    title: &str,
    said: &str,
    answered: &str,
) -> String {
    let created = c
        .call("conversation.create", json!({ "workspace": workspace }))
        .await;
    let id = created["result"]["conversation"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let topic = format!("conversation/{id}");
    let mut seq = c.resub(&topic).await["seq"].as_u64().unwrap();
    provider.push_text(answered);
    c.call(
        "conversation.send",
        json!({ "conversation": id, "text": said }),
    )
    .await;
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;
    c.call("unsub", json!({ "topic": topic })).await;
    let renamed = c
        .call(
            "conversation.rename",
            json!({ "conversation": id, "title": title }),
        )
        .await;
    assert!(renamed["error"].is_null(), "{renamed}");
    id
}

#[tokio::test]
async fn conversations_are_found_by_title_and_by_what_was_said() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let other = c.call("workspace.create", json!({ "name": "Other" })).await;
    let other = other["result"]["workspace"]["slug"]
        .as_str()
        .unwrap_or_else(|| panic!("{other}"))
        .to_owned();

    let kitchen = conversation(
        &mut c,
        &provider,
        "default",
        "Kitchen notes",
        "Deploy 🚀 the Crème brûlée today",
        "The worktree is clean.",
    )
    .await;
    let preview = conversation(
        &mut c,
        &provider,
        "default",
        "Worktree preview",
        "wait for the first build",
        "Built.",
    )
    .await;
    conversation(
        &mut c,
        &provider,
        &other,
        "Worktree elsewhere",
        "crème in another workspace",
        "Noted.",
    )
    .await;

    // By the person's words, accents and case ignored; offsets in UTF-16 units.
    let result = search(&mut c, "default", "creme BRULEE", 20).await;
    assert_eq!(result["total"], 1, "{result}");
    let hit = &result["results"][0];
    assert_eq!(hit["id"], kitchen.as_str());
    assert_eq!(hit["title"], "Kitchen notes");
    assert_eq!(hit["state"], "your-turn");
    assert_eq!(
        hit["snippet"],
        json!({ "text": "Deploy 🚀 the Crème brûlée today", "start": 14, "end": 26 }),
        "{result}"
    );
    // The same time as the conversation list shows.
    let listed = c.call("sub", json!({ "topic": "workspace/default" })).await;
    let header = &listed["result"]["snapshot"]["conversations"][kitchen.as_str()];
    assert!(header["updatedAt"].is_i64(), "{listed}");
    assert_eq!(hit["lastActivity"], header["updatedAt"]);

    // By the agent's prose; the title match comes first and has no excerpt.
    let result = search(&mut c, "default", "worktree", 20).await;
    assert_eq!(titles(&result), ["Worktree preview", "Kitchen notes"]);
    assert_eq!(result["results"][0]["snippet"], Value::Null);
    assert_eq!(result["results"][0]["id"], preview.as_str());
    assert_eq!(
        result["results"][1]["snippet"],
        json!({ "text": "The worktree is clean.", "start": 4, "end": 12 })
    );
    // Only the workspace asked.
    let elsewhere = search(&mut c, &other, "worktree creme", 20).await;
    assert_eq!(elsewhere["total"], 0, "{elsewhere}");
    assert_eq!(
        titles(&search(&mut c, &other, "creme", 20).await),
        ["Worktree elsewhere"]
    );

    // The total is of every match; the limit cuts the hits alone. A short word read every
    // conversation: the total is complete.
    let cut = search(&mut c, "default", "t", 1).await;
    assert_eq!(
        (
            cut["results"].as_array().unwrap().len(),
            &cut["total"],
            &cut["partial"]
        ),
        (1, &json!(2), &json!(false))
    );

    // An ended conversation is still found; one being deleted is not, until restored.
    let ended = c
        .call(
            "conversation.setState",
            json!({ "conversation": preview, "state": "ended" }),
        )
        .await;
    assert!(ended["error"].is_null(), "{ended}");
    let result = search(&mut c, "default", "first build", 20).await;
    assert_eq!(result["results"][0]["state"], "ended", "{result}");
    c.call("conversation.delete", json!({ "conversation": preview }))
        .await;
    assert_eq!(
        search(&mut c, "default", "first build", 20).await["total"],
        0
    );
    c.call("conversation.restore", json!({ "conversation": preview }))
        .await;
    assert_eq!(
        search(&mut c, "default", "first build", 20).await["total"],
        1
    );
}

#[tokio::test]
async fn what_is_typed_is_plain_text_and_malformed_params_are_refused() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    conversation(&mut c, &provider, "default", "Budget", "the plan", "Fine.").await;

    // Nothing typed: no hit, no error. Operators, quotes and wildcards: plain text.
    for nothing in ["", "   ", "\n"] {
        let result = search(&mut c, "default", nothing, 20).await;
        assert_eq!(
            result,
            json!({ "results": [], "total": 0, "partial": false }),
            "{nothing:?}"
        );
    }
    let long = "budget ".repeat(2000);
    for typed in [
        "\"",
        "\"\"\"",
        "budget*",
        "bud*",
        "NOT budget",
        "budget OR nothing",
        "title:budget",
        "NEAR(budget plan)",
        "(",
        "^budget",
        "-budget",
        "%",
        "_",
        "'; DROP TABLE messages; --",
        "🚀",
        "a\u{0}b",
        "\u{202E}tegdub",
    ] {
        let result = search(&mut c, "default", typed, 20).await;
        assert_eq!(result["total"], 0, "{typed:?}: {result}");
    }
    assert_eq!(search(&mut c, "default", &long, 20).await["total"], 1);
    // A limit outside 1 to 100 is read as the nearest of them.
    for limit in [0, 1, 100, 4_000_000] {
        assert_eq!(
            titles(&search(&mut c, "default", "BUDGET", limit).await),
            ["Budget"]
        );
    }

    let unknown = c
        .call(
            "conversation.search",
            json!({ "workspace": "nowhere", "query": "budget", "limit": 20 }),
        )
        .await;
    assert_eq!(unknown["error"]["code"], -32001, "{unknown}");
    for params in [
        json!({ "workspace": "Not A Slug", "query": "budget", "limit": 20 }),
        json!({ "workspace": "default", "query": "budget" }),
        json!({ "workspace": "default", "limit": 20 }),
        json!({ "query": "budget", "limit": 20 }),
        json!({ "workspace": "default", "query": "budget", "limit": "20" }),
        json!({ "workspace": "default", "query": "budget", "limit": -1 }),
        json!({ "workspace": "default", "query": "budget", "limit": 2.5 }),
        json!({ "workspace": "default", "query": ["budget"], "limit": 20 }),
        json!({ "workspace": null, "query": "budget", "limit": 20 }),
        json!({ "workspace": "default", "query": "budget", "limit": 20, "offset": 5 }),
        Value::Null,
    ] {
        let refused = c.call("conversation.search", params.clone()).await;
        assert_eq!(refused["error"]["code"], -32602, "{params}: {refused}");
    }
}
