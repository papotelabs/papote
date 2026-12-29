//! The permissions text keeps the kinds, the levels, the tools and the sizes it names true.

use super::*;

/// The permissions text names what the code has: each kind a plugin may be granted and
/// `tool`, Papote's four levels by their names, and the tools it sends the agent to, each a
/// tool a workspace's conversation is offered.
#[test]
fn the_permissions_text_names_the_kinds_the_levels_and_the_tools() {
    use crate::permission_items::{Kind, Preset};
    assert!(PERMISSIONS.starts_with("## Permissions\n"));
    assert_eq!(PERMISSIONS, PERMISSIONS.trim());
    for kind in [
        Kind::Program,
        Kind::FilesRead,
        Kind::FilesWrite,
        Kind::FilesCache,
        Kind::Network,
        Kind::Page,
        Kind::Embed,
        Kind::Secret,
        Kind::Account,
        Kind::Capability,
        Kind::Tool,
    ] {
        assert!(PERMISSIONS.contains(&format!("`{kind}`")), "{kind}");
    }
    for preset in Preset::ALL {
        assert!(PERMISSIONS.contains(preset.name()), "{}", preset.name());
    }
    let offered: Vec<String> = crate::tools::core_tools_for(true)
        .into_iter()
        .map(|t| t.name)
        .collect();
    for tool in [
        crate::permission_tools::LIST_PERMISSIONS,
        crate::permission_tools::REQUEST_PERMISSION,
        crate::restart_plugin::RESTART_PLUGIN,
        crate::add_plugin_source::RELOAD_PLUGIN_SOURCE,
        crate::housekeeping::GUIDE,
    ] {
        let wire = crate::tools::wire_name(tool);
        assert!(PERMISSIONS.contains(&wire), "{wire}");
        assert!(offered.contains(&wire), "{wire} is offered in a workspace");
    }
    for said in [
        "\"power\": true",
        "Read papote__guide with plugin `papote` before writing or changing a plugin.",
        "Never work around a refusal",
        "When another agent called you",
        "only when the request was refused by your level or the item is blocked",
        "Papote itself has no permissions",
        "Always deny",
        "Autonomy: your approval level also says how much autonomy the person wants.",
        "This spares the person cards, not questions",
        "It is never a way around a refusal",
        // `RiskSizes::size_of_grant_request`: never below large for a program.
        "a plugin's request for any program is large",
        // `Engine::large_needs_card`.
        "A large tool asks on every level that asks at all",
    ] {
        assert!(PERMISSIONS.contains(said), "{said}");
    }
}

/// The sizes the permissions text gives are the shipped table's: a row or a kind's size
/// changed without the text fails here.
#[test]
fn the_permissions_text_gives_the_sizes_the_shipped_table_rates() {
    use crate::permission_items::{Item, RiskSizes, Size};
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
        ("tool:git.push", Size::Small),
    ] {
        let parsed = Item::parse(item).unwrap_or_else(|e| panic!("{item}: {e}"));
        assert_eq!(sizes.size_of(&parsed), size, "{item}");
    }
}
