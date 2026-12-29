//! Program paths in grants: resolved when a plugin is added (and when a workspace is seeded),
//! kept as recorded afterwards, and replaced only by **Detect again**.

use super::tests::{dev, setup_with};
use super::*;
use crate::fakes::block_on;
use crate::not_found::NotFoundReason;
use serde_json::json;
use std::path::PathBuf;

fn tools_plugin() -> serde_json::Value {
    json!({ "id": "tools", "name": "Tools", "version": "1.0.0", "api": 1,
        "permissions": { "programs": { "always": ["git>=2.40", "node"], "detect": ["cargo"] } } })
}

fn grant_of(gateway: &PluginGateway, id: &str) -> PluginGrant {
    let list = block_on(gateway.store.added_plugins(&dev())).unwrap();
    list.into_iter().find(|g| g.plugin.as_str() == id).unwrap()
}

#[test]
fn adding_records_where_each_granted_program_was_found() {
    let s = setup_with(vec![tools_plugin()]);
    s.plugins
        .set_programs([("git".to_owned(), PathBuf::from("/bin/git"))].into());
    let plan = block_on(s.gateway.add_plan(&dev(), "tools")).unwrap();
    block_on(s.gateway.add(&dev(), "tools", &plan)).unwrap();
    let grant = grant_of(&s.gateway, "tools");
    // git found, node not (no entry: the runner answers program-missing), cargo (a detect
    // entry) not found either, so not granted.
    assert_eq!(
        grant.program_paths,
        [("git".to_owned(), PathBuf::from("/bin/git"))].into()
    );
    // Once for the plan shown, once more when it is added: `always`, then `detect`.
    let all = vec!["git".to_owned(), "node".to_owned(), "cargo".to_owned()];
    assert_eq!(s.plugins.located(), [all.clone(), all]);
    // The host is told the same record.
    assert_eq!(s.plugins.added(&dev())[0], grant);
}

#[test]
fn detect_again_replaces_the_recorded_paths() {
    let s = setup_with(vec![tools_plugin()]);
    let plan = block_on(s.gateway.add_plan(&dev(), "tools")).unwrap();
    block_on(s.gateway.add(&dev(), "tools", &plan)).unwrap();
    assert!(grant_of(&s.gateway, "tools").program_paths.is_empty());

    s.plugins.set_programs(
        [
            ("git".to_owned(), PathBuf::from("/opt/git")),
            ("node".to_owned(), PathBuf::from("/opt/node")),
        ]
        .into(),
    );
    let grant = block_on(s.gateway.detect_programs(&dev(), "tools")).unwrap();
    assert_eq!(grant.program_paths.len(), 2);
    assert_eq!(grant_of(&s.gateway, "tools"), grant);
    assert_eq!(s.plugins.added(&dev())[0], grant);
    // Nothing else of the grant changes.
    assert_eq!(grant.added_at, s.plugins.added(&dev())[0].added_at);
}

#[test]
fn detect_again_removes_the_paths_of_programs_no_longer_found() {
    let s = setup_with(vec![tools_plugin()]);
    s.plugins.set_programs(
        [
            ("git".to_owned(), PathBuf::from("/opt/git")),
            ("node".to_owned(), PathBuf::from("/opt/node")),
        ]
        .into(),
    );
    let plan = block_on(s.gateway.add_plan(&dev(), "tools")).unwrap();
    block_on(s.gateway.add(&dev(), "tools", &plan)).unwrap();
    assert_eq!(grant_of(&s.gateway, "tools").program_paths.len(), 2);

    s.plugins
        .set_programs([("git".to_owned(), PathBuf::from("/opt/git"))].into());
    let grant = block_on(s.gateway.detect_programs(&dev(), "tools")).unwrap();
    assert_eq!(
        grant.program_paths,
        [("git".to_owned(), PathBuf::from("/opt/git"))].into(),
        "node's stale path is gone"
    );
    assert_eq!(grant_of(&s.gateway, "tools"), grant);
    assert_eq!(s.plugins.added(&dev())[0], grant);
}

#[test]
fn detect_again_needs_the_plugin_added() {
    let s = setup_with(vec![tools_plugin()]);
    let err = block_on(s.gateway.detect_programs(&dev(), "tools")).unwrap_err();
    assert!(
        matches!(&err, GatewayError::Plugin(PluginError::NotFound { reason, .. })
            if reason == &NotFoundReason::NotAdded),
        "{err:?}"
    );
}

#[test]
fn the_version_is_read_and_checked_against_the_manifest() {
    use crate::plugin::program_check::ProgramState;
    let s = setup_with(vec![tools_plugin()]);
    s.plugins.set_programs(
        [
            ("git".to_owned(), PathBuf::from("/bin/git")),
            ("node".to_owned(), PathBuf::from("/bin/node")),
        ]
        .into(),
    );
    s.plugins.set_versions(
        [
            ("git".to_owned(), "git version 2.30.1\n".to_owned()),
            ("node".to_owned(), "v22.6.0\n".to_owned()),
        ]
        .into(),
    );
    let plan = block_on(s.gateway.add_plan(&dev(), "tools")).unwrap();
    // The plan shows what would be recorded.
    let shown: Vec<_> = plan.plugins[0]
        .program_checks
        .iter()
        .map(|c| (c.name.as_str(), c.version.as_deref(), c.state))
        .collect();
    assert_eq!(
        shown,
        [
            ("git", Some("2.30.1"), ProgramState::TooOld),
            ("node", Some("22.6.0"), ProgramState::Found),
            ("cargo", None, ProgramState::Missing),
        ]
    );
    block_on(s.gateway.add(&dev(), "tools", &plan)).unwrap();
    let grant = grant_of(&s.gateway, "tools");
    assert_eq!(grant.program_checks, plan.plugins[0].program_checks);
    // git is too old: no path for the runner, which answers program-missing.
    assert_eq!(
        grant.program_paths,
        [("node".to_owned(), PathBuf::from("/bin/node"))].into()
    );

    // The person updates git and detects again.
    s.plugins
        .set_versions([("git".to_owned(), "git version 2.45.1".to_owned())].into());
    let grant = block_on(s.gateway.detect_programs(&dev(), "tools")).unwrap();
    assert_eq!(grant.program_checks[0].state, ProgramState::Found);
    assert_eq!(grant.program_paths.len(), 2);
    // node's output is gone in the fake: with no requirement it is still found.
    assert_eq!(grant.program_checks[1].state, ProgramState::Found);
    assert_eq!(grant.program_checks[1].version, None);
}

#[test]
fn the_store_page_shows_the_checks_of_the_workspace_asked_about() {
    let s = setup_with(vec![tools_plugin()]);
    s.plugins
        .set_programs([("git".to_owned(), PathBuf::from("/bin/git"))].into());
    let m = crate::plugin::manifest::parse(&tools_plugin().to_string()).unwrap();
    s.plugins.add_details(crate::plugin::details::details(
        &m,
        &[&m],
        Vec::new(),
        &crate::plugin::unusable::HostPlace::os_only(),
    ));
    let plan = block_on(s.gateway.add_plan(&dev(), "tools")).unwrap();
    block_on(s.gateway.add(&dev(), "tools", &plan)).unwrap();
    let anywhere = block_on(s.gateway.details("tools", None)).unwrap();
    assert!(anywhere.program_checks.is_empty());
    let here = block_on(s.gateway.details("tools", Some(&dev()))).unwrap();
    let names: Vec<_> = here
        .program_checks
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["git", "node", "cargo"]);
}

#[test]
fn a_detect_program_installed_after_the_add_is_found_by_detect_again() {
    let s = setup_with(vec![tools_plugin()]);
    let plan = block_on(s.gateway.add_plan(&dev(), "tools")).unwrap();
    block_on(s.gateway.add(&dev(), "tools", &plan)).unwrap();
    let grant = grant_of(&s.gateway, "tools");
    assert!(!grant.program_paths.contains_key("cargo"));
    let listed = |g: &PluginGrant| -> Vec<(String, bool)> {
        crate::plugin::sandbox::programs(g)
            .unwrap()
            .into_iter()
            .map(|p| (p.name, p.path.is_some()))
            .collect()
    };
    let row = |name: &str, found: bool| (name.to_owned(), found);
    // Not found: granted all the same (left ticked on the card), with no path: missing.
    let before = [row("git", false), row("node", false), row("cargo", false)];
    assert_eq!(listed(&grant), before);

    s.plugins
        .set_programs([("cargo".to_owned(), PathBuf::from("/opt/cargo"))].into());
    let grant = block_on(s.gateway.detect_programs(&dev(), "tools")).unwrap();
    assert_eq!(
        grant.program_paths.get("cargo"),
        Some(&PathBuf::from("/opt/cargo"))
    );
    assert_eq!(listed(&grant)[2], row("cargo", true));
}

#[test]
fn the_recheck_at_start_records_programs_installed_since_and_writes_only_a_change() {
    let s = setup_with(vec![tools_plugin()]);
    let plan = block_on(s.gateway.add_plan(&dev(), "tools")).unwrap();
    block_on(s.gateway.add(&dev(), "tools", &plan)).unwrap();
    assert!(grant_of(&s.gateway, "tools").program_paths.is_empty());

    s.plugins
        .set_programs([("git".to_owned(), PathBuf::from("/opt/git"))].into());
    let report = block_on(s.gateway.recheck_programs_at_start());
    assert_eq!(report.changed, 1);
    assert!(report.failures.is_empty());
    let grant = grant_of(&s.gateway, "tools");
    assert_eq!(
        grant.program_paths,
        [("git".to_owned(), PathBuf::from("/opt/git"))].into()
    );
    assert_eq!(s.plugins.added(&dev())[0], grant);

    // Nothing changed since (the recorded file is not on this disk, so git is located again
    // and found at the same place): nothing is written.
    let again = block_on(s.gateway.recheck_programs_at_start());
    assert_eq!(again.changed, 0);
}
