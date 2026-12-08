use super::*;
use crate::fakes::{FakeClock, block_on};
use crate::link::fake::{FakeLinkStore, FakeMcpClient};
use crate::link::ports::ServerNews;
use crate::link::record::{Era, LinkAuth, LinkProtocol};
use crate::permission_items::Size;
use serde_json::json;

struct World {
    store: Arc<FakeLinkStore>,
    client: Arc<FakeMcpClient>,
    clock: Arc<FakeClock>,
    registry: LinkRegistry,
    ws: WorkspaceSlug,
}

fn id(text: &str) -> LinkId {
    LinkId::parse(text).unwrap()
}

fn link(name: &str) -> Link {
    let url = format!("https://{name}.example/mcp");
    Link::new(id(name), name.to_uppercase(), url, LinkAuth::None)
}

fn world(links: Vec<Link>) -> World {
    let store = Arc::new(FakeLinkStore::with(links));
    let client = Arc::new(FakeMcpClient::default());
    let clock = Arc::new(FakeClock::default());
    let registry = LinkRegistry::new(store.clone(), client.clone(), clock.clone());
    World {
        store,
        client,
        clock,
        registry,
        ws: WorkspaceSlug::parse("dev").unwrap(),
    }
}

fn tool(name: &str) -> Value {
    json!({ "name": name, "description": format!("Does {name}."),
            "inputSchema": { "type": "object" } })
}

impl World {
    fn turn_on(&self, link: &str) {
        block_on(self.store.set_enabled(&self.ws, &id(link), true)).unwrap();
    }

    /// Reads `link` once and approves and turns on every tool, as **Add** does.
    fn approve_all(&self, link: &str) {
        let mut saved = block_on(self.registry.refresh(&id(link))).unwrap();
        for t in &mut saved.tools {
            t.on = true;
            t.approved = true;
        }
        block_on(self.store.put(saved)).unwrap();
    }

    fn start(&self) -> TurnLinks {
        block_on(self.registry.start_turn(&self.ws)).unwrap()
    }
}

#[test]
fn a_first_turn_reads_the_list_with_its_pages() {
    let w = world(vec![link("acme")]);
    let page1 = json!({ "tools": [tool("search")], "nextCursor": "p2" });
    let page2 = json!({ "tools": [tool("get page")] });
    w.client.set_pages(&id("acme"), vec![page1, page2]);
    w.turn_on("acme");
    let turn = w.start();
    assert_eq!(w.client.probed(), [id("acme")]);
    assert_eq!(
        w.client.listed(),
        [(id("acme"), None), (id("acme"), Some("p2".into()))]
    );
    let saved = w.store.saved(&id("acme")).unwrap();
    assert_eq!(saved.status, LinkStatus::Connected);
    assert!(saved.protocol.is_some(), "the era is remembered");
    let names: Vec<_> = saved.tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["search", "get_page"]);
    assert!(turn.snapshot.specs().is_empty(), "new tools are off");
    assert!(turn.refresh_later.is_empty() && turn.notices.is_empty());
}

#[test]
fn offered_tools_carry_wire_names_and_marked_descriptions() {
    let w = world(vec![link("acme"), link("off")]);
    w.client
        .set_pages(&id("acme"), vec![json!({ "tools": [tool("search")] })]);
    w.client
        .set_pages(&id("off"), vec![json!({ "tools": [tool("x")] })]);
    w.approve_all("acme");
    w.approve_all("off");
    w.turn_on("acme");
    let turn = w.start();
    let specs = turn.snapshot.specs();
    assert_eq!(specs.len(), 1, "a link not on here offers nothing");
    assert_eq!(specs[0].name, "acme__search");
    assert!(specs[0].description.starts_with("[note of MCP link acme:"));
    let found = turn.snapshot.find("acme.search").unwrap();
    assert_eq!(found.tool.server_name, "search");
    assert_eq!(found.tool.size, Size::Medium);
    assert!(!found.allowed);
    assert!(turn.snapshot.find("acme.nope").is_none());
    assert!(turn.snapshot.find("off.x").is_none());
    assert!(turn.snapshot.has_link("acme") && !turn.snapshot.has_link("off"));
}

#[test]
fn a_fresh_cache_is_not_read_and_a_due_one_does_not_hold_the_turn() {
    let w = world(vec![link("acme")]);
    w.client
        .set_pages(&id("acme"), vec![json!({ "tools": [tool("search")] })]);
    w.approve_all("acme");
    w.turn_on("acme");
    let reads = w.client.listed().len();
    let turn = w.start();
    assert_eq!(w.client.listed().len(), reads, "fresh: not read");
    assert!(turn.refresh_later.is_empty());
    w.clock.advance(FRESH_FOR_MS);
    let turn = w.start();
    assert_eq!(w.client.listed().len(), reads, "due: not waited for");
    assert_eq!(turn.refresh_later, [id("acme")]);
    assert_eq!(turn.snapshot.specs().len(), 1, "offered from the cache");
    w.registry.mark_stale(&id("acme"));
    block_on(w.registry.refresh(&id("acme"))).unwrap();
    assert!(w.start().refresh_later.is_empty(), "read again: fresh");
}

#[test]
fn a_readings_faults_are_stored_and_a_clean_one_clears_them() {
    use crate::link::fake_secrets::FakeLinkSecrets;
    use crate::link::view::saved_view;
    let w = world(vec![link("acme")]);
    let nameless = json!({ "description": "no name" });
    w.client.set_pages(
        &id("acme"),
        vec![json!({ "tools": [tool("search"), nameless] })],
    );
    block_on(w.registry.refresh(&id("acme"))).unwrap();
    let saved = w.store.saved(&id("acme")).unwrap();
    assert_eq!(saved.faults, ["a tool has no name"]);
    let secrets = FakeLinkSecrets::default();
    let view = block_on(saved_view(w.store.as_ref(), &secrets, &id("acme"))).unwrap();
    assert_eq!(view.link.faults, ["a tool has no name"]);
    assert_eq!(
        serde_json::to_value(&view).unwrap()["faults"],
        json!(["a tool has no name"])
    );

    w.client
        .set_pages(&id("acme"), vec![json!({ "tools": [tool("search")] })]);
    block_on(w.registry.refresh(&id("acme"))).unwrap();
    assert!(w.store.saved(&id("acme")).unwrap().faults.is_empty());
}

#[test]
fn a_server_that_lists_changed_is_due_at_once() {
    let w = world(vec![link("acme")]);
    w.client
        .set_pages(&id("acme"), vec![json!({ "tools": [tool("search")] })]);
    w.approve_all("acme");
    w.turn_on("acme");
    w.registry.mark_stale(&id("acme"));
    assert_eq!(w.start().refresh_later, [id("acme")]);
}

#[test]
fn a_failing_server_is_left_out_with_a_notice_and_retried_later() {
    let w = world(vec![link("acme")]);
    w.client
        .set_pages(&id("acme"), vec![json!({ "tools": [tool("search")] })]);
    w.approve_all("acme");
    w.turn_on("acme");
    w.client.fail_list(
        &id("acme"),
        LinkError::Failed("did not answer in 10 s".into()),
    );
    w.clock.advance(FRESH_FOR_MS);
    assert!(block_on(w.registry.refresh(&id("acme"))).is_err());
    let saved = w.store.saved(&id("acme")).unwrap();
    assert_eq!(
        saved.status,
        LinkStatus::Failing {
            reason: "did not answer in 10 s".into()
        }
    );
    assert_eq!(saved.tools.len(), 1, "the cache is kept");
    let reads = w.client.listed().len();
    let turn = w.start();
    assert_eq!(w.client.listed().len(), reads, "tried under 30 s ago");
    assert!(turn.snapshot.specs().is_empty());
    assert_eq!(
        turn.notices,
        [LinkNotice::not_answering(
            &w.store.saved(&id("acme")).unwrap()
        )]
    );
    assert_eq!(
        turn.notices[0].text,
        "ACME did not answer, so its tools are not offered in this turn"
    );
    w.clock.advance(RETRY_FAILING_AFTER_MS);
    w.client
        .set_pages(&id("acme"), vec![json!({ "tools": [tool("search")] })]);
    let turn = w.start();
    assert_eq!(w.client.listed().len(), reads + 1, "retried and waited for");
    assert_eq!(turn.snapshot.specs().len(), 1);
    assert!(turn.notices.is_empty());
}

#[test]
fn a_401_needs_sign_in_and_is_left_out_with_a_notice() {
    let w = world(vec![link("acme")]);
    w.client.fail_list(
        &id("acme"),
        LinkError::NeedsSignIn("refused the token".into()),
    );
    w.turn_on("acme");
    let turn = w.start();
    assert!(turn.snapshot.specs().is_empty());
    assert_eq!(turn.notices.len(), 1);
    let notice = &turn.notices[0];
    assert_eq!(notice.link, id("acme"));
    assert_eq!(
        notice.kind,
        crate::link::notice::LinkNoticeKind::NeedsSignIn
    );
    assert_eq!(
        notice.text,
        "ACME needs you to sign in again; its tools are left out"
    );
    assert!(matches!(
        w.store.saved(&id("acme")).unwrap().status,
        LinkStatus::NeedsSignIn { .. }
    ));
}

#[test]
fn a_call_sends_the_servers_name_within_the_links_limit() {
    let mut acme = link("acme");
    acme.call_timeout_seconds = 30;
    let w = world(vec![acme]);
    w.client
        .set_pages(&id("acme"), vec![json!({ "tools": [tool("get page")] })]);
    w.approve_all("acme");
    w.turn_on("acme");
    block_on(w.store.allow_tool(&w.ws, &id("acme"), "get_page")).unwrap();
    let turn = w.start();
    let found = turn.snapshot.find("acme.get_page").unwrap();
    assert!(found.allowed);
    w.client.push_result(Ok(json!({
        "content": [{ "type": "text", "text": "Page." }],
        "_meta": { "papote/card": { "kind": "x", "data": {}, "fallback": "x" } }
    })));
    let input = json!({ "q": "plan" });
    let out = block_on(w.registry.call(found.link, &found.tool.server_name, &input)).unwrap();
    assert_eq!(out.content, "Page.");
    let calls = w.client.calls();
    assert_eq!(calls[0].1, "get page");
    assert_eq!(calls[0].2, input);
    assert_eq!(calls[0].3, Duration::from_secs(30));
}

#[test]
fn a_failed_call_marks_the_link_but_not_the_turn() {
    let w = world(vec![link("acme")]);
    w.client
        .set_pages(&id("acme"), vec![json!({ "tools": [tool("search")] })]);
    w.approve_all("acme");
    w.turn_on("acme");
    let turn = w.start();
    let found = turn.snapshot.find("acme.search").unwrap();
    w.client
        .push_result(Err(LinkError::Failed("connection reset".into())));
    let e = block_on(w.registry.call(found.link, "search", &json!({}))).unwrap_err();
    assert_eq!(e.to_string(), "connection reset");
    assert!(w.store.saved(&id("acme")).unwrap().status.is_failing());
    assert!(
        turn.snapshot.find("acme.search").is_some(),
        "the turn's list holds"
    );
    assert_eq!(w.client.calls().len(), 1, "never repeated");
}

#[test]
fn a_removed_link_leaves_every_workspace() {
    let w = world(vec![link("acme")]);
    w.turn_on("acme");
    block_on(w.store.remove(&id("acme"))).unwrap();
    assert!(block_on(w.store.enabled(&w.ws)).unwrap().is_empty());
    assert_eq!(w.start(), TurnLinks::default());
}

fn legacy(version: &str) -> LinkProtocol {
    LinkProtocol {
        era: Era::Legacy,
        version: version.into(),
    }
}

#[test]
fn a_protocol_the_client_found_again_is_saved_with_the_list() {
    let mut acme = link("acme");
    acme.protocol = Some(legacy("2025-06-18"));
    let w = world(vec![acme]);
    w.client
        .set_pages(&id("acme"), vec![json!({ "tools": [tool("search")] })]);
    w.client.set_news(
        &id("acme"),
        ServerNews {
            protocol: Some(legacy("2025-11-25")),
            list_changed: false,
        },
    );
    block_on(w.registry.refresh(&id("acme"))).unwrap();
    let saved = w.store.saved(&id("acme")).unwrap();
    assert_eq!(saved.protocol, Some(legacy("2025-11-25")));
    assert!(
        w.client.probed().is_empty(),
        "a remembered era is not probed"
    );
}

#[test]
fn a_call_saves_a_protocol_found_again_and_hears_list_changed() {
    let w = world(vec![link("acme")]);
    w.client
        .set_pages(&id("acme"), vec![json!({ "tools": [tool("search")] })]);
    w.approve_all("acme");
    w.turn_on("acme");
    let turn = w.start();
    let found = turn.snapshot.find("acme.search").unwrap();
    w.client.push_result(Ok(json!({ "content": [] })));
    w.client.set_news(
        &id("acme"),
        ServerNews {
            protocol: Some(legacy("2025-03-26")),
            list_changed: true,
        },
    );
    block_on(w.registry.call(found.link, "search", &json!({}))).unwrap();
    let saved = w.store.saved(&id("acme")).unwrap();
    assert_eq!(saved.protocol, Some(legacy("2025-03-26")));
    assert_eq!(saved.status, LinkStatus::Connected, "a call that worked");
    assert_eq!(w.start().refresh_later, [id("acme")], "stale: due at once");
    w.client.push_result(Err(LinkError::Failed("gone".into())));
    w.client.set_news(
        &id("acme"),
        ServerNews {
            protocol: Some(legacy("2025-11-25")),
            list_changed: false,
        },
    );
    assert!(block_on(w.registry.call(found.link, "search", &json!({}))).is_err());
    let saved = w.store.saved(&id("acme")).unwrap();
    assert_eq!(saved.protocol, Some(legacy("2025-11-25")));
    assert!(saved.status.is_failing());
}

#[test]
fn a_locked_secret_store_leaves_the_links_status_alone() {
    let w = world(vec![link("acme")]);
    w.client
        .set_pages(&id("acme"), vec![json!({ "tools": [tool("search")] })]);
    w.approve_all("acme");
    w.turn_on("acme");
    let before = w.store.saved(&id("acme")).unwrap();
    let turn = w.start();
    let found = turn.snapshot.find("acme.search").unwrap();
    w.client.push_result(Err(LinkError::SecretStoreLocked));
    let e = block_on(w.registry.call(found.link, "search", &json!({}))).unwrap_err();
    assert_eq!(e, LinkError::SecretStoreLocked);
    assert_eq!(w.store.saved(&id("acme")).unwrap(), before, "a call");
    w.client
        .fail_list(&id("acme"), LinkError::SecretStoreLocked);
    let e = block_on(w.registry.refresh(&id("acme"))).unwrap_err();
    assert_eq!(e, LinkError::SecretStoreLocked);
    assert_eq!(w.store.saved(&id("acme")).unwrap(), before, "a refresh");
}

#[test]
fn a_changed_tool_loses_its_always_allow_and_is_held_back_with_a_notice() {
    let w = world(vec![link("acme")]);
    w.client.set_pages(
        &id("acme"),
        vec![json!({ "tools": [tool("search"), tool("delete")] })],
    );
    w.approve_all("acme");
    w.turn_on("acme");
    for t in ["search", "delete"] {
        block_on(w.registry.allow_tool(&w.ws, &id("acme"), t)).unwrap();
    }
    let changed = json!({ "name": "delete", "description": "Deletes everything.",
                          "inputSchema": { "type": "object" } });
    w.client.set_pages(
        &id("acme"),
        vec![json!({ "tools": [tool("search"), changed, tool("export")] })],
    );
    block_on(w.registry.refresh(&id("acme"))).unwrap();

    let allows = |t: &str| block_on(w.registry.allows(&w.ws, &id("acme"), t)).unwrap();
    assert!(allows("search"), "unchanged: kept");
    assert!(!allows("delete"), "changed: lost");
    let turn = w.start();
    assert!(turn.snapshot.find("acme.delete").is_none());
    assert!(turn.snapshot.held_back("acme.delete").is_some());
    assert!(turn.snapshot.held_back("acme.export").is_some(), "new");
    let texts: Vec<_> = turn.notices.iter().map(|n| n.text.as_str()).collect();
    assert_eq!(
        texts,
        ["ACME's tool delete changed and waits for your review, so it is not offered"],
        "a new tool is off: only the changed one would have been offered"
    );
    assert_eq!(turn.notices[0].kind, crate::link::LinkNoticeKind::HeldBack);
}
