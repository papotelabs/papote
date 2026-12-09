//! The auto title over the socket: its two settings in `general.get` / `general.set` (a patch,
//! announced by `general.changed`), and a first message's title replaced live by a model's
//! while its turn runs beside.

use crate::common;

use common::*;
use serde_json::{Value, json};

#[tokio::test]
async fn the_auto_title_settings_are_patched_checked_and_announced() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let fast = json!({ "kind": "tier", "tier": "fast" });
    // `Stores::sqlite` starts with the auto title off; the binary's default is on.
    let got = c.call("general.get", json!({})).await;
    assert_eq!(got["result"]["autoTitle"], false, "{got}");
    assert_eq!(got["result"]["autoTitleModel"], fast, "{got}");

    // A patch names what it changes: the rest stays.
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().display().to_string();
    let set = c
        .call("general.set", json!({ "newWorkspacesFolder": path }))
        .await;
    assert_eq!(set["result"]["autoTitle"], false, "{set}");
    c.notification("general.changed").await;
    let on = c.call("general.set", json!({ "autoTitle": true })).await;
    assert_eq!(on["result"]["autoTitle"], true, "{on}");
    assert_eq!(on["result"]["newWorkspacesFolder"], path, "{on}");
    let changed = c.notification("general.changed").await;
    assert_eq!(changed["params"], on["result"]);

    // An exact model must be one a provider offers now; a tier always passes.
    let exact = json!({ "kind": "exact", "provider": "fake", "model": "fake-small" });
    let set = c
        .call("general.set", json!({ "autoTitleModel": exact }))
        .await;
    assert_eq!(set["result"]["autoTitleModel"], exact, "{set}");
    assert_eq!(set["result"]["autoTitle"], true, "{set}");
    for bad in [
        json!({ "autoTitleModel": { "kind": "exact", "provider": "fake", "model": "gone" } }),
        json!({ "autoTitleModel": { "kind": "exact", "provider": "openai", "model": "gpt" } }),
        json!({ "autoTitleModel": { "kind": "tier", "tier": "fastest" } }),
        json!({ "autoTitleModel": "fast" }),
        json!({ "autoTitle": "yes" }),
        json!({ "autotitle": true }),
    ] {
        let r = c.call("general.set", bad.clone()).await;
        assert_eq!(r["error"]["code"], -32602, "{bad}: {r}");
    }
    let got = c.call("general.get", json!({})).await;
    assert_eq!(got["result"], set["result"], "a refusal saves nothing");
    let best = json!({ "kind": "tier", "tier": "best" });
    let set = c
        .call("general.set", json!({ "autoTitleModel": best }))
        .await;
    assert_eq!(set["result"]["autoTitleModel"], best, "{set}");

    // `null` puts a default back: on, by the fast tier.
    let reset = c
        .call(
            "general.set",
            json!({ "autoTitle": null, "autoTitleModel": null }),
        )
        .await;
    assert_eq!(reset["result"]["autoTitle"], true, "{reset}");
    assert_eq!(reset["result"]["autoTitleModel"], fast, "{reset}");
    assert_eq!(reset["result"]["newWorkspacesFolder"], path, "{reset}");
}

#[tokio::test]
async fn a_first_messages_title_is_replaced_live_by_the_models() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let on = c.call("general.set", json!({ "autoTitle": true })).await;
    assert_eq!(on["result"]["autoTitle"], true, "{on}");

    let id = c.create().await;
    let topic = format!("conversation/{id}");
    let sub = c.call("sub", json!({ "topic": topic })).await;
    let mut seq = sub["result"]["seq"].as_u64().unwrap();
    // The title's call and the turn's start together: whichever asks first, the answer is the
    // same line, a title and a reply at once.
    provider.push_text("Fix the runner restart");
    provider.push_text("Fix the runner restart");
    let first = "How do I fix the runner's restart on Windows?\nIt hangs after a stop.";
    let sent = c
        .call(
            "conversation.send",
            json!({ "conversation": id, "text": first }),
        )
        .await;
    assert!(sent["result"]["turn"].is_string(), "{sent}");

    // The header ends on the person's turn with the model's title, whether the title came
    // while the turn ran or after it.
    let titled_and_over = |op: &Value| {
        op["path"] == json!(["conversation"])
            && op["value"]["state"] == "your-turn"
            && op["value"]["title"] == "Fix the runner restart"
    };
    let patches = c.patches_until(&topic, &mut seq, titled_and_over).await;
    // It started as the message's first line.
    let titles: Vec<&Value> = patches
        .iter()
        .flat_map(|p| p["ops"].as_array().unwrap())
        .filter(|op| op["path"] == json!(["conversation"]))
        .map(|op| &op["value"]["title"])
        .collect();
    assert_eq!(
        titles[0], "How do I fix the runner's restart on Windows?",
        "{titles:?}"
    );

    // Two calls: the turn's, and the title's, with no tools and a line of output.
    let requests = provider.requests();
    assert_eq!(requests.len(), 2);
    let title_calls: Vec<_> = requests.iter().filter(|r| r.tools.is_empty()).collect();
    assert_eq!(title_calls.len(), 1);
    assert!(title_calls[0].system.contains("title"));
    assert_eq!(title_calls[0].max_tokens, 256);

    // The lists carry it too.
    let listed = c.call("sub", json!({ "topic": "conversations" })).await;
    assert_eq!(
        listed["result"]["snapshot"]["conversations"][&id]["title"], "Fix the runner restart",
        "{listed}"
    );
}
