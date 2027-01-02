//! The permissions text keeps the tools it names true, and what it no longer says is still
//! found where an agent reads it: the plugin guide, a tool's description, a refusal.

use crate::housekeeping::PLUGIN_AUTHORING;
use crate::prompt_sources::PERMISSIONS_FILE;

/// The permissions template is one section, and the tools it sends the agent to (and its
/// conditions name) are each a tool a workspace's conversation is offered.
#[test]
fn the_permissions_text_names_the_tools_a_workspace_offers() {
    let written = crate::conditions::render(PERMISSIONS_FILE, &Default::default());
    assert!(written.starts_with("## Permissions\n"), "{written}");
    assert_eq!(
        written.matches("\n## ").count(),
        0,
        "one section: {written}"
    );
    let offered: Vec<String> = crate::tools::core_tools_for(true)
        .into_iter()
        .map(|t| t.name)
        .collect();
    for tool in [
        crate::permission_tools::REQUEST_PERMISSION,
        crate::request_tool::REQUEST_TOOL,
        crate::housekeeping::GUIDE,
    ] {
        let wire = crate::tools::wire_name(tool);
        assert!(PERMISSIONS_FILE.contains(&wire), "{wire}");
        assert!(offered.contains(&wire), "{wire} is offered in a workspace");
        assert!(
            PERMISSIONS_FILE.contains(&format!("tool:{tool}")),
            "{tool}: written only when offered"
        );
    }
    for said in [
        "A plugin's code reaches only what it was granted in this workspace.",
        "Read papote__guide with plugin `papote` before writing or changing a plugin.",
        "Never work around a refusal: no shell command, other plugin or other tool",
        "When another agent called you and you cannot request the item yourself, report the \
         exact item, its plugin and papote__request_permission as the tool that asks for it",
        "Autonomy: it lets most acts through",
        "When the task is unclear, still ask with papote__ask.",
        "only a deny refuses. papote__ask still shows its question.",
    ] {
        assert!(PERMISSIONS_FILE.contains(said), "{said}");
    }
}

/// What the permissions text said of writing plugins, of the item kinds and their sizes, of
/// adding a permission or a tool, is where an agent that needs it reads it.
#[test]
fn what_the_permissions_text_no_longer_says_is_found_where_it_is_needed() {
    for said in [
        "\"power\": true",
        "**Only the person can** turn `power` on",
        "a reload of a plugin with a native backend is large and asks the person on a card at \
         every level but Never ask",
        "A page view changes Papote's interface.",
        "`embed:` is enforced for views",
        "A file item applies once the plugin restarts",
        "No token ever reaches an agent or a sandboxed plugin",
        "raises the account card itself",
        "only the person connects one, in Settings › Connected accounts",
        "A request for any `program` is large (every program runs as the person), and so is a \
         `network` or `secret` item the manifest did not declare.",
        "A large item asks the person on a card at every level that asks at all; Never ask adds \
         it at once.",
        "A small or medium item is added at once at Only most important and Never ask",
    ] {
        assert!(PLUGIN_AUTHORING.contains(said), "the guide: {said}");
    }
    let request = crate::permission_tools::REQUEST_PERMISSION_DESCRIPTION;
    for said in [
        "not while a result says to wait for the person's answer to a card already shown",
        "only then, or when your level refuses, is it for the person to add in the plugin's \
         settings, and you say which of the two",
        "A file item applies once the plugin restarts (papote__restart_plugin)",
        "granted all or none, never a token to you",
    ] {
        assert!(request.contains(said), "request_permission: {said}");
    }
    let tool = crate::request_tool::REQUEST_TOOL_DESCRIPTION;
    for said in [
        "Your approval level decides",
        "one the person removed from this conversation",
        "one its caller does not have: only the person adds those",
        "ask only for what the task needs",
    ] {
        assert!(tool.contains(said), "request_tool: {said}");
    }
    // Papote's own tools have no permissions: the level and Always deny answer them.
    for text in [
        crate::permission_tools::CORE_JUDGED,
        crate::permission_tools::LIST_PERMISSIONS_DESCRIPTION,
        crate::security_settings_tool::GET_SECURITY_SETTINGS_DESCRIPTION,
    ] {
        assert!(
            text.contains("alwaysDeny") || text.contains("Always deny"),
            "{text}"
        );
        assert!(text.contains("no permissions"), "{text}");
    }
}

/// The sizes the plugin guide gives (they were the permissions text's) are the shipped
/// table's: a row or a kind's size changed without the text fails here.
#[test]
fn the_guide_gives_the_sizes_the_shipped_table_rates() {
    use crate::permission_items::{Item, RiskSizes, Size};
    for said in [
        "`files.read` and `files.cache` small",
        "`files.write` medium in the workspace and the plugin's data and cache folders, large \
         elsewhere",
        "`network`, `page`, `embed` small for one origin, large for a glob",
        "`secret` medium",
        "`capability` large, small for `clipboard.write`, `capture.window`, \
         `conversations.read` and `provider.detect`",
    ] {
        assert!(PLUGIN_AUTHORING.contains(said), "{said}");
    }
    let sizes = RiskSizes::shipped();
    for (item, size) in [
        ("program:cargo", Size::Large),
        ("program:git.exe", Size::Large),
        ("program:ffmpeg", Size::Medium),
        ("program:bash", Size::Large),
        ("program:python", Size::Large),
        ("program:docker", Size::Large),
        ("program:kubectl", Size::Large),
        ("program:ssh", Size::Large),
        ("program:sudo", Size::Large),
        ("program:*", Size::Large),
        ("files.read:${workspace}", Size::Small),
        ("files.cache:${cache}/x", Size::Small),
        ("files.write:${workspace}/out", Size::Medium),
        ("files.write:${data}/x", Size::Medium),
        ("files.write:${cache}/x", Size::Medium),
        ("files.write:${home}/x", Size::Large),
        ("network:https://quay.io", Size::Small),
        ("network:https://*.docker.io", Size::Large),
        ("page:https://github.com", Size::Small),
        ("page:*", Size::Large),
        ("embed:http://localhost:8766", Size::Small),
        ("embed:http://localhost:*", Size::Large),
        ("secret:git/token", Size::Medium),
        ("capability:terminal", Size::Large),
        ("capability:run", Size::Large),
        ("capability:browser", Size::Large),
        ("capability:clipboard.write", Size::Small),
        ("capability:capture.window", Size::Small),
        ("capability:conversations.read", Size::Small),
        ("capability:provider.detect", Size::Small),
        ("tool:git.push", Size::Small),
    ] {
        let parsed = Item::parse(item).unwrap_or_else(|e| panic!("{item}: {e}"));
        assert_eq!(sizes.size_of(&parsed), size, "{item}");
    }
}

/// The built-in rules and the permissions text name no plugin: what a plugin's tools need is
/// the plugin's own text to say. The `papote` guide is Papote's, not a plugin's.
#[test]
fn the_built_in_rules_name_no_plugin() {
    let shipped_ids = [
        "browser",
        "calendar",
        "dashboard",
        "diagrams",
        "docker",
        "email",
        "git",
        "mockups",
        "runner",
        "terminal",
        "wiki",
        "screenshot",
        "security",
    ];
    let texts = [
        super::RULES,
        PERMISSIONS_FILE,
        crate::instructions::PLUGINS_FIRST_RULE,
        crate::instructions::NONE_INSTALLED_LEFT,
    ];
    for text in texts {
        let lower = text.to_lowercase();
        for id in shipped_ids {
            for named in [format!("{id}__"), format!("`{id}`"), format!("{id} plugin")] {
                assert!(!lower.contains(&named), "{named} in {text}");
            }
        }
        // A tool a plugin lends, in dotted form, other than Papote's own and the files tool the
        // condition on writing files reads.
        for word in text.split(|c: char| c.is_whitespace() || c == '`') {
            if let Some((prefix, _)) = word.split_once("__") {
                assert_eq!(prefix, "papote", "{word} in {text}");
            }
        }
    }
    assert!(!crate::instructions::PLUGINS_FIRST_RULE.contains("git"));
}
