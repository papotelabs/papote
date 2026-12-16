//! `papote.get_security_settings` and `papote.set_security_settings`: a change waits on the
//! gate's card at every level, Never ask included, and is applied once confirmed, over what
//! Settings saves; a decline changes nothing; a level that denies an area refuses it at once;
//! an unknown name is refused with the valid ones and shows no card; the read lists names and
//! never a value; an engine without a store says what is not available.

use super::confirm_notify::result_of;
use super::request_tool::custom;
use super::{World, world};
use crate::approval_levels::{LevelStore, MemoryLevels};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::command::fake::FakeCommands;
use crate::command::grant::CoreGrantStore;
use crate::confirm::{ConfirmChoice, ConfirmSource, ConfirmWhy};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::permission_items::{ApprovalLevel, Item, Rule, Size, SizeCondition, State};
use crate::plugin::added::Found;
use crate::plugin::manifest::parse;
use crate::secret_store::SecretText;
use crate::secret_store::fake::MemorySecretStore;
use crate::secret_store::service::SecretService;
use crate::view::Topic;
use serde_json::{Value, json};
use std::sync::Arc;

const SET: &str = "papote__set_security_settings";
const GET: &str = "papote__get_security_settings";

/// A world whose engine keeps levels, serves the command tools and reaches a secret store in
/// which GitHub's `token` is set.
struct Sec {
    w: World,
    levels: Arc<MemoryLevels>,
    commands: Arc<FakeCommands>,
    secrets: Arc<SecretService>,
}

/// On the level `mode`, with `own` as the person's own levels.
fn sec_world(mode: &str, own: &[ApprovalLevel]) -> Sec {
    let mut w = world();
    let manifest = json!({ "id": "github", "name": "GitHub", "version": "1.0.0", "api": 1,
        "permissions": { "secrets": [
            { "id": "token", "label": "Token", "description": "To call the API." },
            { "id": "other", "label": "Other", "description": "Never set." } ] } });
    w.plugins.set_found(Found {
        valid: vec![parse(&manifest.to_string()).unwrap()],
        refused: Default::default(),
    });
    let levels = Arc::new(MemoryLevels::default());
    for level in own {
        block_on(levels.save_level(&super::dev_scope(), level)).unwrap();
    }
    let commands = Arc::new(FakeCommands::default());
    let secrets = Arc::new(SecretService::new(
        Arc::new(MemorySecretStore::new(true)),
        w.plugins.clone(),
        w.sink.clone(),
        w.clock.clone(),
    ));
    block_on(secrets.set("github", "token", &SecretText::new("ghp_SECRETVALUE"))).unwrap();
    w.engine = w
        .restarted()
        .with_levels(levels.clone())
        .with_commands(commands.ports())
        .with_secret_names(secrets.clone());
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new(mode).unwrap()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    Sec {
        w,
        levels,
        commands,
        secrets,
    }
}

impl Sec {
    fn token_set(&self) -> Option<bool> {
        let listed = block_on(self.secrets.plugin_secrets("github")).unwrap();
        listed.secrets[0].set
    }

    fn granted(&self) -> Vec<String> {
        let grant = block_on(self.commands.core_grant(&self.w.slug)).unwrap();
        grant.programs
    }
}

fn answer(w: &World, choice: ConfirmChoice, reason: Option<&str>) {
    let card = w.pending_card();
    let answer = CardAnswer::Confirmation {
        choice,
        reason: reason.map(str::to_owned),
        typed: None,
        pick: None,
        options: None,
    };
    let run = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
}

/// A change of each of the four areas.
fn every_area() -> Value {
    json!({
        "approvalLevels": {
            "levels": [ { "id": "ask-every", "everythingElse": "allow" } ],
            "alwaysDeny": ["program:bash"] },
        "riskSizes": { "rows": [ { "item": "program:bash", "size": "small" } ] },
        "papotePermissions": { "addPrograms": ["cargo"], "addHosts": ["https://crates.io"] },
        "secrets": { "remove": [ { "plugin": "github", "id": "token" } ] }
    })
}

#[test]
fn a_change_waits_for_the_card_even_on_never_ask_and_is_applied_once_confirmed() {
    let s = sec_world("never", &[]);
    let w = &s.w;
    w.provider.push_tool_call("toolu_1", SET, every_area());
    w.provider.push_text("Set.");
    let run = w.send("Loosen Ask every, shrink bash, let cargo run and drop my GitHub token.");

    // Never ask lets every other act through; this one waits for the person.
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(block_on(s.levels.levels(&w.scope())).unwrap().is_empty());
    assert_eq!(block_on(s.levels.risk_sizes()).unwrap(), None);
    assert!(s.granted().is_empty());
    assert_eq!(s.token_set(), Some(true), "nothing before the answer");
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.why, ConfirmWhy::GrantsReach);
    assert_eq!(data.tool.as_deref(), Some("papote.set_security_settings"));
    assert_eq!(
        data.action,
        "Change security settings: widens and narrows what agents may do"
    );
    for line in [
        "**Approval level Ask every (`ask-every`), in this workspace only**",
        "- **Widens**: Everything else: ask → allow",
        "**Always deny, in this workspace only**",
        "- **Narrows**: `program:bash`: always denied, with no card, whatever the level says",
        "- **Widens**: `program:bash`: large → small",
        "- **Widens**: papote.run_trimmed may run `cargo` as the person (medium permission)",
        "- **Widens**: its commands may reach `https://crates.io`",
        "**Secret `secret:github/token` (Token) of GitHub**",
    ] {
        assert!(data.details.contains(line), "{line}: {}", data.details);
    }
    let before = w.sink.ops().len();

    answer(w, ConfirmChoice::Confirm, None);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    // Saved where Settings saves each: the workspace's levels and list, not the template's.
    let saved = block_on(s.levels.levels(&w.scope())).unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(
        (saved[0].id.as_str(), saved[0].everything_else),
        ("ask-every", State::Allow)
    );
    let denied = block_on(s.levels.always_deny(&w.scope())).unwrap();
    assert_eq!(denied, [Item::parse("program:bash").unwrap()]);
    let template = crate::approval_levels::LevelScope::Template;
    assert!(block_on(s.levels.levels(&template)).unwrap().is_empty());
    let sizes = block_on(s.levels.risk_sizes()).unwrap().unwrap();
    assert_eq!(
        sizes.size_of(&Item::parse("program:bash").unwrap()),
        Size::Small
    );
    assert_eq!(s.granted(), ["cargo"]);
    // The secret is gone, and every window is told on the topic `secrets`, as when the
    // person clears it in Settings.
    assert_eq!(s.token_set(), Some(false));
    let told = w.sink.ops().split_off(before);
    assert!(told.iter().any(|(topic, _)| *topic == Topic::Secrets));
    let (text, is_error) = result_of(w, "toolu_1");
    assert!(!is_error, "{text}");
    assert!(
        text.starts_with(
            "Security settings changed, confirmed by the person. Approval level Ask every \
             (`ask-every`), in this workspace only: Everything else: ask → allow (widens). "
        ),
        "{text}"
    );
    // The value is in no card, message, model request or patch.
    let everything = format!(
        "{} {} {:?} {:?}",
        serde_json::to_string(&w.cards()).unwrap(),
        serde_json::to_string(&w.messages()).unwrap(),
        w.provider.requests(),
        w.sink.ops()
    );
    assert!(!everything.contains("SECRETVALUE"));
}

#[test]
fn the_template_is_changed_only_when_named_and_no_workspace_follows() {
    let s = sec_world("never", &[]);
    let w = &s.w;
    let input = json!({ "approvalLevels": { "target": "template",
        "levels": [ { "id": "never", "everythingElse": "ask" } ], "alwaysDeny": ["program:git"] } });
    w.provider.push_tool_call("t1", SET, input);
    w.provider.push_text("Set.");
    w.send("Make new workspaces stricter.");
    let CardBody::Confirmation(data) = &w.pending_card().body else {
        panic!("not a confirmation")
    };
    assert!(data.details.contains("in the template for new workspaces"));
    answer(w, ConfirmChoice::Confirm, None);
    let template = crate::approval_levels::LevelScope::Template;
    let saved = block_on(s.levels.levels(&template)).unwrap();
    assert_eq!(saved[0].everything_else, State::Ask);
    assert_eq!(block_on(s.levels.always_deny(&template)).unwrap().len(), 1);
    assert!(block_on(s.levels.levels(&w.scope())).unwrap().is_empty());
    assert!(
        block_on(s.levels.always_deny(&w.scope()))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_decline_changes_nothing() {
    let s = sec_world("important-only", &[]);
    s.w.provider.push_tool_call("toolu_1", SET, every_area());
    s.w.provider.push_text("Left it.");
    s.w.send("Loosen everything.");
    answer(&s.w, ConfirmChoice::Decline, Some("Too much."));
    assert!(block_on(s.levels.levels(&s.w.scope())).unwrap().is_empty());
    let denied = block_on(s.levels.always_deny(&s.w.scope())).unwrap();
    assert!(denied.is_empty());
    assert_eq!(block_on(s.levels.risk_sizes()).unwrap(), None);
    assert!(s.granted().is_empty());
    assert_eq!(s.token_set(), Some(true));
    assert_eq!(
        result_of(&s.w, "toolu_1"),
        (
            "The person declined to run papote.set_security_settings. Reason: Too much.".into(),
            true
        )
    );
}

#[test]
fn a_level_that_denies_an_area_refuses_it_at_once() {
    // One area denied by name, while every other act may go ahead without asking.
    let deny = custom(&[("settings.change:riskSizes", State::Deny)]);
    let s = sec_world("custom", &[deny]);
    let w = &s.w;
    w.provider.push_tool_call("t1", SET, every_area());
    w.provider.push_text("Cannot.");
    let run = w.send("Loosen everything.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    assert_eq!(
        result_of(w, "t1"),
        (
            "refused by the agent's approval level: it may not change the riskSizes security \
             settings. Only the person can change them, in Settings."
                .into(),
            true
        )
    );
    assert_eq!(s.token_set(), Some(true));
    // The call that leaves the denied area out is still the person's to confirm.
    let remove = json!({ "secrets": { "remove": [ { "plugin": "github", "id": "token" } ] } });
    w.provider.push_tool_call("t2", SET, remove.clone());
    w.provider.push_text("Waiting.");
    let run = w.send("Drop my GitHub token.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    answer(w, ConfirmChoice::Confirm, None);
    assert_eq!(s.token_set(), Some(false));

    // Denied by size: these acts are large whatever the table says, so a rule on large
    // settings changes refuses every area, and leaves the smaller settings alone.
    let mut large = custom(&[]);
    large.rules.insert(
        0,
        Rule {
            item: Item::parse("settings.change:*").unwrap(),
            size: SizeCondition::Large,
            state: State::Deny,
            once_a_turn: false,
        },
    );
    let s = sec_world("custom", &[large]);
    s.w.provider.push_tool_call("t1", SET, remove);
    s.w.provider.push_text("Cannot.");
    s.w.send("Drop my GitHub token.");
    assert!(s.w.cards().is_empty());
    let (text, is_error) = result_of(&s.w, "t1");
    assert!(
        is_error && text.contains("may not change the secrets security settings"),
        "{text}"
    );
    // The Tools list says so: denied here, a card on Never ask.
    let call = |s: &Sec| {
        let tools = block_on(s.w.engine.conversation_tools(&s.w.conv)).unwrap();
        let set = tools
            .offered
            .iter()
            .find(|t| t.name == "papote.set_security_settings");
        set.map(|t| (t.size, t.call))
    };
    assert_eq!(call(&s), Some((Size::Large, State::Deny)));
    assert_eq!(
        call(&sec_world("never", &[])),
        Some((Size::Large, State::Ask))
    );
}

#[test]
fn an_unknown_name_is_refused_with_the_valid_ones_and_shows_no_card() {
    let s = sec_world("never", &[]);
    let w = &s.w;
    let level =
        |id: &str| json!({ "approvalLevels": { "levels": [ { "id": id, "reset": true } ] } });
    for (id, input) in [
        ("t1", level("strict")),
        (
            "t2",
            json!({ "approvalLevels": { "levels": [ { "id": "never", "rules": [
                { "item": "program:bash", "state": "sometimes" } ] } ] } }),
        ),
        (
            "t3",
            json!({ "secrets": { "remove": [ { "plugin": "github", "id": "password" } ] } }),
        ),
        (
            "t4",
            json!({ "papotePermissions": { "removePrograms": ["git"] } }),
        ),
        ("t5", json!({})),
        (
            "t6",
            json!({ "secrets": { "set": [ { "plugin": "github", "id": "token", "value": "x" } ] } }),
        ),
        // What is already so asks nothing either.
        ("t7", level("never")),
    ] {
        w.provider.push_tool_call(id, SET, input);
    }
    w.provider.push_text("Cannot.");
    let run = w.send("Change the security settings.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    let refused = |id: &str| {
        let (text, is_error) = result_of(w, id);
        assert!(is_error, "{id}: {text}");
        text
    };
    assert_eq!(
        refused("t1"),
        "unknown approval level \"strict\"; the levels: ask-every (Ask every), ask-large (Ask \
         for shells), important-only (Only most important), never (Never ask)"
    );
    assert_eq!(
        refused("t2"),
        "unknown state \"sometimes\"; the states: allow, ask, deny"
    );
    assert_eq!(
        refused("t3"),
        "github declares no secret \"password\"; its secrets: token (Token), other (Other)"
    );
    assert_eq!(
        refused("t4"),
        "program \"git\" is not granted here; the granted programs: none"
    );
    assert!(refused("t5").starts_with("invalid params: "));
    assert!(refused("t6").starts_with("invalid params: "));
    assert_eq!(
        result_of(w, "t7"),
        (
            "Nothing to change: the security settings are already these.".into(),
            false
        )
    );
    assert_eq!(s.token_set(), Some(true));
}

#[test]
fn the_read_lists_levels_sizes_and_secret_names_never_a_value() {
    let s = sec_world("important-only", &[custom(&[("program:bash", State::Ask)])]);
    let w = &s.w;
    w.provider.push_tool_call("t1", GET, json!({}));
    w.provider
        .push_tool_call("t2", GET, json!({ "sections": ["secrets"] }));
    w.provider
        .push_tool_call("t3", GET, json!({ "sections": ["passwords"] }));
    w.provider.push_text("Read.");
    let run = w.send("What may agents do here?");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);

    let (read, is_error) = result_of(w, "t1");
    assert!(!is_error, "{read}");
    assert!(!read.contains("SECRETVALUE"));
    let read: Value = serde_json::from_str(&read).unwrap();
    assert_eq!(
        read["approvalLevels"]["conversationLevel"],
        "important-only"
    );
    assert_eq!(read["approvalLevels"]["levels"][4]["id"], "custom");
    assert_eq!(
        read["approvalLevels"]["levels"][4]["rules"][0],
        json!({ "item": "program:bash", "state": "ask" })
    );
    assert_eq!(read["approvalLevels"]["alwaysDeny"], json!([]));
    assert_eq!(read["approvalLevels"]["target"], "workspace");
    assert_eq!(read["riskSizes"]["rows"][0]["item"], "program:bash");
    assert!(
        read["papotePermissions"]
            .as_str()
            .unwrap()
            .contains("papote__list_permissions")
    );
    assert_eq!(read["secrets"]["store"]["locked"], false);
    assert_eq!(
        read["secrets"]["plugins"][0]["secrets"],
        json!([ { "id": "token", "label": "Token", "set": true },
            { "id": "other", "label": "Other", "set": false } ])
    );

    let only: Value = serde_json::from_str(&result_of(w, "t2").0).unwrap();
    assert_eq!(only.as_object().unwrap().len(), 1);
    assert_eq!(only["secrets"]["plugins"][0]["plugin"], "github");
    assert_eq!(
        result_of(w, "t3"),
        (
            "unknown section \"passwords\"; the sections: approvalLevels, riskSizes, \
             papotePermissions, secrets"
                .into(),
            true
        )
    );
}

#[test]
fn an_engine_without_the_stores_says_what_is_not_available() {
    let w = world();
    w.provider.push_tool_call("t1", GET, json!({}));
    w.provider.push_tool_call(
        "t2",
        SET,
        json!({ "papotePermissions": { "addPrograms": ["cargo"] } }),
    );
    w.provider.push_tool_call(
        "t3",
        SET,
        json!({ "secrets": { "remove": [ { "plugin": "github", "id": "token" } ] } }),
    );
    w.provider.push_text("Cannot.");
    let run = w.send("Let cargo run.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty());
    let read: Value = serde_json::from_str(&result_of(&w, "t1").0).unwrap();
    assert_eq!(read["secrets"], "the secret store is not available here");
    assert_eq!(
        read["approvalLevels"]["levels"].as_array().unwrap().len(),
        4
    );
    assert_eq!(
        result_of(&w, "t2"),
        (
            "Papote's own permissions are not available here: papote.run_trimmed is not served"
                .into(),
            true
        )
    );
    assert_eq!(
        result_of(&w, "t3"),
        ("the secret store is not available here".into(), true)
    );
}

#[test]
fn outside_any_workspace_the_tools_are_not_served() {
    let mut s = sec_world("never", &[]);
    s.w.conv = block_on(
        s.w.engine
            .create_conversation(None, &ChoicePatch::default()),
    )
    .unwrap()
    .id;
    s.w.provider.push_tool_call("t1", GET, json!({}));
    s.w.provider.push_tool_call("t2", SET, every_area());
    s.w.provider.push_text("Cannot.");
    let run = s.w.send("Loosen everything.");
    assert_eq!(s.w.turn(&run).status, TurnStatus::Completed);
    assert!(s.w.cards().is_empty());
    assert!(result_of(&s.w, "t1").1 && result_of(&s.w, "t2").1);
    assert_eq!(s.token_set(), Some(true));
}
