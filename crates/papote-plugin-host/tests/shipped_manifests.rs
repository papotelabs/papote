//! Here rather than beside the parser: papote-core does no IO, and reading the plugins folder is
//! IO. Every plugin Papote ships is written in the current manifest form: `permissions` a list of
//! items, `tools` a map with sizes, no `confirm`. None needs the reader's conversion (which
//! warns), and the sizes are the ones the older `confirm` marks gave.

use papote_core::permission_items::Size;
use papote_core::plugin::manifest::parse;
use std::path::PathBuf;

fn plugins() -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("the plugins folder is in the repository") {
        let path = entry.expect("a readable entry").path().join("plugin.json");
        if let Ok(text) = std::fs::read_to_string(&path) {
            let name = path
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push((name, text));
        }
    }
    out
}

#[test]
fn every_shipped_plugin_loads_with_no_warning_about_its_permissions_or_tools() {
    let all = plugins();
    assert!(all.len() >= 15, "found {} plugins", all.len());
    for (name, text) in all {
        let m = parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        let old: Vec<&String> = m
            .warnings
            .iter()
            .filter(|w| w.starts_with("permissions:") || w.starts_with("confirm."))
            .collect();
        assert!(old.is_empty(), "{name}: {old:?}");
        let raw: serde_json::Value = serde_json::from_str(&text).expect("strict JSON");
        assert!(raw.get("confirm").is_none(), "{name} still has `confirm`");
        assert!(
            raw.get("permissions").is_none_or(|p| p.is_array()),
            "{name}: permissions is not a list"
        );
        assert!(
            raw.get("tools").is_none_or(|t| t.is_object()),
            "{name}: tools is not a map"
        );
    }
}

#[test]
fn the_tools_that_asked_before_are_sized_as_they_were_marked() {
    let size = |plugin: &str, tool: &str| {
        let text = plugins()
            .into_iter()
            .find(|(n, _)| n == plugin)
            .map(|(_, t)| t)
            .expect("the plugin is shipped");
        parse(&text)
            .expect("it loads")
            .tool_sizes
            .get(tool)
            .copied()
            .unwrap_or(Size::Small)
    };
    // changes-workspace is medium; hard-to-undo, outside-workspace and grants-reach are large.
    for tool in ["stage", "unstage", "commit"] {
        assert_eq!(size("git", tool), Size::Medium, "git.{tool}");
    }
    assert_eq!(size("git", "push"), Size::Large);
    assert_eq!(size("git", "status"), Size::Small);
    assert_eq!(size("files", "write"), Size::Large);
    assert_eq!(size("files", "delete"), Size::Large);
    assert_eq!(size("files", "read"), Size::Small);
    assert_eq!(size("wiki", "delete"), Size::Large);
    assert_eq!(size("mockups", "delete"), Size::Large);
    assert_eq!(size("dashboard", "write_note"), Size::Medium);
    assert_eq!(size("dashboard", "delete_dashboard"), Size::Large);
    assert_eq!(size("dashboard", "get_dashboard"), Size::Small);
}

#[test]
fn the_add_card_lists_each_request_with_its_size_and_each_tool_with_its_own() {
    use papote_core::permission_items::RiskSizes;
    use papote_core::plugin::request_view::{requests_of, tools_of};
    let text = plugins()
        .into_iter()
        .find(|(n, _)| n == "git")
        .map(|(_, t)| t)
        .expect("git is shipped");
    let m = parse(&text).expect("it loads");
    let rows = requests_of(&m, &RiskSizes::shipped());
    let row = |item: &str| rows.iter().find(|r| r.item == item).expect("a row");
    // A build tool runs what the repository says: the shipped sizes make it large.
    assert_eq!(row("program:git").size, Size::Large);
    assert_eq!(row("program:git").version.as_deref(), Some(">=2.38"));
    assert_eq!(row("program:git").words, "Runs `git` as you");
    assert!(row("program:git-lfs").optional);
    assert_eq!(row("files.write:${workspace}").size, Size::Medium);
    assert_eq!(row("files.read:${workspace}").size, Size::Small);
    assert_eq!(row("network:https://github.com").size, Size::Small);
    assert_eq!(row("secret:git/token").size, Size::Medium);
    assert!(
        row("secret:git/token")
            .why
            .as_deref()
            .is_some_and(|w| w.contains("personal access token"))
    );
    assert!(rows.iter().all(|r| !r.glob));
    let tools = tools_of(&m);
    let tool = |name: &str| tools.iter().find(|t| t.name == name).expect("a tool").size;
    assert_eq!(tool("push"), Size::Large);
    assert_eq!(tool("commit"), Size::Medium);
    assert_eq!(tool("status"), Size::Small);
    assert_eq!(tool("create_pull_request"), Size::Large);
    assert_eq!(tool("show_changes"), Size::Small);
    assert_eq!(tools.len(), 11);
}

#[test]
fn what_adding_a_shipped_plugin_grants_is_what_it_granted_before() {
    use papote_core::plugin::added::PluginGrant;
    use papote_core::time::Timestamp;
    let text = plugins()
        .into_iter()
        .find(|(n, _)| n == "git")
        .map(|(_, t)| t)
        .expect("git is shipped");
    let m = parse(&text).expect("it loads");
    assert_eq!(m.permissions.programs.always, ["git>=2.38"]);
    assert_eq!(m.permissions.programs.detect, ["git-lfs"]);
    assert_eq!(m.permissions.files.read, ["${workspace}"]);
    assert_eq!(m.permissions.files.write, ["${workspace}"]);
    assert_eq!(m.permissions.files.cache, ["${data}"]);
    assert_eq!(
        m.permissions.network,
        ["https://github.com", "https://api.github.com"]
    );
    assert_eq!(m.permissions.secrets[0].id, "token");
    assert_eq!(m.permissions.secrets[0].label, "Git token");
    let grant = PluginGrant::of(&m, Timestamp(0));
    assert_eq!(grant.permissions, m.permissions);
    // capability:clipboard.write (the Review's Copy path) is the ninth, and
    // capability:conversations.read (the folder selector's titles) the tenth.
    assert_eq!(grant.granted_items().len(), 10);
    // The Rust plugin keeps the tool folders its programs are given.
    let rust = plugins()
        .into_iter()
        .find(|(n, _)| n == "rust")
        .map(|(_, t)| t)
        .expect("rust is shipped");
    let rust = parse(&rust).expect("it loads");
    assert_eq!(rust.permissions.programs.homes_of("cargo").len(), 2);
    assert_eq!(rust.permissions.programs.detect, ["node", "ping"]);
}
