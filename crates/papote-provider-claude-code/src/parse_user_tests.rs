use super::*;
use serde_json::json;

fn result_of(content: Value) -> Parsed {
    let line = json!({"type": "user", "message": {"role": "user", "content": [
        {"type": "tool_result", "tool_use_id": "toolu_1", "content": content}]}});
    let mut out = Parser::default().feed(&line.to_string(), 0);
    assert_eq!(out.len(), 1, "{out:?}");
    out.remove(0)
}

fn text_of(content: Value) -> String {
    match result_of(content) {
        Parsed::AgentResult {
            call_id,
            content,
            is_error,
        } => {
            assert_eq!((call_id.as_str(), is_error), ("toolu_1", false));
            content
        }
        other => panic!("{other:?}"),
    }
}

fn reference(wire: &str) -> Value {
    json!({"type": "tool_reference", "tool_name": wire})
}

#[test]
fn a_result_of_tool_references_reads_as_the_tools_loaded_in_papotes_names() {
    let loaded = text_of(json!([reference("mcp__papote__dashboard__add_panel")]));
    assert_eq!(loaded, "Loaded: dashboard.add_panel");
    let two = text_of(json!([
        reference("mcp__papote__dashboard__add_panel"),
        reference("mcp__papote__papote__ask"),
    ]));
    assert_eq!(two, "Loaded: dashboard.add_panel, papote.ask");
}

#[test]
fn a_name_without_the_prefix_is_kept_and_an_empty_one_is_left_out() {
    assert_eq!(
        text_of(json!([reference("Other__tool")])),
        "Loaded: Other.tool"
    );
    assert_eq!(text_of(json!([reference("")])), "");
}

#[test]
fn text_blocks_and_plain_strings_read_as_before() {
    assert_eq!(text_of(json!("done")), "done");
    assert_eq!(
        text_of(json!([{"type": "text", "text": "a"}, {"type": "text", "text": "b"}])),
        "a\nb"
    );
    let both = text_of(json!([
        {"type": "text", "text": "found"},
        reference("mcp__papote__git__status"),
    ]));
    assert_eq!(both, "found\nLoaded: git.status");
    assert_eq!(text_of(json!(null)), "");
}
