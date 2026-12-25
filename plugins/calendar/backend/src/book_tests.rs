use super::*;

fn f(title: &str, date: &str) -> Fields {
    Fields {
        title: title.into(),
        date: date.into(),
        start: None,
        end: None,
        note: None,
        repeat: None,
    }
}

fn weekly(title: &str, date: &str) -> Fields {
    let mut f = f(title, date);
    f.repeat = Some(crate::repeat::Repeat::read(&json!({ "every": "weekly" }), date).unwrap());
    f
}

fn occurrences(list: Vec<Occurrence<'_>>) -> Vec<String> {
    list.into_iter().map(|o| format!("{} {}", o.event.id, o.date)).collect()
}

#[test]
fn an_empty_file_object_needs_its_version() {
    assert_eq!(parse(r#"{ "version": 1 }"#).unwrap(), Book::default());
    assert_eq!(parse(r#"{ "version": 1, "events": [] }"#).unwrap(), Book::default());
    for (text, says) in [
        ("{", "not valid JSON"),
        ("[]", "not a JSON object"),
        ("{}", "\"version\" is not 1"),
        (r#"{ "version": "1" }"#, "\"version\" is not 1"),
        (r#"{ "version": 0 }"#, "\"version\" is not 1"),
        (r#"{ "version": 1, "events": {} }"#, "not a list"),
        (r#"{ "version": 1, "events": [{ "title": "A", "date": "2026-01-01" }] }"#, "no id"),
    ] {
        match parse(text) {
            Err(Unreadable::Invalid(why)) => assert!(why.contains(says), "{text}: {why}"),
            other => panic!("{text}: {other:?}"),
        }
    }
    assert_eq!(parse(r#"{ "version": 2, "events": "anything" }"#), Err(Unreadable::Newer(2)));
}

#[test]
fn two_events_may_not_share_an_id() {
    let text = r#"{ "version": 1, "events": [
        { "id": "e", "title": "A", "date": "2026-01-01" }, { "id": "e", "title": "B", "date": "2026-01-02" } ] }"#;
    assert_eq!(parse(text), Err(Unreadable::Invalid("two events have the id e".into())));
}

#[test]
fn a_round_trip_keeps_unknown_keys_and_orders_events() {
    let mut book = parse(r#"{ "version": 1, "owner": "team", "events": [] }"#).unwrap();
    book.add("e2".into(), f("Later", "2026-12-24")).unwrap();
    book.add("e1".into(), f("Sooner", "2026-12-20")).unwrap();
    let text = book.to_text();
    assert!(text.ends_with("}\n"));
    let again = parse(&text).unwrap();
    assert_eq!(again.extra["owner"], "team");
    let ids: Vec<&str> = again.events.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["e1", "e2"]);
}

#[test]
fn between_filters_by_day_both_ends_included() {
    let mut book = Book::default();
    for (id, date) in [("a", "2026-11-30"), ("b", "2026-12-01"), ("c", "2026-12-31"), ("d", "2027-01-01")] {
        book.add(id.into(), f(id, date)).unwrap();
    }
    let ids = |v: Vec<Occurrence<'_>>| v.into_iter().map(|o| o.event.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(book.between(Some("2026-12-01"), Some("2026-12-31"))), ["b", "c"]);
    assert_eq!(ids(book.between(None, Some("2026-12-01"))), ["a", "b"]);
    assert_eq!(ids(book.between(Some("2026-12-31"), None)), ["c", "d"]);
    assert_eq!(book.between(None, None).len(), 4);
}

#[test]
fn between_lists_each_day_of_a_repeating_event_in_order() {
    let mut book = Book::default();
    book.add("w".into(), weekly("Standup", "2026-12-07")).unwrap();
    let mut timed = f("Lunch", "2026-12-14");
    timed.start = Some("12:00".into());
    book.add("l".into(), timed).unwrap();
    assert_eq!(
        occurrences(book.between(Some("2026-12-10"), Some("2026-12-21"))),
        ["w 2026-12-14", "l 2026-12-14", "w 2026-12-21"]
    );
    assert_eq!(occurrences(book.between(None, Some("2026-12-08"))), ["w 2026-12-07"]);
    // No end: each event once, on its first day.
    assert_eq!(occurrences(book.between(Some("2026-12-01"), None)), ["w 2026-12-07", "l 2026-12-14"]);
    let listed = book.between(Some("2026-12-21"), Some("2026-12-21"));
    assert_eq!(listed[0].to_json()["first"], "2026-12-07");
}

#[test]
fn one_day_of_a_repeating_event_is_skipped_or_changed_alone() {
    let mut book = Book::default();
    book.add("w".into(), weekly("Standup", "2026-12-07")).unwrap();
    book.add("o".into(), f("Once", "2026-12-07")).unwrap();
    assert_eq!(book.skip("w", "2026-12-14").unwrap().except, ["2026-12-14"]);
    assert!(book.skip("w", "2026-12-15").unwrap_err().contains("does not fall on"));
    assert!(book.skip("w", "2026-12-14").unwrap_err().contains("does not fall on"));
    assert!(book.skip("o", "2026-12-07").unwrap_err().contains("does not repeat"));
    assert!(book.skip("zz", "2026-12-07").unwrap_err().contains("no event zz"));

    let moved = book.detach("w", "2026-12-21", "m".into(), f("Standup, later", "2026-12-22")).unwrap();
    assert_eq!((moved.id.as_str(), moved.date.as_str()), ("m", "2026-12-22"));
    assert_eq!(book.events[0].except, ["2026-12-14", "2026-12-21"]);
    assert!(
        book.detach("w", "2026-12-28", "x".into(), weekly("x", "2026-12-28"))
            .unwrap_err()
            .contains("cannot repeat")
    );
    assert_eq!(
        occurrences(book.between(Some("2026-12-07"), Some("2026-12-28"))),
        ["o 2026-12-07", "w 2026-12-07", "m 2026-12-22", "w 2026-12-28"]
    );
    // The skipped days survive the file.
    let again = parse(&book.to_text()).unwrap();
    assert_eq!(again.events.iter().find(|e| e.id == "w").unwrap().except, ["2026-12-14", "2026-12-21"]);
}

#[test]
fn removing_a_repeating_event_removes_its_days_changed_alone() {
    let mut book = Book::default();
    book.add("w".into(), weekly("QA weekly", "2026-12-25")).unwrap();
    book.add("o".into(), f("Other", "2026-12-25")).unwrap();
    book.detach("w", "2026-12-25", "m".into(), f("QA weekly changed", "2026-12-25")).unwrap();
    // Through the file, as the plugin reads it again before each change.
    let mut book = parse(&book.to_text()).unwrap();
    book.remove("w").unwrap();
    let ids: Vec<&str> = book.events.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["o"]);
}

#[test]
fn a_full_calendar_or_list_of_skipped_days_refuses_more() {
    let mut book = Book::default();
    book.add("w".into(), weekly("Standup", "2026-12-07")).unwrap();
    book.events[0].except = (0..MAX_EXCEPT).map(|i| format!("1999-01-{:02}", i % 28 + 1)).collect();
    assert!(book.skip("w", "2026-12-14").unwrap_err().contains("already skips"));
    for i in 1..MAX_EVENTS {
        book.events.push(Event::new(format!("e{i}"), f("x", "2026-01-01")));
    }
    assert!(book.detach("w", "2026-12-14", "n".into(), f("x", "2026-12-14")).unwrap_err().contains("5000"));
}

#[test]
fn update_and_remove_find_the_event_or_say_it_is_gone() {
    let mut book = Book::default();
    book.add("a".into(), f("A", "2026-12-01")).unwrap();
    assert_eq!(book.update("a", f("A2", "2026-12-02")).unwrap().title, "A2");
    assert!(book.update("zz", f("x", "2026-12-02")).unwrap_err().contains("no event zz"));
    assert_eq!(book.remove("a").unwrap().id, "a");
    assert!(book.remove("a").unwrap_err().contains("no event a"));
}

#[test]
fn the_calendar_holds_at_most_max_events() {
    let mut book = Book::default();
    for i in 0..MAX_EVENTS {
        book.events.push(Event::new(format!("e{i}"), f("x", "2026-01-01")));
    }
    assert!(book.add("one-more".into(), f("x", "2026-01-01")).unwrap_err().contains("5000"));
    book.events.push(Event::new("over".into(), f("x", "2026-01-01")));
    let text = book.to_text();
    assert_eq!(parse(&text), Err(Unreadable::Invalid(format!("it holds more than {MAX_EVENTS} events"))));
}
