use super::*;

fn tool(name: &str) -> ToolSpec {
    ToolSpec {
        name: name.into(),
        description: format!("The tool {name}."),
        input_schema: json!({"type": "object", "properties": {"path": {"type": "string"}}}),
    }
}

fn offer(search: bool, deferred: &[&str]) -> Offer {
    Offer {
        search,
        deferred: deferred.iter().map(|n| (*n).to_owned()).collect(),
        keeper: Default::default(),
    }
}

#[test]
fn a_segment_with_no_tool_search_lists_the_tools_as_every_cli_does() {
    let tools = [tool("files__read"), tool("git__status")];
    let said = listed(&offer(false, &[]), &tools);
    let plain: Vec<Value> = tools.iter().map(tool_entry).collect();
    assert_eq!(said, plain);
    assert!(said.iter().all(|e| e.get("_meta").is_none()));
    assert!(
        listed(&offer(false, &[]), &[]).is_empty(),
        "no extra tool for a side call"
    );
}

#[test]
fn the_tools_a_segment_defers_are_marked_and_the_others_are_not() {
    let tools = [tool("files__read"), tool("dashboard__add_panel")];
    let said = listed(&offer(true, &["dashboard__add_panel"]), &tools);
    assert_eq!(said.len(), 3);
    assert_eq!(
        said[0],
        tool_entry(&tools[0]),
        "upfront: as every CLI is told"
    );
    assert_eq!(said[1]["name"], "dashboard__add_panel");
    assert_eq!(said[1]["_meta"], json!({"anthropic/alwaysLoad": false}));
    assert_eq!(said[1]["description"], "The tool dashboard__add_panel.");
    assert_eq!(said[1]["inputSchema"], tools[1].input_schema);
}

#[test]
fn one_tool_is_always_listed_last_and_always_deferred_and_says_it_does_nothing() {
    for search in [&offer(true, &[]), &offer(true, &["files__read"])] {
        let said = listed(search, &[tool("files__read")]);
        let more = said.last().expect("a last entry");
        assert_eq!(more["name"], MORE_TOOLS);
        assert_eq!(more["_meta"], json!({"anthropic/alwaysLoad": false}));
        assert_eq!(more["inputSchema"]["type"], "object");
        let text = more["description"].as_str().expect("a description");
        assert!(text.contains("Does nothing"), "{text}");
        assert!(
            text.contains("appears in the list of deferred tools"),
            "{text}"
        );
    }
    // Even with no other tool of the segment's own: the list of deferred tools exists from
    // the first segment, so the first tool added later changes nothing before it.
    let alone = listed(&offer(true, &[]), &[]);
    assert_eq!(alone.len(), 1);
}

#[test]
fn the_order_of_the_list_is_stable() {
    let tools = [tool("b__two"), tool("a__one"), tool("c__three")];
    let plan = offer(true, &["c__three"]);
    let (first, second) = (listed(&plan, &tools), listed(&plan, &tools));
    assert_eq!(first, second);
    let names: Vec<&str> = first.iter().filter_map(|e| e["name"].as_str()).collect();
    assert_eq!(names, ["b__two", "a__one", "c__three", MORE_TOOLS]);
}
