//! `claude -p /usage`'s report read into the plan: the line recorded from 2.1.319 (the
//! scrubbed fields left out) and variants written from its shape where no run produced them.

use super::*;

fn stream(limits: &str) -> String {
    format!(
        r#"{{"type":"system","subtype":"init"}}
{{"type":"assistant","usage_report":{{"session":{{}},"rate_limits":{{"limits":[{limits}],"extra_usage":{{"is_enabled":false}}}}}}}}
{{"type":"result","subtype":"success"}}"#
    )
}

const WEEKLY_ALL: &str = r#"{"kind":"weekly_all","group":"weekly","percent":19,"resets_at":"2026-12-08T16:00:00.817421+00:00","scope":null,"severity":"normal","is_active":true}"#;
const FABLE: &str = r#"{"kind":"weekly_scoped","group":"weekly","percent":4,"resets_at":"2026-12-08T15:59:59.817583+00:00","scope":{"model":{"display_name":"Fable"},"surface":null},"severity":"normal","is_active":false}"#;
const SESSION: &str = r#"{"kind":"session","group":"session","percent":53,"resets_at":"2026-12-06T21:30:00+00:00","scope":null,"severity":"normal","is_active":false}"#;

#[test]
fn the_recorded_report_gives_the_weekly_and_the_fable_windows() {
    let plan = parse_usage(&stream(&format!("{WEEKLY_ALL},{FABLE}"))).unwrap();
    let week = plan.seven_day.unwrap();
    assert!((week.utilization - 0.19).abs() < 1e-9);
    // 2026-12-08T16:00:00Z.
    assert_eq!(week.resets_at, Some(1_796_745_600));
    let fable = &plan.models.unwrap()["Fable"];
    assert!((fable.utilization - 0.04).abs() < 1e-9);
    assert_eq!(fable.resets_at, Some(1_796_745_599));
    assert_eq!(plan.five_hour, None);
    assert_eq!(plan.status, "allowed");
    assert_eq!(plan.limit_type.as_deref(), Some("seven_day"));
    assert_eq!(plan.resets_at, Some(1_796_745_600));
    assert!(!plan.using_overage);
    assert_eq!(plan.reported_at, None);
}

#[test]
fn a_session_limit_is_the_five_hour_window() {
    let plan = parse_usage(&stream(&format!("{SESSION},{WEEKLY_ALL}"))).unwrap();
    let five = plan.five_hour.unwrap();
    assert!((five.utilization - 0.53).abs() < 1e-9);
    assert_eq!(five.resets_at, Some(1_796_592_600));
    assert!(plan.seven_day.is_some());
    assert_eq!(plan.limit_type.as_deref(), Some("five_hour"));
    let by_kind = SESSION.replace(r#""group":"session""#, r#""group":"other""#);
    let by_kind = by_kind.replace(r#""kind":"session""#, r#""kind":"five_hour_all""#);
    assert!(parse_usage(&stream(&by_kind)).unwrap().five_hour.is_some());
}

#[test]
fn a_full_or_rejecting_limit_is_rejected() {
    let full = WEEKLY_ALL.replace(r#""percent":19"#, r#""percent":100"#);
    assert_eq!(parse_usage(&stream(&full)).unwrap().status, "rejected");
    let said = WEEKLY_ALL.replace(r#""severity":"normal""#, r#""severity":"rejected""#);
    assert_eq!(parse_usage(&stream(&said)).unwrap().status, "rejected");
}

#[test]
fn unknown_limits_and_unreadable_ones_are_ignored() {
    let odd = r#"{"kind":"monthly_credits","group":"monthly","percent":50,"resets_at":null}"#;
    let no_percent = r#"{"kind":"weekly_all","group":"weekly","resets_at":"x"}"#;
    let plan = parse_usage(&stream(&format!("{odd},{no_percent},{FABLE}"))).unwrap();
    assert_eq!(plan.seven_day, None);
    assert_eq!(plan.models.unwrap().len(), 1);
    // A reset that is not a date leaves the window without one.
    let bad = WEEKLY_ALL.replace("2026-12-08T16:00:00.817421+00:00", "soon");
    assert_eq!(
        parse_usage(&stream(&bad))
            .unwrap()
            .seven_day
            .unwrap()
            .resets_at,
        None
    );
}

#[test]
fn no_report_or_garbage_is_none() {
    assert_eq!(parse_usage(""), None);
    assert_eq!(parse_usage("not json\n{\"type\":\"result\"}"), None);
    assert_eq!(parse_usage(r#"{"usage_report":{"rate_limits":{}}}"#), None);
    assert_eq!(parse_usage(r#"{"usage_report":"x"}"#), None);
}

#[test]
fn times_are_read_with_their_zone() {
    assert_eq!(unix_seconds("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(unix_seconds("1970-01-02T01:00:00+01:00"), Some(86_400));
    assert_eq!(
        unix_seconds("2026-12-08T16:00:00.5-02:00"),
        Some(1_796_752_800)
    );
    assert_eq!(unix_seconds("1969-12-31T00:00:00Z"), None);
    assert_eq!(unix_seconds("tomorrow"), None);
}

#[test]
fn an_absurd_date_saturates_instead_of_overflowing() {
    assert_eq!(
        unix_seconds("9223372036854775807-12-31T00:00:00Z"),
        Some(i64::MAX as u64)
    );
    assert_eq!(
        unix_seconds("2026-12-08T9223372036854775807:00:00Z"),
        Some(i64::MAX as u64)
    );
}
