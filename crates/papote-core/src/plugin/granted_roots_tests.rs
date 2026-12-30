//! The file selector's roots and the lexical scope check: the same resolution as the runner,
//! without `files.cache` and `${data}`; `..` refused; innermost root, largest access.

// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::added::PluginGrant;
use super::granted_roots::*;
use super::names::PluginId;
use super::permissions::{FilePermissions, Permissions};
use super::sandbox::{Access, GrantError, ResolvedPaths, StartInputs, start_config};
use crate::ids::WorkspaceSlug;
use crate::time::Timestamp;
use std::path::PathBuf;

fn abs(rest: &str) -> PathBuf {
    let root = if cfg!(windows) { "C:\\p" } else { "/p" };
    rest.split('/')
        .filter(|s| !s.is_empty())
        .fold(PathBuf::from(root), |p, s| p.join(s))
}

fn inputs(workspace: Option<PathBuf>) -> StartInputs {
    StartInputs {
        workspace: WorkspaceSlug::parse("acme").unwrap(),
        paths: ResolvedPaths {
            workspace,
            home: Some(abs("home/me")),
            cache: abs("app/plugin-cache/acme/demo"),
            data: abs("app/plugin-data/acme/demo"),
        },
        component: abs("plugins/demo/backend.wasm"),
        compiled_root: abs("app/compiled"),
        app_data: abs("app"),
    }
}

fn grant(read: &[&str], write: &[&str], cache: &[&str]) -> PluginGrant {
    let list = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect();
    PluginGrant {
        plugin: PluginId::parse("demo").unwrap(),
        version: "1.0.0".into(),
        permissions: Permissions {
            files: FilePermissions {
                read: list(read),
                write: list(write),
                cache: list(cache),
            },
            ..Default::default()
        },
        program_paths: Default::default(),
        program_checks: Vec::new(),
        backend: super::manifest::BackendKind::Wasm,
        component_sha256: None,
        pins_updates: true,
        added_at: Timestamp(1),
        allowed_tools: Default::default(),
        items: Default::default(),
        power: false,
        place: None,
    }
}

fn root(path: PathBuf, access: Access) -> GrantedRoot {
    GrantedRoot { path, access }
}

#[test]
fn the_roots_are_the_runners_read_and_write_preopens_without_cache_or_data() {
    let g = grant(&["${home}/docs"], &["${workspace}"], &["${cache}"]);
    let ins = inputs(Some(abs("ws")));
    let roots = granted_roots(&g, &ins).unwrap();
    assert_eq!(
        roots,
        vec![
            root(abs("home/me/docs"), Access::Read),
            root(abs("ws"), Access::ReadWrite),
        ]
    );
    // Every root is one of the runner's pre-opens, with the same access.
    let config = start_config(&g, &ins).unwrap();
    for r in &roots {
        assert!(
            config
                .preopens
                .iter()
                .any(|p| p.host == r.path && p.access == r.access),
            "{r:?}"
        );
    }
}

#[test]
fn a_root_given_twice_keeps_the_larger_access_and_a_covered_one_is_left_out() {
    let g = grant(
        &["${workspace}", "${workspace}/docs"],
        &["${workspace}"],
        &[],
    );
    let roots = granted_roots(&g, &inputs(Some(abs("ws")))).unwrap();
    assert_eq!(roots, vec![root(abs("ws"), Access::ReadWrite)]);
}

#[test]
fn the_runners_refusals_stand() {
    let g = grant(&["${workspace}"], &[], &[]);
    assert_eq!(
        granted_roots(&g, &inputs(None)),
        Err(GrantError::NoWorkspaceFolder)
    );
    // A root around Papote's own data is refused, read-only included.
    let around = if cfg!(windows) { "C:/p" } else { "/p" };
    let g = grant(&[around], &[], &[]);
    assert!(matches!(
        granted_roots(&g, &inputs(None)),
        Err(GrantError::AppDataReachable(_))
    ));
    // A plugin with no file grant has no roots.
    assert_eq!(
        granted_roots(&grant(&[], &[], &[]), &inputs(None)),
        Ok(vec![])
    );
}

#[test]
fn a_network_path_is_refused_in_every_spelling() {
    for text in [
        r"\\host\share",
        "//host/share",
        r"\\?\UNC\host\share\x",
        r"\\?\C:\x",
        r"\\.\pipe\x",
        r"\/host/share",
        r"/\host\share",
        r"  \\host\share",
        "//",
    ] {
        assert!(is_network_path(text), "{text}");
        assert_eq!(check_requested(text), Err(PathRefusal::Network), "{text}");
    }
    for text in ["/a/b", r"C:\a", "C://a", "a//b", "/", ""] {
        assert!(!is_network_path(text), "{text}");
    }
}

#[test]
fn a_requested_path_is_absolute_short_without_nul_or_dot_dot() {
    let ok = abs("ws/src");
    assert_eq!(check_requested(ok.to_str().unwrap()), Ok(ok.clone()));
    let with = |tail: &str| format!("{}{tail}", ok.display());
    assert_eq!(check_requested(&with("/../x")), Err(PathRefusal::DotDot));
    assert_eq!(check_requested(&with("\\..")), Err(PathRefusal::DotDot));
    assert_eq!(check_requested(&with("/a\0")), Err(PathRefusal::Nul));
    assert_eq!(
        check_requested("src/main.rs"),
        Err(PathRefusal::NotAbsolute)
    );
    assert_eq!(check_requested(""), Err(PathRefusal::NotAbsolute));
    let long = with(&"/a".repeat(MAX_REQUESTED_PATH));
    assert_eq!(check_requested(&long), Err(PathRefusal::TooLong));
    // `..` inside a name is a name.
    assert!(check_requested(&with("/a..b")).is_ok());
}

#[test]
fn place_finds_the_innermost_root_and_the_largest_access() {
    let roots = vec![
        root(abs("home/me"), Access::ReadWrite),
        root(abs("home/me/ws"), Access::Read),
    ];
    let placed = place(&roots, &abs("home/me/ws/src")).unwrap();
    assert_eq!(placed.root.path, abs("home/me/ws"));
    assert_eq!(placed.access, Access::ReadWrite);
    let placed = place(&roots, &abs("home/me/other")).unwrap();
    assert_eq!(placed.root.path, abs("home/me"));
    // The root itself is inside it.
    assert!(place(&roots, &abs("home/me")).is_some());
}

#[test]
fn outside_every_root_or_escaping_by_dot_dot_is_nowhere() {
    let roots = vec![root(abs("ws"), Access::Read)];
    assert_eq!(place(&roots, &abs("other")), None);
    assert_eq!(place(&roots, &abs("wsx")), None);
    assert_eq!(place(&roots, &abs("")), None);
    assert_eq!(place(&roots, &abs("ws").join("..").join("other")), None);
    assert_eq!(place(&[], &abs("ws")), None);
}

#[cfg(windows)]
#[test]
fn on_windows_case_and_slashes_do_not_matter() {
    let roots = vec![root(PathBuf::from(r"C:\Work\Proj"), Access::Read)];
    assert!(place(&roots, &PathBuf::from("c:/work/proj/src")).is_some());
}
