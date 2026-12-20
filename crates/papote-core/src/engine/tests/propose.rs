//! `papote.propose_plugin` in a turn: the `add-plugin` card, **Add** and **Decline**, and the
//! answers that come without a card (already added, unknown, refused by a rule).

use super::{World, world};
use crate::card::{CardAnswer, CardBody, CardOutcome, CardStatus};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::message::{Block, Role};
use crate::plugin::added::Found;
use crate::plugin::manifest::parse;
use crate::propose::{AddChoice, AddDecision};
use crate::store::Store;
use serde_json::{Value, json};

/// `app` (requiring `git`), `git` and `lonely` are installed.
pub(super) fn found(w: &World) {
    let m = |id: &str, extra: Value| {
        let mut v = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1,
            "permissions": { "network": [format!("https://{id}.example.com")] } });
        if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
            v.extend(extra.clone());
        }
        parse(&v.to_string()).unwrap()
    };
    w.plugins.set_found(Found {
        valid: vec![
            m(
                "app",
                json!({ "requires": { "git": "^1.0.0" }, "tools": ["build"] }),
            ),
            m("git", json!({})),
            m("lonely", json!({ "requires": { "nowhere": "*" } })),
        ],
        refused: [("folder:broken".to_owned(), "plugin.json: bad".to_owned())].into(),
    });
}

pub(super) fn propose(id: &str) -> Value {
    json!({ "id": id, "reason": "To build the project." })
}

/// The result the model got for the last tool call.
fn last_result(w: &World) -> (String, bool) {
    let messages = w.messages();
    let tool = messages
        .iter()
        .rev()
        .find(|m| m.role == Role::Tool)
        .unwrap();
    match tool.blocks.last().unwrap() {
        Block::ToolResult {
            content, is_error, ..
        } => (content.clone(), *is_error),
        other => panic!("not a result: {other:?}"),
    }
}

pub(super) fn added(w: &World) -> Vec<String> {
    block_on(w.store.added_plugins(&w.slug))
        .unwrap()
        .iter()
        .map(|g| g.plugin.to_string())
        .collect()
}

#[test]
fn the_tool_is_offered_in_a_workspace() {
    let w = world();
    w.provider.push_text("Hi.");
    w.send("Hello");
    let names: Vec<String> = w.provider.requests()[0]
        .tools
        .iter()
        .map(|t| t.name.clone())
        .collect();
    assert!(
        names.contains(&"papote__propose_plugin".to_owned()),
        "{names:?}"
    );
}

#[test]
fn add_adds_the_plugin_with_its_requirements_and_resumes_the_turn() {
    let w = world();
    found(&w);
    w.provider
        .push_tool_call("toolu_1", "papote__propose_plugin", propose("app"));
    w.provider.push_text("Done.");
    let run = w.send("Build it.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    assert_eq!(card.kind(), "add-plugin");
    assert_eq!(card.owner, "papote");
    let CardBody::AddPlugin(data) = &card.body else {
        panic!("{card:?}")
    };
    assert_eq!(data.lends.tools, ["build"]);
    assert_eq!(data.requires[0].id, "git");
    assert_eq!(
        card.fallback,
        "Proposal to add app 1.0.0: To build the project."
    );
    assert!(
        added(&w).is_empty(),
        "nothing is added before the person says so"
    );

    let answer = CardAnswer::AddPlugin {
        choice: AddChoice::Add,
        reason: None,
        plan: None,
        declined: Default::default(),
    };
    let resumed = block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
    assert_eq!(resumed.as_ref(), Some(&run));
    assert_eq!(added(&w), ["git", "app"]);
    assert_eq!(w.plugins.added(&w.slug).len(), 2, "the host was told");
    block_on(w.engine.drive(&run)).unwrap();

    let card = w.cards().into_iter().next().unwrap();
    assert_eq!(card.status, Some(CardStatus::Answered));
    let Some(CardOutcome::AddPlugin(o)) = &card.outcome else {
        panic!("{card:?}")
    };
    assert_eq!(o.decision, AddDecision::Added);
    assert_eq!(o.also_added, ["git"]);
    let (text, is_error) = last_result(&w);
    assert!(text.starts_with("Added: app 1.0.0."), "{text}");
    assert!(!is_error);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

fn grant_of(w: &World, id: &str) -> crate::plugin::added::PluginGrant {
    block_on(w.store.added_plugins(&w.slug))
        .unwrap()
        .into_iter()
        .find(|g| g.plugin.as_str() == id)
        .unwrap()
}

#[test]
fn an_unticked_item_is_not_granted_and_stays_not_listed() {
    let w = world();
    found(&w);
    w.provider
        .push_tool_call("toolu_1", "papote__propose_plugin", propose("app"));
    w.provider.push_text("Done.");
    let run = w.send("Build it.");
    let card = w.pending_card();
    let answer = CardAnswer::AddPlugin {
        choice: AddChoice::Add,
        reason: None,
        plan: None,
        declined: [(
            "git".to_owned(),
            vec!["network:https://git.example.com".to_owned()],
        )]
        .into(),
    };
    block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();

    assert_eq!(added(&w), ["git", "app"]);
    assert!(
        grant_of(&w, "git").granted_items().is_empty(),
        "what was unticked is not granted"
    );
    assert!(grant_of(&w, "git").permissions.network.is_empty());
    assert_eq!(
        grant_of(&w, "app").permissions.network,
        ["https://app.example.com"],
        "what stayed ticked is"
    );
}

#[test]
fn an_item_the_plugin_does_not_request_cannot_be_unticked() {
    let w = world();
    found(&w);
    w.provider
        .push_tool_call("toolu_1", "papote__propose_plugin", propose("app"));
    w.provider.push_text("Done.");
    let run = w.send("Build it.");
    let card = w.pending_card();
    let answer = CardAnswer::AddPlugin {
        choice: AddChoice::Add,
        reason: None,
        plan: None,
        declined: [(
            "app".to_owned(),
            vec!["network:https://other.example.com".to_owned()],
        )]
        .into(),
    };
    block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    assert!(added(&w).is_empty(), "nothing is added");
    let Some(CardOutcome::AddPlugin(o)) = &w.cards()[0].outcome else {
        panic!("{:?}", w.cards()[0])
    };
    assert_eq!(o.decision, AddDecision::Failed);
}

#[test]
fn decline_adds_nothing_and_tells_the_model_why() {
    let w = world();
    found(&w);
    w.provider
        .push_tool_call("toolu_1", "papote__propose_plugin", propose("git"));
    w.provider.push_text("OK.");
    let run = w.send("Use git.");
    let card = w.pending_card();
    let long = CardAnswer::AddPlugin {
        choice: AddChoice::Decline,
        reason: Some("x".repeat(1001)),
        plan: None,
        declined: Default::default(),
    };
    assert!(block_on(w.engine.answer_card(&card.id, &long)).is_err());
    let answer = CardAnswer::AddPlugin {
        choice: AddChoice::Decline,
        reason: Some(" not now ".into()),
        plan: None,
        declined: Default::default(),
    };
    block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    assert!(added(&w).is_empty());
    assert_eq!(w.cards()[0].status, Some(CardStatus::Declined));
    assert_eq!(
        last_result(&w),
        ("Declined by the person: not now.".into(), false)
    );
}

#[test]
fn a_card_whose_plan_changed_fails_instead_of_granting_more() {
    let w = world();
    found(&w);
    w.provider
        .push_tool_call("toolu_1", "papote__propose_plugin", propose("app"));
    w.provider.push_text("OK.");
    let run = w.send("Build it.");
    let card = w.pending_card();
    // Meanwhile (a restart with other plugin folders), `app` asks for more.
    let wider = json!({ "id": "app", "name": "app", "version": "1.0.0", "api": 1,
        "requires": { "git": "^1.0.0" }, "permissions": { "network": ["https://all.example.com"] } });
    let git = json!({ "id": "git", "name": "git", "version": "1.0.0", "api": 1,
        "permissions": { "network": ["https://git.example.com"] } });
    w.plugins.set_found(Found {
        valid: vec![
            parse(&wider.to_string()).unwrap(),
            parse(&git.to_string()).unwrap(),
        ],
        refused: Default::default(),
    });
    let answer = CardAnswer::AddPlugin {
        choice: AddChoice::Add,
        reason: None,
        plan: None,
        declined: Default::default(),
    };
    block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    assert!(added(&w).is_empty());
    let (text, is_error) = last_result(&w);
    assert!(
        text.starts_with("install failed: what adding app asks for changed"),
        "{text}"
    );
    assert!(is_error);
}

#[test]
fn calls_without_a_card_answer_at_once() {
    let w = world();
    found(&w);
    let gateway = w.engine.plugin_gateway();
    let plan = block_on(gateway.add_plan(&w.slug, "git")).unwrap();
    block_on(gateway.add(&w.slug, "git", &plan)).unwrap();
    let cases: [(Value, &str, bool); 9] = [
        (propose("git"), "Already added.", false),
        (propose("nope"), "unknown plugin", true),
        (propose("folder:broken"), "unknown plugin", true),
        (propose("../git"), "unknown plugin", true),
        (propose("GIT"), "unknown plugin", true),
        (propose(""), "unknown plugin", true),
        (
            propose("lonely"),
            "install failed: lonely requires nowhere *, but it is not found",
            true,
        ),
        (json!({ "id": "git" }), "invalid params", true),
        (
            json!({ "id": "git", "reason": "r", "grant": "all" }),
            "invalid params",
            true,
        ),
    ];
    for (i, (input, expected, error)) in cases.into_iter().enumerate() {
        w.provider.push_tool_call(
            &format!("toolu_{i}"),
            "papote__propose_plugin",
            input.clone(),
        );
        w.provider.push_text("OK.");
        w.send("Go.");
        let (text, is_error) = last_result(&w);
        assert!(text.starts_with(expected), "{input}: {text}");
        assert_eq!(is_error, error, "{input}");
    }
    assert!(w.cards().is_empty(), "no card for any of them");
    assert_eq!(added(&w), ["git"]);
}

#[test]
fn an_add_plugin_card_takes_only_its_own_answer() {
    let w = world();
    found(&w);
    w.provider
        .push_tool_call("toolu_1", "papote__propose_plugin", propose("git"));
    w.send("Use git.");
    let card = w.pending_card();
    let wrong = CardAnswer::Question { answers: vec![] };
    assert!(block_on(w.engine.answer_card(&card.id, &wrong)).is_err());
    assert_eq!(w.pending_card().id, card.id);
}

#[test]
fn the_card_says_which_roots_reach_the_app_data_before_adding() {
    use crate::plugin::permissions::HostOs;
    use crate::plugin::unusable::{HostHome, HostPlace, UnusableReason, UnusableRoot};
    let w = world();
    let m = json!({ "id": "homey", "name": "Homey", "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "plugin.wasm" },
        "permissions": { "files": { "read": ["${home}", "${home}/.cargo"] } } });
    w.plugins.set_found(Found {
        valid: vec![parse(&m.to_string()).unwrap()],
        refused: Default::default(),
    });
    let base = std::path::PathBuf::from(if cfg!(windows) { "C:/u" } else { "/u" });
    w.plugins.set_place(HostPlace {
        os: HostOs::current(),
        app_data: Some(base.join("benard").join("AppData").join("papote")),
        home: HostHome::At(base.join("benard")),
        workspace_has_folder: None,
    });
    w.provider
        .push_tool_call("toolu_1", "papote__propose_plugin", propose("homey"));
    w.send("Index my home.");
    let card = w.pending_card();
    let CardBody::AddPlugin(data) = &card.body else {
        panic!("{card:?}")
    };
    assert_eq!(
        data.unusable_here,
        [UnusableRoot {
            root: "${home}".into(),
            reason: UnusableReason::AppData,
        }]
    );
}

#[test]
fn the_card_says_which_workspace_roots_need_a_folder_in_this_workspace() {
    use crate::ids::WorkspaceSlug;
    use crate::plugin::PluginHost;
    use crate::plugin::unusable::{UnusableReason, UnusableRoot};
    let w = world();
    let m = json!({ "id": "repo", "name": "Repo", "version": "1.0.0", "api": 1,
        "backend": { "kind": "wasm", "component": "plugin.wasm" },
        "permissions": { "files": { "read": ["${workspace}/.git"] } } });
    w.plugins.set_found(Found {
        valid: vec![parse(&m.to_string()).unwrap()],
        refused: Default::default(),
    });
    let card_roots = |w: &World, n: &str| {
        w.provider
            .push_tool_call(n, "papote__propose_plugin", propose("repo"));
        w.send("Read the repository.");
        let card = w.pending_card();
        let CardBody::AddPlugin(data) = &card.body else {
            panic!("{card:?}")
        };
        data.unusable_here.clone()
    };
    // The workspace has no folder: the card says so.
    assert_eq!(
        card_roots(&w, "toolu_1"),
        [UnusableRoot {
            root: "${workspace}/.git".into(),
            reason: UnusableReason::NoFolder,
        }]
    );

    let w = world();
    w.plugins.set_found(Found {
        valid: vec![parse(&m.to_string()).unwrap()],
        refused: Default::default(),
    });
    let dev = WorkspaceSlug::parse("dev").unwrap();
    w.plugins
        .set_workspace_folder(&dev, Some(std::path::PathBuf::from("/work/dev")));
    assert!(card_roots(&w, "toolu_1").is_empty());
}
