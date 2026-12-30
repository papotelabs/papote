//! The runner's start configuration: variable substitution, read and write roots, a root given
//! twice, the fixed names, network entries, programs and the compiled-code cache.

use super::added::PluginGrant;
use super::names::PluginId;
use super::permissions::{FilePermissions, Permissions, ProgramPermissions, SecretDecl};
use super::sandbox::*;
use crate::ids::WorkspaceSlug;
use crate::time::Timestamp;
use std::path::PathBuf;

/// An absolute host path on this OS: `C:\p\<rest>` on Windows, `/p/<rest>` elsewhere.
pub(super) fn abs(rest: &str) -> PathBuf {
    let root = if cfg!(windows) { "C:\\p" } else { "/p" };
    rest.split('/')
        .filter(|s| !s.is_empty())
        .fold(PathBuf::from(root), |p, s| p.join(s))
}

pub(super) fn inputs() -> StartInputs {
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

pub(super) fn grant(permissions: Permissions) -> PluginGrant {
    PluginGrant {
        plugin: PluginId::parse("demo").unwrap(),
        version: "1.0.0".into(),
        permissions,
        program_paths: [("git".to_owned(), abs("bin/git.exe"))].into(),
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

fn files(read: &[&str], write: &[&str], cache: &[&str]) -> Permissions {
    let list = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect();
    Permissions {
        files: FilePermissions {
            read: list(read),
            write: list(write),
            cache: list(cache),
        },
        ..Default::default()
    }
}

fn preopens(p: Permissions) -> Vec<(PathBuf, String, Access)> {
    start_config(&grant(p), &inputs())
        .unwrap()
        .preopens
        .into_iter()
        .map(|p| (p.host, p.guest, p.access))
        .collect()
}

#[test]
fn data_alone_is_always_preopened_read_write() {
    assert_eq!(
        preopens(Permissions::default()),
        [(abs("data/demo"), "/data".into(), Access::ReadWrite)]
    );
}

#[test]
fn variables_are_replaced_and_names_are_fixed() {
    let got = preopens(files(
        &["${workspace}"],
        &["${workspace}/.git"],
        &["${cache}/git"],
    ));
    assert_eq!(
        got,
        [
            (abs("ws"), "/workspace".into(), Access::Read),
            (abs("ws/.git"), "/workspace/.git".into(), Access::ReadWrite),
            (
                abs("cache/demo/git"),
                "/cache/git".into(),
                Access::ReadWrite
            ),
            (abs("data/demo"), "/data".into(), Access::ReadWrite),
        ]
    );
}

#[test]
fn read_roots_are_read_only_and_write_and_cache_roots_read_write() {
    let got = preopens(files(
        &["${workspace}/docs"],
        &["${workspace}/out"],
        &["${cache}"],
    ));
    let access: Vec<(&str, Access)> = got.iter().map(|(_, g, a)| (g.as_str(), *a)).collect();
    assert_eq!(
        access,
        [
            ("/workspace/docs", Access::Read),
            ("/workspace/out", Access::ReadWrite),
            ("/cache", Access::ReadWrite),
            ("/data", Access::ReadWrite),
        ]
    );
}

#[test]
fn a_root_given_twice_is_one_preopen_with_the_larger_access() {
    let got = preopens(files(
        &["${workspace}", "${workspace}/"],
        &["${workspace}"],
        &["${data}"],
    ));
    assert_eq!(
        got,
        [
            (abs("ws"), "/workspace".into(), Access::ReadWrite),
            (abs("data/demo"), "/data".into(), Access::ReadWrite),
        ]
    );
}

#[test]
fn a_root_its_parent_already_covers_is_left_out() {
    let got = preopens(files(
        &["${workspace}/.docs", "${data}/index"],
        &["${workspace}"],
        &[],
    ));
    let names: Vec<&str> = got.iter().map(|(_, g, _)| g.as_str()).collect();
    assert_eq!(names, ["/workspace", "/data"]);
}

/// The review's case: a read root inside a read-write root, both under `${home}`. One
/// pre-open; the inner folder is reached as `/roots/.tool/cfg`.
#[test]
fn two_nested_home_roots_give_one_preopen() {
    let got = preopens(files(&["${home}/.tool/cfg"], &["${home}/.tool"], &[]));
    let names: Vec<(&str, Access)> = got.iter().map(|(_, g, a)| (g.as_str(), *a)).collect();
    assert_eq!(
        names,
        [
            ("/roots/.tool", Access::ReadWrite),
            ("/data", Access::ReadWrite)
        ]
    );
    assert_eq!(got[0].0, abs("home/benard/.tool"));
    // Either order in the grant, and a deeper one, give the same.
    let got = preopens(files(
        &["${home}/.tool/cfg", "${home}/.tool/a/b"],
        &["${home}/.tool"],
        &[],
    ));
    assert_eq!(got.len(), 2, "{got:?}");
}

#[test]
fn nested_literal_roots_give_one_preopen() {
    let (outer, inner) = if cfg!(windows) {
        ("C:/opt/tool", "C:/Opt/Tool/cfg")
    } else {
        ("/opt/tool", "/opt/tool/cfg")
    };
    let got = preopens(files(&[outer, inner], &[], &[]));
    let names: Vec<&str> = got.iter().map(|(_, g, _)| g.as_str()).collect();
    assert_eq!(names, ["/roots/tool", "/data"]);
}

/// A read-write root inside a read-only one adds access: both stay (the runner opens each
/// once, so the outer one cannot be swapped through the inner one).
#[test]
fn a_read_write_root_inside_a_read_root_stays_apart() {
    let got = preopens(files(&["${home}/.tool"], &["${home}/.tool/cfg"], &[]));
    let names: Vec<(&str, Access)> = got.iter().map(|(_, g, a)| (g.as_str(), *a)).collect();
    assert_eq!(
        names,
        [
            ("/roots/.tool", Access::Read),
            ("/roots/cfg", Access::ReadWrite),
            ("/data", Access::ReadWrite)
        ]
    );
}

/// Nested across variables (the workspace kept under a granted `${home}` folder): the
/// workspace keeps `/workspace`, which the plugin relies on whatever the person's layout.
#[test]
fn a_root_nested_under_another_variable_keeps_its_name() {
    let mut i = inputs();
    i.paths.workspace = Some(abs("home/benard/projects/acme"));
    let got = start_config(
        &grant(files(&["${workspace}"], &["${home}/projects"], &[])),
        &i,
    )
    .unwrap();
    let names: Vec<&str> = got.preopens.iter().map(|p| p.guest.as_str()).collect();
    assert_eq!(names, ["/workspace", "/roots/projects", "/data"]);
}

#[test]
fn other_roots_go_under_roots_named_from_the_grant_not_the_host() {
    // A literal root is absolute on the host OS: a drive on Windows, `/` elsewhere.
    let (lit1, lit2) = if cfg!(windows) {
        ("C:/opt/tool", "D:/other/tool")
    } else {
        ("/opt/tool", "/other/tool")
    };
    let got = preopens(files(
        &["${home}", lit1, lit2],
        // Read-write inside the read-only `${home}`: more access, so pre-opens of their own.
        &["${home}/.config/tool", "${home}/.cargo"],
        &[],
    ));
    let names: Vec<(&str, Access)> = got.iter().map(|(_, g, a)| (g.as_str(), *a)).collect();
    assert_eq!(
        names,
        [
            ("/roots/home", Access::Read),
            ("/roots/tool", Access::Read),
            ("/roots/tool-2", Access::Read),
            ("/roots/tool-3", Access::ReadWrite),
            ("/roots/.cargo", Access::ReadWrite),
            ("/data", Access::ReadWrite),
        ]
    );
    assert_eq!(got[0].0, abs("home/benard"));
    assert!(
        got.iter().all(|(_, g, _)| !g.contains("benard")),
        "the user name stays out of the plugin"
    );
}

#[test]
fn malformed_roots_and_unresolved_variables_are_refused() {
    for bad in [
        "relative/x",
        "${workspace}/../x",
        "${nope}/x",
        "${workspace}x",
    ] {
        let err = start_config(&grant(files(&[bad], &[], &[])), &inputs());
        assert!(matches!(err, Err(GrantError::Root(_))), "{bad}: {err:?}");
    }
    let mut i = inputs();
    i.paths.home = Some(PathBuf::from("relative"));
    assert_eq!(
        start_config(&grant(Permissions::default()), &i),
        Err(GrantError::Unresolved("${home}"))
    );
}

#[test]
fn a_folder_not_known_fails_only_a_grant_that_names_it() {
    // The workspace has no folder on record: a plugin that asks for none still starts.
    let mut i = inputs();
    i.paths.workspace = None;
    i.paths.home = None;
    assert!(start_config(&grant(files(&[], &[], &["${cache}"])), &i).is_ok());
    assert_eq!(
        start_config(&grant(files(&["${workspace}/src"], &[], &[])), &i),
        Err(GrantError::NoWorkspaceFolder)
    );
    let text = GrantError::NoWorkspaceFolder.to_string();
    assert!(text.contains("${workspace}"), "{text}");
    assert!(text.contains("set the workspace's folder"), "{text}");
    assert_eq!(
        start_config(&grant(files(&[], &["${home}/.cargo"], &[])), &i),
        Err(GrantError::Unresolved("${home}"))
    );
}

#[test]
fn program_paths_come_from_the_grant() {
    let p = Permissions {
        programs: ProgramPermissions {
            always: vec!["git".into()],
            detect: vec![],
            homes: None,
        },
        ..Default::default()
    };
    let mut g = grant(p);
    g.program_paths.clear();
    let c = start_config(&g, &inputs()).unwrap();
    assert_eq!(
        c.programs,
        [GrantedProgram {
            name: "git".into(),
            path: None,
            optional: false,
        }]
    );
}

#[test]
fn a_detect_entry_is_optional_and_an_always_entry_is_not() {
    let p = Permissions {
        programs: ProgramPermissions {
            always: vec!["node".into()],
            detect: vec!["cargo".into(), "git".into(), "node".into()],
            homes: None,
        },
        ..Default::default()
    };
    let mut g = grant(p);
    g.program_paths.insert("cargo".into(), abs("bin/cargo.exe"));
    g.program_paths.insert("node".into(), abs("bin/node.exe"));
    let c = start_config(&g, &inputs()).unwrap();
    let got: Vec<(&str, bool)> = c
        .programs
        .iter()
        .map(|p| (p.name.as_str(), p.optional))
        .collect();
    // `node` is in both lists: `always` wins. `git` is detected only: optional.
    assert_eq!(got, [("node", false), ("cargo", true), ("git", true)]);
}

#[test]
fn the_compiled_cache_is_the_plugins_folder_in_the_compiled_root() {
    let c = start_config(&grant(Permissions::default()), &inputs()).unwrap();
    assert_eq!(c.compiled_root, abs("compiled"));
    assert_eq!(c.compiled_cache, abs("compiled/demo"));
}

#[test]
fn the_compiled_cache_must_lie_outside_every_preopen() {
    let mut i = inputs();
    i.compiled_root = abs("data/demo/compiled");
    assert!(matches!(
        start_config(&grant(Permissions::default()), &i),
        Err(GrantError::CacheReachable(_))
    ));
}

#[test]
fn no_preopen_may_lie_inside_the_compiled_root_even_read_only() {
    // `${home}` is `/p/home/benard`; the compiled root is put above it, so a home grant reaches
    // another plugin's compiled code.
    let mut i = inputs();
    i.compiled_root = abs("home");
    for (read, write) in [
        (&["${home}/other"][..], &[][..]),
        (&[][..], &["${home}/other"][..]),
        (&["${home}"][..], &[][..]),
    ] {
        let got = start_config(&grant(files(read, write, &[])), &i);
        assert!(
            matches!(got, Err(GrantError::CacheReachable(_))),
            "{read:?} {write:?}: {got:?}"
        );
    }
}

#[test]
fn no_root_may_contain_the_compiled_root_even_read_only() {
    // A compiled root kept outside the app data (here `/p/app`): the compiled-code rule alone.
    let mut i = inputs();
    i.compiled_root = abs("home/benard/AppData/papote/compiled");
    let read = start_config(&grant(files(&["${home}"], &[], &[])), &i);
    assert_eq!(read, Err(GrantError::CacheReachable(abs("home/benard"))));
    let write = start_config(&grant(files(&[], &["${home}"], &[])), &i);
    assert_eq!(write, Err(GrantError::CacheReachable(abs("home/benard"))));
    let cache = start_config(&grant(files(&[], &[], &["${cache}"])), &i);
    assert!(cache.is_ok(), "a sibling folder is fine: {cache:?}");
}

#[test]
fn network_entries_get_their_ports() {
    let p = Permissions {
        network: vec![
            "https://registry.npmjs.org".into(),
            "http://example.com".into(),
            "https://example.com:8443".into(),
            "tcp://db.local:5432".into(),
            "https://registry.npmjs.org".into(),
        ],
        ..Default::default()
    };
    let got: Vec<(NetworkScheme, String, u16)> = start_config(&grant(p), &inputs())
        .unwrap()
        .network
        .into_iter()
        .map(|n| (n.scheme, n.host, n.port))
        .collect();
    assert_eq!(
        got,
        [
            (NetworkScheme::Https, "registry.npmjs.org".into(), 443),
            (NetworkScheme::Http, "example.com".into(), 80),
            (NetworkScheme::Https, "example.com".into(), 8443),
            (NetworkScheme::Tcp, "db.local".into(), 5432),
        ]
    );
}

#[test]
fn malformed_network_entries_are_refused() {
    for bad in [
        "ftp://x",
        "tcp://db",
        "tcp://db:0",
        "tcp://db:70000",
        "https://",
        "https://Upper.com",
        "https://a b",
        "example.com",
        "https://host:x",
    ] {
        let p = Permissions {
            network: vec![bad.into()],
            ..Default::default()
        };
        let err = start_config(&grant(p), &inputs());
        assert!(matches!(err, Err(GrantError::Network(_))), "{bad}: {err:?}");
    }
}

#[test]
fn programs_secrets_and_limits() {
    let p = Permissions {
        programs: ProgramPermissions {
            always: vec!["git>=2.40".into(), "node".into()],
            detect: vec!["cargo".into(), "git".into()],
            homes: None,
        },
        secrets: vec![SecretDecl {
            id: "token".into(),
            label: "Token".into(),
            description: String::new(),
        }],
        ..Default::default()
    };
    let c = start_config(&grant(p), &inputs()).unwrap();
    assert_eq!(
        c.programs,
        [
            GrantedProgram {
                name: "git".into(),
                path: Some(abs("bin/git.exe")),
                optional: false,
            },
            GrantedProgram {
                name: "node".into(),
                path: None,
                optional: false,
            },
            GrantedProgram::new("cargo", None).optional(), // granted, never found: missing
        ]
    );
    assert_eq!(c.secrets, ["token"]);
    assert_eq!(
        c.limits,
        RunnerLimits {
            memory_bytes: 256 * 1024 * 1024,
            tool_call_ms: 120_000,
            handler_call_ms: 15_000
        }
    );
    assert_eq!(c.plugin.as_str(), "demo");
    assert_eq!(c.workspace.as_str(), "acme");
}

#[test]
fn the_configuration_round_trips_through_json() {
    let c = start_config(
        &grant(files(&["${workspace}"], &[], &["${cache}/git"])),
        &inputs(),
    )
    .unwrap();
    let text = serde_json::to_string(&c).unwrap();
    assert!(text.contains(r#""access":"readWrite""#), "{text}");
    assert!(text.contains(r#""compiledCache""#), "{text}");
    let back: StartConfig = serde_json::from_str(&text).unwrap();
    assert_eq!(back, c);
}
