//! The start configuration's path checks: a grant must not reach outside its variable's folder
//! or name a drive-relative path, whatever the OS joins segments into (Windows drive prefixes,
//! UNC and verbatim paths, `/x` without a drive).

use super::added::PluginGrant;
use super::names::PluginId;
use super::permissions::{FilePermissions, Permissions};
use super::sandbox::*;
use crate::ids::WorkspaceSlug;
use crate::time::Timestamp;
use std::path::PathBuf;

fn abs(rest: &str) -> PathBuf {
    let root = if cfg!(windows) { r"C:\p" } else { "/p" };
    rest.split('/')
        .filter(|s| !s.is_empty())
        .fold(PathBuf::from(root), |p, s| p.join(s))
}

fn inputs() -> StartInputs {
    StartInputs {
        workspace: WorkspaceSlug::parse("acme").unwrap(),
        paths: ResolvedPaths {
            workspace: Some(abs("ws")),
            home: Some(abs("home/benard")),
            cache: abs("cache/demo"),
            data: abs("data/demo"),
        },
        component: abs("plugins/demo/backend.wasm"),
        compiled_root: abs("compiled"),
        app_data: abs("app"),
    }
}

fn config(read: &[&str], write: &[&str]) -> Result<StartConfig, GrantError> {
    let list = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect();
    let grant = PluginGrant {
        plugin: PluginId::parse("demo").unwrap(),
        version: "1.0.0".into(),
        permissions: Permissions {
            files: FilePermissions {
                read: list(read),
                write: list(write),
                cache: vec![],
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
    };
    start_config(&grant, &inputs())
}

fn refused(root: &str) {
    for got in [config(&[root], &[]), config(&[], &[root])] {
        assert!(matches!(got, Err(GrantError::Root(_))), "{root}: {got:?}");
    }
}

#[test]
fn a_segment_with_a_drive_or_a_reserved_character_is_refused() {
    for root in [
        "${workspace}/C:",
        "${workspace}/a/C:/b",
        "${workspace}/C:x",
        r"${data}/D:\",
        "${home}/c:",
        "${workspace}/a:b",
        "${workspace}/a*b",
        "${workspace}/a?b",
        "${workspace}/a<b",
        "${workspace}/a>b",
        "${workspace}/a|b",
        "${workspace}/a\"b",
        r"${workspace}\\?\C:\x",
        "${workspace}/NUL",
        "${workspace}/con.txt",
        "${workspace}/a/Com1",
    ] {
        refused(root);
    }
}

#[test]
fn drive_relative_unc_and_verbatim_literals_are_refused() {
    for root in [
        "C:x",
        "C:",
        "1:/x",
        r"\\server\share",
        "//server/share",
        r"\\?\C:\x",
        "//?/C:/x",
        "C:/a/D:/b",
    ] {
        refused(root);
    }
}

#[test]
fn every_preopen_stays_inside_its_variable_and_is_absolute() {
    let c = config(
        &["${workspace}/a/b", "${home}/.config"],
        &["${data}/x", "${workspace}"],
    )
    .unwrap();
    for p in &c.preopens {
        assert!(p.host.is_absolute(), "{p:?}");
    }
    let ws = abs("ws");
    assert!(c.preopens.iter().any(|p| p.host == ws));
    assert!(
        c.preopens
            .iter()
            .any(|p| p.host == abs("home/benard/.config"))
    );
}

/// Refused as unusable on this OS, with the plain message the person reads.
fn not_here(root: &str, os: &str) {
    for got in [config(&[root], &[]), config(&[], &[root])] {
        let err = got.unwrap_err();
        assert!(
            matches!(&err, GrantError::NotOnThisOs { root: r, .. } if r == root),
            "{root}: {err:?}"
        );
        assert_eq!(
            err.to_string(),
            format!("the file root {root} cannot be used on {os}")
        );
    }
}

#[cfg(windows)]
#[test]
fn on_windows_a_literal_needs_a_drive() {
    // `/x` is drive-relative on Windows (`/Windows` is `C:\Windows` or `D:\Windows`).
    not_here("/x", "Windows");
    not_here("/opt/tool", "Windows");
    let c = config(&["C:/tools/x", "d:/y"], &[]).unwrap();
    let hosts: Vec<&PathBuf> = c.preopens.iter().map(|p| &p.host).collect();
    assert_eq!(hosts[0], &PathBuf::from("C:/tools/x"));
    assert_eq!(hosts[1], &PathBuf::from("d:/y"));
}

/// A literal drive root is named by its letter, lowercase and without the colon: a guest name
/// `/roots/D:` would carry a drive into the component's paths.
#[cfg(windows)]
#[test]
fn a_literal_drive_root_is_named_by_its_letter() {
    let c = config(&["D:/", "e:/"], &[]).unwrap();
    let guests: Vec<&str> = c.preopens.iter().map(|p| p.guest.as_str()).collect();
    assert_eq!(guests[..2], ["/roots/d", "/roots/e"]);
}

#[cfg(not(windows))]
#[test]
fn elsewhere_a_drive_literal_is_not_absolute() {
    not_here("C:/tools/x", "macOS or Linux");
    let c = config(&["/opt/tool"], &[]).unwrap();
    assert_eq!(c.preopens[0].host, PathBuf::from("/opt/tool"));
}

/// A workspace on a network share, and app data (so `${data}`, `${cache}`) on one.
#[cfg(windows)]
fn unc_inputs() -> StartInputs {
    let mut i = inputs();
    i.paths.workspace = Some(PathBuf::from(r"\\server\proj"));
    i.app_data = PathBuf::from(r"\\?\UNC\nas\users\benard\papote");
    i.paths.data = i.app_data.join(r"plugin-data\acme\demo");
    i.paths.cache = i.app_data.join(r"plugin-cache\acme\demo");
    i.compiled_root = i.app_data.join("compiled");
    i
}

#[cfg(windows)]
#[test]
fn a_unc_workspace_and_unc_app_data_resolve() {
    let grant = |read: &[&str], write: &[&str]| {
        let list = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect();
        let mut g = config_grant();
        g.permissions.files.read = list(read);
        g.permissions.files.write = list(write);
        g
    };
    let i = unc_inputs();
    let c = start_config(
        &grant(
            &["${workspace}", "${cache}/git"],
            &["${workspace}/out", "${data}/x"],
        ),
        &i,
    )
    .unwrap();
    let got: Vec<(PathBuf, &str)> = c
        .preopens
        .iter()
        .map(|p| (p.host.clone(), p.guest.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (PathBuf::from(r"\\server\proj"), "/workspace"),
            (i.paths.cache.join("git"), "/cache/git"),
            (PathBuf::from(r"\\server\proj\out"), "/workspace/out"),
            (i.paths.data.clone(), "/data"),
        ]
    );
    // An escape through a segment is still refused, whatever the base.
    for bad in [
        "${workspace}/C:",
        "${workspace}/../other",
        r"${workspace}\\?\C:\x",
        "${data}/a:b",
        "${cache}/NUL",
    ] {
        let got = start_config(&grant(&[bad], &[]), &i);
        assert!(matches!(got, Err(GrantError::Root(_))), "{bad}: {got:?}");
    }
    // A literal UNC root stays refused: it is the plugin's text, not the person's folder.
    let got = start_config(&grant(&[r"\\server\share"], &[]), &i);
    assert!(matches!(got, Err(GrantError::Root(_))), "{got:?}");
}

fn config_grant() -> PluginGrant {
    PluginGrant {
        plugin: PluginId::parse("demo").unwrap(),
        version: "1.0.0".into(),
        permissions: Permissions::default(),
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

/// The start configuration with the workspace folder at `~/projects/app`.
fn config_workspace_in_home(read: &[&str], write: &[&str]) -> Vec<(String, Access)> {
    let list = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect();
    let grant = PluginGrant {
        permissions: Permissions {
            files: FilePermissions {
                read: list(read),
                write: list(write),
                cache: vec![],
            },
            ..Default::default()
        },
        ..config_grant()
    };
    let mut i = inputs();
    i.paths.workspace = Some(abs("home/benard/projects/app"));
    let c = start_config(&grant, &i).unwrap();
    c.preopens
        .into_iter()
        .map(|p| (p.guest, p.access))
        .collect()
}

/// Two roots on one host folder are one pre-open; when one of them is `${workspace}`, it keeps
/// `/workspace` whichever came first, for the plugin relies on that name.
#[test]
fn a_root_on_the_workspace_folder_keeps_the_fixed_name_in_either_order() {
    let want = [
        ("/workspace".to_owned(), Access::Read),
        ("/data".to_owned(), Access::ReadWrite),
    ];
    for read in [
        ["${home}/projects/app", "${workspace}"],
        ["${workspace}", "${home}/projects/app"],
    ] {
        assert_eq!(config_workspace_in_home(&read, &[]), want, "{read:?}");
    }
}

/// The merged root takes the wider access of the two, under the fixed name.
#[test]
fn a_home_read_and_a_workspace_write_on_one_folder_is_workspace_read_write() {
    let want = [
        ("/workspace".to_owned(), Access::ReadWrite),
        ("/data".to_owned(), Access::ReadWrite),
    ];
    assert_eq!(
        config_workspace_in_home(&["${home}/projects/app"], &["${workspace}"]),
        want
    );
    assert_eq!(
        config_workspace_in_home(&["${workspace}"], &["${home}/projects/app"]),
        want
    );
}
