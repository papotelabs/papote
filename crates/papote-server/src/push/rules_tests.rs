//! The push rules as a table, each row one difference from a plain entry that is pushed.

use super::*;
use papote_core::ids::{NotificationId, WorkspaceSlug};
use std::collections::BTreeMap;

fn at(utc: &str) -> Timestamp {
    Timestamp(utc.parse::<jiff::Timestamp>().unwrap().as_millisecond())
}

fn entry(kind: NotificationKind, workspace: Option<&str>) -> Notification {
    Notification {
        id: NotificationId::parse("n_01JD3X9A2K0000000000000000").unwrap(),
        workspace: workspace.map(|w| WorkspaceSlug::parse(w).unwrap()),
        conversation: None,
        card: None,
        kind,
        title: "t".into(),
        body: None,
        action: None,
        refused: None,
        secret_store_locked: false,
        program_missing: None,
        plugin_updated: None,
        at: Timestamp(0),
        read: false,
        settled: None,
    }
}

fn prefs() -> PushPrefs {
    PushPrefs {
        kinds: vec![
            NotificationKind::NeedsYou,
            NotificationKind::Notify,
            NotificationKind::TurnFinished,
        ],
        show_text: true,
        workspaces: BTreeMap::from([
            (
                WorkspaceSlug::parse("quiet").unwrap(),
                PushWorkspaceLevel::BellOnly,
            ),
            (
                WorkspaceSlug::parse("urgent").unwrap(),
                PushWorkspaceLevel::NeedsMe,
            ),
        ]),
        dnd_until: None,
        nightly: false,
        time_zone: "Europe/Paris".into(),
    }
}

const NOON: &str = "2026-01-15T11:00:00Z";

#[test]
fn the_rule_table() {
    use NotificationKind::*;
    let read = |mut n: Notification| {
        n.read = true;
        n
    };
    let dnd = |mut p: PushPrefs| {
        p.dnd_until = Some(at("2026-01-15T12:00:00Z"));
        p
    };
    let dnd_over = |mut p: PushPrefs| {
        p.dnd_until = Some(at("2026-01-15T10:00:00Z"));
        p
    };
    let nightly = |mut p: PushPrefs| {
        p.nightly = true;
        p
    };
    let rows: Vec<(&str, Notification, PushPrefs, &str, bool)> = vec![
        (
            "a plain entry",
            entry(Notify, Some("dev")),
            prefs(),
            NOON,
            true,
        ),
        (
            "outside any workspace",
            entry(TurnFinished, None),
            prefs(),
            NOON,
            true,
        ),
        (
            "already read",
            read(entry(NeedsYou, Some("dev"))),
            prefs(),
            NOON,
            false,
        ),
        (
            "a kind not wanted",
            entry(Notice, Some("dev")),
            prefs(),
            NOON,
            false,
        ),
        (
            "plugin updated, not wanted",
            entry(PluginUpdated, None),
            prefs(),
            NOON,
            false,
        ),
        (
            "bell only stops needs-you",
            entry(NeedsYou, Some("quiet")),
            prefs(),
            NOON,
            false,
        ),
        (
            "needs me lets needs-you",
            entry(NeedsYou, Some("urgent")),
            prefs(),
            NOON,
            true,
        ),
        (
            "needs me stops the rest",
            entry(TurnFinished, Some("urgent")),
            prefs(),
            NOON,
            false,
        ),
        (
            "do not disturb",
            entry(Notify, Some("dev")),
            dnd(prefs()),
            NOON,
            false,
        ),
        (
            "dnd stops needs-you too",
            entry(NeedsYou, Some("dev")),
            dnd(prefs()),
            NOON,
            false,
        ),
        (
            "dnd over",
            entry(Notify, Some("dev")),
            dnd_over(prefs()),
            NOON,
            true,
        ),
        (
            "nightly by day",
            entry(Notify, None),
            nightly(prefs()),
            NOON,
            true,
        ),
        // 22:30 and 07:30 in Paris (UTC+1 in January), then 08:30.
        (
            "nightly at night",
            entry(Notify, None),
            nightly(prefs()),
            "2026-01-15T21:30:00Z",
            false,
        ),
        (
            "nightly at dawn",
            entry(NeedsYou, None),
            nightly(prefs()),
            "2026-01-15T06:30:00Z",
            false,
        ),
        (
            "nightly ends at 8",
            entry(Notify, None),
            nightly(prefs()),
            "2026-01-15T07:30:00Z",
            true,
        ),
        (
            "no nightly at night",
            entry(Notify, None),
            prefs(),
            "2026-01-15T21:30:00Z",
            true,
        ),
    ];
    for (what, n, p, now, pushed) in rows {
        assert_eq!(wants(&n, &p, at(now)), pushed, "{what}");
    }
}

#[test]
fn the_night_is_the_browsers_own() {
    let mut p = prefs();
    p.nightly = true;
    // 21:30 UTC is 16:30 in New York: day there, night in Paris.
    let now = at("2026-01-15T21:30:00Z");
    assert!(dnd_active(&p, now));
    p.time_zone = "America/New_York".into();
    assert!(!dnd_active(&p, now));
    // Summer time moves the night with the clock: 20:30 UTC is 22:30 in Paris in July.
    p.time_zone = "Europe/Paris".into();
    assert!(dnd_active(&p, at("2026-07-15T20:30:00Z")));
    assert!(!dnd_active(&p, at("2026-01-15T20:30:00Z")));
}

#[test]
fn time_zones_are_known_or_refused() {
    assert!(known_time_zone("Europe/Paris"));
    assert!(known_time_zone("UTC"));
    assert!(!known_time_zone("Mars/Olympus"));
    assert!(!known_time_zone(""));
    assert!(!known_time_zone(&"A".repeat(MAX_TIME_ZONE + 1)));
}

#[test]
fn time_zones_load_from_the_bundled_database_without_the_hosts() {
    // A host with no /usr/share/zoneinfo (the Docker image) falls back to this copy.
    let bundled = jiff::tz::TimeZoneDatabase::bundled();
    for zone in ["Europe/Paris", "America/New_York", "Asia/Tokyo"] {
        assert!(bundled.get(zone).is_ok(), "{zone} is bundled");
    }
}

#[test]
fn a_zone_that_no_longer_loads_keeps_the_night_in_utc() {
    let mut p = prefs();
    p.nightly = true;
    p.time_zone = "Mars/Olympus".into();
    assert!(dnd_active(&p, at("2026-01-15T23:30:00Z")));
    assert!(!dnd_active(&p, at("2026-01-15T12:00:00Z")));
}
