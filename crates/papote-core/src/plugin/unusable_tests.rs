//! Which `files.*` roots are listed as unusable here, and why (`os`, `appData`, `noHome`,
//! `noFolder`).

use super::permissions::{FilePermissions, HostOs, Permissions};
use super::unusable::*;
use serde_json::json;
use std::path::PathBuf;

/// An absolute host path on this OS: `C:\p\<rest>` on Windows, `/p/<rest>` elsewhere.
fn abs(rest: &str) -> PathBuf {
    let root = if cfg!(windows) { r"C:\p" } else { "/p" };
    rest.split('/')
        .filter(|s| !s.is_empty())
        .fold(PathBuf::from(root), |p, s| p.join(s))
}

/// The same path as a manifest writes a literal root (forward slashes).
fn literal(rest: &str) -> String {
    abs(rest).to_string_lossy().replace('\\', "/")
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

/// The desktop layout: the app data inside the home.
fn desktop() -> HostPlace {
    HostPlace {
        os: HostOs::current(),
        app_data: Some(abs("home/benard/AppData/Roaming/papote")),
        home: HostHome::At(abs("home/benard")),
        workspace_has_folder: None,
    }
}

fn os(root: &str) -> UnusableRoot {
    UnusableRoot {
        root: root.into(),
        reason: UnusableReason::Os,
    }
}

fn app_data(root: &str) -> UnusableRoot {
    UnusableRoot {
        root: root.into(),
        reason: UnusableReason::AppData,
    }
}

#[test]
fn literal_roots_unusable_on_an_os_are_listed_once() {
    let p = files(
        &["/opt/tool", "${home}/.config", "C:/tools"],
        &["/opt/tool", "${workspace}"],
        &["/var/cache/x"],
    );
    assert_eq!(p.validate(), Ok(()));
    let on = |os| HostPlace {
        os,
        app_data: None,
        home: HostHome::Unknown,
        workspace_has_folder: None,
    };
    assert_eq!(
        on(HostOs::Windows).unusable_roots(&p),
        [os("/opt/tool"), os("/var/cache/x")]
    );
    assert_eq!(on(HostOs::Unix).unusable_roots(&p), [os("C:/tools")]);
    assert!(
        HostPlace::os_only()
            .unusable_roots(&Permissions::default())
            .is_empty()
    );
}

#[test]
fn a_home_around_the_app_data_is_unusable_read_only_included() {
    // Decided 2026-11-15: no grant may contain the app data, read-only included.
    for p in [
        files(&["${home}"], &[], &[]),
        files(&[], &["${home}"], &[]),
        files(&[], &[], &["${home}/AppData"]),
    ] {
        let root = p
            .files
            .read
            .iter()
            .chain(&p.files.write)
            .chain(&p.files.cache);
        let root = root.clone().next().unwrap().clone();
        assert_eq!(desktop().unusable_roots(&p), [app_data(&root)]);
    }
}

#[test]
fn the_app_data_itself_and_what_lies_inside_are_unusable() {
    let p = files(
        &[
            "${home}/AppData/Roaming/papote",
            "${home}/AppData/Roaming/papote/plugin-data/acme/other",
        ],
        &[],
        &[],
    );
    assert_eq!(
        desktop().unusable_roots(&p),
        [
            app_data("${home}/AppData/Roaming/papote"),
            app_data("${home}/AppData/Roaming/papote/plugin-data/acme/other"),
        ]
    );
}

#[test]
fn narrower_roots_and_own_folders_are_usable() {
    let p = files(
        &[
            "${home}/.cargo",
            "${home}/.gitconfig",
            "${home}/AppData/Roaming/other",
        ],
        &["${workspace}", "${data}/x"],
        &["${cache}"],
    );
    assert!(desktop().unusable_roots(&p).is_empty());
}

#[test]
fn a_literal_root_around_the_app_data_is_unusable() {
    let around = literal("home");
    let inside = literal("home/benard/AppData/Roaming/papote/store.db");
    let beside = literal("home/benard/.cargo");
    let p = files(&[&around, &inside, &beside], &[], &[]);
    assert_eq!(
        desktop().unusable_roots(&p),
        [app_data(&around), app_data(&inside)]
    );
}

/// On Windows the comparison ignores letter case, as its file systems do.
#[cfg(windows)]
#[test]
fn letter_case_does_not_hide_the_app_data_on_windows() {
    let p = files(&["c:/P/HOME"], &[], &[]);
    assert_eq!(desktop().unusable_roots(&p), [app_data("c:/P/HOME")]);
}

#[test]
fn an_unusable_os_root_is_said_once_with_the_os_reason() {
    // `/opt/tool` on Windows is drive-relative: the OS reason wins over any other.
    let place = HostPlace {
        os: HostOs::Windows,
        ..desktop()
    };
    let p = files(&["/opt/tool"], &["/opt/tool"], &[]);
    assert_eq!(place.unusable_roots(&p), [os("/opt/tool")]);
}

#[test]
fn without_a_known_home_or_app_data_only_the_os_rule_applies() {
    let p = files(&["${home}"], &[], &[]);
    let no_home = HostPlace {
        home: HostHome::Unknown,
        ..desktop()
    };
    assert!(no_home.unusable_roots(&p).is_empty());
    let no_app_data = HostPlace {
        app_data: None,
        ..desktop()
    };
    assert!(no_app_data.unusable_roots(&p).is_empty());
}

#[test]
fn the_wire_shape_is_root_and_reason() {
    assert_eq!(
        serde_json::to_value(app_data("${home}")).unwrap(),
        json!({ "root": "${home}", "reason": "appData" })
    );
    assert_eq!(
        serde_json::to_value(os("/opt/tool")).unwrap(),
        json!({ "root": "/opt/tool", "reason": "os" })
    );
}

/// The backend of a manifest written with `backend` (`null` for none).
fn backend(backend: serde_json::Value) -> Option<super::manifest::Backend> {
    // `power`, so that a native backend is read too.
    let mut m =
        json!({ "id": "tool", "name": "Tool", "version": "1.0.0", "api": 1, "power": true });
    if !backend.is_null() {
        m["backend"] = backend;
    }
    super::manifest::parse(&m.to_string()).unwrap().backend
}

/// A home around the app data, and a root unusable on this OS.
fn both_rules() -> (Permissions, Vec<UnusableRoot>) {
    let other_os = match HostOs::current() {
        HostOs::Windows => "/opt/tool",
        HostOs::Unix => "C:/tools",
    };
    (
        files(&["${home}", other_os], &[], &[]),
        vec![app_data("${home}"), os(other_os)],
    )
}

#[test]
fn a_wasm_plugin_is_judged_by_the_sandbox_rules() {
    let (p, expected) = both_rules();
    let explicit = backend(json!({ "kind": "wasm", "component": "plugin.wasm" }));
    assert_eq!(desktop().unusable_for(explicit.as_ref(), &p), expected);
    // Without `kind`, a component is wasm: the default kind is judged too.
    let default = backend(json!({ "component": "plugin.wasm" }));
    assert_eq!(desktop().unusable_for(default.as_ref(), &p), expected);
}

#[test]
fn a_native_plugin_runs_unsandboxed_so_no_root_is_unusable() {
    let (p, _) = both_rules();
    let native = backend(json!({ "kind": "native", "run": ["./bin/tool"] }));
    assert!(native.is_some());
    assert!(desktop().unusable_for(native.as_ref(), &p).is_empty());
}

#[test]
fn a_plugin_without_a_backend_starts_nothing_so_no_root_is_unusable() {
    let (p, _) = both_rules();
    assert!(backend(serde_json::Value::Null).is_none());
    assert!(desktop().unusable_for(None, &p).is_empty());
}

fn no_folder(root: &str) -> UnusableRoot {
    UnusableRoot {
        root: root.into(),
        reason: UnusableReason::NoFolder,
    }
}

#[test]
fn a_workspace_root_is_flagged_only_in_a_workspace_without_a_folder() {
    let p = files(&["${workspace}"], &["${workspace}/.git"], &["${data}"]);
    assert_eq!(
        desktop().in_workspace(false).unusable_roots(&p),
        [no_folder("${workspace}"), no_folder("${workspace}/.git")]
    );
    assert!(desktop().in_workspace(true).unusable_roots(&p).is_empty());
    // No workspace in hand (the store page): not judged.
    assert!(desktop().unusable_roots(&p).is_empty());
}

#[test]
fn a_workspace_lookalike_is_refused_by_the_manifest_and_never_flagged() {
    // `${workspace}x` names no variable: the manifest check refuses it, and the list, which
    // runs after that check, would not take it for `${workspace}` anyway.
    let p = files(&["${workspace}x", "${workspace}-other/a"], &[], &[]);
    assert!(p.validate().is_err());
    let place = HostPlace {
        os: HostOs::current(),
        ..desktop().in_workspace(false)
    };
    assert!(
        place
            .unusable_roots(&p)
            .iter()
            .all(|u| u.reason != UnusableReason::NoFolder)
    );
}

#[test]
fn the_os_reason_comes_before_app_data_which_comes_before_no_folder() {
    // One root holds one reason, the first: `os`, then `appData`, then `noFolder`.
    let windows = HostPlace {
        os: HostOs::Windows,
        ..desktop().in_workspace(false)
    };
    let p = files(&["/opt/tool", "${home}", "${workspace}"], &[], &[]);
    assert_eq!(
        windows.unusable_roots(&p),
        [
            os("/opt/tool"),
            app_data("${home}"),
            no_folder("${workspace}")
        ]
    );
}

#[test]
fn a_native_or_backend_less_plugin_never_gets_no_folder() {
    let p = files(&["${workspace}"], &[], &[]);
    let place = desktop().in_workspace(false);
    let wasm = backend(json!({ "kind": "wasm", "component": "b.wasm" }));
    assert_eq!(
        place.unusable_for(wasm.as_ref(), &p),
        [no_folder("${workspace}")]
    );
    let native = backend(json!({ "kind": "native", "run": ["./run"] }));
    assert!(place.unusable_for(native.as_ref(), &p).is_empty());
    assert!(place.unusable_for(None, &p).is_empty());
}

#[test]
fn no_folder_is_written_no_folder_on_the_wire() {
    assert_eq!(
        serde_json::to_value(no_folder("${workspace}")).unwrap(),
        json!({ "root": "${workspace}", "reason": "noFolder" })
    );
}

fn no_home(root: &str) -> UnusableRoot {
    UnusableRoot {
        root: root.into(),
        reason: UnusableReason::NoHome,
    }
}

/// The desktop layout on a machine known to have no home folder.
fn homeless() -> HostPlace {
    HostPlace {
        home: HostHome::Missing,
        ..desktop()
    }
}

#[test]
fn a_home_root_is_no_home_only_where_the_home_is_known_missing() {
    let p = files(
        &["${home}"],
        &["${home}/.cargo"],
        &["${data}", "${cache}/x"],
    );
    assert_eq!(
        homeless().unusable_roots(&p),
        [no_home("${home}"), no_home("${home}/.cargo")]
    );
    // Not known (no sandbox, a fake): not judged, unlike known missing.
    let unknown = HostPlace {
        home: HostHome::Unknown,
        ..desktop()
    };
    assert!(unknown.unusable_roots(&p).is_empty());
    // Known: judged against the app data only (`.cargo` is beside it).
    assert_eq!(desktop().unusable_roots(&p), [app_data("${home}")]);
}

#[test]
fn a_home_lookalike_is_refused_by_the_manifest_and_never_no_home() {
    let p = files(&["${home}x", "${homes}/a"], &[], &[]);
    assert!(p.validate().is_err());
    assert!(
        homeless()
            .unusable_roots(&p)
            .iter()
            .all(|u| u.reason != UnusableReason::NoHome)
    );
}

#[test]
fn no_home_comes_after_os_and_app_data_and_before_no_folder() {
    // Each root its first reason: `os`, `appData`, `noHome`, then `noFolder`.
    let place = HostPlace {
        os: HostOs::Windows,
        ..homeless().in_workspace(false)
    };
    let p = files(
        &[
            "/opt/tool",
            "C:/p/home",
            "${home}/.gitconfig",
            "${workspace}",
        ],
        &[],
        &[],
    );
    let expected_app_data = if cfg!(windows) {
        vec![app_data("C:/p/home")]
    } else {
        // Elsewhere the app data is `/p/…`, which `C:/p/home` does not contain.
        Vec::new()
    };
    let mut expected = vec![os("/opt/tool")];
    expected.extend(expected_app_data);
    expected.extend([no_home("${home}/.gitconfig"), no_folder("${workspace}")]);
    assert_eq!(place.unusable_roots(&p), expected);
}

#[test]
fn only_a_wasm_plugin_gets_no_home() {
    let p = files(&["${home}"], &[], &[]);
    let wasm = backend(json!({ "kind": "wasm", "component": "b.wasm" }));
    assert_eq!(
        homeless().unusable_for(wasm.as_ref(), &p),
        [no_home("${home}")]
    );
    let native = backend(json!({ "kind": "native", "run": ["./run"] }));
    assert!(homeless().unusable_for(native.as_ref(), &p).is_empty());
    assert!(homeless().unusable_for(None, &p).is_empty());
}

#[test]
fn no_home_is_written_no_home_on_the_wire() {
    assert_eq!(
        serde_json::to_value(no_home("${home}")).unwrap(),
        json!({ "root": "${home}", "reason": "noHome" })
    );
}

#[test]
fn the_server_s_resolved_home_is_known_present_or_known_missing() {
    assert_eq!(HostHome::from(None), HostHome::Missing);
    let at = abs("home/benard");
    assert_eq!(HostHome::from(Some(at.clone())), HostHome::At(at));
}
