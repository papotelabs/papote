use super::*;

fn ws() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\work\site")
    } else {
        PathBuf::from("/work/site")
    }
}

#[test]
fn the_plugin_sources_the_instructions_and_the_agent_files_are_protected() {
    let root = ws();
    let list = protected_paths(Some(&root));
    assert_eq!(list.len(), PROTECTED.len());
    assert!(list.contains(&root.join(".papote").join("plugin")));
    assert!(list.contains(&root.join(".papote").join("instructions.md")));
    assert!(list.contains(&root.join(".papote").join("agents")));
    assert!(protected_paths(None).is_empty());
}

#[test]
fn a_write_inside_a_protected_path_is_blocked_and_the_rest_of_the_workspace_is_not() {
    let root = ws();
    let list = protected_paths(Some(&root));
    let papote = root.join(".papote");
    for blocked in [
        papote.join("plugin"),
        papote.join("plugin").join("plugin.json"),
        papote.join("plugin").join("backend").join("main.wasm"),
        papote.join("instructions.md"),
        papote.join("agents").join("writer.md"),
    ] {
        assert!(blocks(&list, &blocked, false), "{}", blocked.display());
    }
    for free in [
        root.join("src").join("main.rs"),
        root.clone(),
        papote.clone(),
        papote.join("work").join("x"),
        papote.join("plugins"),
        papote.join("instructions.md.bak"),
        papote.join("agents-old"),
    ] {
        assert!(!blocks(&list, &free, false), "{}", free.display());
    }
}

#[test]
fn removing_or_moving_a_folder_that_holds_a_protected_path_is_blocked_too() {
    let root = ws();
    let list = protected_paths(Some(&root));
    let papote = root.join(".papote");
    assert!(blocks(&list, &papote, true));
    assert!(blocks(&list, &root, true));
    assert!(
        !blocks(&list, &papote, false),
        "creating or touching it is fine"
    );
    assert!(!blocks(&list, &root.join("src"), true));
}

#[test]
fn a_write_grant_on_the_workspace_still_starts_with_the_protected_paths() {
    use crate::plugin::permissions::{FilePermissions, Permissions};
    use crate::plugin::sandbox::{Access, start_config};
    use crate::plugin::sandbox_tests::{abs, grant, inputs};
    let permissions = Permissions {
        files: FilePermissions {
            read: vec![],
            write: vec!["${workspace}".into()],
            cache: vec![],
        },
        ..Default::default()
    };
    let config = start_config(&grant(permissions.clone()), &inputs()).unwrap();
    assert!(
        config
            .preopens
            .iter()
            .any(|p| p.host == abs("ws") && p.access == Access::ReadWrite),
        "the workspace is writable"
    );
    assert_eq!(config.protected, protected_paths(Some(&abs("ws"))));
    assert!(blocks(
        &config.protected,
        &abs("ws/.papote/plugin/plugin.json"),
        false
    ));
    assert!(!blocks(&config.protected, &abs("ws/src/lib.rs"), false));

    let mut no_folder = inputs();
    no_folder.paths.workspace = None;
    let config = start_config(&grant(Permissions::default()), &no_folder).unwrap();
    assert!(config.protected.is_empty());
}

#[cfg(windows)]
#[test]
fn letter_case_does_not_get_around_it_on_windows() {
    let list = protected_paths(Some(&ws()));
    assert!(blocks(
        &list,
        Path::new(r"c:\WORK\Site\.PAPOTE\Plugin\a.txt"),
        false
    ));
    assert!(blocks(
        &list,
        Path::new("C:/work/site/.papote/AGENTS/x.md"),
        false
    ));
}
