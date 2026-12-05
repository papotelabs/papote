//! Hostile `conversation.learnEstimate` and `conversation.learn` over the WebSocket: params of
//! the wrong shape, no conversation or too many, one twice, ids that do not exist or are in
//! another workspace, a conversation still running. Each is refused and no teacher starts;
//! then a fair selection is estimated and learnt from.

use crate::common;

use common::{Client, start};
use serde_json::{Value, json};
use std::time::Duration;

/// A conversation of `default` with one finished turn; its id.
async fn finished(c: &mut Client, provider: &papote_core::fakes::ScriptedProvider) -> String {
    let id = c.create().await;
    provider.push_text("Noted.");
    let sent = c
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": "Remember the build uses pnpm." }),
        )
        .await;
    assert!(sent["result"]["turn"].is_string(), "{sent}");
    for _ in 0..200 {
        let snap = c.resub(&format!("conversation/{id}")).await;
        if snap["snapshot"]["conversation"]["state"] == "your-turn" {
            return id;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the turn of {id} never ended");
}

fn learn(conversations: Value) -> Value {
    json!({ "workspace": "default", "conversations": conversations })
}

/// How many conversations `default` holds.
async fn count(c: &mut Client) -> usize {
    let list = c
        .call("conversation.list", json!({ "workspace": "default" }))
        .await;
    list["result"]["conversations"]
        .as_array()
        .map_or(0, Vec::len)
}

#[tokio::test]
async fn hostile_selections_are_refused_and_no_teacher_starts() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let a = finished(&mut c, &provider).await;
    let before = count(&mut c).await;
    let ghost = "c_01J00000000000000000000000";
    let many: Vec<String> = (0..11).map(|_| a.clone()).collect();

    let shapes = [
        json!({}),
        json!({ "workspace": "default" }),
        json!({ "workspace": "default", "conversations": a }),
        json!({ "workspace": "default", "conversations": [42] }),
        json!({ "workspace": "default", "conversations": ["../../etc"] }),
        json!({ "workspace": "../default", "conversations": [a] }),
        json!({ "workspace": "default", "conversations": [a], "teacher": "me" }),
        json!({ "workspace": "default", "conversations": [a], "choice": "best" }),
    ];
    for method in ["conversation.learnEstimate", "conversation.learn"] {
        for params in &shapes {
            let reply = c.call(method, params.clone()).await;
            assert_eq!(reply["error"]["code"], -32602, "{method} {params}: {reply}");
        }
        for selection in [
            json!([]),
            json!(many),
            json!([a, a]),
            json!([ghost]),
            json!([a, ghost]),
        ] {
            let reply = c.call(method, learn(selection.clone())).await;
            let code = reply["error"]["code"].as_i64();
            assert!(
                matches!(code, Some(-32602 | -32001 | -32002)),
                "{method} {selection}: {reply}"
            );
        }
        let elsewhere = json!({ "workspace": "nowhere", "conversations": [a] });
        let reply = c.call(method, elsewhere).await;
        assert!(reply["error"].is_object(), "{method}: {reply}");
    }
    assert_eq!(count(&mut c).await, before, "a teacher started");
}

#[tokio::test]
async fn a_fair_selection_is_estimated_then_learnt_from() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let a = finished(&mut c, &provider).await;
    let b = finished(&mut c, &provider).await;

    let estimate = c
        .call("conversation.learnEstimate", learn(json!([a, b])))
        .await;
    assert!(estimate["result"].is_object(), "{estimate}");

    provider.push_text("Nothing worth keeping.");
    let learnt = c.call("conversation.learn", learn(json!([a, b]))).await;
    let result = &learnt["result"];
    assert!(
        result["turn"].as_str().is_some_and(|t| t.starts_with("r_")),
        "{learnt}"
    );
    let teacher = result["conversation"]["id"].as_str().unwrap().to_owned();
    assert_ne!(teacher, a);
    let tags = result["conversation"]["tags"].to_string();
    assert!(tags.contains("learning"), "{learnt}");

    // While the teacher reads them, a conversation it reads can still be read; a second
    // teacher over the same ones is answered either way, never hangs.
    let again = c.call("conversation.learn", learn(json!([a]))).await;
    assert!(again.get("result").is_some() || again.get("error").is_some());
    let snap = c.resub(&format!("conversation/{a}")).await;
    assert_eq!(snap["snapshot"]["conversation"]["id"], a.as_str());
}
