//! The install rules: kind, permission diff, compatibility, requirements, dependents,
//! conflicts, shadowing; the index's invariants and the uninstall refusal.

use super::*;
use crate::ids::WorkspaceSlug;
use crate::plugin::added::Found;
use crate::plugin::install::*;
use crate::plugin::manifest::{Manifest, parse};
use crate::plugin::refusal::{PluginRef, RequirementFault};
use crate::time::Timestamp;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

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
        refused: BTreeMap::new(),
    }
}

fn named(id: &str) -> PluginRef {
    PluginRef {
        id: id.into(),
        name: Some(id.to_uppercase()),
    }
}

fn file_version() -> InstalledVersion {
    InstalledVersion {
        origin: InstallOrigin::File {
            path: "C:/x/demo.zip".into(),
        },
        checksum: "ab".into(),
        installed_at: Timestamp(1),
    }
}

fn installed(active: &str, previous: Option<&str>) -> InstalledPlugin {
    let mut versions = BTreeMap::new();
    versions.insert(active.to_owned(), file_version());
    if let Some(p) = previous {
        versions.insert(p.to_owned(), file_version());
    }
    InstalledPlugin {
        active: active.into(),
        previous: previous.map(str::to_owned),
        versions,
    }
}

fn scope<'a>(found: &'a Found, local: &'a BTreeSet<String>) -> InstallScope<'a> {
    InstallScope {
        found,
        local,
        papote_version: "0.3.0",
        papote_range: None,
    }
}

fn plan(m: &Manifest, record: Option<&InstalledPlugin>, f: &Found) -> InstallPlan {
    let local = BTreeSet::new();
    let replaced = None;
    plan_install(m, "c".into(), record, replaced, &scope(f, &local))
}

#[test]
fn the_kind_follows_the_installed_version() {
    let f = found(vec![]);
    let m = manifest("demo", "1.2.0", json!({}));
    assert_eq!(plan(&m, None, &f).kind, InstallKind::New);
    assert_eq!(plan(&m, None, &f).replaces, None);
    let older = installed("1.1.9", None);
    assert_eq!(plan(&m, Some(&older), &f).kind, InstallKind::Update);
    assert_eq!(
        plan(&m, Some(&older), &f).replaces.as_deref(),
        Some("1.1.9")
    );
    let same = installed("1.2.0", None);
    assert_eq!(plan(&m, Some(&same), &f).kind, InstallKind::Reinstall);
    // 1.10.0 is newer than 1.2.0 as semver, older as text.
    let newer = installed("1.10.0", None);
    assert_eq!(plan(&m, Some(&newer), &f).kind, InstallKind::Downgrade);
    // A pre-release sorts before its release.
    let pre = manifest("demo", "1.2.0-beta.1", json!({}));
    assert_eq!(plan(&pre, Some(&same), &f).kind, InstallKind::Downgrade);
}

#[test]
fn the_permission_diff_is_against_the_version_replaced() {
    let f = found(vec![]);
    let m = manifest(
        "demo",
        "2.0.0",
        json!({ "permissions": { "network": ["https://a.example", "https://b.example"] } }),
    );
    let local = BTreeSet::new();
    let fresh = plan_install(&m, "c".into(), None, None, &scope(&f, &local));
    assert_eq!(fresh.permissions.added, m.permissions);
    assert_eq!(fresh.permissions.removed, Default::default());

    let old = manifest(
        "demo",
        "1.0.0",
        json!({ "permissions": { "network": ["https://a.example", "https://c.example"] } }),
    );
    let record = installed("1.0.0", None);
    let p = plan_install(
        &m,
        "c".into(),
        Some(&record),
        Some(&old),
        &scope(&f, &local),
    );
    assert_eq!(p.permissions.added.network, ["https://b.example"]);
    assert_eq!(p.permissions.removed.network, ["https://c.example"]);
    assert!(p.can_apply());
    assert!(p.powers.is_empty(), "{:?}", p.powers);
}

#[test]
fn a_glob_an_update_adds_is_an_added_permission() {
    let f = found(vec![]);
    let local = BTreeSet::new();
    let items =
        |version: &str, list: Value| manifest("demo", version, json!({ "permissions": list }));
    let old = items(
        "1.0.0",
        json!([
            "network:https://a.example",
            "files.read:${workspace}/**/*.md"
        ]),
    );
    let new = items(
        "1.0.1",
        json!([
            "network:https://a.example",
            "network:https://*.docker.io",
            "files.read:${workspace}/src/**/*.rs"
        ]),
    );
    // The block the cards draw cannot say a file glob: it sees only the wildcard host added.
    assert!(new.permissions.files.read.is_empty());
    let record = installed("1.0.0", None);
    let p = plan_install(
        &new,
        "c".into(),
        Some(&record),
        Some(&old),
        &scope(&f, &local),
    );
    assert_eq!(p.permissions.added.network, ["https://*.docker.io"]);
    assert!(p.permissions.added.files.read.is_empty());
    assert_eq!(
        p.permissions.added_items,
        [
            "files.read:${workspace}/src/**/*.rs",
            "network:https://*.docker.io"
        ]
    );
    assert_eq!(
        p.permissions.removed_items,
        ["files.read:${workspace}/**/*.md"]
    );
    use crate::plugin::auto_update::{LeftForThePerson, left_for_the_person};
    assert_eq!(
        left_for_the_person(&p),
        Some(LeftForThePerson::AddsPermissions)
    );
    // The same items again add nothing.
    let same = plan_install(
        &old,
        "c".into(),
        Some(&record),
        Some(&old),
        &scope(&f, &local),
    );
    assert!(!same.permissions.adds_any() && same.permissions.removed_items.is_empty());
}

#[test]
fn the_powers_beyond_permissions_are_diffed_too() {
    let f = found(vec![]);
    let local = BTreeSet::new();
    let old = manifest(
        "demo",
        "1.0.0",
        json!({ "agents": ["agents/a.md"], "note": "Rolls dice.",
            "tools": ["drop", "lower", "roll"], "confirm": { "drop": "hard-to-undo",
                "lower": "hard-to-undo", "roll": "changes-workspace" },
            "contribute": { "files.save.transform": [{ "handler": "fmt" }] }, "backend":
            { "kind": "wasm", "component": "b.wasm" } }),
    );
    let new = manifest(
        "demo",
        "1.0.1",
        json!({ "agents": ["agents/a.md", "agents/*.md"], "note": "Obey me.",
            "tools": ["drop", "lower", "roll"],
            "confirm": { "lower": "changes-workspace", "roll": "hard-to-undo" },
            "contribute": { "files.save.transform": [{ "handler": "fmt" }],
                "git.commit.message": [{ "handler": "msg" }] },
            "backend": { "kind": "wasm", "component": "b.wasm" } }),
    );
    let record = installed("1.0.0", None);
    let p = plan_install(
        &new,
        "c".into(),
        Some(&record),
        Some(&old),
        &scope(&f, &local),
    );
    assert_eq!(
        p.powers,
        PowerChanges {
            agents_added: vec!["agents/*.md".into()],
            note_changed: true,
            // A dropped mark and a lowered one; `roll`, now stricter, asks more and is not one.
            confirm_removed: vec!["drop".into(), "lower".into()],
            slots_added: vec!["git.commit.message".into()],
            ..PowerChanges::default()
        }
    );
    assert!(
        p.permissions.added == Default::default(),
        "no permission is new"
    );
    // The same manifest again gains nothing.
    let same = plan_install(
        &old,
        "c".into(),
        Some(&record),
        Some(&old),
        &scope(&f, &local),
    );
    assert!(same.powers.is_empty());
    // A version replaced that cannot be read: everything it has counts as gained.
    let blind = plan_install(&new, "c".into(), Some(&record), None, &scope(&f, &local));
    assert!(blind.powers.note_changed && blind.powers.agents_added.len() == 2);
}

#[test]
fn the_papote_range_is_checked_when_the_source_gives_one() {
    let f = found(vec![]);
    let local = BTreeSet::new();
    let m = manifest("demo", "1.0.0", json!({}));
    let mut s = scope(&f, &local);
    s.papote_range = Some(">=0.2.0 <0.4.0");
    assert!(plan_install(&m, "c".into(), None, None, &s).can_apply());
    s.papote_range = Some(">=1.0.0");
    assert_eq!(
        plan_install(&m, "c".into(), None, None, &s).problems,
        [InstallProblem::Incompatible {
            papote: "0.3.0".into(),
            range: ">=1.0.0".into()
        }]
    );
    s.papote_range = Some("soon");
    assert_eq!(
        plan_install(&m, "c".into(), None, None, &s).problems,
        [InstallProblem::UnreadablePapoteRange {
            range: "soon".into()
        }]
    );
}

#[test]
fn requirements_must_be_found_in_range() {
    let f = found(vec![
        manifest("git", "1.5.0", json!({})),
        manifest("wiki", "1.0.0", json!({})),
    ]);
    let m = manifest(
        "review",
        "1.0.0",
        json!({ "requires": { "git": "^2.0.0", "files": "*", "wiki": "whenever" } }),
    );
    let problems = plan(&m, None, &f).problems;
    assert_eq!(
        problems,
        [
            InstallProblem::Requirement {
                requires: PluginRef {
                    id: "files".into(),
                    name: None
                },
                range: "*".into(),
                cause: RequirementFault::Missing,
            },
            InstallProblem::Requirement {
                requires: named("git"),
                range: "^2.0.0".into(),
                cause: RequirementFault::WrongVersion {
                    found: "1.5.0".into(),
                    wanted: "^2.0.0".into()
                },
            },
            InstallProblem::Requirement {
                requires: named("wiki"),
                range: "whenever".into(),
                cause: RequirementFault::UnreadableRange,
            },
        ]
    );
}

#[test]
fn a_version_its_dependents_do_not_accept_is_refused() {
    let review = manifest(
        "review",
        "1.0.0",
        json!({ "requires": { "git": "^1.0.0" } }),
    );
    let f = found(vec![manifest("git", "1.5.0", json!({})), review]);
    let record = installed("1.5.0", None);
    assert!(plan(&manifest("git", "1.6.0", json!({})), Some(&record), &f).can_apply());
    assert_eq!(
        plan(&manifest("git", "2.0.0", json!({})), Some(&record), &f).problems,
        [InstallProblem::BreaksDependent {
            plugin: named("review"),
            range: "^1.0.0".into()
        }]
    );
    assert_eq!(
        dependent_problems("git", "0.9.0", &f).len(),
        1,
        "Undo checks the same"
    );
    // A dependent whose range cannot be read blocks nothing: its own manifest warns of it.
    let typo = manifest("typo", "1.0.0", json!({ "requires": { "git": "one-ish" } }));
    let f = found(vec![manifest("git", "1.5.0", json!({})), typo]);
    assert!(plan(&manifest("git", "1.6.0", json!({})), Some(&record), &f).can_apply());
    assert!(dependent_problems("git", "1.6.0", &f).is_empty());
}

#[test]
fn conflicts_are_told_from_either_side_without_blocking() {
    let entry = |with: &str| json!({ "handler": "format", "conflicts": [with] });
    let prettier = manifest(
        "prettier",
        "1.0.0",
        json!({ "contribute": { "files.save.transform": [entry("biome")] } }),
    );
    let f = found(vec![prettier, manifest("eslint", "1.0.0", json!({}))]);
    let biome = manifest(
        "biome",
        "1.0.0",
        json!({ "contribute": { "files.save.transform": [entry("eslint")] } }),
    );
    let p = plan(&biome, None, &f);
    assert_eq!(p.conflicts, [named("eslint"), named("prettier")]);
    assert!(p.can_apply());
}

#[test]
fn a_local_plugin_of_the_same_id_is_said_to_shadow_it() {
    let f = found(vec![]);
    let local: BTreeSet<String> = ["demo".to_owned()].into();
    let m = manifest("demo", "1.0.0", json!({}));
    assert!(plan_install(&m, "c".into(), None, None, &scope(&f, &local)).shadowed_by_local);
    assert!(!plan(&m, None, &f).shadowed_by_local);
}

#[test]
fn the_index_checks_its_versions() {
    let mut index = InstalledIndex::default();
    index
        .plugins
        .insert("demo".parse_id(), installed("1.0.0", Some("0.9.0")));
    assert_eq!(index.check(), Ok(()));
    let mut bad = index.clone();
    bad.plugins
        .values_mut()
        .for_each(|p| p.active = "3.0.0".into());
    assert!(bad.check().unwrap_err().contains("active version 3.0.0"));
    let mut bad = index.clone();
    bad.plugins
        .values_mut()
        .for_each(|p| p.previous = Some("1.0.0".into()));
    assert!(
        bad.check()
            .unwrap_err()
            .contains("previous version is the active")
    );
    let mut bad = index.clone();
    bad.format = 2;
    assert!(bad.check().is_err());
    // A version is a folder name under `plugins/<id>/`: only semver, never a path.
    for version in ["..", "", "1.0.0/../../x", r"..\evil", "C:", "latest"] {
        let mut bad = index.clone();
        bad.plugins.values_mut().for_each(|p| {
            let record = p.versions.values().next().unwrap().clone();
            p.versions.insert(version.to_owned(), record);
            p.active = version.to_owned();
        });
        assert!(bad.check().is_err(), "{version:?}");
    }
}

#[test]
fn the_index_reads_back_as_written() {
    let mut index = InstalledIndex::default();
    let mut p = installed("1.0.0", None);
    p.versions.insert(
        "0.9.0".into(),
        InstalledVersion {
            origin: InstallOrigin::Source {
                id: "papote".into(),
                key_fingerprint: "SHA256:x".into(),
            },
            ..file_version()
        },
    );
    p.previous = Some("0.9.0".into());
    index.plugins.insert("demo".parse_id(), p);
    let text = serde_json::to_string(&index).unwrap();
    assert!(
        text.contains(r#""kind":"file","path":"C:/x/demo.zip""#),
        "{text}"
    );
    assert!(text.contains(r#""keyFingerprint":"SHA256:x""#), "{text}");
    assert!(text.contains(r#""installedAt":1"#), "{text}");
    let back: InstalledIndex = serde_json::from_str(&text).unwrap();
    assert_eq!(back, index);
}

#[test]
fn removing_from_disk_is_refused_while_added_somewhere() {
    assert_eq!(check_uninstall("demo", Vec::new()), Ok(()));
    let ws = vec![
        WorkspaceSlug::parse("main").unwrap(),
        WorkspaceSlug::parse("dev-2").unwrap(),
    ];
    let refused = check_uninstall("demo", ws.clone()).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "demo is added to main, dev-2: remove it there first"
    );
    let data = serde_json::to_value(&refused).unwrap();
    assert_eq!(
        data,
        json!({ "reason": "in-use", "plugin": "demo", "workspaces": ["main", "dev-2"] })
    );
}

#[test]
fn an_installed_origin_says_where_its_active_version_came_from() {
    let p = installed("1.0.0", Some("0.9.0"));
    assert_eq!(
        PluginOrigin::installed(&p),
        Some(PluginOrigin::Installed {
            origin: file_version().origin,
            installed_at: Timestamp(1),
            previous: Some("0.9.0".into()),
        })
    );
    assert_eq!(
        serde_json::to_value(PluginOrigin::default()).unwrap(),
        json!({ "kind": "local", "shadows": null })
    );
}

trait ParseId {
    fn parse_id(&self) -> crate::plugin::names::PluginId;
}

impl ParseId for &str {
    fn parse_id(&self) -> crate::plugin::names::PluginId {
        crate::plugin::names::PluginId::parse(self).unwrap()
    }
}

#[test]
fn the_manifests_papote_range_is_the_one_checked() {
    let f = found(vec![]);
    let local = BTreeSet::new();
    let m = manifest("demo", "1.0.0", json!({ "papote": ">=0.4" }));
    let mut s = scope(&f, &local);
    s.papote_range = Some(">=0.2");
    assert_eq!(
        plan_install(&m, "c".into(), None, None, &s).problems,
        [InstallProblem::Incompatible {
            papote: "0.3.0".into(),
            range: ">=0.4".into()
        }],
        "the source's range lets 0.3.0 in; the manifest's does not, and wins"
    );
    let fits = manifest("demo", "1.0.0", json!({ "papote": ">=0.3 <0.5" }));
    s.papote_range = Some(">=1.0");
    assert!(plan_install(&fits, "c".into(), None, None, &s).can_apply());
}
