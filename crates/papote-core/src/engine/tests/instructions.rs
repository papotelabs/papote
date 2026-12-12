//! The instructions a step sends: Papote's rules, then the workspace, then a note per added
//! plugin, rebuilt at every step from the store and the plugins found.

use super::{World, world};
use crate::agents::PERMISSIONS;
use crate::engine::DEFAULT_SYSTEM_PROMPT;
use crate::fakes::block_on;
use crate::instructions::{
    DESCRIPTION_MAX, NONE_INSTALLED_LEFT, PLUGINS_FIRST_RULE, PROPOSABLE_HEADING,
};
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::manifest::{Manifest, parse};
use crate::plugin::plugin_text::{mark_note, mark_note_within};
use crate::store::{ChangeSet, Store};
use crate::time::Timestamp;
use serde_json::{Value, json};

fn manifest(id: &str, name: &str, extra: Value) -> Manifest {
    let mut v = json!({ "id": id, "name": name, "version": "1.0.0", "api": 1 });
    if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
        v.extend(extra.clone());
    }
    parse(&v.to_string()).unwrap()
}

/// Adds `manifests` to the workspace and makes them the plugins found.
fn add(w: &World, manifests: Vec<Manifest>) {
    let grants = manifests
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    block_on(w.store.set_added_plugins(&w.slug, grants)).unwrap();
    w.plugins.set_found(Found {
        valid: manifests,
        refused: Default::default(),
    });
}

/// The Assistant's own layer 4: the body of its shipped file.
fn assistant() -> &'static str {
    &crate::agents::assistant().body
}

/// The instructions of the last model call after one more turn.
fn system_of_next_turn(w: &World) -> String {
    w.provider.push_text("Ok.");
    w.send("Hi");
    w.provider.requests().pop().unwrap().system
}

#[test]
fn a_workspace_without_plugins_gets_the_rules_then_the_workspace() {
    let w = world();
    let assistant = assistant();
    assert_eq!(
        system_of_next_turn(&w),
        format!(
            "{DEFAULT_SYSTEM_PROMPT}\n\n{PERMISSIONS}\n\n## Workspace\nYou are working in the \
             workspace \"Dev\". It has no folder.\nNo plugins are added to it: you have only \
             Papote's own tools.

{PROPOSABLE_HEADING}
{PLUGINS_FIRST_RULE}
{NONE_INSTALLED_LEFT}

## Your own instructions
{assistant}"
        )
    );
}

/// Every agent of a workspace is told how permissions work, right after Papote's rules: the
/// Assistant, and an agent a plugin lends, whose own file says nothing of them. Outside any
/// workspace there is no plugin, and nothing is said.
#[test]
fn the_assistant_and_a_plugins_agent_both_read_how_permissions_work() {
    let (mut w, _) = super::agents::with_agents();
    let prefix = format!("{DEFAULT_SYSTEM_PROMPT}\n\n{PERMISSIONS}\n\n## Workspace\n");

    let system = system_of_next_turn(&w);
    assert!(system.starts_with(&prefix), "{system}");
    assert!(system.ends_with(assistant()), "{system}");

    super::agents::start_with(&mut w, "git.engineer");
    let lent = system_of_next_turn(&w);
    assert!(lent.starts_with(&prefix), "{lent}");
    assert!(
        lent.ends_with("## Your own instructions\nCommit with care."),
        "{lent}"
    );
    for said in [
        "papote__request_permission",
        "papote__list_permissions",
        "Never work around a refusal",
    ] {
        assert!(lent.contains(said), "{said}");
    }

    w.conv = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    let home = system_of_next_turn(&w);
    assert!(home.starts_with(DEFAULT_SYSTEM_PROMPT), "{home}");
    assert!(!home.contains("## Permissions"), "{home}");
}

#[test]
fn the_added_plugins_are_listed_and_their_notes_follow_by_id() {
    let w = world();
    add(
        &w,
        vec![
            manifest(
                "wiki",
                "Wiki",
                json!({ "note": "Pages of the wiki.", "guide": "GUIDE.md" }),
            ),
            manifest("dash", "Dashboard", json!({ "note": "Panels." })),
            manifest("files", "Files", json!({ "guide": "GUIDE.md" })),
        ],
    );
    let system = system_of_next_turn(&w);
    assert!(system.starts_with(DEFAULT_SYSTEM_PROMPT), "{system}");
    assert!(
        system.contains(
            "Plugins added to it, whose tools are prefixed with their id: Dashboard (`dash`), \
             Files (`files`), Wiki (`wiki`)."
        ),
        "{system}"
    );
    let assistant = assistant();
    assert!(
        system.ends_with(&format!(
            "## Plugin notes\n- `dash`: {}\n- `wiki`: {} (Full guide: \
             papote__guide with plugin `wiki`.)

## Your own instructions
{assistant}",
            mark_note("dash", "Panels."),
            mark_note("wiki", "Pages of the wiki.")
        )),
        "{system}"
    );
}

#[test]
fn a_plugin_added_but_no_longer_found_is_listed_by_id_without_a_note() {
    let w = world();
    add(
        &w,
        vec![manifest("wiki", "Wiki", json!({ "note": "Pages." }))],
    );
    w.plugins.set_found(Found::default());
    let system = system_of_next_turn(&w);
    assert!(
        system.contains("prefixed with their id: `wiki`."),
        "{system}"
    );
    assert!(!system.contains("## Plugin notes"), "{system}");
}

#[test]
fn the_layers_are_read_again_at_every_step() {
    let w = world();
    let before = system_of_next_turn(&w);
    assert!(before.contains("\"Dev\""));

    add(
        &w,
        vec![manifest("dash", "Dashboard", json!({ "note": "Panels." }))],
    );
    block_on(w.engine.rename_workspace(&w.slug, "Home lab")).unwrap();
    let mut ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    ws.folder = Some("C:\\lab".into());
    block_on(w.store.commit(ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    }))
    .unwrap();

    let after = system_of_next_turn(&w);
    assert!(
        after.contains("workspace \"Home lab\". Its folder is C:\\lab."),
        "{after}"
    );
    assert!(
        after.ends_with(&format!(
            "## Plugin notes\n- `dash`: {}\n\n## Your own instructions\n{}",
            mark_note("dash", "Panels."),
            assistant()
        )),
        "{after}"
    );
}

#[test]
fn the_plugins_found_but_not_added_are_listed_under_the_plugins_first_rule() {
    let w = world();
    let files = manifest(
        "files",
        "Files",
        json!({ "description": "Read, search, edit and write files." }),
    );
    let git = manifest("git", "Git", json!({ "description": "Commits." }));
    let wiki = manifest("wiki", "Wiki", json!({ "note": "Pages." }));
    // Only the wiki is added; files and git are found besides it.
    add(&w, vec![wiki.clone()]);
    w.plugins.set_found(Found {
        valid: vec![wiki, git, files],
        refused: Default::default(),
    });
    let system = system_of_next_turn(&w);
    assert!(
        system.contains(&format!(
            "prefixed with their id: Wiki (`wiki`).\n\n{PROPOSABLE_HEADING}\n\
             {PLUGINS_FIRST_RULE}\n- Files (`files`): {}\n- Git (`git`): {}\n\n## Plugin notes",
            mark_note_within(
                "files",
                "Read, search, edit and write files.",
                DESCRIPTION_MAX
            ),
            mark_note_within("git", "Commits.", DESCRIPTION_MAX),
        )),
        "{system}"
    );
    assert!(!system.contains("- Wiki (`wiki`)"), "{system}");
}

#[test]
fn with_every_plugin_found_added_the_rule_sends_the_agent_to_the_marketplace() {
    let w = world();
    add(
        &w,
        vec![manifest(
            "files",
            "Files",
            json!({ "description": "Files." }),
        )],
    );
    let system = system_of_next_turn(&w);
    // Nothing installed is left, but the marketplace may offer one: the rule stays.
    assert!(
        system.contains(&format!(
            "{PROPOSABLE_HEADING}\n{PLUGINS_FIRST_RULE}\n{NONE_INSTALLED_LEFT}"
        )),
        "{system}"
    );
}
