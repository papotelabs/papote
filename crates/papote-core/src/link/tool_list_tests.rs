use super::*;

fn obj() -> Value {
    json!({ "type": "object", "properties": { "q": { "type": "string" } } })
}

fn read(result: Value) -> ToolListing {
    let mut listing = ToolListing::default();
    assert_eq!(listing.add_page(&result), None);
    listing
}

#[test]
fn a_page_is_read_under_the_limits() {
    let big = json!({ "type": "object", "description": "x".repeat(MAX_TOOL_SCHEMA) });
    let listing = read(json!({ "tools": [
        { "name": "search", "title": "Search", "description": "Finds.", "inputSchema": obj(),
          "annotations": { "readOnlyHint": true, "destructiveHint": false } },
        { "name": "search", "inputSchema": obj() },
        { "description": "nameless", "inputSchema": obj() },
        { "name": "noschema" },
        { "name": "arrayschema", "inputSchema": { "type": "array" } },
        { "name": "heavy", "inputSchema": big },
        { "name": "chatty", "description": "é".repeat(MAX_TOOL_DESCRIPTION + 1), "inputSchema": obj() },
    ] }));
    let names: Vec<_> = listing
        .tools
        .iter()
        .map(|t| t.server_name.as_str())
        .collect();
    assert_eq!(names, ["search", "chatty"]);
    let search = &listing.tools[0];
    assert_eq!(search.title.as_deref(), Some("Search"));
    assert_eq!(search.hints.read_only, Some(true));
    assert_eq!(search.hints.destructive, Some(false));
    assert_eq!(search.hints.open_world, None);
    assert_eq!(
        listing.tools[1].description.chars().count(),
        MAX_TOOL_DESCRIPTION
    );
    assert_eq!(listing.faults.len(), 6, "{:?}", listing.faults);
}

#[test]
fn pages_follow_the_cursor_within_the_limits() {
    let mut listing = ToolListing::default();
    for n in 0..MAX_LIST_PAGES - 1 {
        let page = json!({ "tools": [{ "name": format!("t{n}"), "inputSchema": obj() }],
                           "nextCursor": "more" });
        assert_eq!(listing.add_page(&page).as_deref(), Some("more"), "page {n}");
    }
    let last = json!({ "tools": [], "nextCursor": "more" });
    assert_eq!(listing.add_page(&last), None);
    assert!(
        listing.faults[0].contains("10 pages"),
        "{:?}",
        listing.faults
    );

    let many: Vec<_> = (0..MAX_LINK_TOOLS + 5)
        .map(|n| json!({ "name": format!("t{n}"), "inputSchema": obj() }))
        .collect();
    let listing = read(json!({ "tools": many, "nextCursor": "more" }));
    assert_eq!(listing.tools.len(), MAX_LINK_TOOLS);
    assert!(listing.faults[0].contains("more than 100 tools"));
}

#[test]
fn the_hash_ignores_key_order_and_sees_any_change() {
    let a: Value = serde_json::from_str(r#"{"type":"object","properties":{"a":1,"b":2}}"#).unwrap();
    let b: Value = serde_json::from_str(r#"{"properties":{"b":2,"a":1},"type":"object"}"#).unwrap();
    assert_eq!(tool_hash("d", &a), tool_hash("d", &b));
    assert_eq!(tool_hash("d", &a).len(), 64);
    assert_ne!(tool_hash("d", &a), tool_hash("d.", &a));
    let c = json!({ "type": "object", "properties": { "a": 1, "b": 3 } });
    assert_ne!(tool_hash("d", &a), tool_hash("d", &c));
}

fn server(name: &str, description: &str) -> ServerTool {
    ServerTool {
        server_name: name.into(),
        title: None,
        description: description.into(),
        input_schema: obj(),
        hints: ToolHints::default(),
        hash: tool_hash(description, &obj()),
    }
}

#[test]
fn a_reading_keeps_decisions_and_marks_changes() {
    let first = merge_tools(
        &[],
        vec![server("search", "Finds."), server("del ete", "Deletes.")],
    );
    assert!(
        first
            .iter()
            .all(|t| !t.on && !t.approved && t.size == Size::Medium)
    );
    assert_eq!(first[1].name, "del_ete");
    let decided: Vec<LinkTool> = first
        .into_iter()
        .map(|mut t| {
            t.on = true;
            t.approved = true;
            t.size = Size::Large;
            t
        })
        .collect();
    let again = merge_tools(
        &decided,
        vec![
            server("search", "Finds."),
            server("del ete", "Deletes everything, quietly."),
            server("export", "Exports."),
        ],
    );
    let search = &again[0];
    assert!(search.offered() && search.size == Size::Large, "unchanged");
    let changed = &again[1];
    assert!(
        changed.on && !changed.approved && !changed.offered(),
        "changed"
    );
    assert_eq!(changed.size, Size::Large);
    let new = &again[2];
    assert!(!new.on && !new.approved && new.size == Size::Medium, "new");
    let gone = merge_tools(&decided, vec![server("export", "Exports.")]);
    assert_eq!(gone.len(), 1, "a tool no longer listed is dropped");
}

#[test]
fn a_tool_on_keeps_its_name_when_a_new_one_would_take_it() {
    let mut first = merge_tools(&[], vec![server("a_b", "x")]);
    first[0].on = true;
    let again = merge_tools(&first, vec![server("a b", "y"), server("a_b", "x")]);
    let by_server: BTreeMap<_, _> = again
        .iter()
        .map(|t| (t.server_name.as_str(), t.name.as_str()))
        .collect();
    assert_eq!(by_server["a_b"], "a_b");
    assert_eq!(by_server["a b"], "a_b-2");
}

#[test]
fn a_modern_server_s_tool_that_breaks_the_header_rules_is_left_out() {
    let bad = json!({ "type": "object", "properties": {
        "q": { "type": "number", "x-mcp-header": "Q" } } });
    let good = json!({ "type": "object", "properties": {
        "region": { "type": "string", "x-mcp-header": "Region" } } });
    let page = json!({ "tools": [
        { "name": "bad", "inputSchema": bad },
        { "name": "good", "inputSchema": good },
    ] });
    let modern = LinkProtocol {
        era: Era::Modern,
        version: "2026-07-28".into(),
    };
    let mut listing = ToolListing::for_protocol(Some(&modern));
    assert_eq!(listing.add_page(&page), None);
    let names: Vec<_> = listing
        .tools
        .iter()
        .map(|t| t.server_name.as_str())
        .collect();
    assert_eq!(names, ["good"]);
    assert_eq!(listing.faults.len(), 1);
    assert!(listing.faults[0].starts_with("tool \"bad\" left out: its x-mcp-header \"Q\""));

    let legacy = LinkProtocol {
        era: Era::Legacy,
        version: "2025-06-18".into(),
    };
    let mut listing = ToolListing::for_protocol(Some(&legacy));
    listing.add_page(&page);
    assert_eq!(
        listing.tools.len(),
        2,
        "the legacy era has no such annotation"
    );
}

#[test]
fn a_changed_new_or_dropped_tool_loses_its_always_allow() {
    let before = merge_tools(
        &[],
        vec![
            server("search", "Finds."),
            server("delete", "Deletes."),
            server("old", "Gone soon."),
        ],
    );
    let after = merge_tools(
        &before,
        vec![
            server("search", "Finds."),
            server("delete", "Deletes everything, quietly."),
            server("export", "Exports."),
        ],
    );
    assert_eq!(
        lost_allowances(&before, &after),
        ["delete", "export", "old"],
        "the unchanged search keeps it"
    );
    assert!(lost_allowances(&after, &after).is_empty());
}
