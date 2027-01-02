//! `workspace.create`, `.rename` and `.delete` over the fakes, and the `workspaces` topic.

use super::{World, world};
use crate::agent_default::AgentDefault;
use crate::conversation::{ConversationState, SettingsPatch};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::WorkspaceSlug;
use crate::not_found::NotFoundReason;
use crate::plugin::added::PluginGrant;
use crate::plugin::manifest::BackendKind;
use crate::plugin::names::PluginId;
use crate::plugin::permissions::Permissions;
use crate::store::Store;
use crate::time::Timestamp;
use crate::view::{PatchOp, Topic};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn slug(s: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(s).unwrap()
}

/// The values set on `topic` at `path`, in order.
fn sets(w: &World, topic: &Topic, path: &[&str]) -> Vec<Value> {
    w.sink
        .ops()
        .into_iter()
        .filter(|(t, _)| t == topic)
        .filter_map(|(_, op)| match op {
            PatchOp::Set { path: p, value } if json!(p) == json!(path) => Some(value),
            _ => None,
        })
        .collect()
}

fn grant(id: &str) -> PluginGrant {
    PluginGrant {
        plugin: PluginId::parse(id).unwrap(),
        version: "1.0.0".into(),
        permissions: Permissions::default(),
        program_paths: BTreeMap::new(),
        program_checks: Vec::new(),
        backend: BackendKind::Wasm,
        component_sha256: Some("00".into()),
        pins_updates: true,
        added_at: Timestamp(0),
        allowed_tools: Default::default(),
        items: Default::default(),
        power: false,
        place: None,
    }
}

#[test]
fn create_derives_the_slug_from_the_name_and_saves_nothing_else() {
    let w = world();
    let ws = block_on(w.engine.create_workspace("  Café Crème ", None)).unwrap();
    assert_eq!(ws.slug.as_str(), "cafe-creme");
    assert_eq!(ws.name, "Café Crème");
    assert_eq!(ws.folder, None);
    assert_eq!(
        block_on(w.store.workspace(&ws.slug)).unwrap(),
        Some(ws.clone())
    );
    assert!(
        block_on(w.store.added_plugins(&ws.slug))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn create_numbers_a_slug_already_taken() {
    let w = world();
    let a = block_on(w.engine.create_workspace("Dev", None)).unwrap();
    let b = block_on(w.engine.create_workspace("dev!", None)).unwrap();
    assert_eq!(a.slug.as_str(), "dev-2", "the world already has `dev`");
    assert_eq!(b.slug.as_str(), "dev-3");
    assert_eq!(
        block_on(w.store.workspace(&slug("dev")))
            .unwrap()
            .unwrap()
            .name,
        "Dev"
    );
}

#[test]
fn create_refuses_an_empty_name_and_writes_nothing() {
    let w = world();
    for name in ["", "   ", "\t\n"] {
        let err = block_on(w.engine.create_workspace(name, None)).unwrap_err();
        assert!(matches!(err, EngineError::Invalid(_)), "{name:?}: {err:?}");
    }
    assert_eq!(block_on(w.store.workspaces()).unwrap().len(), 1);
}

#[test]
fn create_records_the_folder_and_tells_the_host() {
    let w = world();
    let ws = block_on(w.engine.create_workspace("Site", Some("/srv/site".into()))).unwrap();
    assert_eq!(ws.folder.as_deref(), Some("/srv/site"));
    assert_eq!(
        w.plugins.folders().last(),
        Some(&(ws.slug.clone(), Some(PathBuf::from("/srv/site"))))
    );
}

#[test]
fn create_publishes_the_workspace_on_the_list_and_its_own_topic() {
    let w = world();
    let ws = block_on(w.engine.create_workspace("Site", None)).unwrap();
    assert_eq!(
        sets(&w, &Topic::Workspaces, &["workspaces", "site"]),
        vec![entry(&ws)]
    );
    let own = Topic::Workspace(ws.slug.clone());
    assert_eq!(sets(&w, &own, &["workspace", "name"]), vec![json!("Site")]);
    assert_eq!(sets(&w, &own, &["workspace", "folder"]), vec![Value::Null]);
}

#[test]
fn rename_changes_the_name_only_and_publishes_it() {
    let w = world();
    let ws = block_on(w.engine.rename_workspace(&w.slug, " Development ")).unwrap();
    assert_eq!(ws.slug, w.slug);
    assert_eq!(ws.name, "Development");
    assert_eq!(
        block_on(w.store.workspace(&w.slug)).unwrap(),
        Some(ws.clone())
    );
    let own = Topic::Workspace(w.slug.clone());
    assert_eq!(
        sets(&w, &own, &["workspace", "name"]),
        vec![json!("Development")]
    );
    assert_eq!(
        sets(&w, &Topic::Workspaces, &["workspaces", "dev"]),
        vec![entry(&ws)]
    );
}

#[test]
fn rename_refuses_an_empty_name_or_an_unknown_workspace() {
    let w = world();
    let err = block_on(w.engine.rename_workspace(&w.slug, "  ")).unwrap_err();
    assert!(matches!(err, EngineError::Invalid(_)), "{err:?}");
    let err = block_on(w.engine.rename_workspace(&slug("nope"), "X")).unwrap_err();
    assert!(matches!(
        err,
        EngineError::NotFound {
            reason: NotFoundReason::UnknownWorkspace,
            ..
        }
    ));
}

#[test]
fn settings_set_publishes_the_record_on_the_list_too() {
    let w = world();
    let patch = SettingsPatch {
        max_steps_per_turn: Some(7),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &patch)).unwrap();
    let listed = sets(&w, &Topic::Workspaces, &["workspaces", "dev"]);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["settings"]["maxStepsPerTurn"], json!(7));
}

#[test]
fn delete_moves_the_conversations_out_and_removes_what_is_kept_for_it() {
    let w = world();
    block_on(w.store.set_added_plugins(&w.slug, vec![grant("demo")])).unwrap();
    block_on(
        w.store
            .set_agent_default(&w.slug, "assistant", Some(AgentDefault::default())),
    )
    .unwrap();
    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();

    assert_eq!(block_on(w.store.workspace(&w.slug)).unwrap(), None);
    assert!(block_on(w.store.added_plugins(&w.slug)).unwrap().is_empty());
    assert!(
        block_on(w.store.agent_defaults(&w.slug))
            .unwrap()
            .is_empty()
    );
    let conv = w.conversation();
    assert_eq!(conv.workspace, None, "kept, outside any workspace");
    assert_eq!(conv.state, ConversationState::YourTurn);
    assert!(w.plugins.added(&w.slug).is_empty(), "its plugins stop");
    assert_eq!(w.plugins.folders().last(), Some(&(w.slug.clone(), None)));
}

#[test]
fn delete_takes_the_moved_conversations_out_of_their_working_folder() {
    use crate::conversation::WorkingFolder;
    use crate::store::ChangeSet;
    let w = world();
    let mut conv = w.conversation();
    conv.working_folder = Some(Box::new(WorkingFolder {
        plugin: "git".into(),
        path: ".worktrees/header".into(),
        label: "header".into(),
        details: None,
    }));
    let set = ChangeSet {
        conversations: vec![conv],
        ..Default::default()
    };
    block_on(w.store.commit(set)).unwrap();
    w.engine
        .folders_known
        .lock()
        .unwrap()
        .insert(w.conv.clone(), None);

    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();

    let saved = w.conversation();
    assert_eq!(saved.workspace, None);
    assert!(saved.working_folder.is_none(), "saved without the folder");
    assert!(!w.engine.folder_known(&w.conv), "its folder is forgotten");
    let id = w.conv.to_string();
    let listed = sets(&w, &Topic::Conversations, &["conversations", &id]);
    assert_eq!(listed.last().unwrap()["workingFolder"], Value::Null);
}

#[test]
fn delete_publishes_the_moves_and_the_workspace_gone() {
    let w = world();
    block_on(
        w.store
            .set_agent_default(&w.slug, "assistant", Some(AgentDefault::default())),
    )
    .unwrap();
    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();
    let id = w.conv.to_string();
    let listed = sets(&w, &Topic::Conversations, &["conversations", &id]);
    assert_eq!(listed.last().unwrap()["workspace"], Value::Null);
    let own = Topic::Workspace(w.slug.clone());
    let in_own = sets(&w, &own, &["conversations", &id]);
    assert_eq!(
        in_own.last(),
        Some(&Value::Null),
        "after its creation's set"
    );
    assert_eq!(
        sets(&w, &own, &["agentDefaults", "assistant"]),
        vec![Value::Null]
    );
    assert_eq!(
        sets(&w, &Topic::Workspaces, &["workspaces", "dev"]),
        vec![Value::Null]
    );
}

#[test]
fn delete_is_refused_while_a_turn_runs_and_changes_nothing() {
    let w = world();
    w.provider.push_text("Hello.");
    block_on(w.engine.send(&w.conv, "Hi")).unwrap();
    assert_eq!(w.conversation().state, ConversationState::Working);
    let err = block_on(w.engine.delete_workspace(&w.slug, false)).unwrap_err();
    assert_eq!(
        err,
        EngineError::WorkspaceRunning {
            workspace: w.slug.clone(),
            conversations: vec![w.conv.clone()],
        }
    );
    assert!(block_on(w.store.workspace(&w.slug)).unwrap().is_some());
    assert_eq!(w.conversation().workspace, Some(w.slug.clone()));
}

#[test]
fn delete_of_an_unknown_workspace_is_not_found() {
    let w = world();
    let err = block_on(w.engine.delete_workspace(&slug("nope"), false)).unwrap_err();
    assert!(matches!(
        err,
        EngineError::NotFound {
            reason: NotFoundReason::UnknownWorkspace,
            ..
        }
    ));
}

#[test]
fn a_slug_freed_by_a_deletion_can_be_taken_again() {
    let w = world();
    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();
    let ws = block_on(w.engine.create_workspace("Dev", None)).unwrap();
    assert_eq!(ws.slug, w.slug);
    assert!(block_on(w.store.conversations(&w.slug)).unwrap().is_empty());
}

#[test]
fn the_snapshot_lists_every_workspace_by_slug() {
    let w = world();
    block_on(w.engine.create_workspace("Site", None)).unwrap();
    let snap = block_on(w.engine.workspaces_snapshot()).unwrap();
    let slugs: Vec<_> = snap.workspaces.keys().map(|s| s.to_string()).collect();
    assert_eq!(slugs, ["dev", "site"]);
}

/// `app` requires `git`; `git` declares a logo. Both are found, `ghost` is not.
fn found_for_entries(w: &World) {
    use crate::plugin::added::Found;
    use crate::plugin::manifest::parse;
    let m = |id: &str, extra: Value| {
        let mut v = json!({ "id": id, "name": id.to_uppercase(), "version": "1.0.0", "api": 1 });
        if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
            v.extend(extra.clone());
        }
        parse(&v.to_string()).unwrap()
    };
    w.plugins.set_found(Found {
        valid: vec![
            m("app", json!({ "requires": { "git": "^1.0.0" } })),
            m("git", json!({ "logo": "assets/git.svg" })),
        ],
        refused: BTreeMap::new(),
    });
}

#[test]
fn the_entry_lists_the_plugins_added_with_their_names_and_logos() {
    let w = world();
    found_for_entries(&w);
    block_on(
        w.store
            .set_added_plugins(&w.slug, vec![grant("git"), grant("ghost")]),
    )
    .unwrap();
    let snap = block_on(w.engine.workspaces_snapshot()).unwrap();
    let plugins = &snap.workspaces[&w.slug].as_ref().unwrap().plugins;
    let seen: Vec<_> = plugins
        .iter()
        .map(|p| (p.id.as_str(), p.name.as_str(), p.logo.as_deref()))
        .collect();
    assert_eq!(
        seen,
        [
            ("git", "GIT", Some("assets/git.svg")),
            ("ghost", "ghost", None)
        ]
    );
}

#[test]
fn adding_and_removing_a_plugin_sets_the_entry_again() {
    let w = world();
    found_for_entries(&w);
    let gateway = w.engine.plugin_gateway();
    let plan = block_on(gateway.add_plan(&w.slug, "app")).unwrap();
    block_on(gateway.add(&w.slug, "app", &plan)).unwrap();
    let ids_of = |entry: &Value| -> Vec<String> {
        entry["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let sets = sets(&w, &Topic::Workspaces, &["workspaces", "dev"]);
    assert_eq!(ids_of(sets.last().unwrap()), ["git", "app"]);
    assert_eq!(
        sets.last().unwrap()["slug"],
        "dev",
        "the record is flattened"
    );

    block_on(gateway.remove(&w.slug, "app")).unwrap();
    let sets = self::sets(&w, &Topic::Workspaces, &["workspaces", "dev"]);
    assert_eq!(ids_of(sets.last().unwrap()), ["git"]);
}

/// What `workspaces` holds for a workspace with no plugin added: its record and no plugins.
fn entry(ws: &crate::conversation::Workspace) -> Value {
    let mut v = json!(ws);
    v["plugins"] = json!([]);
    v
}
