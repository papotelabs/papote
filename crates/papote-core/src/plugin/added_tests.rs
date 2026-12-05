//! The add and remove rules: requirements added along, ranges, conflicts, dependents, and
//! hostile ids.

use super::PluginError;
use super::added::*;
use super::manifest::{BackendKind, Manifest, parse};
use super::unusable::HostPlace;
use crate::not_found::NotFoundReason;
use crate::time::Timestamp;
use serde_json::{Value, json};

fn manifest(id: &str, version: &str, extra: Value) -> Manifest {
    let mut m = json!({ "id": id, "name": id.to_uppercase(), "version": version, "api": 1 });
    if let (Some(m), Some(extra)) = (m.as_object_mut(), extra.as_object()) {
        m.extend(extra.clone());
    }
    parse(&m.to_string()).unwrap()
}

fn found(list: Vec<Manifest>) -> Found {
    Found {
        valid: list,
        refused: [("folder:broken".to_owned(), "plugin.json: bad".to_owned())].into(),
    }
}

fn granted(found: &Found, ids: &[&str]) -> Vec<PluginGrant> {
    ids.iter()
        .map(|id| PluginGrant::of(found.get(id).unwrap(), Timestamp(1)))
        .collect()
}

/// How the rules name a plugin found by `manifest` (its name is its id in capitals).
fn named(id: &str) -> PluginRef {
    PluginRef {
        id: id.into(),
        name: Some(id.to_uppercase()),
    }
}

fn ids(plan: &[&Manifest]) -> Vec<String> {
    plan.iter().map(|m| m.id.to_string()).collect()
}

fn conflicting(id: &str, with: &str) -> Manifest {
    let entry = json!({ "handler": "format", "conflicts": [with, "Not An Id", id] });
    manifest(
        id,
        "1.0.0",
        json!({ "contribute": { "files.save.transform": [entry] } }),
    )
}

#[test]
fn a_plugin_without_requirements_adds_alone() {
    let f = found(vec![manifest("demo", "1.0.0", json!({}))]);
    let plan = plan_add(&f, &[], "demo").unwrap();
    assert_eq!(ids(&plan), ["demo"]);
    assert_eq!(
        AddPlan::of(&plan, &HostPlace::os_only()).plugins[0].name,
        "DEMO"
    );
}

#[test]
fn missing_requirements_are_added_first_transitively() {
    let f = found(vec![
        manifest("app", "1.0.0", json!({ "requires": { "git": "^1.2.0" } })),
        manifest(
            "git",
            "1.4.0",
            json!({ "requires": { "files": ">=1.0.0" } }),
        ),
        manifest("files", "2.0.0", json!({})),
    ]);
    assert_eq!(
        ids(&plan_add(&f, &[], "app").unwrap()),
        ["files", "git", "app"]
    );
    // One already added is checked, not added again.
    let added = granted(&f, &["files"]);
    assert_eq!(ids(&plan_add(&f, &added, "app").unwrap()), ["git", "app"]);
}

#[test]
fn a_requirement_cycle_adds_each_plugin_once() {
    let f = found(vec![
        manifest("a", "1.0.0", json!({ "requires": { "b": "*" } })),
        manifest("b", "1.0.0", json!({ "requires": { "a": "*" } })),
    ]);
    assert_eq!(ids(&plan_add(&f, &[], "a").unwrap()), ["b", "a"]);
}

#[test]
fn requirements_that_cannot_be_met_refuse_the_add() {
    let f = found(vec![
        manifest("app", "1.0.0", json!({ "requires": { "git": "^2.0.0" } })),
        manifest("git", "1.4.0", json!({})),
        manifest("lost", "1.0.0", json!({ "requires": { "nowhere": "*" } })),
        manifest(
            "odd",
            "1.0.0",
            json!({ "requires": { "git": "about two" } }),
        ),
    ]);
    let fault = |id| match plan_add(&f, &[], id) {
        Err(ChangeError::Refused(ChangeRefusal::Requirement(unmet))) => unmet.fault,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        fault("app"),
        RequirementFault::WrongVersion {
            found: "1.4.0".into(),
            wanted: "^2.0.0".into()
        }
    );
    assert_eq!(fault("lost"), RequirementFault::Missing);
    assert_eq!(fault("odd"), RequirementFault::UnreadableRange);
    // Both ends are named; a requirement not found has no name.
    assert_eq!(
        plan_add(&f, &[], "lost"),
        Err(ChangeError::Refused(ChangeRefusal::Requirement(Box::new(
            UnmetRequirement {
                plugin: named("lost"),
                requires: PluginRef {
                    id: "nowhere".into(),
                    name: None
                },
                range: "*".into(),
                fault: RequirementFault::Missing,
            }
        ))))
    );
    let Err(ChangeError::Refused(refusal)) = plan_add(&f, &[], "app") else {
        panic!("app is refused");
    };
    assert_eq!(refusal.reason(), "requirement");
    assert_eq!(refusal.plugins(), ["git"]);
}

#[test]
fn unknown_refused_and_hostile_ids_are_not_found_or_unavailable() {
    let f = found(vec![manifest("demo", "1.0.0", json!({}))]);
    for id in [
        "nope",
        "",
        "DEMO",
        "demo ",
        "../demo",
        "demo\u{0}",
        "papote",
        "folder:demo",
        "dé",
    ] {
        assert!(
            matches!(
                plan_add(&f, &[], id),
                Err(ChangeError::Plugin(PluginError::NotFound {
                    reason: NotFoundReason::UnknownPlugin,
                    ..
                }))
            ),
            "{id:?}"
        );
    }
    assert!(matches!(
        plan_add(&f, &[], "folder:broken"),
        Err(ChangeError::Plugin(PluginError::Unavailable(why))) if why == "plugin.json: bad"
    ));
}

#[test]
fn adding_twice_is_refused() {
    let f = found(vec![manifest("demo", "1.0.0", json!({}))]);
    let added = granted(&f, &["demo"]);
    assert_eq!(
        plan_add(&f, &added, "demo"),
        Err(ChangeError::Refused(ChangeRefusal::AlreadyAdded(named(
            "demo"
        ))))
    );
}

#[test]
fn declared_conflicts_refuse_the_add_from_either_side() {
    let f = found(vec![
        conflicting("prettier", "biome"),
        manifest("biome", "1.0.0", json!({})),
        manifest("solo", "1.0.0", json!({})),
    ]);
    // Only plugin ids count, and never the plugin itself.
    assert_eq!(
        declared_conflicts(f.get("prettier").unwrap()),
        ["biome".to_owned()].into()
    );
    let conflict = |plugin: &str, with: &str| {
        Err(ChangeError::Refused(ChangeRefusal::Conflict {
            plugin: named(plugin),
            with: named(with),
        }))
    };
    // The newcomer declares it.
    let added = granted(&f, &["biome"]);
    assert_eq!(
        plan_add(&f, &added, "prettier").map(|p| ids(&p)),
        conflict("prettier", "biome")
    );
    // A plugin already added declares it.
    let added = granted(&f, &["prettier"]);
    assert_eq!(
        plan_add(&f, &added, "biome").map(|p| ids(&p)),
        conflict("prettier", "biome")
    );
    // Without the other there, it adds.
    assert!(plan_add(&f, &[], "prettier").is_ok());
    assert!(plan_add(&f, &added, "solo").is_ok());
}

#[test]
fn a_conflict_between_a_plugin_and_its_own_requirement_is_refused() {
    let mut app = conflicting("app", "git");
    app.requires.insert("git".into(), "*".into());
    let f = found(vec![app, manifest("git", "1.0.0", json!({}))]);
    assert!(matches!(
        plan_add(&f, &[], "app"),
        Err(ChangeError::Refused(ChangeRefusal::Conflict { .. }))
    ));
}

#[test]
fn a_plugin_another_requires_cannot_be_removed() {
    let f = found(vec![
        manifest("app", "1.0.0", json!({ "requires": { "git": "*" } })),
        manifest("git", "1.0.0", json!({})),
    ]);
    let added = granted(&f, &["git", "app"]);
    assert_eq!(
        check_remove(&f, &added, "git"),
        Err(ChangeError::Refused(ChangeRefusal::RequiredBy {
            plugin: named("git"),
            by: vec![named("app")],
        }))
    );
    assert_eq!(required_by(&f, &added, "git"), [named("app")]);
    assert!(required_by(&f, &added, "app").is_empty());
    assert_eq!(check_remove(&f, &added, "app"), Ok(()));
    let without_app = granted(&f, &["git"]);
    assert_eq!(check_remove(&f, &without_app, "git"), Ok(()));
}

#[test]
fn removing_what_is_not_added_is_not_found_and_a_lost_plugin_can_go() {
    let f = found(vec![manifest("demo", "1.0.0", json!({}))]);
    // Found but not added is `not-added`; anything else is an unknown plugin.
    for (id, why) in [
        ("demo", NotFoundReason::NotAdded),
        ("folder:broken", NotFoundReason::NotAdded),
        ("nope", NotFoundReason::UnknownPlugin),
        ("", NotFoundReason::UnknownPlugin),
        ("../x", NotFoundReason::UnknownPlugin),
        ("DEMO", NotFoundReason::UnknownPlugin),
    ] {
        assert!(
            matches!(
                check_remove(&f, &[], id),
                Err(ChangeError::Plugin(PluginError::NotFound { reason, .. })) if reason == why
            ),
            "{id:?}"
        );
    }
    // Added once, its folder gone since: it can still be removed.
    let added = granted(&f, &["demo"]);
    assert_eq!(check_remove(&found(Vec::new()), &added, "demo"), Ok(()));
}

#[test]
fn a_grant_records_the_manifest_permissions_and_round_trips() {
    let m = manifest(
        "net",
        "1.2.3",
        json!({ "permissions": { "network": ["https://api.example.com"] } }),
    );
    let grant = PluginGrant::of(&m, Timestamp(42));
    assert_eq!(grant.permissions.network, ["https://api.example.com"]);
    let text = serde_json::to_value(&grant).unwrap();
    assert_eq!(text["plugin"], "net");
    assert_eq!(text["addedAt"], 42);
    let back: PluginGrant = serde_json::from_value(text.clone()).unwrap();
    assert_eq!(back, grant);
    // A record whose id breaks the rules is not read back.
    let mut bad = text;
    bad["plugin"] = json!("../evil");
    assert!(serde_json::from_value::<PluginGrant>(bad).is_err());
}

#[test]
fn a_grant_in_an_older_shape_is_not_read() {
    // A `workspace_plugins` body written before kinds and paths were recorded: such rows are
    // removed by store migration 8, and none is read back.
    let old = json!({
        "plugin": "demo",
        "version": "0.1.0",
        "permissions": { "programs": { "always": ["node>=22.6"] } },
        "addedAt": 7
    });
    assert!(serde_json::from_value::<PluginGrant>(old.clone()).is_err());
    let mut with_paths = old;
    with_paths["programPaths"] = json!({});
    assert!(
        serde_json::from_value::<PluginGrant>(with_paths.clone()).is_err(),
        "no backend"
    );
    with_paths["backend"] = json!("wasm");
    let grant: PluginGrant = serde_json::from_value(with_paths).unwrap();
    assert_eq!(grant.component_sha256, None);
}

#[test]
fn program_paths_are_recorded_by_name() {
    let m = manifest(
        "tools",
        "1.0.0",
        json!({ "permissions": { "programs": { "always": ["git>=2.40", "node"], "detect": ["cargo"] } } }),
    );
    let mut grant = PluginGrant::of(&m, Timestamp(1));
    assert!(grant.program_paths.is_empty());
    // `always` first, then `detect`: a detected program is granted where its path is recorded.
    assert_eq!(grant.program_names(), ["git", "node", "cargo"]);
    grant
        .program_paths
        .insert("git".into(), std::path::PathBuf::from("/usr/bin/git"));
    let text = serde_json::to_value(&grant).unwrap();
    assert_eq!(text["programPaths"]["git"], "/usr/bin/git");
    assert_eq!(serde_json::from_value::<PluginGrant>(text).unwrap(), grant);
}

fn backend(kind: &str) -> Value {
    if kind == "wasm" {
        json!({ "backend": { "kind": "wasm", "component": "b.wasm" } })
    } else {
        json!({ "power": true, "backend": { "kind": "native", "run": ["./run"] } })
    }
}

#[test]
fn a_grant_records_the_kind_it_was_added_with_and_allows_only_it() {
    let mut boxed = PluginGrant::of(&manifest("boxed", "1.0.0", backend("wasm")), Timestamp(1));
    assert_eq!(boxed.backend, BackendKind::Wasm);
    // The gateway records the hash before the grant is stored.
    assert_eq!(
        boxed.allows(BackendKind::Wasm),
        Err(BackendChanged::NoComponent)
    );
    boxed.component_sha256 = Some("ab12".into());
    assert_eq!(boxed.allows(BackendKind::Wasm), Ok(()));
    // Its plugin.json edited to run natively: refused, saying to add it again.
    let err = boxed.allows(BackendKind::Native).unwrap_err();
    assert_eq!(
        err,
        BackendChanged::Kind {
            recorded: BackendKind::Wasm,
            now: BackendKind::Native
        }
    );
    assert!(err.to_string().contains("from wasm to native"), "{err}");
    assert!(err.to_string().contains("add it again"), "{err}");

    let free = PluginGrant::of(&manifest("free", "1.0.0", backend("native")), Timestamp(1));
    assert_eq!(free.backend, BackendKind::Native);
    assert_eq!(free.allows(BackendKind::Native), Ok(()));
    assert!(free.allows(BackendKind::Wasm).is_err());

    // Added without a backend: recorded as the sandboxed kind, with no component, so a wasm
    // backend it gains later does not start under this grant, nor a native one.
    let none = PluginGrant::of(&manifest("plain", "1.0.0", json!({})), Timestamp(1));
    assert_eq!(none.backend, BackendKind::Wasm);
    let err = none.allows(BackendKind::Wasm).unwrap_err();
    assert_eq!(err, BackendChanged::NoComponent);
    assert!(err.to_string().contains("add it again"), "{err}");
    assert!(none.allows(BackendKind::Native).is_err());
}

#[test]
fn a_native_backend_starts_only_under_a_grant_that_records_power() {
    let free = PluginGrant::of(&manifest("free", "1.0.0", backend("native")), Timestamp(1));
    assert!(free.power);
    // A grant recorded without it (before the field, or edited): refused, saying to add again.
    let mut unrecorded = free.clone();
    unrecorded.power = false;
    let err = unrecorded.allows(BackendKind::Native).unwrap_err();
    assert_eq!(err, BackendChanged::NotPower);
    assert!(err.to_string().contains("add it again"), "{err}");
    // A wasm plugin is no different for saying `power`.
    let mut boxed = PluginGrant::of(&manifest("boxed", "1.0.0", backend("wasm")), Timestamp(1));
    assert!(!boxed.power);
    boxed.component_sha256 = Some("ab12".into());
    assert_eq!(boxed.allows(BackendKind::Wasm), Ok(()));
}

#[test]
fn proposable_leaves_out_the_added_and_those_an_add_would_refuse_sorted_by_id() {
    let f = found(vec![
        manifest("wiki", "1.0.0", json!({})),
        conflicting("prettier", "biome"),
        manifest("biome", "1.0.0", json!({})),
        manifest("app", "1.0.0", json!({ "requires": { "gone": "^1.0.0" } })),
        manifest("files", "1.0.0", json!({})),
    ]);
    assert_eq!(
        ids(&proposable(&f, &[], false)),
        ["biome", "files", "prettier", "wiki"]
    );
    // Added: not listed; conflicting with an added plugin: not listed either.
    let added = granted(&f, &["biome"]);
    assert_eq!(ids(&proposable(&f, &added, false)), ["files", "wiki"]);
}

#[test]
fn proposable_lists_experimental_plugins_only_when_the_setting_is_on() {
    let f = found(vec![
        manifest("files", "1.0.0", json!({})),
        manifest("lab", "1.0.0", json!({ "experimental": true })),
    ]);
    assert_eq!(ids(&proposable(&f, &[], false)), ["files"]);
    assert_eq!(ids(&proposable(&f, &[], true)), ["files", "lab"]);
}
