//! `papote.link_mcp`'s checks, the card's data and the result text.

#![allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test

use super::*;
use crate::link::local::LocalKind;
use crate::link::record::LinkTool;
use serde_json::json;

fn call() -> Value {
    json!({ "url": "https://mcp.acme.example/mcp", "name": " Acme search ",
            "reason": " To search your notes. " })
}

fn with(key: &str, value: Value) -> Value {
    let mut v = call();
    v[key] = value;
    v
}

#[test]
fn a_call_is_read_trimmed_and_never_needs_a_secret() {
    let args = parse_link_mcp(&call()).unwrap();
    assert_eq!(args.name, "Acme search");
    assert_eq!(args.reason, "To search your notes.");
    assert_eq!((args.id, args.auth, args.tools.len()), (None, None, 0));
    let schema = link_mcp_schema();
    assert_eq!(schema["additionalProperties"], false);
    let props: Vec<&String> = schema["properties"].as_object().unwrap().keys().collect();
    assert_eq!(props.len(), ARGUMENTS.len());
    for p in props {
        assert!(ARGUMENTS.contains(&p.as_str()), "{p}");
        assert!(!["token", "secret", "password", "header"].contains(&p.as_str()));
    }
}

#[test]
fn an_address_with_a_key_or_not_https_is_refused_with_the_rule() {
    for (url, why) in [
        ("https://mcp.acme.example/mcp?key=1", "query"),
        ("https://me:pw@mcp.acme.example/mcp", "user or a password"),
        ("http://mcp.acme.example/mcp", "http://"),
        ("ftp://mcp.acme.example/", "https://"),
        ("http://10.0.0.5/mcp", "http://"),
        ("https://169.254.169.254/", "link-local"),
    ] {
        let e = parse_link_mcp(&with("url", json!(url))).unwrap_err();
        assert!(e.starts_with("invalid url: "), "{url}: {e}");
        assert!(e.contains(why), "{url}: {e}");
        assert!(e.ends_with(NEVER_GUESS), "{e}");
    }
    // A local literal host is the card's question, not a refusal.
    for url in [
        "https://10.0.0.5/mcp",
        "http://127.0.0.1:8080/mcp",
        "http://localhost/mcp",
    ] {
        assert!(parse_link_mcp(&with("url", json!(url))).is_ok(), "{url}");
    }
}

#[test]
fn the_other_arguments_are_checked() {
    let e = parse_link_mcp(&with("token", json!("abc"))).unwrap_err();
    assert!(e.starts_with("unknown argument: token"), "{e}");
    let e = parse_link_mcp(&with("id", json!("Acme_1"))).unwrap_err();
    assert!(e.starts_with("invalid id: "), "{e}");
    let e = parse_link_mcp(&with("id", json!("papote"))).unwrap_err();
    assert!(e.contains("reserved"), "{e}");
    assert!(parse_link_mcp(&with("name", json!("  "))).is_err());
    assert!(parse_link_mcp(&with("name", json!("a\nb"))).is_err());
    assert!(parse_link_mcp(&with("reason", json!("x".repeat(301)))).is_err());
    assert!(parse_link_mcp(&with("auth", json!("basic"))).is_err());
    let many: Vec<Value> = (0..21)
        .map(|i| json!({ "name": format!("t{i}") }))
        .collect();
    assert!(parse_link_mcp(&with("tools", json!(many))).is_err());
    let long = json!([{ "name": "t", "description": "d".repeat(501) }]);
    assert!(parse_link_mcp(&with("tools", long)).is_err());
    let extra = json!([{ "name": "t", "secret": "x" }]);
    assert!(parse_link_mcp(&with("tools", extra)).is_err());
    let ok = parse_link_mcp(&with(
        "tools",
        json!([{ "name": " search ", "description": "  " }]),
    ))
    .unwrap();
    assert_eq!(
        ok.tools,
        [ClaimedTool {
            name: "search".into(),
            description: None
        }]
    );
}

#[test]
fn an_id_is_made_from_the_name_and_kept_free() {
    let id = |s: &str| id_from_name(s).map(|i| i.to_string());
    assert_eq!(id("Acme search"), Some("acme-search".into()));
    assert_eq!(id("  2 Notes!! (beta) "), Some("notes-beta".into()));
    assert_eq!(id("Été"), Some("t".into()));
    assert_eq!(id("123"), None);
    assert_eq!(id("Papote"), None, "reserved");
    assert_eq!(id(&"a".repeat(40)).unwrap().len(), 24);
    let base = LinkId::parse("acme").unwrap();
    assert_eq!(free_id(&base, |_| true), Some(base.clone()));
    let taken = ["acme", "acme-2"];
    let free = free_id(&base, |i| !taken.contains(&i.as_str())).unwrap();
    assert_eq!(free.as_str(), "acme-3");
    let long = LinkId::parse(&"b".repeat(24)).unwrap();
    let free = free_id(&long, |i| i.as_str() != long.as_str()).unwrap();
    assert_eq!(free.as_str(), format!("{}-2", "b".repeat(22)));
    assert_eq!(free_id(&base, |_| false), None);
}

#[test]
fn the_card_shows_the_host_the_claim_and_a_local_address_to_confirm() {
    let mut v = with("url", json!("https://10.0.0.5:8080/mcp"));
    v["auth"] = json!("bearer");
    v["tools"] = json!([{ "name": "search", "description": "Finds pages." }]);
    let args = parse_link_mcp(&v).unwrap();
    let data = LinkMcpData::proposed(&args, LinkId::parse("acme").unwrap());
    assert_eq!(data.host, "10.0.0.5");
    assert_eq!(data.auth, LinkAuth::Bearer);
    assert_eq!(data.local.unwrap().kind, LocalKind::Private);
    assert!(!data.existing);
    assert_eq!(
        data.fallback(),
        "Proposal to link the MCP server Acme search (10.0.0.5): To search your notes."
    );
    let saved = serde_json::to_value(&data).unwrap();
    assert_eq!(
        saved["tools"],
        json!([{ "name": "search", "description": "Finds pages." }])
    );
    assert_eq!(saved["local"]["kind"], "private");
    assert_eq!(serde_json::from_value::<LinkMcpData>(saved).unwrap(), data);
    let public = LinkMcpData::proposed(&parse_link_mcp(&call()).unwrap(), data.id.clone());
    assert_eq!(
        (public.host.as_str(), public.local),
        ("mcp.acme.example", None)
    );
}

#[test]
fn an_existing_links_card_shows_its_own_fields_and_offered_tools() {
    let mut link = Link::new(
        LinkId::parse("acme").unwrap(),
        "Acme".into(),
        "https://mcp.acme.example/mcp".into(),
        LinkAuth::Header,
    );
    let tool = |name: &str, on: bool| LinkTool {
        server_name: name.into(),
        name: name.into(),
        title: None,
        description: format!("\n  Does {name}.\nMore."),
        input_schema: json!({ "type": "object" }),
        hints: Default::default(),
        hash: String::new(),
        approved: true,
        on,
        size: crate::permission_items::Size::Medium,
    };
    link.tools = vec![tool("search", true), tool("delete", false)];
    let data = LinkMcpData::existing(&link, "To search.");
    assert!(data.existing);
    assert_eq!(data.auth, LinkAuth::Header);
    assert_eq!(
        data.tools,
        [ClaimedTool {
            name: "search".into(),
            description: Some("Does search.".into())
        }]
    );
}

#[test]
fn the_result_says_what_became_of_the_card() {
    let data = LinkMcpData::proposed(
        &parse_link_mcp(&call()).unwrap(),
        LinkId::parse("acme").unwrap(),
    );
    let out = |decision, reason: Option<&str>, tools: &[&str]| LinkMcpOutcome {
        decision,
        reason: reason.map(str::to_owned),
        tools: tools.iter().map(|t| (*t).to_owned()).collect(),
    };
    let linked = out(LinkMcpDecision::Linked, None, &["acme.search", "acme.get"]);
    assert_eq!(
        result_text(&data, &linked),
        (
            "Linked: acme, 2 tools: acme.search, acme.get. They are available from your next \
             step."
                .into(),
            false
        )
    );
    let declined = out(LinkMcpDecision::Declined, None, &[]);
    assert_eq!(
        result_text(&data, &declined).0,
        "Declined by the person: no reason given."
    );
    let failed = out(LinkMcpDecision::Failed, Some("a plugin acme is added"), &[]);
    assert_eq!(
        result_text(&data, &failed),
        ("link failed: a plugin acme is added".into(), true)
    );
}

#[test]
fn same_url_compares_parsed_addresses() {
    assert!(same_url(
        "https://MCP.acme.example/mcp",
        "https://mcp.acme.example:443/mcp"
    ));
    assert!(!same_url(
        "https://mcp.acme.example/mcp",
        "https://mcp.acme.example/mcp/"
    ));
}
