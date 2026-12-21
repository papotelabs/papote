//! The engine reading approval levels: a custom level's rules and size conditions, each
//! workspace's own levels and Always deny list, the template, an id nothing has any more, and
//! the locked rows. The four built-in levels keep the behaviour the other gate tests pin down.

use super::command::{Cmd, cmd_world};
use super::confirm_notify::result_of;
use crate::approval_levels::{LevelScope, LevelStore, MemoryLevels};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::fakes::block_on;
use crate::permission_items::{
    ApprovalLevel, Item, Preset, Rule, SizeCondition, State, locked_rules,
};
use crate::plugin::added::Found;
use crate::plugin::manifest::parse;
use serde_json::json;
use std::sync::Arc;

fn rule(item: &str, size: SizeCondition, state: State) -> Rule {
    Rule {
        item: Item::parse(item).unwrap(),
        size,
        state,
        once_a_turn: false,
    }
}

/// A level `tight`: cargo goes, any other large program is refused, a plugin tool of `demo` is
/// refused, the rest goes ahead.
fn tight() -> ApprovalLevel {
    ApprovalLevel {
        id: "tight".into(),
        name: "Tight".into(),
        description: "For tests.".into(),
        rules: vec![
            rule("program:cargo", SizeCondition::Any, State::Allow),
            rule("program:*", SizeCondition::Large, State::Deny),
            rule("tool:demo.*", SizeCondition::Any, State::Deny),
        ],
        everything_else: State::Allow,
    }
}

fn on_level(c: &mut Cmd, store: &Arc<MemoryLevels>, id: &str) {
    // The engine of `cmd_world`, which serves the command tools, with the store.
    let placeholder = c.w.restarted();
    let engine = std::mem::replace(&mut c.w.engine, placeholder);
    c.w.engine = engine.with_levels(store.clone());
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new(id).unwrap()),
        ..Default::default()
    };
    block_on(c.w.engine.choose(&c.w.conv, &patch)).unwrap();
}

#[test]
fn a_custom_levels_rules_judge_the_programs_and_tools_an_agent_uses() {
    let mut c = cmd_world();
    let store = Arc::new(MemoryLevels::default());
    block_on(store.save_level(&c.w.scope(), &tight())).unwrap();
    on_level(&mut c, &store, "tight");
    c.on_path(&["cargo", "docker"]);

    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.call("t2", json!({ "argv": ["docker", "ps"] }));
    c.w.provider.push_text("Done.");
    c.w.send("Run both.");
    let refused = result_of(&c.w, "t2");
    assert!(refused.1, "{refused:?}");
    assert!(refused.0.contains("approval level"), "{refused:?}");
    assert!(refused.0.contains("program:docker"), "{refused:?}");
    assert!(!result_of(&c.w, "t1").1, "cargo goes");
    assert!(c.cards_of("confirmation").is_empty(), "nothing asked");
}

#[test]
fn a_denied_plugin_tool_is_refused_before_it_runs() {
    let w = super::world();
    let m = parse(
        &json!({ "id": "demo", "name": "Demo", "version": "1.0.0", "api": 1, "tools": ["fetch"] })
            .to_string(),
    )
    .unwrap();
    w.plugins.set_found(Found {
        valid: vec![m],
        refused: Default::default(),
    });
    let store = Arc::new(MemoryLevels::default());
    block_on(store.save_level(&w.scope(), &tight())).unwrap();
    let mut w = w;
    w.engine = w.restarted().with_levels(store);
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new("tight").unwrap()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w.provider
        .push_tool_call("toolu_1", "demo__fetch", json!({}));
    w.provider.push_text("Refused.");
    w.send("Fetch.");
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error && text.contains("approval level"), "{text}");
    assert!(w.plugins.calls().is_empty(), "the plugin never ran");
}

#[test]
fn a_level_that_is_gone_is_the_default_level() {
    let mut c = cmd_world();
    let store = Arc::new(MemoryLevels::default());
    block_on(store.save_level(&c.w.scope(), &tight())).unwrap();
    on_level(&mut c, &store, "tight");
    // Deleted behind the conversation's back (another window): it reads as the default.
    assert!(block_on(store.delete_level(&c.w.scope(), "tight")).unwrap());
    c.on_path(&["docker"]);
    c.call("t1", json!({ "argv": ["docker", "ps"] }));
    c.w.provider.push_text("Done.");
    c.w.send("Run it.");
    // Only most important: a program is not asked about, and not refused either.
    assert!(!result_of(&c.w, "t1").1, "{:?}", result_of(&c.w, "t1"));
    assert!(c.cards_of("confirmation").is_empty());
}

#[test]
fn the_workspaces_always_deny_refuses_a_program_its_level_allows_with_no_card() {
    let mut c = cmd_world();
    let store = Arc::new(MemoryLevels::default());
    block_on(store.save_level(&c.w.scope(), &tight())).unwrap();
    let denied = [Item::parse("program:cargo").unwrap()];
    block_on(store.save_always_deny(&c.w.scope(), &denied)).unwrap();
    // The template's list is another's: it does not reach this workspace.
    let docker = [Item::parse("program:docker").unwrap()];
    block_on(store.save_always_deny(&LevelScope::Template, &docker)).unwrap();
    on_level(&mut c, &store, "tight");
    c.on_path(&["cargo", "ffmpeg"]);
    c.call("t1", json!({ "argv": ["cargo", "test"] }));
    c.call("t2", json!({ "argv": ["ffmpeg", "-version"] }));
    c.w.provider.push_text("Done.");
    c.w.send("Run both.");
    let cargo = result_of(&c.w, "t1");
    assert!(cargo.1, "{cargo:?}");
    assert!(cargo.0.contains("Always deny"), "{cargo:?}");
    assert!(cargo.0.contains("program:cargo"), "{cargo:?}");
    assert!(!result_of(&c.w, "t2").1, "ffmpeg goes");
    assert!(c.cards_of("confirmation").is_empty(), "nothing asked");
}

fn world_with_levels() -> (super::World, Arc<MemoryLevels>) {
    let mut w = super::world();
    let store = Arc::new(MemoryLevels::default());
    w.engine = w.restarted().with_levels(store.clone());
    (w, store)
}

#[test]
fn a_workspace_keeps_its_levels_edits_a_built_in_one_and_resets_it_to_papotes() {
    let (w, store) = world_with_levels();
    let here = w.scope();
    let all = block_on(w.engine.levels(&here)).unwrap();
    assert_eq!(all.len(), 4);
    // Each says whether it is one of Papote's four, and the locked rows above its rules: none
    // for Never ask, which never asks.
    assert!(all.iter().all(|l| l.built_in));
    for l in &all {
        let expected = if l.level.id == "never" {
            Vec::new()
        } else {
            locked_rules()
        };
        assert_eq!(l.locked, expected, "{}", l.level.id);
    }
    let listed = serde_json::to_value(&all[0]).unwrap();
    assert_eq!(listed["builtIn"], json!(true));
    assert_eq!(listed["locked"][0]["item"], json!("plugin.grant:*"));
    assert_eq!(listed["locked"][1]["item"], json!("workspace.delete:*"));
    assert!(
        listed["id"].is_string(),
        "the level's own fields stay at the top"
    );
    // A copy of a level under a new name gets an id of its own.
    let mine = block_on(
        w.engine
            .new_level(&here, &ApprovalMode::AskEvery, "My level"),
    )
    .unwrap();
    assert!(!mine.built_in);
    let mine = mine.level;
    assert_eq!(
        (mine.id.as_str(), mine.name.as_str()),
        ("my-level", "My level")
    );
    assert_eq!(mine.everything_else, State::Ask);
    let again = block_on(
        w.engine
            .new_level(&here, &ApprovalMode::AskEvery, "My level"),
    )
    .unwrap();
    assert_eq!(again.level.id, "my-level-2");
    assert_eq!(block_on(w.engine.levels(&here)).unwrap().len(), 6);
    assert_eq!(
        block_on(w.engine.levels(&LevelScope::Template))
            .unwrap()
            .len(),
        4,
        "the template has none of the workspace's own"
    );
    // Editing a built-in level keeps its id; resetting writes Papote's own rows back.
    let mut never = ApprovalLevel::preset(Preset::NeverAsk);
    never.everything_else = State::Ask;
    block_on(w.engine.save_level(&here, never)).unwrap();
    let viewed = block_on(w.engine.level_in(&here, &ApprovalMode::Never)).unwrap();
    assert_eq!(viewed.level.level.everything_else, State::Ask);
    assert!(viewed.level.built_in);
    let back = block_on(w.engine.reset_level(&here, &ApprovalMode::Never)).unwrap();
    assert_eq!(back.level.everything_else, State::Allow);
    let kept = block_on(store.levels(&here)).unwrap();
    assert_eq!(
        kept.iter().find(|l| l.id == "never"),
        Some(&ApprovalLevel::preset(Preset::NeverAsk)),
        "a workspace keeps Papote's rows as its own"
    );
    assert!(
        block_on(
            w.engine
                .reset_level(&here, &ApprovalMode::new("my-level").unwrap())
        )
        .is_err()
    );
    // What breaks a rule of the shape is refused.
    let mut bad = mine.clone();
    bad.name = "  ".into();
    assert!(block_on(w.engine.save_level(&here, bad)).is_err());
    let mut bad = mine;
    bad.rules = vec![rule("program:*", SizeCondition::Any, State::Ask); 201];
    assert!(block_on(w.engine.save_level(&here, bad)).is_err());
    // A workspace that is none is refused.
    let nowhere = LevelScope::Workspace(crate::ids::WorkspaceSlug::parse("nowhere").unwrap());
    assert!(block_on(w.engine.levels(&nowhere)).is_err());
}

#[test]
fn a_reset_in_the_template_forgets_its_edit() {
    let (w, store) = world_with_levels();
    let mut never = ApprovalLevel::preset(Preset::NeverAsk);
    never.everything_else = State::Ask;
    block_on(w.engine.save_level(&LevelScope::Template, never)).unwrap();
    block_on(
        w.engine
            .reset_level(&LevelScope::Template, &ApprovalMode::Never),
    )
    .unwrap();
    assert!(
        block_on(store.levels(&LevelScope::Template))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_conversation_may_only_choose_a_level_its_workspace_has() {
    let (w, _) = world_with_levels();
    let ghost = ChoicePatch {
        approval_mode: Some(ApprovalMode::new("ghost").unwrap()),
        ..Default::default()
    };
    assert!(matches!(
        block_on(w.engine.choose(&w.conv, &ghost)),
        Err(crate::engine::EngineError::NotFound { .. })
    ));
    // The template's own level is no level of this workspace.
    block_on(
        w.engine
            .new_level(&LevelScope::Template, &ApprovalMode::Never, "Mine"),
    )
    .unwrap();
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new("mine").unwrap()),
        ..Default::default()
    };
    assert!(block_on(w.engine.choose(&w.conv, &patch)).is_err());
    block_on(w.engine.new_level(&w.scope(), &ApprovalMode::Never, "Mine")).unwrap();
    assert_eq!(
        block_on(w.engine.choose(&w.conv, &patch))
            .unwrap()
            .approval_mode
            .as_str(),
        "mine"
    );
}

#[test]
fn deleting_a_level_moves_what_names_it_to_the_default_and_counts_it() {
    let (w, store) = world_with_levels();
    let here = w.scope();
    let mine = block_on(w.engine.new_level(&here, &ApprovalMode::Never, "Mine"))
        .unwrap()
        .level;
    let id = ApprovalMode::new(&mine.id).unwrap();
    let patch = ChoicePatch {
        approval_mode: Some(id.clone()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    let general = crate::agent_default::AgentDefault {
        approval_mode: Some(id.clone()),
        ..Default::default()
    };
    block_on(w.engine.set_general_agent_default(&w.slug, Some(general))).unwrap();
    let uses = block_on(w.engine.level_uses(&here, &id)).unwrap();
    assert_eq!((uses.conversations, uses.defaults), (1, 1));
    assert!(
        block_on(w.engine.delete_level(&here, &ApprovalMode::Never)).is_err(),
        "built in"
    );

    let moved = block_on(w.engine.delete_level(&here, &id)).unwrap();
    assert_eq!(moved, uses);
    assert_eq!(w.conversation().approval_mode, ApprovalMode::ImportantOnly);
    let general = block_on(w.engine.general_agent_default(&w.slug)).unwrap();
    assert_eq!(
        general.default.approval_mode,
        Some(ApprovalMode::ImportantOnly)
    );
    assert!(block_on(store.levels(&here)).unwrap().is_empty());
    assert!(block_on(w.engine.delete_level(&here, &id)).is_err(), "gone");
}

#[test]
fn deleting_a_level_moves_stale_defaults_and_the_template_moves_home_conversations() {
    use crate::store::Store;
    let (w, _) = world_with_levels();
    let here = w.scope();
    let id = ApprovalMode::new("mine").unwrap();
    block_on(w.engine.new_level(&here, &ApprovalMode::Never, "Mine")).unwrap();
    block_on(
        w.engine
            .new_level(&LevelScope::Template, &ApprovalMode::Never, "Mine"),
    )
    .unwrap();
    let on_mine = crate::agent_default::AgentDefault {
        approval_mode: Some(id.clone()),
        provider: Some("gone".into()),
        ..Default::default()
    };
    // Defaults a check would refuse: an agent whose file is gone, the Teacher (never offered),
    // a general default naming a provider no longer configured.
    for agent in ["removed.agent", "papote.teacher"] {
        block_on(
            w.store
                .set_agent_default(&w.slug, agent, Some(on_mine.clone())),
        )
        .unwrap();
    }
    block_on(w.store.set_general_agent_default(&w.slug, Some(on_mine))).unwrap();
    let patch = ChoicePatch {
        approval_mode: Some(id.clone()),
        ..Default::default()
    };
    let home = block_on(w.engine.create_conversation(None, &patch)).unwrap();
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();

    let uses = block_on(w.engine.level_uses(&here, &id)).unwrap();
    assert_eq!((uses.conversations, uses.defaults), (1, 3));
    assert_eq!(block_on(w.engine.delete_level(&here, &id)).unwrap(), uses);
    let defaults = block_on(w.store.agent_defaults(&w.slug)).unwrap();
    for agent in ["removed.agent", "papote.teacher"] {
        let d = &defaults[agent];
        assert_eq!(d.approval_mode, Some(ApprovalMode::ImportantOnly));
        assert_eq!(d.provider.as_deref(), Some("gone"), "the rest is kept");
    }
    let general = block_on(w.store.general_agent_default(&w.slug))
        .unwrap()
        .unwrap();
    assert_eq!(general.approval_mode, Some(ApprovalMode::ImportantOnly));
    assert_eq!(w.conversation().approval_mode, ApprovalMode::ImportantOnly);
    // The Home conversation reads the template: still on its level there.
    let kept = block_on(w.store.conversation(&home.id)).unwrap().unwrap();
    assert_eq!(kept.approval_mode, id);

    let template = LevelScope::Template;
    let uses = block_on(w.engine.level_uses(&template, &id)).unwrap();
    assert_eq!((uses.conversations, uses.defaults), (1, 0));
    block_on(w.engine.delete_level(&template, &id)).unwrap();
    let home = block_on(w.store.conversation(&home.id)).unwrap().unwrap();
    assert_eq!(home.approval_mode, ApprovalMode::ImportantOnly);
}

#[test]
fn the_view_names_the_rules_that_can_never_match() {
    let (w, _) = world_with_levels();
    let mut level = ApprovalLevel::preset(Preset::OnlyMostImportant);
    level.id = "hidden".into();
    level
        .rules
        .insert(0, rule("program:*", SizeCondition::Any, State::Ask));
    level
        .rules
        .insert(1, rule("program:cargo", SizeCondition::Any, State::Allow));
    block_on(w.engine.save_level(&LevelScope::Template, level)).unwrap();
    let view = block_on(
        w.engine
            .level_in(&LevelScope::Template, &ApprovalMode::new("hidden").unwrap()),
    )
    .unwrap();
    assert_eq!(view.never_used.len(), 1);
    assert_eq!(view.never_used[0].rule, 1);
}

#[test]
fn an_edited_risk_sizes_table_changes_what_a_size_condition_asks() {
    let (w, _) = world_with_levels();
    let ask_large = ApprovalMode::new("ask-large").unwrap();
    let state = |act: &str| {
        block_on(w.engine.try_level(&w.scope(), &ask_large, act))
            .unwrap()
            .state
    };
    assert_eq!(state("program:docker"), State::Ask, "Papote rates it large");

    let view = block_on(w.engine.risk_sizes_view());
    assert_eq!(view.rows, view.shipped);
    let mut rows = view.rows;
    rows.retain(|r| r.item != Item::parse("program:docker").unwrap());
    rows.push(crate::permission_items::SizeRow {
        item: Item::parse("program:docker").unwrap(),
        size: crate::permission_items::Size::Medium,
    });
    block_on(w.engine.save_risk_sizes(rows)).unwrap();
    assert_eq!(
        state("program:docker"),
        State::Allow,
        "lowered by the person"
    );
    assert_eq!(state("program:bash"), State::Ask, "the rest is as it was");

    // A turn reads the table when it starts.
    let view = block_on(w.engine.reset_risk_sizes()).unwrap();
    assert_eq!(view.rows, view.shipped);
    assert_eq!(state("program:docker"), State::Ask);

    // A tool's row overrides what its plugin declares; a grant has no row of its own.
    let row = |item: &str| crate::permission_items::SizeRow {
        item: Item::parse(item).unwrap(),
        size: crate::permission_items::Size::Large,
    };
    block_on(w.engine.save_risk_sizes(vec![row("tool:git.push")])).unwrap();
    assert_eq!(state("tool:git.push"), State::Ask);
    let grant = row("plugin.grant:git:program:git");
    assert!(block_on(w.engine.save_risk_sizes(vec![grant])).is_err());
}

#[test]
fn a_level_is_looked_up_by_the_conversations_id_whatever_the_stores_order() {
    let store = MemoryLevels::default();
    let scope = LevelScope::Template;
    block_on(store.save_level(&scope, &tight())).unwrap();
    let mut edited = ApprovalLevel::preset(Preset::NeverAsk);
    edited.everything_else = State::Deny;
    block_on(store.save_level(&scope, &edited)).unwrap();
    let stored = block_on(store.levels(&scope)).unwrap();
    let never = crate::approval_levels::resolve(&ApprovalMode::Never, &stored);
    assert_eq!(
        never.everything_else,
        State::Deny,
        "an edited built-in level"
    );
    let tight = crate::approval_levels::resolve(&ApprovalMode::new("tight").unwrap(), &stored);
    assert_eq!(tight.name, "Tight");
}
