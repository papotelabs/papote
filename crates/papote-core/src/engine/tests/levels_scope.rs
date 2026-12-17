//! Levels per workspace: each workspace and the template answer with their own levels and
//! Always deny list, and a new workspace is given a copy of the template it then owns.

use crate::approval_levels::{LevelScope, LevelStore, MemoryLevels};
use crate::choice::ApprovalMode;
use crate::fakes::block_on;
use crate::permission_items::{ApprovalLevel, Item, Matched, Preset, Rule, SizeCondition, State};
use std::sync::Arc;

fn world_with_levels() -> (super::World, Arc<MemoryLevels>) {
    let mut w = super::world();
    let store = Arc::new(MemoryLevels::default());
    w.engine = w.restarted().with_levels(store.clone());
    (w, store)
}

fn item(text: &str) -> Item {
    Item::parse(text).unwrap()
}

#[test]
fn each_scope_answers_with_its_own_levels_and_always_deny() {
    let (w, _) = world_with_levels();
    let here = w.scope();
    let mut never = ApprovalLevel::preset(Preset::NeverAsk);
    never.rules.push(Rule {
        item: item("program:docker"),
        size: SizeCondition::Any,
        state: State::Ask,
        once_a_turn: false,
    });
    block_on(w.engine.save_level(&here, never)).unwrap();
    let try_it = |scope: &LevelScope, act: &str| {
        block_on(w.engine.try_level(scope, &ApprovalMode::Never, act)).unwrap()
    };
    assert_eq!(try_it(&here, "program:docker").state, State::Ask);
    assert_eq!(
        try_it(&LevelScope::Template, "program:docker").state,
        State::Allow
    );
    assert!(block_on(w.engine.try_level(&here, &ApprovalMode::Never, "program:*")).is_err());

    let items = vec![
        item("program:git"),
        item("program:docker"),
        item("program:git"),
    ];
    let saved = block_on(w.engine.save_always_deny(&here, items)).unwrap();
    assert_eq!(saved.len(), 2, "each item once");
    assert_eq!(block_on(w.engine.always_deny(&here)).unwrap(), saved);
    assert!(
        block_on(w.engine.always_deny(&LevelScope::Template))
            .unwrap()
            .is_empty()
    );
    let git = try_it(&here, "program:git");
    assert_eq!(
        (git.state, git.matched),
        (State::Deny, Matched::AlwaysDeny(0))
    );
    // The level's own docker row is now covered: the view says it is never used.
    let view = block_on(w.engine.level_in(&here, &ApprovalMode::Never)).unwrap();
    assert_eq!(view.never_used.len(), 1);
    assert_eq!(view.never_used[0].covered_by, Matched::AlwaysDeny(1));
    let too_many: Vec<Item> = (0..201).map(|i| item(&format!("program:p{i}"))).collect();
    assert!(block_on(w.engine.save_always_deny(&here, too_many)).is_err());
}

#[test]
fn a_new_workspace_is_given_the_template_and_keeps_it_when_the_template_changes() {
    let (w, store) = world_with_levels();
    let template = LevelScope::Template;
    let mut never = ApprovalLevel::preset(Preset::NeverAsk);
    never.everything_else = State::Ask;
    block_on(w.engine.save_level(&template, never.clone())).unwrap();
    block_on(w.engine.new_level(&template, &ApprovalMode::Never, "Mine")).unwrap();
    let denied = vec![item("program:docker")];
    block_on(w.engine.save_always_deny(&template, denied.clone())).unwrap();

    let made = block_on(w.engine.create_workspace("Site", None)).unwrap();
    let scope = LevelScope::Workspace(made.slug.clone());
    let given = block_on(store.levels(&scope)).unwrap();
    let ids: Vec<&str> = given.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(
        ids,
        ["ask-every", "ask-large", "important-only", "never", "mine"],
        "every level whole, the built-in ones included"
    );
    assert_eq!(given[3], never);
    assert_eq!(block_on(store.always_deny(&scope)).unwrap(), denied);

    // The template changed later: the workspace keeps what it was given.
    block_on(w.engine.reset_level(&template, &ApprovalMode::Never)).unwrap();
    block_on(w.engine.save_always_deny(&template, Vec::new())).unwrap();
    assert_eq!(block_on(store.levels(&scope)).unwrap(), given);
    assert_eq!(block_on(store.always_deny(&scope)).unwrap(), denied);
    // Reset in the workspace gives Papote's rows, not the template's edit.
    let back = block_on(w.engine.reset_level(&scope, &ApprovalMode::Never)).unwrap();
    assert_eq!(back.level, ApprovalLevel::preset(Preset::NeverAsk));

    // Deleted, its levels and list go with it.
    block_on(w.engine.delete_workspace(&made.slug, false)).unwrap();
    assert!(block_on(store.levels(&scope)).unwrap().is_empty());
    assert!(block_on(store.always_deny(&scope)).unwrap().is_empty());
}
