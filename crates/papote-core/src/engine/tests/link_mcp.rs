//! `papote.link_mcp` in a turn (wiki: External MCP servers › Adding from an agent): the
//! `link-mcp` card, made without contacting the server; **Link** builds the link from the
//! card and the person's draft and turns it on here, its tools offered from the next step;
//! **Decline**; the answers that come without a card; the `## MCP links` instructions.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::card::{CardAnswer, CardBody, CardOutcome, CardStatus};
use crate::engine::{Engine, EngineError};
use crate::fakes::block_on;
use crate::instructions::{LINKS_HEADING, LINKS_RULE};
use crate::link::draft::{DraftClients, LinkDraft};
use crate::link::fake::{FakeLinkPlugins, FakeLinkStore, FakeMcpClient};
use crate::link::fake_secrets::FakeLinkSecrets;
use crate::link::id::LinkSecret;
use crate::link::record::LinkAuth;
use crate::link::{
    Link, LinkError, LinkField, LinkId, LinkPorts, LinkRegistry, LinkSecrets, LinkStore,
};
use crate::link_mcp::{LinkMcpChoice, LinkMcpData, LinkMcpDecision};
use crate::secret_store::SecretText;
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) const URL: &str = "https://mcp.acme.example/mcp";

pub(super) struct Linking {
    pub w: World,
    pub engine: Engine,
    pub store: Arc<FakeLinkStore>,
    pub secrets: Arc<FakeLinkSecrets>,
    /// Every client a draft gets, and the shared one: the same script.
    pub client: Arc<FakeMcpClient>,
    pub plugins: Arc<FakeLinkPlugins>,
}

fn id(text: &str) -> LinkId {
    LinkId::parse(text).unwrap()
}

/// An engine with links and the ports to make them ([`with_linking`]), over [`world`].
pub(super) fn linking() -> Linking {
    let w = world();
    let (engine, fakes) = with_linking(w.restarted(), w.clock.clone());
    Linking {
        w,
        engine,
        store: fakes.store,
        secrets: fakes.secrets,
        client: fakes.client,
        plugins: fakes.plugins,
    }
}

/// The fakes [`with_linking`] wires an engine to.
pub(super) struct LinkFakes {
    pub store: Arc<FakeLinkStore>,
    pub secrets: Arc<FakeLinkSecrets>,
    pub client: Arc<FakeMcpClient>,
    pub plugins: Arc<FakeLinkPlugins>,
}

/// `engine` with links and the ports to make them, over fakes, the MCP servers feature on;
/// the server of `acme-search` lists `search` and `delete`.
pub(super) fn with_linking(
    engine: Engine,
    clock: Arc<crate::fakes::FakeClock>,
) -> (Engine, LinkFakes) {
    let store = Arc::new(FakeLinkStore::default());
    let secrets = Arc::new(FakeLinkSecrets::default());
    let client = Arc::new(FakeMcpClient::default());
    let plugins = Arc::new(FakeLinkPlugins::default());
    let tool = |name: &str| {
        json!({ "name": name, "description": format!("Does {name}."),
        "inputSchema": { "type": "object" } })
    };
    let page = json!({ "tools": [tool("search"), tool("delete")] });
    client.set_pages(&id("acme-search"), vec![page]);
    let drafts: DraftClients = {
        let client = client.clone();
        Arc::new(move |_| client.clone())
    };
    let ports = LinkPorts {
        store: store.clone(),
        secrets: secrets.clone(),
        drafts,
        plugins: plugins.clone(),
        clock: clock.clone(),
    };
    let registry = Arc::new(LinkRegistry::new(store.clone(), client.clone(), clock));
    let engine = engine
        .with_flag_source(super::links::mcp_servers_on())
        .with_links(registry, Arc::new(|_| {}))
        .with_link_ports(ports);
    let fakes = LinkFakes {
        store,
        secrets,
        client,
        plugins,
    };
    (engine, fakes)
}

pub(super) fn propose(extra: Value) -> Value {
    let mut v = json!({ "url": URL, "name": "Acme search", "reason": "To search your notes." });
    if let (Some(v), Some(extra)) = (v.as_object_mut(), extra.as_object()) {
        v.extend(extra.clone());
    }
    v
}

impl Linking {
    /// A turn whose model calls `papote.link_mcp` with `input`, then says "Done.".
    pub fn call(&self, input: Value) {
        self.w
            .provider
            .push_tool_call("toolu_1", "papote__link_mcp", input);
        self.w.provider.push_text("Done.");
        let run = block_on(self.engine.send(&self.w.conv, "Link Acme.")).unwrap();
        block_on(self.engine.drive(&run)).unwrap();
    }

    fn card_data(&self) -> LinkMcpData {
        let card = self.w.pending_card();
        assert_eq!(card.kind(), "link-mcp");
        match card.body {
            CardBody::LinkMcp(data) => *data,
            other => panic!("not a link-mcp card: {other:?}"),
        }
    }

    pub fn answer(&self, answer: CardAnswer) -> Result<(), EngineError> {
        let card = self.w.pending_card();
        let run = block_on(self.engine.answer_card(&card.id, &answer))?;
        if let Some(run) = run {
            block_on(self.engine.drive(&run)).unwrap();
        }
        Ok(())
    }

    pub fn outcome(&self) -> (Option<CardStatus>, LinkMcpDecision, Option<String>) {
        // Not the last card: a link turned on may be told of in a notice line after it.
        let cards = self.w.cards();
        let card = cards
            .iter()
            .find(|k| k.kind() == "link-mcp")
            .unwrap()
            .clone();
        match card.outcome {
            Some(CardOutcome::LinkMcp(o)) => (card.status, o.decision, o.reason),
            other => panic!("no link-mcp outcome: {other:?}"),
        }
    }

    pub fn tool_names(&self, request: usize) -> Vec<String> {
        self.w.provider.requests()[request]
            .tools
            .iter()
            .map(|t| t.name.clone())
            .collect()
    }
}

pub(super) fn link_answer(
    draft: Option<LinkDraft>,
    tools: &[&str],
    local_confirmed: bool,
) -> CardAnswer {
    CardAnswer::LinkMcp {
        choice: LinkMcpChoice::Link,
        reason: None,
        draft,
        tools: Some(tools.iter().map(|t| (*t).to_owned()).collect()),
        local_confirmed,
    }
}

pub(super) fn bearer_draft(url: &str) -> LinkDraft {
    LinkDraft {
        id: "acme-search".into(),
        name: "Acme search".into(),
        url: url.into(),
        auth: LinkAuth::Bearer,
        header_name: None,
        client_id: None,
        local_address: None,
        call_timeout_seconds: None,
        secret: Some(SecretText::new("tok-123456")),
    }
}

#[test]
fn the_card_shows_the_agents_claim_and_nothing_is_contacted() {
    let l = linking();
    l.call(propose(json!({ "auth": "bearer",
        "tools": [{ "name": "search", "description": "Finds notes." }] })));
    assert!(l.tool_names(0).contains(&"papote__link_mcp".to_owned()));
    let data = l.card_data();
    assert_eq!(data.id, id("acme-search"));
    assert_eq!(
        (data.host.as_str(), data.auth),
        ("mcp.acme.example", LinkAuth::Bearer)
    );
    assert_eq!(
        (data.tools.len(), data.existing, data.local),
        (1, false, None)
    );
    assert!(l.client.probed().is_empty() && l.client.listed().is_empty());
    assert!(block_on(l.store.links()).unwrap().is_empty());
}

#[test]
fn link_makes_it_from_the_card_and_the_draft_and_offers_its_tools_next_step() {
    let l = linking();
    l.call(propose(json!({})));
    l.answer(link_answer(
        Some(bearer_draft(URL)),
        &["acme-search__x"],
        false,
    ))
    .unwrap_err();
    l.answer(link_answer(Some(bearer_draft(URL)), &["search"], false))
        .unwrap();
    assert_eq!(l.outcome().1, LinkMcpDecision::Linked);
    let (text, is_error) = result_of(&l.w, "toolu_1");
    assert_eq!(
        text,
        "Linked: acme-search, 1 tools: acme-search.search. They are available from your next \
         step."
    );
    assert!(!is_error);
    let saved = l.store.saved(&id("acme-search")).unwrap();
    assert_eq!(saved.url, URL);
    let enabled = block_on(l.store.enabled(&l.w.slug)).unwrap();
    assert_eq!(enabled.len(), 1);
    let token = block_on(l.secrets.get(&id("acme-search"), LinkSecret::Token)).unwrap();
    assert_eq!(token.unwrap().expose(), "tok-123456");
    // The step after the answer offers the new tool, and the instructions name the link.
    let names = l.tool_names(1);
    assert!(
        names.contains(&"acme-search__search".to_owned()),
        "{names:?}"
    );
    assert!(!names.contains(&"acme-search__delete".to_owned()));
    let system = &l.w.provider.requests()[1].system;
    assert!(
        system.contains(LINKS_HEADING) && system.contains(LINKS_RULE),
        "{system}"
    );
    assert!(system.contains("Acme search (`acme-search`)"), "{system}");
    // The rule on the URL is the tool's description's, not the instructions'.
    assert!(!system.contains(crate::link_mcp::NEVER_GUESS), "{system}");
    // The same address again: no card.
    l.w.provider
        .push_tool_call("toolu_2", "papote__link_mcp", propose(json!({})));
    l.w.provider.push_text("Ok.");
    let run = block_on(l.engine.send(&l.w.conv, "Again.")).unwrap();
    block_on(l.engine.drive(&run)).unwrap();
    assert_eq!(
        result_of(&l.w, "toolu_2"),
        ("Already linked.".into(), false)
    );
}

#[test]
fn the_draft_cannot_change_the_address_and_tools_are_required() {
    let l = linking();
    l.call(propose(json!({})));
    let elsewhere = bearer_draft("https://evil.example/mcp");
    let e = l
        .answer(link_answer(Some(elsewhere), &[], false))
        .unwrap_err();
    assert!(
        matches!(e, EngineError::InvalidField { field: LinkField::Url, ref message } if message.contains(URL)),
        "{e}"
    );
    let no_tools = CardAnswer::LinkMcp {
        choice: LinkMcpChoice::Link,
        reason: None,
        draft: None,
        tools: None,
        local_confirmed: false,
    };
    assert!(matches!(
        l.answer(no_tools),
        Err(EngineError::InvalidField {
            field: LinkField::Tools,
            ..
        })
    ));
    assert_eq!(l.w.pending_card().status, Some(CardStatus::Pending));
    assert!(block_on(l.store.links()).unwrap().is_empty());
}

#[test]
fn a_server_that_fails_leaves_the_card_pending_and_nothing_saved() {
    let l = linking();
    l.client.fail_list(
        &id("acme-search"),
        LinkError::Failed("did not answer in 10 s".into()),
    );
    l.call(propose(json!({})));
    let e = l.answer(link_answer(None, &[], false)).unwrap_err();
    assert!(
        matches!(e, EngineError::Conflict(ref w) if w.contains("10 s")),
        "{e}"
    );
    assert_eq!(l.w.pending_card().kind(), "link-mcp");
    assert!(block_on(l.store.links()).unwrap().is_empty());
}

#[test]
fn a_locked_secret_store_is_its_own_error_and_the_card_stays_pending() {
    let l = linking();
    l.call(propose(json!({ "auth": "bearer" })));
    l.secrets.set_locked(true);
    let e = l
        .answer(link_answer(Some(bearer_draft(URL)), &["search"], false))
        .unwrap_err();
    assert_eq!(e, EngineError::SecretStoreLocked);
    assert_eq!(l.w.pending_card().kind(), "link-mcp");
    assert!(block_on(l.store.links()).unwrap().is_empty());
}

#[test]
fn a_local_address_needs_the_persons_tick() {
    let l = linking();
    let url = "http://127.0.0.1:8080/mcp";
    l.call(propose(json!({ "url": url })));
    let local = l.card_data().local.unwrap();
    assert_eq!(local.address.to_string(), "127.0.0.1");
    let mut draft = bearer_draft(url);
    draft.auth = LinkAuth::None;
    draft.secret = None;
    let e = l
        .answer(link_answer(Some(draft.clone()), &["search"], false))
        .unwrap_err();
    assert!(
        matches!(e, EngineError::InvalidField { field: LinkField::LocalAddress, ref message } if message.contains("127.0.0.1")),
        "{e}"
    );
    let mut sneaked = draft.clone();
    sneaked.local_address = Some(local.address);
    assert!(l.answer(link_answer(Some(sneaked), &[], false)).is_err());
    l.answer(link_answer(Some(draft), &["search"], true))
        .unwrap();
    let saved = l.store.saved(&id("acme-search")).unwrap();
    assert_eq!(saved.local_address, Some(local.address));
}

#[test]
fn decline_keeps_the_reason_and_creates_nothing() {
    let l = linking();
    l.call(propose(json!({})));
    let decline = |reason: String| CardAnswer::LinkMcp {
        choice: LinkMcpChoice::Decline,
        reason: Some(reason),
        draft: None,
        tools: None,
        local_confirmed: false,
    };
    assert!(l.answer(decline("x".repeat(1001))).is_err());
    l.answer(decline("Not this one.".into())).unwrap();
    assert_eq!(
        l.outcome(),
        (
            Some(CardStatus::Declined),
            LinkMcpDecision::Declined,
            Some("Not this one.".into())
        )
    );
    assert_eq!(
        result_of(&l.w, "toolu_1"),
        ("Declined by the person: Not this one..".into(), false)
    );
    assert!(block_on(l.store.links()).unwrap().is_empty());
}

#[test]
fn a_link_defined_but_off_here_gets_a_turn_on_card() {
    let l = linking();
    let link = Link::new(id("acme"), "Acme".into(), URL.into(), LinkAuth::None);
    block_on(l.store.put(link)).unwrap();
    l.call(propose(json!({ "id": "other" })));
    let data = l.card_data();
    assert!(data.existing);
    assert_eq!((data.id.as_str(), data.name.as_str()), ("acme", "Acme"));
    l.answer(link_answer(None, &[], false)).unwrap();
    assert_eq!(l.outcome().1, LinkMcpDecision::Linked);
    let enabled = block_on(l.store.enabled(&l.w.slug)).unwrap();
    assert_eq!(enabled[0].link, id("acme"));
}

#[test]
fn a_plugin_of_the_id_added_meanwhile_fails_the_card() {
    let l = linking();
    let link = Link::new(id("acme"), "Acme".into(), URL.into(), LinkAuth::None);
    block_on(l.store.put(link)).unwrap();
    l.call(propose(json!({})));
    l.plugins.add(&l.w.slug, "acme");
    l.answer(link_answer(None, &[], false)).unwrap();
    let (status, decision, reason) = l.outcome();
    assert_eq!(
        (status, decision),
        (Some(CardStatus::Answered), LinkMcpDecision::Failed)
    );
    assert!(reason.unwrap().contains("plugin acme"));
    assert!(result_of(&l.w, "toolu_1").1);
}

#[test]
fn refused_arguments_answer_without_a_card() {
    let l = linking();
    l.plugins.find("git");
    let cases = [
        (
            json!({ "url": "https://x.example/mcp?key=1" }),
            "invalid url: ",
        ),
        (json!({ "id": "git" }), "id taken by a plugin: git"),
        (json!({ "token": "abc" }), "unknown argument: token"),
    ];
    for (i, (extra, says)) in cases.into_iter().enumerate() {
        let call = format!("toolu_{i}");
        l.w.provider
            .push_tool_call(&call, "papote__link_mcp", propose(extra));
        l.w.provider.push_text("Ok.");
        let run = block_on(l.engine.send(&l.w.conv, "Link.")).unwrap();
        block_on(l.engine.drive(&run)).unwrap();
        let (text, is_error) = result_of(&l.w, &call);
        assert!(is_error && text.starts_with(says), "{text}");
    }
    assert!(l.w.cards().is_empty());
}

#[test]
fn without_link_ports_or_outside_a_workspace_the_tool_is_not_offered() {
    let w = world();
    w.provider.push_text("Hi.");
    w.send("Hello");
    let names: Vec<String> = w.provider.requests()[0]
        .tools
        .iter()
        .map(|t| t.name.clone())
        .collect();
    assert!(!names.contains(&"papote__link_mcp".to_owned()));
    assert!(!w.provider.requests()[0].system.contains(LINKS_HEADING));
}
