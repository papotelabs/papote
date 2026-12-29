use super::*;

fn rule(v: Value) -> Repeat {
    Repeat::read(&v, "2026-01-31").unwrap()
}

fn err(v: Value) -> String {
    Repeat::read(&v, "2026-01-31").unwrap_err()
}

#[test]
fn a_rule_is_read_and_written_back() {
    let r = rule(json!({ "every": "weekly", "interval": 2, "until": "2026-03-01" }));
    assert_eq!(
        r,
        Repeat {
            every: Every::Weekly,
            interval: 2,
            end: End::Until("2026-03-01".into())
        }
    );
    assert_eq!(r.to_json(), json!({ "every": "weekly", "interval": 2, "until": "2026-03-01" }));
    let r = rule(json!({ "every": "daily", "interval": 1, "count": 3 }));
    assert_eq!(r.to_json(), json!({ "every": "daily", "count": 3 }));
    assert_eq!(rule(json!({ "every": "yearly", "until": null })).end, End::Never);
}

#[test]
fn a_bad_rule_says_why() {
    assert!(err(json!("weekly")).contains("object"));
    assert!(err(json!({ "every": "hourly" })).contains("daily, weekly"));
    assert!(err(json!({ "every": "daily", "byDay": "MO" })).contains("byDay"));
    assert!(err(json!({ "every": "daily", "interval": 0 })).contains("interval"));
    assert!(err(json!({ "every": "daily", "interval": 100 })).contains("1 to 99"));
    assert!(err(json!({ "every": "daily", "count": 1.5 })).contains("count"));
    assert!(err(json!({ "every": "daily", "until": "soon" })).contains("until"));
    assert!(err(json!({ "every": "daily", "until": "2026-01-30" })).contains("before its first day"));
    assert!(err(json!({ "every": "daily", "until": "2026-02-01", "count": 2 })).contains("not both"));
}

#[test]
fn daily_and_weekly_days_jump_to_the_range() {
    let r = rule(json!({ "every": "daily", "interval": 3 }));
    assert_eq!(
        r.days("2026-01-31", "2026-02-01", "2026-02-10", &[]),
        ["2026-02-03", "2026-02-06", "2026-02-09"]
    );
    // Across years and a leap day.
    let r = rule(json!({ "every": "weekly" }));
    assert_eq!(r.days("2027-12-28", "2028-02-27", "2028-03-08", &[]), ["2028-02-29", "2028-03-07"]);
    // Before the first day: nothing; far ahead: still found at once.
    assert!(r.days("2026-01-31", "2025-01-01", "2026-01-30", &[]).is_empty());
    assert_eq!(r.days("2026-01-31", "9999-12-25", "9999-12-31", &[]), ["9999-12-25"]);
    let skipped = ["2026-02-07".to_owned()];
    assert_eq!(r.days("2026-01-31", "2026-01-31", "2026-02-14", &skipped), ["2026-01-31", "2026-02-14"]);
}

#[test]
fn daily_and_weekly_days_stop_at_the_last_day_there_is() {
    // Whatever `from` is: a step past 9999-12-31 has a five-digit year, never listed.
    let r = rule(json!({ "every": "daily" }));
    for from in ["1000-01-01", "9999-12-30"] {
        assert_eq!(r.days("9999-12-30", from, "9999-12-31", &[]), ["9999-12-30", "9999-12-31"], "from {from}");
    }
    let r = rule(json!({ "every": "weekly", "interval": 99 }));
    assert_eq!(r.days("9999-12-01", "1000-01-01", "9999-12-31", &[]), ["9999-12-01"]);
    // The end is included, as an `until` is.
    let r = rule(json!({ "every": "weekly", "until": "2026-02-14" }));
    assert_eq!(r.days("2026-01-31", "2026-02-01", "2026-02-07", &[]), ["2026-02-07"]);
    assert_eq!(r.days("2026-01-31", "2026-02-08", "2026-12-31", &[]), ["2026-02-14"]);
}

#[test]
fn the_end_stops_the_repeats() {
    let r = rule(json!({ "every": "daily", "count": 3 }));
    assert_eq!(
        r.days("2026-01-31", "2026-01-01", "2026-12-31", &[]),
        ["2026-01-31", "2026-02-01", "2026-02-02"]
    );
    // A skipped day still counts.
    assert_eq!(r.days("2026-01-31", "2026-01-01", "2026-12-31", &["2026-02-01".into()]).len(), 2);
    let r = rule(json!({ "every": "weekly", "until": "2026-02-14" }));
    assert_eq!(r.days("2026-01-31", "2026-01-01", "2026-12-31", &[]).len(), 3);
    let r = rule(json!({ "every": "daily" }));
    assert_eq!(r.days("2026-01-31", "2026-01-31", "9999-12-31", &[]).len(), MAX_IN_RANGE);
}

#[test]
fn months_without_the_day_are_skipped() {
    let r = rule(json!({ "every": "monthly" }));
    assert_eq!(
        r.days("2026-01-31", "2026-01-01", "2026-06-30", &[]),
        ["2026-01-31", "2026-03-31", "2026-05-31"]
    );
    // Straight to a far range.
    assert_eq!(r.days("2026-01-31", "3026-07-01", "3026-08-31", &[]), ["3026-07-31", "3026-08-31"]);
    let r = rule(json!({ "every": "monthly", "count": 3 }));
    assert_eq!(r.days("2026-01-31", "2026-04-01", "2027-12-31", &[]), ["2026-05-31"]);
    let r = Repeat::read(&json!({ "every": "yearly", "interval": 2 }), "2024-02-29").unwrap();
    assert_eq!(
        r.days("2024-02-29", "2024-01-01", "2036-12-31", &[]),
        ["2024-02-29", "2028-02-29", "2032-02-29", "2036-02-29"]
    );
    let r = Repeat::read(&json!({ "every": "yearly", "until": "2027-06-01" }), "2026-12-19").unwrap();
    assert_eq!(r.days("2026-12-19", "2026-01-01", "2030-12-31", &[]), ["2026-12-19"]);
    let r = Repeat::read(&json!({ "every": "yearly" }), "9998-05-01").unwrap();
    assert_eq!(r.days("9998-05-01", "9998-01-01", "9999-12-31", &[]).len(), 2);
}

#[test]
fn it_says_which_days_it_falls_on_and_its_rule() {
    let r = rule(json!({ "every": "weekly" }));
    assert!(r.falls_on("2026-01-31", "2026-02-07"));
    assert!(!r.falls_on("2026-01-31", "2026-02-08"));
    assert_eq!(r.describe(), "weekly");
    assert_eq!(
        rule(json!({ "every": "monthly", "interval": 2, "count": 4 })).describe(),
        "every 2 months, 4 times"
    );
    assert_eq!(rule(json!({ "every": "daily", "until": "2026-03-01" })).describe(), "daily until 2026-03-01");
}

#[test]
fn serials_round_trip() {
    for day in ["1000-01-01", "1970-01-01", "2000-02-29", "2026-12-31", "9999-12-31"] {
        let (y, m, d) = parts(day);
        assert_eq!(format_day(serial(y, m, d)), day);
    }
    assert_eq!(serial(1970, 1, 1), 0);
}
