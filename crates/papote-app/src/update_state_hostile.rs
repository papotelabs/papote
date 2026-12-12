//! Hostile tests of the update state machine: every refused move, from every state, changes
//! nothing; late news (a check or download ending after the state moved on) is ignored;
//! progress arithmetic at its edges.

use super::fixtures::{Stage, machine_in, offered};
use super::*;

/// A machine in each stage, with its stage.
fn every_state() -> impl Iterator<Item = (Stage, Machine)> {
    Stage::ALL
        .into_iter()
        .map(|stage| (stage, machine_in(stage)))
}

#[test]
fn install_is_refused_in_every_state_but_ready() {
    for (stage, mut m) in every_state() {
        let before = m.clone();
        let ok = m.start_install().is_ok();
        assert_eq!(ok, stage == Stage::Ready, "install from {stage:?}");
        if !ok {
            assert_eq!(
                m, before,
                "a refused install from {stage:?} changed the machine"
            );
        }
    }
}

#[test]
fn download_is_refused_in_every_state_but_available() {
    for (stage, mut m) in every_state() {
        let before = m.clone();
        let ok = m.start_download().is_ok();
        assert_eq!(ok, stage == Stage::Available, "download from {stage:?}");
        if !ok {
            assert_eq!(
                m, before,
                "a refused download from {stage:?} changed the machine"
            );
        }
    }
}

#[test]
fn a_second_check_while_checking_downloading_or_ready_is_skipped() {
    for (stage, mut m) in every_state() {
        let before = m.clone();
        let go = m.start_check() == CheckStart::Go;
        let expected = matches!(stage, Stage::Idle | Stage::Available | Stage::Error);
        assert_eq!(go, expected, "check from {stage:?}");
        if !go {
            assert_eq!(
                m, before,
                "a skipped check from {stage:?} changed the machine"
            );
        }
    }
}

#[test]
fn a_second_install_while_one_runs_is_refused() {
    let mut m = machine_in(Stage::Ready);
    assert_eq!(m.start_install(), Ok(()));
    let err = m.start_install().unwrap_err();
    assert!(err.contains("already installing"), "{err}");
    assert!(
        m.can_install().is_err(),
        "the exit hook must not install beside a running install"
    );
}

#[test]
fn a_failed_install_lets_a_later_download_install_again() {
    let mut m = machine_in(Stage::Ready);
    m.start_install().unwrap();
    m.failed("installer would not start".into());
    assert!(matches!(m.state(), UpdateState::Error { .. }));
    assert_eq!(m.start_check(), CheckStart::Go);
    m.checked(Some(offered("1.0.0")), 2);
    m.start_download().unwrap();
    m.downloaded(None);
    assert!(
        m.start_install().is_ok(),
        "the install guard outlived its failure"
    );
}

#[test]
fn a_check_result_arriving_after_the_state_moved_on_is_ignored() {
    for (stage, mut m) in every_state() {
        if stage == Stage::Checking {
            continue;
        }
        let before = m.clone();
        m.checked(Some(offered("9.9.9")), 99);
        assert_eq!(m, before, "a stray check result rewrote {stage:?}");
    }
}

#[test]
fn download_news_outside_downloading_is_ignored() {
    for (stage, mut m) in every_state() {
        if stage == Stage::Downloading {
            continue;
        }
        let before = m.clone();
        m.progress(5, Some(10));
        m.downloaded(Some("late".into()));
        m.cancelled(offered("0.0.1"));
        assert_eq!(m, before, "stray download news rewrote {stage:?}");
    }
}

#[test]
fn cancel_after_the_download_finished_keeps_it_ready() {
    let mut m = machine_in(Stage::Ready);
    m.cancelled(offered("1.0.0"));
    assert!(matches!(m.state(), UpdateState::Ready { .. }));
    assert!(m.can_install().is_ok());
}

#[test]
fn an_error_never_installs_and_retrying_starts_over() {
    let mut m = machine_in(Stage::Error);
    assert!(m.can_install().is_err());
    assert!(
        m.start_download().is_err(),
        "an error is not an update in hand"
    );
    assert_eq!(m.start_check(), CheckStart::Go);
}

#[test]
fn not_configured_survives_every_move() {
    let mut m = Machine::new(Err("no key".into()));
    let before = m.clone();
    m.start_check();
    m.checked(Some(offered("1.0.0")), 1);
    m.progress(1, None);
    m.downloaded(None);
    m.cancelled(offered("1.0.0"));
    m.failed("x".into());
    m.channel_changed();
    let _ = m.start_download();
    let _ = m.start_install();
    assert_eq!(m, before);
}

#[test]
fn changing_channel_mid_download_or_when_ready_drops_the_update() {
    for (stage, mut m) in every_state() {
        if stage == Stage::NotConfigured {
            continue;
        }
        m.channel_changed();
        assert_eq!(m.state(), &UpdateState::Idle, "after {stage:?}");
        assert!(m.can_install().is_err());
        assert_eq!(m.last_checked(), None);
    }
}

#[test]
fn progress_past_the_announced_size_is_not_reported_per_chunk() {
    let t = 1000;
    assert!(worth_reporting(999, 1000, Some(t)), "reaching the total");
    // A server sending more than its Content-Length: no event per chunk.
    let flood = (1000..1009)
        .filter(|&b| worth_reporting(b, b + 1, Some(t)))
        .count();
    assert_eq!(flood, 0);
}

#[test]
fn progress_arithmetic_does_not_overflow() {
    assert!(worth_reporting(u64::MAX - 1, u64::MAX, Some(u64::MAX)));
    let _ = worth_reporting(u64::MAX / 2, u64::MAX, Some(10));
    let _ = worth_reporting(0, u64::MAX, None);
    assert!(
        !worth_reporting(10, 20, Some(0)),
        "a zero size is unknown: per MiB"
    );
}

#[test]
fn check_due_at_the_edges_of_the_clock() {
    assert!(
        check_due(Some(u64::MAX), 0),
        "a clock gone backwards is due"
    );
    assert!(!check_due(Some(0), 1));
    assert!(check_due(Some(0), u64::MAX));
}

#[test]
fn a_hostile_version_and_notes_serialize_as_plain_strings() {
    let s = UpdateStatus {
        seq: u64::MAX,
        version: "0.1.0".into(),
        channel: UpdateChannel::Beta,
        last_checked: Some(u64::MAX),
        state: UpdateState::Available {
            version: "9.9.9\"},\"kind\":\"ready".into(),
            notes: Some("<script>alert(1)</script>".into()),
            date: Some("not a date".into()),
        },
    };
    let v = serde_json::to_value(&s).unwrap();
    assert_eq!(v["state"]["kind"], "available");
    assert_eq!(v["state"]["version"], "9.9.9\"},\"kind\":\"ready");
    assert_eq!(v["state"]["notes"], "<script>alert(1)</script>");
}
