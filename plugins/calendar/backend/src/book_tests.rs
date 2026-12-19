use super::*;

fn f(title: &str, date: &str) -> Fields {
    Fields {
        title: title.into(),
        date: date.into(),
        start: None,
        end: None,
        note: None,
    }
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
    let ids = |v: Vec<&Event>| v.into_iter().map(|e| e.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(book.between(Some("2026-12-01"), Some("2026-12-31"))), ["b", "c"]);
    assert_eq!(ids(book.between(None, Some("2026-12-01"))), ["a", "b"]);
    assert_eq!(ids(book.between(Some("2026-12-31"), None)), ["c", "d"]);
    assert_eq!(book.between(None, None).len(), 4);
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
