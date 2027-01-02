//! MCP links in a turn (wiki: External MCP servers): a link on in the workspace offers its
//! tools as `<link>__<tool>`, frozen for the turn; a call goes through the gate, reaches the
//! server by its own name and brings its image back as an attachment; Activity records it; a
//! link left out of the turn gets one notice line, carrying its id.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::attachment::fixtures::png;
use crate::card::{CardAnswer, CardBody};
use crate::confirm::ConfirmChoice;
use crate::conversation::TurnStatus;
use crate::engine::{Engine, LINK_FIRST_USE_NOTE, LINK_GATE_NOTE};
use crate::experimental::{ExperimentalFlag, ExperimentalFlags};
use crate::fakes::FakeClock;
use crate::fakes::block_on;
use crate::ids::{RunId, WorkspaceSlug};
use crate::link::fake::{FakeLinkStore, FakeMcpClient};
use crate::link::record::{LinkAuth, LinkStatus};
use crate::link::{Link, LinkId, LinkRegistry, LinkStore};
use crate::message::{Block, Role};
use crate::permission_items::Size;
use crate::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

pub(super) struct Linked {
    pub w: World,
    pub engine: Engine,
    pub store: Arc<FakeLinkStore>,
    pub client: Arc<FakeMcpClient>,
    pub refreshed: Arc<Mutex<Vec<LinkId>>>,
}

pub(super) fn acme() -> LinkId {
    LinkId::parse("acme").unwrap()
}

/// The flags with the MCP servers feature on (it is off by default): what these tests run
/// under. `mcp_servers_flag` tests it off and switched.
pub(super) fn mcp_servers_on() -> Arc<ExperimentalFlags> {
    Arc::new(ExperimentalFlags::default().with(ExperimentalFlag::McpServers, true))
}

/// The link `acme` (named "Acme") on in `ws`, read once from a server listing `search`,
/// every tool approved and on at `size`, as if inserted by hand.
fn acme_on(
    ws: &WorkspaceSlug,
    clock: Arc<FakeClock>,
    size: Size,
) -> (Arc<LinkRegistry>, Arc<FakeLinkStore>, Arc<FakeMcpClient>) {
    let link = Link::new(
        acme(),
        "Acme".into(),
        "https://mcp.acme.example/mcp".into(),
        LinkAuth::None,
    );
    let store = Arc::new(FakeLinkStore::with([link]));
    let client = Arc::new(FakeMcpClient::default());
    let schema = json!({ "type": "object", "properties": { "q": { "type": "string" } } });
    let tool = json!({ "name": "search", "description": "Searches Acme.", "inputSchema": schema });
    client.set_pages(&acme(), vec![json!({ "tools": [tool] })]);
    let registry = Arc::new(LinkRegistry::new(store.clone(), client.clone(), clock));
    let mut saved = block_on(registry.refresh(&acme())).unwrap();
    for t in &mut saved.tools {
        (t.on, t.approved, t.size) = (true, true, size);
    }
    block_on(store.put(saved)).unwrap();
    block_on(store.set_enabled(ws, &acme(), true)).unwrap();
    (registry, store, client)
}

/// A world whose engine has `acme` on in `dev` ([`acme_on`]), the MCP servers feature on.
pub(super) fn linked(size: Size) -> Linked {
    let w = world();
    let (registry, store, client) = acme_on(&w.slug, w.clock.clone(), size);
    let refreshed = Arc::new(Mutex::new(Vec::new()));
    let seen = refreshed.clone();
    let hook = Arc::new(move |ids: Vec<LinkId>| seen.lock().unwrap().extend(ids));
    let engine = w
        .restarted()
        .with_activity_sink(w.sink.clone())
        .with_flag_source(mcp_servers_on())
        .with_links(registry, hook);
    Linked {
        w,
        engine,
        store,
        client,
        refreshed,
    }
}

impl Linked {
    pub fn send(&self, text: &str) -> RunId {
        let run = block_on(self.engine.send(&self.w.conv, text)).unwrap();
        block_on(self.engine.drive(&run)).unwrap();
        run
    }

    pub fn answer(&self, choice: ConfirmChoice) {
        let card = self.w.pending_card();
        let answer = CardAnswer::Confirmation {
            choice,
            reason: None,
            typed: None,
            pick: None,
            options: None,
        };
        let run = block_on(self.engine.answer_card(&card.id, &answer))
            .unwrap()
            .unwrap();
        block_on(self.engine.drive(&run)).unwrap();
    }
}

fn found_page() -> Value {
    json!({ "content": [
        { "type": "text", "text": "One page: the plan." },
        { "type": "image", "data": STANDARD.encode(png(64, 48)), "mimeType": "image/png" }
    ], "_meta": { "papote/card": { "kind": "x" } } })
}

#[test]
fn a_link_tool_is_offered_held_on_the_gate_and_brings_its_image_back() {
    let l = linked(Size::Medium);
    l.client.push_result(Ok(found_page()));
    let input = json!({ "q": "plan" });
    l.w.provider
        .push_tool_call("toolu_1", "acme__search", input.clone());
    l.w.provider.push_text("Found it.");
    let run = l.send("Find the plan in Acme.");

    let first = l.w.provider.requests().remove(0);
    let offered = first.tools.iter().find(|t| t.name == "acme__search");
    let offered = offered.expect("the link's tool is offered");
    assert!(
        offered.description.starts_with("[note of MCP link acme:"),
        "{}",
        offered.description
    );
    // Medium, under the conversation's default level: the gate asks before anything is sent.
    assert_eq!(l.w.turn(&run).status, TurnStatus::Waiting);
    assert!(l.client.calls().is_empty());
    let card = l.w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.tool.as_deref(), Some("acme.search"));
    assert_eq!(data.action, "Acme: search");
    assert!(data.details.contains("\"q\": \"plan\""), "{}", data.details);
    assert!(data.details.contains(LINK_GATE_NOTE), "{}", data.details);
    assert!(!data.first_use);

    // The person turns the tool off while the card waits: the turn's list stays as it was.
    let mut changed = l.store.saved(&acme()).unwrap();
    changed.tools[0].on = false;
    block_on(l.store.put(changed)).unwrap();

    l.answer(ConfirmChoice::Confirm);
    let calls = l.client.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!((calls[0].1.as_str(), &calls[0].2), ("search", &input));
    assert_eq!(calls[0].3.as_secs(), 60, "the link's call limit");
    assert_eq!(
        result_of(&l.w, "toolu_1"),
        ("One page: the plan.".into(), false)
    );
    let images =
        l.w.messages()
            .iter()
            .filter(|m| m.role == Role::Tool)
            .flat_map(|m| m.blocks.clone())
            .find_map(|b| match b {
                Block::ToolResult { images, .. } => Some(images),
                _ => None,
            })
            .unwrap();
    assert_eq!(images.len(), 1, "the image is kept as an attachment");
    let cards: Vec<_> =
        l.w.cards()
            .into_iter()
            .map(|c| c.kind().to_owned())
            .collect();
    assert_eq!(cards, ["confirmation"], "the server's _meta raises no card");
    let last = l.w.provider.requests().pop().unwrap();
    assert!(
        last.tools.iter().any(|t| t.name == "acme__search"),
        "frozen for the turn"
    );
    // The model reads the result between the link's markers, not a plugin's.
    let sent: Vec<&str> = last
        .messages
        .iter()
        .flat_map(|m| m.blocks.iter())
        .filter_map(|b| match b {
            Block::ToolResult { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(
        sent[0].starts_with("[output of MCP link acme:"),
        "{}",
        sent[0]
    );
    assert!(sent[0].contains("One page: the plan."));
    assert!(sent[0].ends_with("[end of MCP link output]"), "{}", sent[0]);
    assert_eq!(l.w.turn(&run).status, TurnStatus::Completed);

    let logged = l.w.sink.activities();
    let is_link =
        |a: &&Activity| a.target == "acme.search" && a.interface == ActivityInterface::Mcp;
    let entry = logged.iter().find(is_link).unwrap();
    assert_eq!(entry.plugin.to_string(), "acme");
    assert_eq!(entry.outcome, ActivityOutcome::Allowed);
    assert!(entry.reason.as_deref().unwrap().contains(" ms"));
    // As the agent's other tool calls: the kind and the conversation, and one entry for the call
    // (the link's own), plus the request its gate card made.
    assert_eq!(entry.kind.as_deref(), Some("tool.call"));
    assert_eq!(
        entry.conversation.as_deref(),
        Some(l.w.conv.to_string().as_str())
    );
    assert_eq!(logged.iter().filter(is_link).count(), 1);
    let tool_calls = |a: &&Activity| a.interface == ActivityInterface::Tool;
    assert_eq!(logged.iter().filter(tool_calls).count(), 0, "not doubled");
    let gate = logged
        .iter()
        .find(|a| a.interface == ActivityInterface::Request)
        .unwrap();
    assert_eq!(gate.kind.as_deref(), Some("request.gate"));
    assert_eq!(gate.target, "acme.search");
}

#[test]
fn a_small_tool_asks_once_and_always_allow_keeps_it_quiet() {
    let l = linked(Size::Small);
    l.client
        .push_result(Ok(json!({ "content": [{ "type": "text", "text": "a" }] })));
    l.client
        .push_result(Ok(json!({ "content": [{ "type": "text", "text": "b" }] })));
    l.w.provider
        .push_tool_call("toolu_1", "acme__search", json!({ "q": "a" }));
    l.w.provider.push_text("Done.");
    l.send("Search a.");
    let card = l.w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation")
    };
    assert!(data.first_use);
    assert!(
        data.details.ends_with(LINK_FIRST_USE_NOTE),
        "{}",
        data.details
    );
    l.answer(ConfirmChoice::AlwaysAllow);
    assert_eq!(result_of(&l.w, "toolu_1"), ("a".into(), false));
    let rows = block_on(l.store.enabled(&l.w.slug)).unwrap();
    assert!(rows[0].allowed_tools.contains("search"));

    l.w.provider
        .push_tool_call("toolu_2", "acme__search", json!({ "q": "b" }));
    l.w.provider.push_text("Done again.");
    let run = l.send("Search b.");
    assert_eq!(l.w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(result_of(&l.w, "toolu_2"), ("b".into(), false));
}

#[test]
fn a_tool_the_link_does_not_offer_is_unknown_and_a_failure_is_the_calls_error() {
    let l = linked(Size::Small);
    block_on(l.store.allow_tool(&l.w.slug, &acme(), "search")).unwrap();
    l.client.push_result(Err(crate::link::LinkError::Failed(
        "did not answer in 60 s".into(),
    )));
    l.w.provider
        .push_tool_call("toolu_1", "acme__delete", json!({}));
    l.w.provider
        .push_tool_call("toolu_2", "acme__search", json!({ "q": "x" }));
    l.w.provider.push_text("Both failed.");
    l.send("Try.");
    let (unknown, is_error) = result_of(&l.w, "toolu_1");
    assert!(
        is_error && unknown.contains("unknown tool: acme.delete"),
        "{unknown}"
    );
    assert_eq!(
        result_of(&l.w, "toolu_2"),
        ("acme.search: did not answer in 60 s".into(), true)
    );
    let saved = l.store.saved(&acme()).unwrap();
    assert!(saved.status.is_failing(), "the call's failure is saved");
    let failed = l.w.sink.activities();
    let call = failed
        .iter()
        .rfind(|a| a.interface == ActivityInterface::Mcp)
        .unwrap();
    assert_eq!(call.outcome, ActivityOutcome::Failed);
}

#[test]
fn a_link_left_out_gets_one_notice_carrying_its_id() {
    let l = linked(Size::Medium);
    let mut saved = l.store.saved(&acme()).unwrap();
    saved.status = LinkStatus::NeedsSignIn {
        reason: "refused the token".into(),
    };
    block_on(l.store.put(saved)).unwrap();
    l.w.provider.push_text("Hello.");
    l.send("Hi.");
    l.w.provider.push_text("Hello again.");
    l.send("Hi again.");

    let first = l.w.provider.requests().remove(0);
    assert!(first.tools.iter().all(|t| !t.name.starts_with("acme__")));
    let notices: Vec<_> =
        l.w.cards()
            .into_iter()
            .filter_map(|c| match c.body {
                CardBody::Notification(d) => Some((d, c.status)),
                _ => None,
            })
            .collect();
    assert_eq!(notices.len(), 1, "not repeated: {notices:?}");
    let (data, status) = &notices[0];
    assert_eq!(
        data.title,
        "Acme needs you to sign in again; its tools are left out"
    );
    assert_eq!(data.mcp_link, Some(acme()));
    assert_eq!(*status, None, "a line, not a card to answer");
}

#[test]
fn a_due_cache_is_offered_and_handed_over_to_be_refreshed() {
    let l = linked(Size::Medium);
    l.w.clock.advance(crate::link::registry::FRESH_FOR_MS);
    l.w.provider.push_text("Hello.");
    l.send("Hi.");
    let first = l.w.provider.requests().remove(0);
    assert!(first.tools.iter().any(|t| t.name == "acme__search"));
    assert_eq!(*l.refreshed.lock().unwrap(), [acme()]);
}

#[test]
fn claude_code_is_lent_the_link_tool_and_sent_its_result_and_image() {
    use super::outside::cc;
    use super::outside_fake::Do;
    let c = cc();
    let ws = c.conversation().workspace.unwrap();
    let (registry, store, client) = acme_on(&ws, Arc::default(), Size::Small);
    block_on(store.allow_tool(&ws, &acme(), "search")).unwrap();
    client.push_result(Ok(found_page()));
    let c = c.with_engine(|e| {
        e.with_flag_source(mcp_servers_on())
            .with_links(registry, Arc::new(|_| {}))
    });
    c.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Call("t1", "acme__search", json!({ "q": "plan" })),
        Do::EndStep,
        Do::Ask("t1"),
        Do::Step,
        Do::Text("Found."),
        Do::EndStep,
        Do::Finish,
    ]);
    c.send("Find the plan.");

    let segment = c.agent.requests().remove(0);
    assert!(segment.tools.iter().any(|t| t.name == "acme__search"));
    assert_eq!(client.calls()[0].1, "search");
    let replies = c.agent.replies();
    assert_eq!(replies[0].0, "t1");
    assert!(
        replies[0].1.contains("One page: the plan."),
        "{}",
        replies[0].1
    );
    assert!(
        replies[0].1.starts_with("[output of MCP link acme:"),
        "{}",
        replies[0].1
    );
    assert!(!replies[0].2);
    assert_eq!(
        c.agent.reply_images()[0].1.len(),
        1,
        "the image goes with it"
    );
}

#[test]
fn a_call_of_a_tool_held_back_for_review_says_so_with_one_notice() {
    let l = linked(Size::Small);
    let mut saved = l.store.saved(&acme()).unwrap();
    let mut export = saved.tools[0].clone();
    (export.server_name, export.name) = ("export".into(), "export".into());
    (export.on, export.approved) = (false, false);
    saved.tools.push(export);
    block_on(l.store.put(saved)).unwrap();
    for id in ["toolu_1", "toolu_2"] {
        l.w.provider.push_tool_call(id, "acme__export", json!({}));
    }
    l.w.provider.push_text("It is held back.");
    l.send("Export.");

    let first = l.w.provider.requests().remove(0);
    assert!(first.tools.iter().all(|t| t.name != "acme__export"));
    for id in ["toolu_1", "toolu_2"] {
        assert_eq!(
            result_of(&l.w, id),
            (crate::engine::links::held_back_result("acme.export"), true)
        );
    }
    assert!(l.client.calls().is_empty(), "nothing reached the server");
    let notices: Vec<_> =
        l.w.cards()
            .into_iter()
            .filter_map(|c| match c.body {
                CardBody::Notification(d) => Some(d),
                _ => None,
            })
            .collect();
    assert_eq!(notices.len(), 1, "not repeated: {notices:?}");
    assert_eq!(
        notices[0].title,
        "Acme's tool export is new and waits for your review, so it is not offered"
    );
    assert_eq!(notices[0].mcp_link, Some(acme()));
}

#[test]
fn listing_the_links_outside_a_turn_refreshes_and_saves_nothing() {
    let l = linked(Size::Medium);
    l.w.clock.advance(crate::link::registry::FRESH_FOR_MS);
    let (listed, probed) = (l.client.listed(), l.client.probed());
    let before = l.store.saved(&acme()).unwrap();

    let due = block_on(l.engine.links_now(&l.w.slug));
    assert!(due.has_link("acme"), "a due cache is offered as it stands");

    let mut failing = before.clone();
    failing.status = LinkStatus::Failing {
        reason: "did not answer in 10 s".into(),
    };
    block_on(l.store.put(failing.clone())).unwrap();
    let left_out = block_on(l.engine.links_now(&l.w.slug));
    assert!(!left_out.has_link("acme"), "a failing link is left out");

    assert_eq!((l.client.listed(), l.client.probed()), (listed, probed));
    assert_eq!(l.store.saved(&acme()), Some(failing), "nothing was saved");
    assert!(l.refreshed.lock().unwrap().is_empty());
}
