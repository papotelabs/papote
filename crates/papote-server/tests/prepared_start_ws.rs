//! `prepared.start` sends what the person saw (`at`, `expect`, `changed`), Test start renders a
//! draft, `prepared.check` checks one, and a conversation started from a preset keeps its title.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;
use crate::prepared_run_ws::{UNSET, add_own, run, setup};

use common::*;
use serde_json::{Value, json};

/// The workspace's conversations; one removed is `null` on the topic until it is resubscribed
/// fresh, so it is left out.
async fn conversations(c: &mut Client) -> serde_json::Map<String, Value> {
    let mut all = c.resub("workspace/default").await["snapshot"]["conversations"]
        .as_object()
        .unwrap()
        .clone();
    all.retain(|_, v| !v.is_null());
    all
}

fn with(mut p: Value, extra: Value) -> Value {
    p.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    p
}

#[tokio::test]
async fn a_render_answers_its_instant_and_a_later_one_at_it_gives_the_same_text() {
    let (mut c, _, _plugins, _work) = setup().await;
    let id = add_own(
        &mut c,
        json!({ "places": ["new-menu"], "title": "Day", "syntax": "jinja",
                "prompt": "{{ papote.date }} {{ papote.time }}" }),
    )
    .await;
    let at = "2020-01-02T03:04:05Z";
    let r = c
        .call("prepared.render", run(&id, "new-menu", json!({ "at": at })))
        .await;
    let local = at
        .parse::<jiff::Timestamp>()
        .unwrap()
        .to_zoned(jiff::tz::TimeZone::system());
    assert_eq!(
        r["result"]["text"],
        local.strftime("%Y-%m-%d %H:%M").to_string(),
        "{r}"
    );
    assert_eq!(r["result"]["at"], at);
    let now = c
        .call("prepared.render", run(&id, "new-menu", json!({})))
        .await;
    let again = c
        .call(
            "prepared.render",
            run(&id, "new-menu", json!({ "at": now["result"]["at"] })),
        )
        .await;
    assert_eq!(again["result"]["text"], now["result"]["text"]);
    let bad = c
        .call(
            "prepared.render",
            run(&id, "new-menu", json!({ "at": "yesterday" })),
        )
        .await;
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
}

#[tokio::test]
async fn a_start_sends_only_the_text_seen_and_keeps_the_presets_title() {
    let (mut c, provider, _plugins, _work) = setup().await;
    let params = run(
        "asker.ticket",
        "new-menu",
        json!({ "inputs": { "ticket": "PAP-482" } }),
    );
    let before = conversations(&mut c).await.len();
    let changed = c
        .call(
            "prepared.start",
            with(params.clone(), json!({ "expect": "Review PAP-1" })),
        )
        .await;
    assert_eq!(
        changed["result"],
        json!({ "status": "changed" }),
        "{changed}"
    );
    assert_eq!(
        conversations(&mut c).await.len(),
        before,
        "nothing was created"
    );

    provider.push_text("Done.");
    let started = c
        .call(
            "prepared.start",
            with(params, json!({ "expect": "Review PAP-482" })),
        )
        .await;
    assert_eq!(started["result"]["status"], "started", "{started}");
    let conv = started["result"]["conversation"].as_str().unwrap();
    c.wait_until_let_go(conv).await;
    let made = &conversations(&mut c).await[conv];
    assert_eq!(made["presetTitle"], "Ticket", "{made}");
    assert!(
        !made.to_string().contains("input.ticket"),
        "a title, never the template"
    );
}

#[tokio::test]
async fn a_start_whose_message_cannot_be_sent_leaves_no_conversation() {
    let (mut c, _, _plugins, _work) = setup().await;
    let id = add_own(
        &mut c,
        json!({ "places": ["new-menu"], "title": "Blank", "syntax": "jinja",
                "prompt": "{{ input.t }}", "inputs": [{ "name": "t", "type": "text" }] }),
    )
    .await;
    let before = conversations(&mut c).await.len();
    let r = c
        .call(
            "prepared.start",
            run(&id, "new-menu", json!({ "inputs": { "t": "   " } })),
        )
        .await;
    assert!(
        r.get("error").is_some(),
        "an empty message is not sent: {r}"
    );
    assert_eq!(conversations(&mut c).await.len(), before, "{r}");
}

#[tokio::test]
async fn test_start_renders_a_draft_with_real_values_and_stores_nothing() {
    let (mut c, _, _plugins, _work) = setup().await;
    let draft = json!({ "title": "New", "syntax": "jinja",
                        "prompt": format!("{{{{ env.PATH | length > 0 }}}} {{{{ env.{UNSET} }}}} {{{{ input.n }}}}"),
                        "inputs": [{ "name": "n", "type": "text", "default": "x" }] });
    let p = json!({ "workspace": "default", "place": "new-menu", "draft": draft,
                    "env": { UNSET: "once" } });
    let r = c.call("prepared.render", p.clone()).await;
    assert_eq!(r["result"]["text"], "True once x", "{r}");
    let listed = c
        .call("prepared.list", json!({ "workspace": "default" }))
        .await;
    assert_eq!(
        listed["result"]["presets"].as_array().unwrap().len(),
        2,
        "the plugin's two, none added"
    );
    let refused = c.call("prepared.start", p).await;
    assert_eq!(refused["error"]["code"], -32602, "{refused}");

    let plugin = json!({ "workspace": "default", "place": "start", "preset": "asker.plan",
                         "draft": { "prompt": "{{ env.PATH }}", "syntax": "jinja" } });
    let r = c.call("prepared.render", plugin).await;
    assert_eq!(r["result"]["status"], "failed", "{r}");
    assert!(
        r["result"]["message"]
            .as_str()
            .unwrap()
            .contains("of plugin asker uses env.PATH: only your own"),
        "{r}"
    );
    let none = c
        .call(
            "prepared.render",
            json!({ "workspace": "default", "place": "start" }),
        )
        .await;
    assert_eq!(none["error"]["code"], -32602, "{none}");
}

#[tokio::test]
async fn the_check_says_what_a_draft_uses_or_its_line() {
    let (mut c, _, _plugins, _work) = setup().await;
    let check = |draft: Value, preset: Option<&str>| {
        let mut p = json!({ "workspace": "default", "draft": draft });
        if let Some(id) = preset {
            p["preset"] = json!(id);
        }
        p
    };
    let ok = c
        .call(
            "prepared.check",
            check(
                json!({ "places": ["new-menu", "conversation/message"], "syntax": "jinja",
                        "prompt": "{{ env.HOME }} {{ fact.message }} {{ input.t }}",
                        "inputs": [{ "name": "t", "type": "text", "required": true }] }),
                None,
            ),
        )
        .await;
    assert_eq!(
        ok["result"],
        json!({ "status": "valid",
                "uses": { "env": ["HOME"], "papote": [], "fact": ["message"], "input": ["t"] },
                "needsDialog": true,
                "needs": [{ "place": "new-menu", "facts": ["message"] }] }),
        "{ok}"
    );
    let broken = c
        .call(
            "prepared.check",
            check(
                json!({ "syntax": "jinja", "prompt": "a\n{% if true %}" }),
                None,
            ),
        )
        .await;
    assert_eq!(broken["result"]["status"], "failed", "{broken}");
    assert_eq!(broken["result"]["line"], 2, "{broken}");
    let env = c
        .call(
            "prepared.check",
            check(
                json!({ "syntax": "jinja", "prompt": "{{ env.HOME }}" }),
                Some("asker.plan"),
            ),
        )
        .await;
    assert!(
        env["result"]["message"]
            .as_str()
            .unwrap()
            .contains("only your own prepared conversations"),
        "{env}"
    );
    let unknown = c
        .call(
            "prepared.check",
            check(json!({ "prompt": "x" }), Some("asker.nope")),
        )
        .await;
    assert_eq!(unknown["error"]["code"], -32602, "{unknown}");
}

#[tokio::test]
async fn a_conversation_opened_unsent_from_a_preset_keeps_its_title() {
    let (mut c, _, _plugins, _work) = setup().await;
    let made = c
        .call(
            "conversation.create",
            json!({ "workspace": "default", "preset": "asker.plan" }),
        )
        .await;
    assert_eq!(
        made["result"]["conversation"]["presetTitle"], "Plan a feature",
        "{made}"
    );
    let plain = c
        .call("conversation.create", json!({ "workspace": "default" }))
        .await;
    assert!(
        plain["result"]["conversation"].get("presetTitle").is_none(),
        "{plain}"
    );
    let homeless = c
        .call("conversation.create", json!({ "preset": "asker.plan" }))
        .await;
    assert_eq!(homeless["error"]["code"], -32602, "{homeless}");
    let unknown = c
        .call(
            "conversation.create",
            json!({ "workspace": "default", "preset": "own.9" }),
        )
        .await;
    assert_eq!(unknown["error"]["code"], -32602, "{unknown}");
}
