//! Tests of a plugin's permissions: granted and blocked lists, and how they decide an act.

use super::tests::{act, it};
use super::*;

fn perms(granted: &[&str], blocked: &[&str]) -> Permissions {
    Permissions {
        granted: granted.iter().map(|t| it(t)).collect(),
        blocked: blocked.iter().map(|t| it(t)).collect(),
    }
}

#[test]
fn blocked_everything_with_one_granted_host_reaches_that_host_only() {
    let p = perms(&["network:https://quay.io"], &["network:*"]);
    assert_eq!(p.decide(&act("network:https://quay.io")), Decision::Granted);
    assert_eq!(p.decide(&act("network:https://ghcr.io")), Decision::Blocked);
    assert_eq!(p.decide(&act("program:git")), Decision::NotListed);
}

#[test]
fn a_tie_goes_to_blocked() {
    let p = perms(
        &["program:cargo", "tool:git.*"],
        &["program:cargo", "tool:git.*"],
    );
    assert_eq!(p.decide(&act("program:cargo")), Decision::Blocked);
    assert_eq!(p.decide(&act("tool:git.push")), Decision::Blocked);
}

#[test]
fn globs_are_judged_by_literal_characters() {
    let p = perms(&["tool:git.*"], &["tool:*"]);
    assert_eq!(p.decide(&act("tool:git.push")), Decision::Granted);
    assert_eq!(p.decide(&act("tool:svn.push")), Decision::Blocked);
    let p = perms(&["tool:*"], &["tool:git.p*"]);
    assert_eq!(p.decide(&act("tool:git.push")), Decision::Blocked);
    assert_eq!(p.decide(&act("tool:git.pull")), Decision::Blocked);
    assert_eq!(p.decide(&act("tool:git.status")), Decision::Granted);
}

#[test]
fn the_deepest_folder_wins() {
    let p = perms(
        &[
            "files.write:${workspace}/**",
            "files.write:${workspace}/.papote/runner",
        ],
        &[
            "files.write:${workspace}/.papote/**",
            "files.write:${workspace}/.papote/runner/secret",
        ],
    );
    assert_eq!(
        p.decide(&act("files.write:${workspace}/src/a")),
        Decision::Granted
    );
    assert_eq!(
        p.decide(&act("files.write:${workspace}/.papote/x")),
        Decision::Blocked
    );
    assert_eq!(
        p.decide(&act("files.write:${workspace}/.papote/runner/logs")),
        Decision::Granted
    );
    assert_eq!(
        p.decide(&act("files.write:${workspace}/.papote/runner/secret/k")),
        Decision::Blocked
    );
}

#[test]
fn permissions_round_trip_as_two_lists_of_strings() {
    let p = perms(&["program:git", "network:*"], &["tool:git.push"]);
    let json = serde_json::to_value(&p).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"granted": ["program:git", "network:*"], "blocked": ["tool:git.push"]})
    );
    let back: Permissions = serde_json::from_value(json).unwrap();
    assert_eq!(back, p);
    let empty: Permissions = serde_json::from_str("{}").unwrap();
    assert_eq!(empty, Permissions::default());
    assert!(serde_json::from_str::<Permissions>(r#"{"granted":["bogus"]}"#).is_err());
}
