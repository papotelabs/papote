//! The instructions a step sends: Papote's rules written for the step's setup, the
//! Permissions section of the conversation's level, then the workspace, then a note per added
//! plugin, rebuilt at every step from the store and the plugins found.

use super::{World, world};
use crate::conditions::Setup;
use crate::engine::DEFAULT_SYSTEM_PROMPT;
use crate::fakes::block_on;
use crate::instructions::{
    DESCRIPTION_MAX, NONE_INSTALLED_LEFT, PLUGINS_FIRST_RULE, PROPOSABLE_HEADING,
};
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::manifest::{Manifest, parse};
use crate::plugin::plugin_text::{mark_note, mark_note_within};
use crate::provider::ModelRequest;
use crate::store::{ChangeSet, Store};
use crate::time::Timestamp;
use crate::tools::dotted_name;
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

/// The last model call after one more turn.
fn request_of_next_turn(w: &World) -> ModelRequest {
    w.provider.push_text("Ok.");
    w.send("Hi");
    w.provider.requests().pop().unwrap()
}

/// The instructions of the last model call after one more turn.
fn system_of_next_turn(w: &World) -> String {
    request_of_next_turn(w).system
}

/// What `req` offered, as the conditions read it.
fn setup_of(req: &ModelRequest) -> Setup {
    Setup::offering(req.tools.iter().map(|t| dotted_name(&t.name)))
}

/// The Permissions section of the world's conversation for a step offering `req`'s tools: its
/// level, Always deny list and sizes as the engine reads them.
fn permissions_for(w: &World, req: &ModelRequest) -> String {
    let mode = w.conversation().approval_mode;
    let level = block_on(w.engine.level_in(&w.scope(), &mode))
        .unwrap()
        .level
        .level;
    let deny = block_on(w.engine.always_deny(&w.scope())).unwrap();
    let sizes = block_on(w.engine.risk_sizes());
    crate::permission_text::render(&level, &deny, &sizes, &setup_of(req))
}

/// The rules and the Permissions section a step offering `req`'s tools starts with.
fn prefix_for(w: &World, req: &ModelRequest) -> String {
    let rules = crate::conditions::render(DEFAULT_SYSTEM_PROMPT, &setup_of(req));
    format!(
        "{}\n\n{}\n\n## Workspace\n",
        rules.trim(),
        permissions_for(w, req)
    )
}

#[test]
fn a_workspace_without_plugins_gets_the_rules_then_the_workspace() {
    let w = world();
    let assistant = assistant();
    let req = request_of_next_turn(&w);
    let rules = crate::conditions::render(DEFAULT_SYSTEM_PROMPT, &setup_of(&req));
    let permissions = permissions_for(&w, &req);
    assert_eq!(
        req.system,
        format!(
            "{rules}\n\n{permissions}\n\n## Workspace\nYou are working in the \
             workspace \"Dev\". It has no folder.\nNo plugins are added to it: you have only \
             Papote's own tools.

{PROPOSABLE_HEADING}
{PLUGINS_FIRST_RULE}
{NONE_INSTALLED_LEFT}

## Your own instructions
{assistant}"
        )
    );
    // The Assistant has every tool: every block of the rules is written, no marker is.
    assert!(rules.contains("papote__request_tool adds it"), "{rules}");
    assert!(rules.contains("their setup is at fault"), "{rules}");
    assert!(!req.system.contains("<!--"), "{}", req.system);
    assert!(permissions.starts_with("## Permissions\nYour approval level is \""));
}

/// Every agent of a workspace is told how permissions work, right after Papote's rules: the
/// Assistant, and an agent a plugin lends, whose own file says nothing of them. Outside any
/// workspace there is no plugin, and nothing is said.
#[test]
fn the_assistant_and_a_plugins_agent_both_read_how_permissions_work() {
    let (mut w, _) = super::agents::with_agents();

    let req = request_of_next_turn(&w);
    assert!(
        req.system.starts_with(&prefix_for(&w, &req)),
        "{}",
        req.system
    );
    assert!(req.system.ends_with(assistant()), "{}", req.system);

    super::agents::start_with(&mut w, "git.engineer");
    let req = request_of_next_turn(&w);
    let lent = &req.system;
    assert!(lent.starts_with(&prefix_for(&w, &req)), "{lent}");
    assert!(
        lent.ends_with("## Your own instructions\nCommit with care."),
        "{lent}"
    );
    assert!(lent.contains("Never work around a refusal"), "{lent}");
    assert_eq!(lent.matches("## Permissions").count(), 1, "{lent}");

    w.conv = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    let home = system_of_next_turn(&w);
    assert!(
        home.starts_with("You are working with one person."),
        "{home}"
    );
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
    assert!(
        system.starts_with("You are working with one person."),
        "{system}"
    );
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
            "## Plugin notes\n- `dash`: {}\n- `wiki`: {} (Read its guide first: \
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
