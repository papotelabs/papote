//! No pre-open reaches the app's data folder except the plugin's own `${data}` and `${cache}`
//! (decided 2026-11-15), read-only included: a root containing it, such as `${home}`, is
//! refused too; plugins name narrower roots (`${home}/.cargo`).

use super::added::PluginGrant;
use super::names::PluginId;
use super::permissions::{FilePermissions, Permissions};
use super::sandbox::*;
use crate::ids::WorkspaceSlug;
use crate::time::Timestamp;
use std::path::{Path, PathBuf};

fn abs(rest: &str) -> PathBuf {
    let root = if cfg!(windows) { r"C:\p" } else { "/p" };
    rest.split('/')
        .filter(|s| !s.is_empty())
        .fold(PathBuf::from(root), |p, s| p.join(s))
}

/// As the desktop app lays it out: app data inside the home, the plugin's folders inside it.
fn inputs() -> StartInputs {
    StartInputs {
        workspace: WorkspaceSlug::parse("acme").unwrap(),
        paths: ResolvedPaths {
            workspace: Some(abs("home/benard/proj")),
            home: Some(abs("home/benard")),
            cache: abs("home/benard/app/plugin-cache/acme/demo"),
            data: abs("home/benard/app/plugin-data/acme/demo"),
        },
        component: abs("plugins/demo/backend.wasm"),
        compiled_root: abs("home/benard/app/compiled"),
        app_data: abs("home/benard/app"),
    }
}

fn config(read: &[&str], write: &[&str], cache: &[&str]) -> Result<StartConfig, GrantError> {
    let list = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect();
    let grant = PluginGrant {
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
    };
    start_config(&grant, &inputs())
}

#[test]
fn the_plugins_own_folders_and_below_are_allowed() {
    let c = config(&["${data}/index"], &["${cache}/git"], &["${cache}"]).unwrap();
    assert_eq!(c.app_data, abs("home/benard/app"));
    assert_eq!(c.own_data, abs("home/benard/app/plugin-data/acme/demo"));
    assert_eq!(c.own_cache, abs("home/benard/app/plugin-cache/acme/demo"));
    let guests: Vec<&str> = c.preopens.iter().map(|p| p.guest.as_str()).collect();
    assert_eq!(guests, ["/cache", "/data"]);
}

#[test]
fn a_root_inside_the_app_data_is_refused_read_or_write() {
    // The app data folder itself, read or write.
    for got in [
        config(&["${home}/app"], &[], &[]),
        config(&[], &["${home}/app"], &[]),
    ] {
        assert_eq!(
            got,
            Err(GrantError::AppDataReachable(abs("home/benard/app")))
        );
    }
    for root in [
        "${home}/app/store.db",
        "${home}/app/plugin-data",
        "${home}/app/plugin-data/acme",
        "${home}/app/plugin-data/acme/other",
        "${home}/app/plugin-cache/acme/other",
        "${home}/app/plugin-data/other-ws/demo",
    ] {
        for got in [config(&[root], &[], &[]), config(&[], &[root], &[])] {
            assert!(
                matches!(got, Err(GrantError::AppDataReachable(_))),
                "{root}: {got:?}"
            );
        }
    }
}

#[test]
fn a_root_containing_the_app_data_is_refused_read_only_included() {
    // Decided 2026-11-15: a read-only `${home}` around the app data is refused, and says the
    // app data (not the compiled code inside it) is why.
    let home = abs("home/benard");
    for got in [
        config(&["${home}"], &[], &[]),
        config(&[], &["${home}"], &[]),
    ] {
        assert_eq!(got, Err(GrantError::AppDataReachable(home.clone())));
    }
    let app = abs("home/benard/app");
    let compiled = app.join("compiled");
    assert_eq!(overlap(&home, &compiled, &app, &[]), Some(Overlap::AppData));
    assert_eq!(overlap(&app, &compiled, &app, &[]), Some(Overlap::AppData));
    let narrow = config(
        &["${home}/.cargo", "${home}/.gitconfig"],
        &["${workspace}"],
        &[],
    );
    assert!(
        narrow.is_ok(),
        "narrower roots and siblings are fine: {narrow:?}"
    );
}

#[test]
fn a_root_inside_the_compiled_code_says_so() {
    let app = abs("home/benard/app");
    let compiled = app.join("compiled");
    assert_eq!(
        overlap(&compiled.join("other"), &compiled, &app, &[]),
        Some(Overlap::Compiled)
    );
    assert_eq!(
        config(&["${home}/app/compiled/other"], &[], &[]),
        Err(GrantError::CacheReachable(abs(
            "home/benard/app/compiled/other"
        )))
    );
}

#[test]
fn the_error_says_what_the_person_needs() {
    let text = GrantError::AppDataReachable(abs("home/benard/app")).to_string();
    assert!(text.contains("Papote's own data folder"), "{text}");
    assert!(text.contains("its own data and cache folders"), "{text}");
    assert!(text.contains("${home}/.cargo"), "{text}");
}

#[test]
fn an_own_folder_outside_the_app_data_exempts_nothing() {
    // A caller's mistake (an own folder around the app data) must not open the app data up.
    let app = abs("home/benard/app");
    let own = abs("home");
    let own: [&Path; 1] = [&own];
    let compiled = app.join("compiled");
    assert_eq!(
        overlap(&app.join("store.db"), &compiled, &app, &own),
        Some(Overlap::AppData)
    );
    let mine = app.join("plugin-data/acme/demo");
    let mine_ref: [&Path; 1] = [&mine];
    assert_eq!(overlap(&mine.join("x"), &compiled, &app, &mine_ref), None);
    // An own folder is exempt below it, never above: its parent is still refused.
    assert_eq!(
        overlap(&app.join("plugin-data/acme"), &compiled, &app, &mine_ref),
        Some(Overlap::AppData)
    );
}

#[test]
fn a_relative_app_data_folder_is_unresolved() {
    let mut i = inputs();
    i.app_data = PathBuf::from("app");
    let grant = PluginGrant {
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
    };
    assert_eq!(
        start_config(&grant, &i),
        Err(GrantError::Unresolved("the app data folder"))
    );
}
