//! MCP servers behind their experimental switch (Settings › Experimental, `mcpServers`, off by
//! default): while it is off a link on in the workspace stays saved but lends no tool and is
//! neither read nor called, `papote.link_mcp` and a card's **Link** are refused with
//! [`MCP_SERVERS_OFF`]; turned on, the links are lent again from the next step.

use super::confirm_notify::result_of;
use super::link_mcp::{Linking, bearer_draft, link_answer, linking, propose};
use super::links::{Linked, acme, linked};
use crate::card::{CardAnswer, CardStatus};
use crate::confirm::ConfirmChoice;
use crate::engine::EngineError;
use crate::experimental::{ExperimentalFlag, ExperimentalFlags, FlagSource};
use crate::fakes::block_on;
use crate::ids::WorkspaceSlug;
use crate::instructions::LINKS_HEADING;
use crate::link::ports::WorkspaceLink;
use crate::link::{Link, LinkError, LinkId, LinkRegistry, LinkStore};
use crate::link_mcp::{LinkMcpChoice, LinkMcpDecision, MCP_SERVERS_OFF};
use crate::permission_items::Size;
use async_trait::async_trait;
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const URL: &str = "https://mcp.acme.example/mcp";

/// The switch as Settings › Experimental holds it, read by the engine at each use.
#[derive(Default)]
struct Switch(AtomicBool);

impl Switch {
    fn set(&self, on: bool) {
        self.0.store(on, Ordering::SeqCst);
    }
}

impl FlagSource for Switch {
    fn flags(&self) -> ExperimentalFlags {
        let on = self.0.load(Ordering::SeqCst);
        ExperimentalFlags::default().with(ExperimentalFlag::McpServers, on)
    }
}

/// `acme` on in `dev`, its tool `search` of `size`, under a switch that starts off.
fn linked_off(size: Size) -> (Linked, Arc<Switch>) {
    let switch = Arc::new(Switch::default());
    let mut l = linked(size);
    l.engine = l.engine.with_flag_source(switch.clone());
    (l, switch)
}

/// An engine that can make links, under a switch that starts off.
fn linking_off() -> (Linking, Arc<Switch>) {
    let switch = Arc::new(Switch::default());
    let mut l = linking();
    l.engine = l.engine.with_flag_source(switch.clone());
    (l, switch)
}

/// The names of the tools the model was offered at its `request`th call.
fn offered(l: &Linked, request: usize) -> Vec<String> {
    l.w.provider.requests()[request]
        .tools
        .iter()
        .map(|t| t.name.clone())
        .collect()
}

#[test]
fn the_switch_is_off_unless_a_flag_source_says_otherwise() {
    assert!(!ExperimentalFlags::default().mcp_servers);
    let w = super::world();
    assert!(!w.engine.mcp_servers_on(), "the engine's default source");
}

#[test]
fn while_off_a_linked_server_lends_no_tool_and_is_not_read() {
    let (l, _switch) = linked_off(Size::Small);
    // Due, so a turn's start would read it again were the feature on.
    l.w.clock.advance(crate::link::registry::FRESH_FOR_MS);
    let (listed, probed) = (l.client.listed(), l.client.probed());
    let saved = l.store.saved(&acme());

    l.w.provider.push_text("Hello.");
    l.send("Hi.");
    let names = offered(&l, 0);
    assert!(!names.iter().any(|n| n.starts_with("acme__")), "{names:?}");
    let system = &l.w.provider.requests()[0].system;
    assert!(!system.contains(LINKS_HEADING), "{system}");
    assert!(!block_on(l.engine.links_now(&l.w.slug)).has_link("acme"));

    // Not connected: nothing read, nothing handed to be refreshed, no notice.
    assert_eq!((l.client.listed(), l.client.probed()), (listed, probed));
    assert!(l.refreshed.lock().unwrap().is_empty());
    assert!(l.w.cards().is_empty());
    // Still saved, and on where it was.
    assert_eq!(l.store.saved(&acme()), saved);
    let on = block_on(l.store.enabled(&l.w.slug)).unwrap();
    assert_eq!(on.len(), 1);
    assert_eq!(on[0].link, acme());
}

#[test]
fn a_call_of_a_links_tool_while_off_reaches_no_server() {
    let (l, _switch) = linked_off(Size::Small);
    l.w.provider
        .push_tool_call("toolu_1", "acme__search", json!({ "q": "plan" }));
    l.w.provider.push_text("It is not there.");
    l.send("Find the plan in Acme.");
    let (_, is_error) = result_of(&l.w, "toolu_1");
    assert!(is_error);
    assert!(l.client.calls().is_empty(), "nothing reached the server");
    assert!(l.w.cards().is_empty(), "no gate card for a tool not lent");
}

#[test]
fn turning_it_on_lends_the_tools_again_and_off_takes_them_back() {
    let (l, switch) = linked_off(Size::Small);
    l.w.provider.push_text("One.");
    l.send("Hi.");
    assert!(!offered(&l, 0).contains(&"acme__search".to_owned()));

    switch.set(true);
    l.w.provider.push_text("Two.");
    l.send("Again.");
    assert!(offered(&l, 1).contains(&"acme__search".to_owned()));
    assert!(block_on(l.engine.links_now(&l.w.slug)).has_link("acme"));

    switch.set(false);
    l.w.provider.push_text("Three.");
    l.send("And again.");
    assert!(!offered(&l, 2).contains(&"acme__search".to_owned()));
}

#[test]
fn turned_off_while_a_call_waits_on_its_card_the_call_is_not_sent() {
    let (l, switch) = linked_off(Size::Medium);
    switch.set(true);
    l.w.provider
        .push_tool_call("toolu_1", "acme__search", json!({ "q": "plan" }));
    l.w.provider.push_text("Could not.");
    l.send("Find the plan in Acme.");
    assert_eq!(l.w.pending_card().kind(), "confirmation");

    switch.set(false);
    l.answer(ConfirmChoice::Confirm);
    assert!(l.client.calls().is_empty(), "nothing reached the server");
    assert!(
        result_of(&l.w, "toolu_1").1,
        "the call's result is an error"
    );
    // The turn's snapshot, taken while on, lends nothing once off.
    let last = l.w.provider.requests().pop().unwrap();
    assert!(last.tools.iter().all(|t| t.name != "acme__search"));
}

/// The links' store, that turns the switch off the first time a turn's start reads the links
/// on in a workspace: the switch is turned off while the turn takes its snapshot.
struct OffWhileRead {
    store: Arc<dyn LinkStore>,
    switch: Arc<Switch>,
    armed: AtomicBool,
}

#[async_trait]
impl LinkStore for OffWhileRead {
    async fn links(&self) -> Result<Vec<Link>, LinkError> {
        self.store.links().await
    }
    async fn link(&self, id: &LinkId) -> Result<Option<Link>, LinkError> {
        self.store.link(id).await
    }
    async fn put(&self, link: Link) -> Result<(), LinkError> {
        self.store.put(link).await
    }
    async fn remove(&self, id: &LinkId) -> Result<(), LinkError> {
        self.store.remove(id).await
    }
    async fn enabled(&self, ws: &WorkspaceSlug) -> Result<Vec<WorkspaceLink>, LinkError> {
        let rows = self.store.enabled(ws).await;
        if self.armed.swap(false, Ordering::SeqCst) {
            self.switch.set(false);
        }
        rows
    }
    async fn on_in(&self, link: &LinkId) -> Result<Vec<WorkspaceSlug>, LinkError> {
        self.store.on_in(link).await
    }
    async fn set_enabled(&self, ws: &WorkspaceSlug, link: &LinkId, on: bool) -> LinkResult {
        self.store.set_enabled(ws, link, on).await
    }
    async fn allow_tool(&self, ws: &WorkspaceSlug, link: &LinkId, tool: &str) -> LinkResult {
        self.store.allow_tool(ws, link, tool).await
    }
    async fn disallow_tools(&self, link: &LinkId, tools: &[String]) -> LinkResult {
        self.store.disallow_tools(link, tools).await
    }
}

type LinkResult = Result<(), LinkError>;

#[test]
fn turned_off_while_a_turn_reads_its_links_the_turn_offers_and_refreshes_none() {
    let (mut l, switch) = linked_off(Size::Small);
    switch.set(true);
    // Due, so the turn's start hands it to be refreshed unless the switch is read again.
    l.w.clock.advance(crate::link::registry::FRESH_FOR_MS);
    let store = Arc::new(OffWhileRead {
        store: l.store.clone(),
        switch: switch.clone(),
        armed: AtomicBool::new(true),
    });
    let registry = Arc::new(LinkRegistry::new(
        store.clone(),
        l.client.clone(),
        l.w.clock.clone(),
    ));
    let seen = l.refreshed.clone();
    let hook = Arc::new(move |ids: Vec<LinkId>| seen.lock().unwrap().extend(ids));
    l.engine =
        l.w.restarted()
            .with_flag_source(switch.clone())
            .with_links(registry, hook);

    l.w.provider.push_text("Hello.");
    l.send("Hi.");
    assert!(!store.armed.load(Ordering::SeqCst), "turned off mid-read");
    assert!(!offered(&l, 0).contains(&"acme__search".to_owned()));
    assert!(l.refreshed.lock().unwrap().is_empty(), "nothing refreshed");
}

#[test]
fn always_allow_on_a_links_card_is_refused_once_off_never_taken_for_a_plugins() {
    let (l, switch) = linked_off(Size::Small);
    switch.set(true);
    l.w.provider
        .push_tool_call("toolu_1", "acme__search", json!({ "q": "a" }));
    l.w.provider.push_text("Done.");
    l.send("Search a.");
    let card = l.w.pending_card();

    switch.set(false);
    let answer = CardAnswer::Confirmation {
        choice: ConfirmChoice::AlwaysAllow,
        reason: None,
        typed: None,
        pick: None,
        options: None,
    };
    let e = block_on(l.engine.answer_card(&card.id, &answer)).unwrap_err();
    assert_eq!(e, EngineError::Conflict(MCP_SERVERS_OFF.into()));
    let rows = block_on(l.store.enabled(&l.w.slug)).unwrap();
    assert!(rows[0].allowed_tools.is_empty(), "nothing allowed");
    assert!(l.client.calls().is_empty(), "nothing reached the server");
}

#[test]
fn link_mcp_is_refused_while_off_and_says_where_the_switch_is() {
    let (l, _switch) = linking_off();
    l.call(propose(json!({})));
    assert_eq!(
        result_of(&l.w, "toolu_1"),
        (MCP_SERVERS_OFF.to_owned(), true)
    );
    assert!(MCP_SERVERS_OFF.contains("Settings › Experimental"));
    assert!(l.w.cards().is_empty(), "no card");
    assert!(l.client.probed().is_empty() && l.client.listed().is_empty());
    assert!(block_on(l.store.links()).unwrap().is_empty());
    // Still offered, so the agent can tell the person why it cannot link.
    assert!(l.tool_names(0).contains(&"papote__link_mcp".to_owned()));
}

#[test]
fn a_cards_link_is_refused_once_off_and_works_once_on_again() {
    let (l, switch) = linking_off();
    switch.set(true);
    l.call(propose(json!({})));
    assert_eq!(l.w.pending_card().kind(), "link-mcp");

    switch.set(false);
    let link = || link_answer(Some(bearer_draft(URL)), &["search"], false);
    let e = l.answer(link()).unwrap_err();
    assert_eq!(e, EngineError::Conflict(MCP_SERVERS_OFF.into()));
    assert_eq!(l.w.pending_card().status, Some(CardStatus::Pending));
    assert!(block_on(l.store.links()).unwrap().is_empty());
    assert!(l.client.listed().is_empty(), "the server was not read");

    switch.set(true);
    l.answer(link()).unwrap();
    assert_eq!(l.outcome().1, LinkMcpDecision::Linked);
    assert!(l.tool_names(1).contains(&"acme-search__search".to_owned()));
}

#[test]
fn a_card_can_still_be_declined_while_off() {
    let (l, switch) = linking_off();
    switch.set(true);
    l.call(propose(json!({})));
    switch.set(false);
    l.answer(CardAnswer::LinkMcp {
        choice: LinkMcpChoice::Decline,
        reason: None,
        draft: None,
        tools: None,
        local_confirmed: false,
    })
    .unwrap();
    assert_eq!(l.outcome().1, LinkMcpDecision::Declined);
}
