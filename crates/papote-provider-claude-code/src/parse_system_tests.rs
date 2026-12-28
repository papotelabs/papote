use super::*;
use serde_json::json;

fn init_line(tools: &[&str]) -> String {
    json!({"type": "system", "subtype": "init", "session_id": "s", "model": "m",
        "tools": tools, "mcp_servers": [{"name": "papote", "status": "connected"}]})
    .to_string()
}

fn failed_with(out: &[Parsed]) -> Option<&str> {
    match out.first() {
        Some(Parsed::Failed(e)) => Some(e.message.as_str()),
        _ => None,
    }
}

#[test]
fn the_tool_search_is_accepted_only_when_it_was_asked_for() {
    let line = init_line(&["ToolSearch", "mcp__papote__files__read"]);
    let asked = Parser::new(true).feed(&line, 0);
    assert!(matches!(asked[0], Parsed::Init { .. }), "{asked:?}");

    let not_asked = Parser::new(false).feed(&line, 0);
    let said = failed_with(&not_asked).expect("a failure");
    assert!(said.contains("ToolSearch"), "{said}");
    let by_default = Parser::default().feed(&line, 0);
    assert!(failed_with(&by_default).is_some());
}

#[test]
fn any_other_builtin_is_refused_even_when_the_tool_search_was_asked_for() {
    for builtin in ["Bash", "Read", "Task", "ToolSearchX", "toolsearch"] {
        let line = init_line(&["ToolSearch", "mcp__papote__files__read", builtin]);
        let out = Parser::new(true).feed(&line, 0);
        let said = failed_with(&out).unwrap_or_else(|| panic!("{builtin} was accepted"));
        assert!(said.contains(builtin), "{said}");
    }
}

#[test]
fn a_segment_that_asked_for_the_search_may_list_none_of_it() {
    // Claude Code lists it only when it loads tools later: not listing it is no failure.
    let line = init_line(&["mcp__papote__files__read"]);
    assert!(matches!(
        Parser::new(true).feed(&line, 0)[0],
        Parsed::Init { .. }
    ));
}

#[test]
fn deferred_tools_with_no_tool_search_in_init_are_a_claude_too_old() {
    let without = init_line(&["mcp__papote__files__read"]);
    let out = Parser::new(true).with_deferred(true).feed(&without, 0);
    let said = failed_with(&out).expect("a failure");
    assert!(
        said.contains("too old") && said.contains("2.1.358"),
        "{said}"
    );

    // With it listed, or with nothing deferred, the segment goes on.
    let with = init_line(&["ToolSearch", "mcp__papote__files__read"]);
    let out = Parser::new(true).with_deferred(true).feed(&with, 0);
    assert!(matches!(out[0], Parsed::Init { .. }), "{out:?}");
    let out = Parser::new(true).with_deferred(false).feed(&without, 0);
    assert!(matches!(out[0], Parsed::Init { .. }), "{out:?}");
}

#[test]
fn a_compact_boundary_is_read_and_another_subtype_is_not() {
    let boundary = json!({"type": "system", "subtype": "compact_boundary",
        "compact_metadata": {"trigger": "auto", "pre_tokens": 190000}});
    assert_eq!(
        Parser::default().feed(&boundary.to_string(), 0),
        vec![Parsed::Compacted]
    );
    let other = json!({"type": "system", "subtype": "status"});
    assert!(Parser::default().feed(&other.to_string(), 0).is_empty());
}
