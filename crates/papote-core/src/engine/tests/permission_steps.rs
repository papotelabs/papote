//! The next step a result names when a plugin lacks a grant: a source read again, a plugin
//! restarted or proposed though added, and a tool refused something all say what
//! `papote.request_permission` would do with the item at the conversation's level, and send
//! the agent to the person only for what it cannot add itself. The request then does what the
//! result said.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::approval_levels::{LevelStore, MemoryLevels};
use crate::card::CardBody;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::permission_items::{
    Act, ApprovalLevel, Decision, Item, Preset, Rule, SizeCondition, State,
};
use crate::plugin::PluginHost;
use crate::plugin::added::{Found, PluginGrant};
use crate::plugin::folder_sources::{FakeFolderSources, SourceEntry};
use crate::plugin::grant_items::GrantOrigin;
use crate::plugin::manifest::{Manifest, parse};
use crate::plugin::view::PluginsSnapshot;
use crate::store::{ChangeSet, Store};
use crate::time::Timestamp;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(windows)]
const ROOT: &str = r"C:\work\site";
#[cfg(not(windows))]
const ROOT: &str = "/work/site";

/// The workspace's own power plugin.
const PLUGIN: &str = "site-power";
/// What a frame view of it needs: small.
const SMALL: &str = "embed:http://localhost:8766";
/// A shell: large.
const LARGE: &str = "program:bash";
/// A host the person said **Never** to.
const BLOCKED: &str = "network:https://tracker.example";

const HEAD: &str = "site-power asks for more than it is granted in this workspace, and runs \
without it until then:";

fn item(text: &str) -> Item {
    Item::parse(text).unwrap()
}

fn own_plugin() -> PathBuf {
    PathBuf::from(ROOT).join(".papote").join("plugin")
}

/// The power plugin's `plugin.json` at `version`, requesting `permissions`.
fn manifest_text(version: &str, permissions: &[&str]) -> String {
    json!({ "id": PLUGIN, "name": "Site power", "description": "The workspace's own.",
        "version": version, "api": 1, "power": true, "permissions": permissions })
    .to_string()
}

fn manifest(version: &str, permissions: &[&str]) -> Manifest {
    parse(&manifest_text(version, permissions)).unwrap()
}

pub(super) fn choose(w: &World, mode: ApprovalMode) {
    let patch = ChoicePatch {
        approval_mode: Some(mode),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
}

/// The person's levels holding one of their own, `custom`: Papote's *Only most important* with
/// a `plugin.grant:*` row set to `state` first, so it can ask, add or refuse a small or medium
/// permission whatever the shipped levels do; it still asks before a host, so the locked rows
/// answer a large one.
pub(super) fn levels_with_custom(state: State) -> Arc<MemoryLevels> {
    let store = Arc::new(MemoryLevels::default());
    let mut level = ApprovalLevel::preset(Preset::OnlyMostImportant);
    level.id = "custom".into();
    level.name = "Custom".into();
    level.rules.insert(
        0,
        Rule {
            item: item("plugin.grant:*"),
            size: SizeCondition::Any,
            state,
            once_a_turn: false,
        },
    );
    block_on(store.save_level(&super::dev_scope(), &level)).unwrap();
    store
}

/// A world whose workspace folder is [`ROOT`], whose `.papote/plugin` is the source `mine`, and
/// whose power plugin was added at 0.1.0 asking for nothing. Since then the agent rewrote its
/// manifest: 0.2.0 requests `permissions`, and the person had blocked `blocked`. The
/// conversation is on Papote's default level, or with `custom` on the person's own level whose
/// `plugin.grant:*` row is that state.
fn changed_world(custom: Option<State>, permissions: &[&str], blocked: &[&str]) -> World {
    let mut w = world();
    let mut ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    ws.folder = Some(ROOT.into());
    let set = ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    };
    block_on(w.store.commit(set)).unwrap();

    let fake = Arc::new(FakeFolderSources::new());
    fake.folder(ROOT, None);
    fake.folder(own_plugin(), Some(&manifest_text("0.2.0", permissions)));
    fake.source(SourceEntry {
        id: "mine".into(),
        name: "mine".into(),
        address: Some(own_plugin().display().to_string()),
        local_folder: true,
        enabled: true,
        derived: false,
    });
    let mut engine = w.restarted().with_folder_sources(fake);
    if let Some(state) = custom {
        engine = engine.with_levels(levels_with_custom(state));
    }
    w.engine = engine;
    if custom.is_some() {
        choose(&w, ApprovalMode::new("custom").unwrap());
    }

    let mut grant = PluginGrant::of(&manifest("0.1.0", &[]), Timestamp(0));
    for text in blocked {
        grant.block_item(item(text));
    }
    block_on(w.store.set_added_plugins(&w.slug, vec![grant.clone()])).unwrap();
    w.plugins.set_added(&w.slug, vec![grant]);
    // What the host finds once the folder is read again.
    w.plugins.set_found(Found {
        valid: vec![manifest("0.2.0", permissions)],
        refused: Default::default(),
    });
    w
}

fn stored(w: &World) -> PluginGrant {
    block_on(w.store.added_plugins(&w.slug)).unwrap().remove(0)
}

fn confirmations(w: &World) -> usize {
    w.cards()
        .iter()
        .filter(|c| matches!(c.body, CardBody::Confirmation(_)))
        .count()
}

/// The agent calls `tool` with `input` as the call `id`, then says "Done.".
fn call(w: &World, id: &str, tool: &str, input: Value) -> (String, bool) {
    w.provider.push_tool_call(id, tool, input);
    w.provider.push_text("Done.");
    w.send("Go.");
    result_of(w, id)
}

fn reload(w: &World, id: &str) -> String {
    let (text, is_error) = call(w, id, "papote__reload_plugin_source", json!({}));
    assert!(!is_error, "{text}");
    text
}

// ---- papote.reload_plugin_source ----

#[test]
fn a_reload_says_what_a_request_would_do_with_a_small_a_large_and_a_blocked_item() {
    let w = changed_world(Some(State::Allow), &[SMALL, LARGE, BLOCKED], &[BLOCKED]);
    assert_eq!(
        reload(&w, "toolu_1"),
        format!(
            "Read the source mine again: site-power 0.2.0.\n{HEAD}\n\
             - {SMALL} (small): papote__request_permission adds it at once at your approval \
             level.\n\
             - {LARGE} (large): papote__request_permission asks the person on a card.\n\
             - {BLOCKED} (small): blocked by the person; only they can unblock it, in the \
             plugin's settings."
        )
    );
    assert_eq!(confirmations(&w), 0, "a reload shows no card");
    assert!(stored(&w).granted_items().is_empty(), "and grants nothing");
}

#[test]
fn at_a_shipped_level_a_small_item_needs_the_persons_card_and_the_reload_says_so() {
    // Only most important and Never ask add a small item at once: only the levels that ask
    // before one are checked here.
    for mode in [ApprovalMode::AskEvery, ApprovalMode::AskLarge] {
        let w = changed_world(None, &[SMALL], &[]);
        choose(&w, mode.clone());
        w.provider
            .push_tool_call("toolu_1", "papote__reload_plugin_source", json!({}));
        w.provider.push_text("Done.");
        w.send("Go.");
        // Ask every asks before the reload itself: the person confirms its gate card. Ask for
        // shells lets a small reload of a sandboxed plugin through.
        if mode == ApprovalMode::AskEvery {
            let card = w.pending_card();
            let yes = crate::card::CardAnswer::Confirmation {
                choice: crate::confirm::ConfirmChoice::Confirm,
                reason: None,
                typed: None,
                pick: None,
                options: None,
            };
            let run = block_on(w.engine.answer_card(&card.id, &yes))
                .unwrap()
                .unwrap();
            block_on(w.engine.drive(&run)).unwrap();
        } else {
            assert_eq!(confirmations(&w), 0, "{mode}: {:?}", w.cards());
        }
        let (text, is_error) = result_of(&w, "toolu_1");
        assert!(!is_error, "{text}");
        assert!(
            text.ends_with(&format!(
                "\n- {SMALL} (small): papote__request_permission asks the person on a card."
            )),
            "{mode}: {text}"
        );
        assert!(!text.to_lowercase().contains("settings"), "{mode}: {text}");
    }
}

#[test]
fn at_never_ask_a_small_item_is_added_at_once_and_the_reload_says_so() {
    let w = changed_world(None, &[SMALL], &[]);
    choose(&w, ApprovalMode::Never);
    let text = reload(&w, "toolu_1");
    assert!(
        text.ends_with(&format!(
            "\n- {SMALL} (small): papote__request_permission adds it at once at your approval \
             level."
        )),
        "{text}"
    );
}

#[test]
fn at_a_level_that_refuses_the_reload_sends_the_agent_to_the_person_and_says_why() {
    let w = changed_world(Some(State::Deny), &[SMALL, LARGE], &[]);
    let text = reload(&w, "toolu_1");
    assert!(
        text.contains(&format!(
            "\n- {SMALL} (small): your approval level refuses to add it; only the person can, \
             in the plugin's settings."
        )),
        "{text}"
    );
    // The locked row asks for a large item whatever the level's own rules say.
    assert!(
        text.ends_with(&format!(
            "\n- {LARGE} (large): papote__request_permission asks the person on a card."
        )),
        "{text}"
    );
}

#[test]
fn a_reload_of_a_plugin_whose_grant_covers_its_manifest_says_nothing_of_permissions() {
    let w = changed_world(Some(State::Allow), &[], &[]);
    assert_eq!(
        reload(&w, "toolu_1"),
        "Read the source mine again: site-power 0.2.0."
    );
}

/// The case that started this: a frame view added to the workspace's power plugin needs a new
/// `embed` item. The reload's result steers the agent to the request, the request adds the item
/// at once at this level, and at no point is the person sent to Settings or shown a card.
#[test]
fn after_a_reload_reports_a_small_item_the_request_grants_it_with_no_card() {
    let w = changed_world(Some(State::Allow), &[SMALL], &[]);
    w.provider
        .push_tool_call("toolu_1", "papote__reload_plugin_source", json!({}));
    w.provider.push_tool_call(
        "toolu_2",
        "papote__request_permission",
        json!({ "plugin": PLUGIN, "item": SMALL, "reason": "Its new tab frames the dev server." }),
    );
    w.provider
        .push_tool_call("toolu_3", "papote__reload_plugin_source", json!({}));
    w.provider.push_text("The tab shows the dev server now.");
    let run = w.send("Add a tab that shows my dev server.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed, "never waited");
    assert!(w.cards().is_empty(), "no card: {:?}", w.cards());

    let (reloaded, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error, "{reloaded}");
    assert!(
        reloaded.ends_with(&format!(
            "\n- {SMALL} (small): papote__request_permission adds it at once at your approval \
             level."
        )),
        "{reloaded}"
    );
    assert!(!reloaded.to_lowercase().contains("settings"), "{reloaded}");
    assert!(!reloaded.contains("the person confirms"), "{reloaded}");

    assert_eq!(
        result_of(&w, "toolu_2"),
        (
            format!(
                "Granted: {SMALL} for {PLUGIN}. (Not asked: your approval level lets this \
                 through.)"
            ),
            false
        )
    );
    let grant = stored(&w);
    assert_eq!(grant.decide(&Act::parse(SMALL).unwrap()), Decision::Granted);
    assert!(matches!(
        grant.origin_of(&item(SMALL)),
        GrantOrigin::Level { level, conversation: Some(_) } if level == "custom"
    ));
    assert_eq!(grant.permissions.embed, ["http://localhost:8766"]);

    // Read again, nothing is missing any more.
    assert_eq!(
        result_of(&w, "toolu_3"),
        (
            "Read the source mine again: site-power 0.2.0.".to_owned(),
            false
        )
    );
}

/// What the reload promises is what the request does, for the two outcomes the agent cannot
/// act on as well: both use [`crate::permission_outcome::outcome`].
#[test]
fn the_request_refuses_what_the_reload_said_only_the_person_can_add() {
    let w = changed_world(Some(State::Deny), &[SMALL, BLOCKED], &[BLOCKED]);
    let text = reload(&w, "toolu_1");
    assert!(
        text.contains("your approval level refuses to add it"),
        "{text}"
    );
    assert!(text.contains("blocked by the person"), "{text}");

    let request = |i: &str| json!({ "plugin": PLUGIN, "item": i, "reason": "For its tab." });
    let (refused, is_error) = call(&w, "toolu_2", "papote__request_permission", request(SMALL));
    assert!(is_error, "{refused}");
    assert_eq!(
        refused,
        format!(
            "refused by the agent's approval level: it may not add {SMALL} to {PLUGIN}. Only \
             the person can add it, in the plugin's settings."
        )
    );
    let (blocked, is_error) = call(
        &w,
        "toolu_3",
        "papote__request_permission",
        request(BLOCKED),
    );
    assert!(is_error, "{blocked}");
    assert_eq!(
        blocked,
        format!(
            "blocked by the person: {BLOCKED}. Only they can unblock it, in the plugin's \
             settings."
        )
    );
    assert_eq!(confirmations(&w), 0);
    assert!(stored(&w).granted_items().is_empty());
}

// ---- papote.restart_plugin and papote.propose_plugin ----

/// The host says the power plugin is running.
fn running(w: &World) {
    let view = json!({
        "id": PLUGIN, "name": "Site power", "version": "0.2.0", "description": "",
        "keywords": [], "warnings": [], "added": null, "host": [], "unusableHere": [],
        "requiredBy": [], "state": "running", "error": null, "tabs": [], "status": [],
        "cards": [], "panes": [], "commands": [], "menus": [], "viewers": [], "search": [],
        "links": [], "workspaceHas": {}, "settings": null
    });
    let snapshot: PluginsSnapshot =
        serde_json::from_value(json!({ "plugins": { PLUGIN: view } })).unwrap();
    w.plugins.set_snapshot(snapshot);
}

#[test]
fn a_restart_ends_with_what_the_plugin_still_lacks_and_how_it_is_granted() {
    let w = changed_world(None, &[SMALL], &[]);
    running(&w);
    let (text, is_error) = call(
        &w,
        "toolu_1",
        "papote__restart_plugin",
        json!({ "plugin": PLUGIN }),
    );
    assert!(!is_error, "{text}");
    assert!(
        text.starts_with("Plugin site-power restarted: it was running"),
        "{text}"
    );
    assert!(
        text.ends_with(&format!(
            "\n{HEAD}\n- {SMALL} (small): papote__request_permission asks the person on a card."
        )),
        "{text}"
    );

    // Its grant covering its manifest, the result is as it was.
    let w = changed_world(None, &[], &[]);
    running(&w);
    let (text, _) = call(
        &w,
        "toolu_1",
        "papote__restart_plugin",
        json!({ "plugin": PLUGIN }),
    );
    assert!(text.ends_with("lets this through.)"), "{text}");
}

#[test]
fn proposing_a_plugin_already_added_says_what_it_now_lacks() {
    let w = changed_world(Some(State::Allow), &[SMALL], &[]);
    let propose = json!({ "id": PLUGIN, "reason": "It has a new tab." });
    assert_eq!(
        call(&w, "toolu_1", "papote__propose_plugin", propose.clone()),
        (
            format!(
                "Already added.\n{HEAD}\n- {SMALL} (small): papote__request_permission adds it \
                 at once at your approval level."
            ),
            false
        )
    );
    assert!(
        w.cards().is_empty(),
        "no add card for a plugin already added"
    );

    let w = changed_world(Some(State::Allow), &[], &[]);
    assert_eq!(
        call(&w, "toolu_1", "papote__propose_plugin", propose),
        ("Already added.".to_owned(), false)
    );
}
