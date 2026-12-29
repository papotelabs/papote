use super::*;

fn fields(v: Value) -> Result<Fields, String> {
    Fields::read(v.as_object().unwrap())
}

#[test]
fn days_and_times_are_checked() {
    for good in ["2026-12-19", "2024-02-29", "2000-02-29", "1000-01-01", "9999-12-31"] {
        assert!(is_date(good), "{good}");
    }
    for bad in [
        "2026-2-19",
        "2026-13-01",
        "2026-00-10",
        "2026-04-31",
        "2023-02-29",
        "1900-02-29",
        "26-12-19",
        "2026/12/19",
        "2026-12-1x",
        "+026-12-19",
        "0999-12-31",
        "",
    ] {
        assert!(!is_date(bad), "{bad}");
    }
    for good in ["00:00", "09:30", "23:59"] {
        assert!(is_time(good), "{good}");
    }
    for bad in ["24:00", "12:60", "9:30", "09-30", "0930", "ab:cd", ""] {
        assert!(!is_time(bad), "{bad}");
    }
    assert!(!is_date("2026-1é-01") && !is_time("1é:0"));
}

#[test]
fn fields_are_trimmed_and_blank_ones_are_none() {
    let f = fields(json!({ "title": "  Dentist ", "date": "2026-12-21", "start": " 09:00", "end": "", "note": "   " })).unwrap();
    assert_eq!(
        f,
        Fields {
            title: "Dentist".into(),
            date: "2026-12-21".into(),
            start: Some("09:00".into()),
            end: None,
            note: None,
            repeat: None,
        }
    );
}

#[test]
fn fields_say_what_is_wrong() {
    let cases = [
        (json!({ "date": "2026-12-21" }), "the title is empty"),
        (json!({ "title": " ", "date": "2026-12-21" }), "the title is empty"),
        (json!({ "title": 3, "date": "2026-12-21" }), "title must be text"),
        (json!({ "title": "x".repeat(MAX_TITLE + 1), "date": "2026-12-21" }), "longer than 200"),
        (json!({ "title": "A" }), "the date is missing"),
        (json!({ "title": "A", "date": "21/12/2026" }), "not a day"),
        (json!({ "title": "A", "date": "2026-12-21", "start": "9h" }), "not written HH:MM"),
        (json!({ "title": "A", "date": "2026-12-21", "end": "10:00" }), "needs a start"),
        (
            json!({ "title": "A", "date": "2026-12-21", "start": "10:00", "end": "09:00" }),
            "ends (09:00) before it starts (10:00)",
        ),
        (
            json!({ "title": "A", "date": "2026-12-21", "note": "n".repeat(MAX_NOTE + 1) }),
            "note is longer",
        ),
    ];
    for (input, says) in cases {
        let e = fields(input.clone()).unwrap_err();
        assert!(e.contains(says), "{input}: {e}");
    }
    assert!(fields(json!({ "title": "A", "date": "2026-12-21", "start": "10:00", "end": "10:00", "note": null })).is_ok());
}

#[test]
fn an_event_keeps_the_keys_it_does_not_know() {
    let v = json!({ "id": "ev_1", "title": "Trip", "date": "2026-12-24", "colour": "red", "start": "08:00" });
    let e = Event::from_json(&v).unwrap();
    assert!(!e.all_day());
    assert_eq!(e.to_json(), v);
    let mut e = e;
    e.set(Fields {
        title: "Trip".into(),
        date: "2026-12-25".into(),
        start: None,
        end: None,
        note: Some("Bring snacks".into()),
        repeat: None,
    });
    assert_eq!(
        e.to_json(),
        json!({ "id": "ev_1", "title": "Trip", "date": "2026-12-25", "colour": "red", "note": "Bring snacks" })
    );
    assert!(e.all_day());
}

#[test]
fn an_event_of_the_file_needs_an_id_and_good_fields() {
    assert!(Event::from_json(&json!([])).unwrap_err().contains("not an object"));
    assert!(Event::from_json(&json!({ "title": "A", "date": "2026-12-24" })).unwrap_err().contains("no id"));
    assert!(
        Event::from_json(&json!({ "id": " ", "title": "A", "date": "2026-12-24" }))
            .unwrap_err()
            .contains("no id")
    );
    let e = Event::from_json(&json!({ "id": "ev_9", "title": "A", "date": "2026-02-30" })).unwrap_err();
    assert!(e.starts_with("event ev_9: ") && e.contains("not a day"), "{e}");
}

#[test]
fn the_order_is_day_then_all_day_then_start() {
    let mk = |id: &str, date: &str, start: Option<&str>| {
        Event::new(
            id.into(),
            Fields {
                title: id.into(),
                date: date.into(),
                start: start.map(Into::into),
                end: None,
                note: None,
                repeat: None,
            },
        )
    };
    let mut list = [
        mk("c", "2026-12-20", Some("09:00")),
        mk("b", "2026-12-20", None),
        mk("d", "2026-12-20", Some("13:00")),
        mk("a", "2026-12-19", Some("23:00")),
    ];
    list.sort_by(|x, y| x.order_key(&x.date).cmp(&y.order_key(&y.date)));
    let ids: Vec<&str> = list.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c", "d"]);
}

#[test]
fn a_repeating_event_keeps_its_rule_and_skipped_days() {
    let v = json!({
        "id": "ev_1", "title": "Standup", "date": "2026-12-14", "start": "09:00",
        "repeat": { "every": "weekly", "count": 4 }, "except": ["2026-12-28", "2026-12-21", "2026-12-28"],
    });
    let mut e = Event::from_json(&v).unwrap();
    assert_eq!(e.except, ["2026-12-21", "2026-12-28"]);
    assert_eq!(e.to_json()["except"], json!(["2026-12-21", "2026-12-28"]));
    assert_eq!(e.days("2026-12-01", "2027-01-31"), ["2026-12-14", "2027-01-04"]);
    assert!(e.falls_on("2027-01-04") && !e.falls_on("2026-12-21"));
    let on = e.on("2027-01-04");
    assert_eq!(on["date"], "2027-01-04");
    assert_eq!(on["first"], "2026-12-14");
    assert!(on.get("except").is_none());
    // No longer repeating: the skipped days go with the rule.
    e.set(fields(json!({ "title": "Standup", "date": "2026-12-14" })).unwrap());
    assert!(e.except.is_empty());
    assert_eq!(e.to_json(), json!({ "id": "ev_1", "title": "Standup", "date": "2026-12-14" }));
    assert!(e.on("2026-12-14").get("first").is_none());
    assert!(e.days("2026-12-15", "2026-12-31").is_empty());
}

#[test]
fn a_bad_repeat_or_skipped_day_refuses_the_event() {
    let base = |extra: Value| {
        let mut v = json!({ "id": "ev_1", "title": "A", "date": "2026-12-14" });
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        Event::from_json(&v).unwrap_err()
    };
    assert!(base(json!({ "repeat": { "every": "often" } })).contains("every must be"));
    assert!(base(json!({ "except": ["2026-12-21"] })).contains("only for a repeating"));
    assert!(base(json!({ "repeat": { "every": "daily" }, "except": "2026-12-21" })).contains("list of days"));
    assert!(base(json!({ "repeat": { "every": "daily" }, "except": ["soon"] })).contains("YYYY-MM-DD"));
    let many: Vec<String> = (0..=MAX_EXCEPT).map(|_| "2026-12-21".to_owned()).collect();
    assert!(base(json!({ "repeat": { "every": "daily" }, "except": many })).contains("more than 1000"));
    assert!(fields(json!({ "title": "A", "date": "2026-12-14", "repeat": { "every": "daily", "until": "2026-12-01" } })).is_err());
}
