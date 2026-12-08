//! The pure parts of `papote.add_plugin_source` and `papote.reload_plugin_source`: parsing,
//! the path helpers, the source's name, the card and the result texts.

use super::*;
use crate::confirm::{ConfirmSource, ConfirmWhy};
use crate::ids::WorkspaceSlug;
use crate::plugin::manifest::parse;
use crate::plugin::permissions::Permissions;
use crate::plugin::reload::{PluginReload, UngrantedPermissions};
use std::path::PathBuf;

fn manifest(name: &str) -> Manifest {
    parse(
        &json!({ "id": "site-tools", "name": name, "description": "D.", "version": "0.1.0",
            "api": 1 })
        .to_string(),
    )
    .unwrap()
}

fn plan(power: bool) -> AddPlan {
    let m = manifest("Site tools");
    AddPlan {
        folder: "/work/site/.papote/plugin".into(),
        relative: ".papote/plugin".into(),
        name: "Site tools".into(),
        plugin: m.id,
        plugin_name: m.name,
        version: m.version,
        power,
    }
}

fn reload(plugin: &str, version: &str) -> PluginReload {
    let id = parse(
        &json!({ "id": plugin, "name": "X", "description": "D.", "version": version, "api": 1 })
            .to_string(),
    )
    .unwrap()
    .id;
    PluginReload {
        plugin: id,
        version: version.into(),
        ungranted: Vec::new(),
    }
}

// ---- parse ----

#[test]
fn the_path_defaults_to_the_workspaces_own_plugin() {
    for input in [json!({}), json!({ "path": "" }), json!({ "path": "   " })] {
        let call = parse_add_plugin_source(&input).unwrap();
        assert_eq!(call.path, DEFAULT_FOLDER, "{input}");
        assert_eq!(call.name, None);
    }
}

#[test]
fn the_path_and_name_are_trimmed_and_an_empty_name_is_none() {
    let call =
        parse_add_plugin_source(&json!({ "path": "  plugins/a b ", "name": "  Mine " })).unwrap();
    assert_eq!(call.path, "plugins/a b");
    assert_eq!(call.name.as_deref(), Some("Mine"));
    let call = parse_add_plugin_source(&json!({ "name": "  " })).unwrap();
    assert_eq!(call.name, None);
}

#[test]
fn a_unicode_path_is_kept() {
    let call = parse_add_plugin_source(&json!({ "path": "plugins/café ☕" })).unwrap();
    assert_eq!(call.path, "plugins/café ☕");
}

#[test]
fn a_url_is_refused() {
    for url in [
        "https://github.com/me/p",
        "file:///C:/p",
        "git+ssh://host/p",
    ] {
        let e = parse_add_plugin_source(&json!({ "path": url })).unwrap_err();
        assert!(e.contains("is an address, not a folder"), "{url}: {e}");
    }
}

#[test]
fn a_network_or_verbatim_path_is_refused() {
    for p in [
        r"\\server\share",
        "//server/share",
        r"\\?\C:\x",
        r"  \\server\s",
    ] {
        let e = parse_add_plugin_source(&json!({ "path": p })).unwrap_err();
        assert!(e.contains("network (UNC)"), "{p}: {e}");
    }
}

#[test]
fn a_nul_is_refused() {
    let e = parse_add_plugin_source(&json!({ "path": "a\0b" })).unwrap_err();
    assert_eq!(e, "invalid params: path: it holds a NUL character");
}

#[test]
fn unknown_or_mistyped_params_are_refused() {
    let e = parse_add_plugin_source(&json!({ "folder": "x" })).unwrap_err();
    assert!(e.starts_with("invalid params"), "{e}");
    let e = parse_add_plugin_source(&json!({ "path": 3 })).unwrap_err();
    assert!(e.starts_with("invalid params"), "{e}");
    let e = parse_reload_plugin_source(&json!({ "id": "x" })).unwrap_err();
    assert!(e.starts_with("invalid params"), "{e}");
}

#[test]
fn the_reload_source_is_trimmed_and_empty_is_the_default() {
    assert_eq!(parse_reload_plugin_source(&json!({})).unwrap(), None);
    assert_eq!(
        parse_reload_plugin_source(&json!({ "source": "  " })).unwrap(),
        None
    );
    assert_eq!(
        parse_reload_plugin_source(&json!({ "source": " mine " })).unwrap(),
        Some("mine".into())
    );
}

// ---- paths ----

#[cfg(windows)]
#[test]
fn inside_folds_case_and_separators_on_windows() {
    let root = Path::new(r"C:\Work\Site");
    assert!(inside(Path::new(r"c:\work\site\.papote\plugin"), root));
    assert!(inside(Path::new(r"C:\Work\Site"), root));
    assert!(!inside(Path::new(r"C:\Work\Site-other"), root));
    assert!(!inside(Path::new(r"C:\Work"), root));
    assert!(!inside(Path::new(r"D:\Work\Site\x"), root));
}

#[cfg(not(windows))]
#[test]
fn inside_compares_folder_by_folder() {
    let root = Path::new("/work/site");
    assert!(inside(Path::new("/work/site/.papote/plugin"), root));
    assert!(inside(Path::new("/work/site"), root));
    assert!(!inside(Path::new("/work/site-other"), root));
    assert!(!inside(Path::new("/work"), root));
    assert!(!inside(Path::new("/Work/Site/x"), root));
}

#[test]
fn relative_joins_with_slashes_and_is_dot_for_the_root() {
    let root = PathBuf::from("work").join("site");
    assert_eq!(
        relative(&root.join(".papote").join("plugin"), &root),
        ".papote/plugin"
    );
    assert_eq!(relative(&root, &root), ".");
    assert_eq!(relative(&root.join("a b").join("é"), &root), "a b/é");
}

#[test]
fn same_folder_ignores_case_spaces_and_trailing_separators() {
    assert!(same_folder("C:\\Work\\Site\\", "c:\\work\\site"));
    assert!(same_folder(" /work/site/ ", "/work/site"));
    assert!(!same_folder("/work/site", "/work/site2"));
}

// ---- name ----

#[test]
fn the_name_given_is_kept_or_refused_with_why() {
    let m = manifest("Site tools");
    let folder = Path::new("plugin");
    assert_eq!(source_name(Some("Mine"), &m, folder).unwrap(), "Mine");
    let e = source_name(Some("Built-in"), &m, folder).unwrap_err();
    assert!(
        e.starts_with("invalid params: name:") && e.contains("reserved"),
        "{e}"
    );
    let long = "x".repeat(500);
    let e = source_name(Some(&long), &m, folder).unwrap_err();
    assert!(e.contains("at most"), "{e}");
    let e = source_name(Some("a\tb"), &m, folder).unwrap_err();
    assert!(e.contains("control character"), "{e}");
}

#[test]
fn the_default_name_is_the_plugins_then_the_folders() {
    let folder = Path::new("work").join("my-plugin");
    assert_eq!(
        source_name(None, &manifest("Site tools"), &folder).unwrap(),
        "Site tools"
    );
    assert_eq!(
        source_name(None, &manifest("Papote"), &folder).unwrap(),
        "my-plugin"
    );
    let e = source_name(None, &manifest("Local"), Path::new("built-in")).unwrap_err();
    assert!(e.contains("give a `name`"), "{e}");
}

// ---- card ----

#[test]
fn the_card_is_the_gates_and_names_the_folder_and_plugin() {
    let data = confirmation(&plan(false));
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.why, ConfirmWhy::GrantsReach);
    assert_eq!(data.tool.as_deref(), Some(ADD_PLUGIN_SOURCE));
    assert_eq!(
        data.action,
        "Add the folder .papote/plugin as a plugin source"
    );
    for part in [
        "/work/site/.papote/plugin",
        "Site tools",
        "site-tools",
        "0.1.0",
    ] {
        assert!(data.details.contains(part), "{part}: {}", data.details);
    }
    assert!(!data.details.contains(POWER_LINE));
    assert!(
        data.details
            .contains("does not add the plugin to any workspace")
    );
}

#[test]
fn a_power_plugins_card_carries_the_power_line() {
    assert!(confirmation(&plan(true)).details.contains(POWER_LINE));
}

#[test]
fn a_long_relative_folder_keeps_the_action_short() {
    let mut p = plan(false);
    p.relative = "a/".repeat(200);
    let data = confirmation(&p);
    assert!(
        data.action.chars().count() <= crate::confirm::ACTION_MAX,
        "{}",
        data.action.chars().count()
    );
}

// ---- results ----

#[test]
fn added_names_the_source_and_the_plugin_to_propose() {
    let read = FolderRead {
        plugins: vec![reload("site-tools", "0.1.0")],
        refused: Vec::new(),
    };
    let (text, is_error) = added("site-tools", &plan(false), &read);
    assert!(!is_error);
    assert_eq!(
        text,
        "Added the source site-tools (\"Site tools\") reading /work/site/.papote/plugin. It \
         offers: site-tools 0.1.0. Propose it now with papote__propose_plugin { \"id\": \
         \"site-tools\" }; papote__search_plugins finds it from now on."
    );
}

#[test]
fn added_is_an_error_when_its_plugin_was_not_read() {
    let read = FolderRead {
        plugins: vec![reload("another", "1.0.0")],
        refused: vec!["site-tools: the id is taken".into()],
    };
    let (text, is_error) = added("src", &plan(false), &read);
    assert!(is_error);
    assert!(
        text.contains("But its plugin site-tools was not read"),
        "{text}"
    );
    assert!(
        text.contains("Refused:\n- site-tools: the id is taken"),
        "{text}"
    );
    assert!(
        text.ends_with("papote__reload_plugin_source { \"source\": \"src\" }."),
        "{text}"
    );
}

#[test]
fn reloaded_lists_each_plugin_and_what_it_asks_beyond_its_grant() {
    let mut asking = reload("deploy", "2.0.0");
    asking.ungranted = vec![
        UngrantedPermissions {
            workspace: WorkspaceSlug::parse("site").unwrap(),
            permissions: Permissions::default(),
            requests: Vec::new(),
        },
        UngrantedPermissions {
            workspace: WorkspaceSlug::parse("blog").unwrap(),
            permissions: Permissions::default(),
            requests: Vec::new(),
        },
    ];
    let read = FolderRead {
        plugins: vec![reload("site-tools", "0.2.0"), asking],
        refused: Vec::new(),
    };
    let (text, is_error) = reloaded("mine", &read);
    assert!(!is_error);
    assert!(
        text.starts_with("Read the source mine again: site-tools 0.2.0, deploy 2.0.0."),
        "{text}"
    );
    assert!(
        text.contains("deploy now asks for more than it is granted in the workspaces site, blog"),
        "{text}"
    );
}

#[test]
fn reloaded_names_a_single_workspace() {
    let mut asking = reload("deploy", "2.0.0");
    asking.ungranted = vec![UngrantedPermissions {
        workspace: WorkspaceSlug::parse("site").unwrap(),
        permissions: Permissions::default(),
        requests: Vec::new(),
    }];
    let read = FolderRead {
        plugins: vec![asking],
        refused: Vec::new(),
    };
    let (text, _) = reloaded("mine", &read);
    assert!(text.contains("granted in the workspace site:"), "{text}");
}

#[test]
fn reloaded_is_an_error_when_a_folder_was_refused() {
    let read = FolderRead {
        plugins: Vec::new(),
        refused: vec!["a: bad".into(), "b: worse".into()],
    };
    assert_eq!(
        reloaded("mine", &read),
        (
            "Read the source mine again: no plugin was read. Refused:\n- a: bad\n- b: worse".into(),
            true
        )
    );
}
