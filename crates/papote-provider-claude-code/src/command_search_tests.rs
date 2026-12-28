//! `--tools ToolSearch` and `alwaysLoad`: on for a segment that has tools, off (as before) for
//! one with none.

use super::tests::{args, request, spec_without_env_or_system_file, value_after};
use super::*;
use papote_core::provider::ToolSpec;

fn with_tools(session: SessionStart) -> SegmentRequest {
    let mut r = request(session, "default");
    r.tools = vec![ToolSpec {
        name: "files__read".into(),
        description: "Reads a file.".into(),
        input_schema: serde_json::json!({"type": "object"}),
    }];
    r
}

#[test]
fn a_segment_with_tools_leaves_the_tool_search_on_and_nothing_else() {
    for session in [
        SessionStart::New("u".into()),
        SessionStart::Resume("u".into()),
    ] {
        let request = with_tools(session);
        assert!(searches(&request));
        let a = args(&spec_without_env_or_system_file(&request));
        assert_eq!(value_after(&a, "--tools").as_deref(), Some("ToolSearch"));
        assert_eq!(
            value_after(&a, "--allowedTools").as_deref(),
            Some("mcp__papote")
        );
        assert_eq!(
            value_after(&a, "--permission-mode").as_deref(),
            Some("dontAsk")
        );
    }
}

#[test]
fn a_segment_with_no_tools_runs_as_before() {
    let request = request(SessionStart::New("u".into()), "default");
    assert!(!searches(&request));
    let a = args(&spec_without_env_or_system_file(&request));
    assert_eq!(value_after(&a, "--tools").as_deref(), Some(""));
    assert!(!a.iter().any(|x| x.contains("ToolSearch")));
}

#[test]
fn the_server_loads_its_tools_upfront_only_with_tool_search() {
    let on = mcp_config(4100, "r_1", true);
    assert_eq!(on["mcpServers"]["papote"]["alwaysLoad"], true);
    assert_eq!(on["mcpServers"]["papote"]["type"], "http");
    let off = mcp_config(4100, "r_1", false);
    assert!(off["mcpServers"]["papote"].get("alwaysLoad").is_none());
    let (mut on_without, off) = (on.clone(), off);
    on_without["mcpServers"]["papote"]
        .as_object_mut()
        .map(|o| o.remove("alwaysLoad"));
    assert_eq!(on_without, off, "the rest of the config is the same");
}
