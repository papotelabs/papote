//! Settings › Agents: an agent's default per workspace, applied when a conversation starts and
//! never to one already started.

use super::world;
use crate::agent_default::AgentDefault;
use crate::choice::{ChoicePatch, Effort};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::WorkspaceSlug;
use crate::path;
use crate::view::{PatchOp, Topic};
use serde_json::json;

fn default(v: serde_json::Value) -> AgentDefault {
    serde_json::from_value(v).unwrap()
}

fn patch(v: serde_json::Value) -> ChoicePatch {
    serde_json::from_value(v).unwrap()
}

#[test]
fn without_defaults_each_agent_resolves_to_the_launch_default() {
    let w = world();
    let rows = block_on(w.engine.agent_defaults(&w.slug)).unwrap();
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "assistant",
            "papote.agent-writer",
            "papote.settings",
            "papote.workspace-configurator"
        ]
    );
    let row = &rows[0];
    assert_eq!(
        (row.name.as_str(), row.label.as_str()),
        ("assistant", "Assistant")
    );
    assert_eq!(row.default, None);
    assert_eq!(
        (
            row.resolved.provider.as_str(),
            row.resolved.model.as_str(),
            row.resolved.effort
        ),
        ("fake", "fake-model", None)
    );
    assert!(!row.default_unavailable);
}

#[test]
fn the_general_default_is_saved_published_and_fills_what_an_agent_default_leaves() {
    let w = world();
    let view = block_on(w.engine.set_general_agent_default(
        &w.slug,
        Some(default(
            json!({ "provider": "fake", "model": "fake-small", "effort": "high", "approvalMode": "ask-large" }),
        )),
    ))
    .unwrap();
    assert_eq!(view.default.model.as_deref(), Some("fake-small"));
    assert!(!view.unavailable);
    let published = w.sink.ops().into_iter().any(|(t, op)| {
        t == Topic::Workspace(w.slug.clone())
            && matches!(op, PatchOp::Set { ref path, .. } if *path == path!["generalAgentDefault"])
    });
    assert!(published, "the workspace's views see the change");
    let snapshot = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    assert!(snapshot.general_agent_default.is_some());

    // The row of the agent shows what a new conversation runs on now.
    let rows = block_on(w.engine.agent_defaults(&w.slug)).unwrap();
    assert_eq!(
        (rows[0].resolved.model.as_str(), rows[0].resolved.effort),
        ("fake-small", Some(Effort::High))
    );
    block_on(w.engine.set_agent_default(
        &w.slug,
        "assistant",
        Some(default(json!({ "effort": "low", "approvalMode": "never" }))),
    ))
    .unwrap();
    let c = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &ChoicePatch::default()),
    )
    .unwrap();
    assert_eq!(
        (c.model.as_str(), c.effort),
        ("fake-small", Some(Effort::Low))
    );
    assert_eq!(c.approval_mode, crate::choice::ApprovalMode::Never);

    // A default naming something not offered is refused; an empty one clears.
    let bad = block_on(
        w.engine
            .set_general_agent_default(&w.slug, Some(default(json!({ "provider": "gone" })))),
    );
    assert!(matches!(bad, Err(EngineError::Invalid(_))));
    block_on(w.engine.set_general_agent_default(&w.slug, None)).unwrap();
    assert_eq!(
        block_on(w.engine.general_agent_default(&w.slug)).unwrap(),
        Default::default()
    );
}

#[test]
fn a_default_is_saved_published_and_used_by_new_conversations_of_that_workspace() {
    let w = world();
    let d = default(json!({ "provider": "fake", "model": "fake-small", "effort": "max" }));
    let row = block_on(
        w.engine
            .set_agent_default(&w.slug, "assistant", Some(d.clone())),
    )
    .unwrap();
    assert_eq!(row.default.as_ref(), Some(&d));
    assert_eq!(
        (row.resolved.model.as_str(), row.resolved.effort),
        ("fake-small", Some(Effort::Max))
    );
    let published = w.sink.ops().into_iter().any(|(t, op)| {
        t == Topic::Workspace(w.slug.clone())
            && op == PatchOp::set(path!["agentDefaults", "assistant"], &d)
    });
    assert!(published, "the workspace's views see the change");
    let snapshot = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    assert_eq!(snapshot.agent_defaults.get("assistant"), Some(&Some(d)));

    let c = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &ChoicePatch::default()),
    )
    .unwrap();
    assert_eq!(
        (c.model.as_str(), c.effort),
        ("fake-small", Some(Effort::Max))
    );
}

#[test]
fn the_conversation_choice_beats_the_default_and_home_ignores_it() {
    let w = world();
    let d = default(json!({ "provider": "fake", "model": "fake-small", "effort": "low" }));
    block_on(w.engine.set_agent_default(&w.slug, "assistant", Some(d))).unwrap();
    let own = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &patch(json!({ "effort": "high" }))),
    )
    .unwrap();
    assert_eq!(
        (own.model.as_str(), own.effort),
        ("fake-small", Some(Effort::High))
    );
    let home = block_on(w.engine.create_conversation(None, &ChoicePatch::default())).unwrap();
    assert_eq!(
        (home.model.as_str(), home.effort),
        ("fake-model", None),
        "outside a workspace: the launch default"
    );
}

#[test]
fn a_later_change_of_the_default_leaves_existing_conversations_alone() {
    let w = world();
    let before = w.conversation();
    let d = default(json!({ "provider": "fake", "model": "fake-small" }));
    block_on(w.engine.set_agent_default(&w.slug, "assistant", Some(d))).unwrap();
    assert_eq!(w.conversation(), before);
    block_on(w.engine.set_agent_default(&w.slug, "assistant", None)).unwrap();
    assert_eq!(w.conversation(), before);
}

#[test]
fn clearing_removes_it_and_publishes_null() {
    let w = world();
    let d = default(json!({ "effort": "medium" }));
    block_on(w.engine.set_agent_default(&w.slug, "assistant", Some(d))).unwrap();
    let row = block_on(w.engine.set_agent_default(
        &w.slug,
        "assistant",
        Some(AgentDefault::default()),
    ))
    .unwrap();
    assert_eq!(row.default, None, "an empty default clears");
    assert_eq!(row.resolved.effort, None);
    let last = w.sink.ops().pop().unwrap();
    assert_eq!(
        last,
        (
            Topic::Workspace(w.slug.clone()),
            PatchOp::set(path!["agentDefaults", "assistant"], &None::<AgentDefault>)
        )
    );
    assert!(
        block_on(w.engine.workspace_snapshot(&w.slug))
            .unwrap()
            .agent_defaults
            .is_empty()
    );
}

#[test]
fn unknown_values_are_refused_and_nothing_is_written() {
    let w = world();
    let commits = w.store.commits();
    for (agent, bad) in [
        ("assistant", json!({ "provider": "openai" })),
        ("assistant", json!({ "provider": "fake", "model": "gpt-9" })),
        ("assistant", json!({ "model": "fake-small" })),
        ("git.engineer", json!({ "effort": "low" })),
    ] {
        let err = block_on(
            w.engine
                .set_agent_default(&w.slug, agent, Some(default(bad))),
        )
        .unwrap_err();
        assert!(matches!(err, EngineError::Invalid(_)), "{err}");
    }
    let err = block_on(w.engine.set_agent_default(&w.slug, "git.engineer", None)).unwrap_err();
    assert!(matches!(err, EngineError::Invalid(m) if m.contains("assistant")));
    let other = WorkspaceSlug::parse("nope").unwrap();
    let err = block_on(w.engine.agent_defaults(&other)).unwrap_err();
    assert!(matches!(err, EngineError::NotFound { .. }));
    assert_eq!(w.store.commits(), commits);
}

#[test]
fn a_default_gone_stale_is_shown_and_skipped() {
    let w = world();
    // Saved while another provider was configured, now gone.
    let gone = default(json!({ "provider": "openai", "model": "gpt-9" }));
    block_on(crate::store::Store::set_agent_default(
        w.store.as_ref(),
        &w.slug,
        "assistant",
        Some(gone),
    ))
    .unwrap();
    let row = &block_on(w.engine.agent_defaults(&w.slug)).unwrap()[0];
    assert!(row.default_unavailable);
    assert_eq!(row.resolved.model, "fake-model");
    let c = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &ChoicePatch::default()),
    )
    .unwrap();
    assert_eq!(c.model, "fake-model");
}
