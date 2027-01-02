//! `papote.tag`, `papote.rename`, `papote.close` on the conversation; `papote.guide`; and
//! `papote.show_secret` up to the secret store.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::card::CardBody;
use crate::conversation::{Conversation, ConversationState, TurnStatus};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::WorkspaceSlug;
use crate::path;
use crate::plugin::added::PluginGrant;
use crate::plugin::manifest::parse;
use crate::plugin::names::PluginId;
use crate::plugin::secrets::SecretSource;
use crate::show_secret::{NOT_SET, UNKNOWN_REFERENCE};
use crate::store::Store;
use crate::time::Timestamp;
use crate::view::{PatchOp, PathSeg, Topic};
use async_trait::async_trait;
use serde_json::json;
use std::sync::Arc;

/// The headers published on `topic`, in order.
fn headers(w: &World, topic: &Topic, at: &[PathSeg]) -> Vec<Conversation> {
    w.sink
        .ops()
        .into_iter()
        .filter(|(t, _)| t == topic)
        .filter_map(|(_, op)| match op {
            PatchOp::Set { path, value } if path == at => serde_json::from_value(value).ok(),
            _ => None,
        })
        .collect()
}

#[test]
fn tag_and_rename_change_the_header_and_publish_it() {
    let w = world();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__tag",
        json!({ "add": ["Needs Review", "runner"] }),
    );
    w.provider.push_tool_call(
        "toolu_2",
        "papote__rename",
        json!({ "title": "Fix the runner restart" }),
    );
    w.provider
        .push_tool_call("toolu_3", "papote__tag", json!({ "remove": ["runner"] }));
    w.provider.push_tool_call(
        "toolu_4",
        "papote__rename",
        json!({ "title": "\"Quoted\"" }),
    );
    w.provider.push_text("Done.");
    w.send("Label this.");

    assert_eq!(
        result_of(&w, "toolu_1"),
        ("needs-review, runner".into(), false)
    );
    assert_eq!(
        result_of(&w, "toolu_2"),
        ("Title is now: Fix the runner restart.".into(), false)
    );
    assert_eq!(result_of(&w, "toolu_3"), ("needs-review".into(), false));
    assert!(result_of(&w, "toolu_4").1);
    let conv = w.conversation();
    assert_eq!(conv.tags, ["needs-review"]);
    assert_eq!(conv.title, "Fix the runner restart");
    assert_eq!(conv.state, ConversationState::YourTurn);

    // Each change is published on the conversation, the list and the workspace.
    let own_path = path!["conversation"];
    let own = headers(&w, &w.topic(), &own_path);
    assert!(own.iter().any(|c| c.tags == ["needs-review", "runner"]));
    let in_list = path!["conversations", w.conv.to_string()];
    let listed = headers(&w, &Topic::Conversations, &in_list);
    assert!(listed.iter().any(|c| c.title == "Fix the runner restart"));
    let ws = headers(&w, &Topic::Workspace(w.slug.clone()), &in_list);
    assert_eq!(
        ws.last().map(|c| c.tags.clone()),
        Some(vec!["needs-review".to_owned()])
    );
}

#[test]
fn an_agents_rename_loses_its_markdown_marks() {
    let w = world();
    w.provider.push_tool_call(
        "toolu_1",
        "papote__rename",
        json!({ "title": "**Git PRs, cleanup & status report**" }),
    );
    w.provider
        .push_tool_call("toolu_2", "papote__rename", json!({ "title": "****" }));
    w.provider.push_text("Done.");
    w.send("Label this.");

    let title = "Git PRs, cleanup & status report";
    assert_eq!(
        result_of(&w, "toolu_1"),
        (format!("Title is now: {title}."), false)
    );
    assert!(result_of(&w, "toolu_2").1, "marks alone are no title");
    assert_eq!(w.conversation().title, title);
}

#[test]
fn close_ends_the_conversation_when_the_turn_completes() {
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__close", json!({}));
    w.provider.push_text("All done, closing.");
    let run = w.send("Finish up.");

    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "The conversation will close when this turn ends.".into(),
            false
        )
    );
    // The last message still arrived, after the call.
    let last = w.messages().pop().unwrap();
    assert_eq!(
        last.blocks,
        vec![crate::message::Block::Text {
            text: "All done, closing.".into()
        }]
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.conversation().state, ConversationState::Ended);
    let sent = block_on(w.engine.send(&w.conv, "Wait, one more thing."));
    assert!(matches!(sent, Err(EngineError::Ended)), "{sent:?}");

    // A close call with parameters is refused and closes nothing.
    let w = world();
    w.provider
        .push_tool_call("toolu_1", "papote__close", json!({ "now": true }));
    w.provider.push_text("Hm.");
    w.send("Close.");
    assert!(result_of(&w, "toolu_1").1);
    assert_eq!(w.conversation().state, ConversationState::YourTurn);
}

#[test]
fn guide_reads_the_plugins_guide() {
    let w = world();
    w.plugins
        .set_guide("wiki", Some("# Wiki\nWrite pages with wiki_*."));
    w.plugins.set_guide("bare", None);
    for (i, plugin) in ["wiki", "bare", "nowhere"].iter().enumerate() {
        w.provider.push_tool_call(
            &format!("toolu_{i}"),
            "papote__guide",
            json!({ "plugin": plugin }),
        );
    }
    w.provider.push_text("Read.");
    w.send("Read the guides.");
    assert_eq!(
        result_of(&w, "toolu_0"),
        ("# Wiki\nWrite pages with wiki_*.".into(), false)
    );
    assert_eq!(
        result_of(&w, "toolu_1"),
        ("plugin has no guide".into(), true)
    );
    assert_eq!(result_of(&w, "toolu_2"), ("unknown plugin".into(), true));
    assert!(w.cards().is_empty());
}

/// `papote` answers Papote's guide to writing plugins, though no plugin of that id is added
/// (none can be: the id is reserved).
#[test]
fn guide_papote_reads_the_plugin_authoring_guide() {
    let w = world();
    w.provider
        .push_tool_call("toolu_0", "papote__guide", json!({ "plugin": " papote " }));
    w.provider.push_text("Read.");
    w.send("How do I write a plugin?");
    assert_eq!(
        result_of(&w, "toolu_0"),
        (crate::housekeeping::PLUGIN_AUTHORING.to_owned(), false)
    );
}

/// A store that holds one value, for one plugin's secret.
pub(super) struct OneSecret;

#[async_trait]
impl SecretSource for OneSecret {
    async fn read(
        &self,
        _workspace: &WorkspaceSlug,
        plugin: &PluginId,
        id: &str,
    ) -> Result<Option<String>, crate::plugin::secrets::SecretReadError> {
        Ok((plugin.as_str() == "github" && id == "token").then(|| "ghp_SECRETVALUE".into()))
    }
}

pub(super) fn github_added(w: &World, slug: &WorkspaceSlug) {
    let m = parse(
        &json!({ "id": "github", "name": "GitHub", "version": "1.0.0", "api": 1,
            "permissions": { "secrets": [
                { "id": "token", "label": "Token", "description": "To call the API." },
                { "id": "other", "label": "Other", "description": "Never set." } ] } })
        .to_string(),
    )
    .unwrap();
    block_on(
        w.store
            .set_added_plugins(slug, vec![PluginGrant::of(&m, Timestamp(0))]),
    )
    .unwrap();
}

#[test]
fn show_secret_shows_a_card_with_the_reference_only() {
    let w = world();
    github_added(&w, &w.slug);
    let engine = w.restarted().with_secret_source(Arc::new(OneSecret));
    let call = |id: &str, secret: &str| {
        w.provider.push_tool_call(
            id,
            "papote__show_secret",
            json!({ "label": "GitHub token", "secret": secret }),
        );
    };
    call("toolu_1", "secret:github/token");
    call("toolu_2", "secret:github/other");
    call("toolu_3", "secret:github/undeclared");
    call("toolu_4", "secret:gitlab/token");
    call("toolu_5", "secret:workspace/token");
    call("toolu_6", "ghp_pasted");
    w.provider.push_text("Shown.");
    let run = block_on(engine.send(&w.conv, "Show me the token.")).unwrap();
    block_on(engine.drive(&run)).unwrap();

    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Shown to the person. You do not have the value and cannot ask for it.".into(),
            false
        )
    );
    assert_eq!(result_of(&w, "toolu_2"), (NOT_SET.into(), true));
    for id in ["toolu_3", "toolu_4", "toolu_5"] {
        assert_eq!(result_of(&w, id), (UNKNOWN_REFERENCE.into(), true), "{id}");
    }
    assert_eq!(
        result_of(&w, "toolu_6"),
        ("not a store reference".into(), true)
    );
    let cards = w.cards();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].kind(), "secret");
    assert_eq!(cards[0].status, None);
    assert!(matches!(&cards[0].body, CardBody::Secret(d) if d.secret == "secret:github/token"));
    // The value is nowhere: not in the card, the messages, the model's requests, the patches.
    let everything = format!(
        "{} {} {:?} {:?}",
        serde_json::to_string(&cards).unwrap(),
        serde_json::to_string(&w.messages()).unwrap(),
        w.provider.requests(),
        w.sink.ops()
    );
    assert!(!everything.contains("SECRETVALUE"));
}

#[test]
fn without_a_secret_store_nothing_is_set() {
    let w = world();
    github_added(&w, &w.slug);
    w.provider.push_tool_call(
        "toolu_1",
        "papote__show_secret",
        json!({ "label": "GitHub token", "secret": "secret:github/token" }),
    );
    w.provider.push_text("No.");
    w.send("Show me the token.");
    assert_eq!(result_of(&w, "toolu_1"), (NOT_SET.into(), true));
    assert!(w.cards().is_empty());
}
