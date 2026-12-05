use super::*;
use crate::ids::WorkspaceSlug;
use crate::plugin::activity::{Activity, ActivityInterface as I, ActivityOutcome as O};
use crate::plugin::names::GrantOwner;

fn entry(
    n: u64,
    plugin: &str,
    interface: I,
    outcome: O,
    bytes: u64,
    reason: &str,
) -> ActivityEntry {
    let mut activity = Activity::one(
        WorkspaceSlug::parse("main").unwrap(),
        GrantOwner::parse(plugin).unwrap(),
        interface,
        "t".into(),
        outcome,
        bytes,
        (!reason.is_empty()).then(|| reason.to_owned()),
    );
    if interface == I::Filesystem && n == 7 {
        activity.count = 5;
    }
    ActivityEntry {
        number: n,
        at: Timestamp(i64::try_from(n).unwrap()),
        activity,
    }
}

#[test]
fn each_use_lands_in_its_total() {
    let log = [
        entry(1, "git", I::Http, O::Allowed, 100, ""),
        entry(2, "git", I::Sockets, O::Allowed, 50, ""),
        entry(3, "git", I::Proxy, O::Allowed, 1_000, ""),
        entry(4, "git", I::Process, O::Allowed, 0, PROCESS_STARTED),
        entry(5, "git", I::Process, O::Allowed, 300, "exit 0"),
        entry(6, "git", I::Secrets, O::Allowed, 0, ""),
        entry(7, "git", I::Filesystem, O::Allowed, 0, ""),
        entry(8, "git", I::Http, O::Refused, 0, "not granted"),
        entry(9, "git", I::Process, O::Failed, 0, "program-missing: x"),
        entry(10, "demo", I::Filesystem, O::Allowed, 0, ""),
        entry(11, "papote", I::Process, O::Allowed, 0, PROCESS_STARTED),
    ];
    let usage = tally(&log);
    let plugins: Vec<&str> = usage.iter().map(|u| u.plugin.as_str()).collect();
    assert_eq!(plugins, ["demo", "git", "papote"], "sorted by id");
    let git = &usage[1];
    let t = |count, bytes| Tally { count, bytes };
    assert_eq!(git.network, t(2, 150));
    assert_eq!(git.proxy, t(1, 1_000));
    assert_eq!(git.programs, t(1, 300), "one run, its output's bytes");
    assert_eq!(git.secrets, t(1, 0));
    assert_eq!(git.files, t(5, 0), "a folded report counts each use");
    assert_eq!(git.refusals, t(1, 0));
    assert_eq!(git.failures, t(1, 0));
    assert_eq!(usage[0].files, t(1, 0));
    assert_eq!(usage[2].programs, t(1, 0));
}

#[test]
fn the_windows_and_the_wire() {
    let now = Timestamp(10 * DAY_MS);
    assert_eq!(UsageWindow::Day.since(now), Some(Timestamp(9 * DAY_MS)));
    assert_eq!(UsageWindow::Week.since(now), Some(Timestamp(3 * DAY_MS)));
    assert_eq!(UsageWindow::All.since(now), None);
    for (w, text) in [
        (UsageWindow::Day, "24h"),
        (UsageWindow::Week, "7d"),
        (UsageWindow::All, "all"),
    ] {
        assert_eq!(serde_json::to_value(w).unwrap(), text);
    }
    let usage = tally(&[entry(1, "git", I::Http, O::Allowed, 7, "")]);
    let wire = serde_json::to_value(&usage[0]).unwrap();
    assert_eq!(
        wire["network"],
        serde_json::json!({ "count": 1, "bytes": 7 })
    );
    assert_eq!(wire["plugin"], "git");
}
