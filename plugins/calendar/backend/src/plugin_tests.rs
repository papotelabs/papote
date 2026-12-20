use super::*;
use papote_plugin_sdk::Server;
use std::path::PathBuf;

struct Fixture {
    dir: PathBuf,
    server: Server<Calendar>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture() -> Fixture {
    let dir = std::env::temp_dir().join(format!("papote-calendar-{}", papote_plugin_sdk::ids::new_id("p")));
    std::fs::create_dir_all(&dir).unwrap();
    let mut n = 0;
    let calendar = Calendar::new(
        Store::new(&dir),
        Box::new(move || {
            n += 1;
            format!("ev_{n}")
        }),
    );
    Fixture {
        dir,
        server: Server::new(calendar),
    }
}

impl Fixture {
    /// Sends a request, answering its `result` or `error`.
    fn send(&mut self, method: &str, params: Value) -> Value {
        let line = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
        serde_json::from_str(&self.server.handle(&line).unwrap()).unwrap()
    }

    fn ok(&mut self, method: &str, params: Value) -> Value {
        let answer = self.send(method, params);
        assert!(answer.get("error").is_none(), "{answer}");
        answer["result"].clone()
    }

    fn error(&mut self, method: &str, params: Value) -> (i64, String) {
        let answer = self.send(method, params);
        let e = &answer["error"];
        (e["code"].as_i64().unwrap(), e["message"].as_str().unwrap().to_owned())
    }

    fn tool(&mut self, name: &str, arguments: Value) -> (bool, String) {
        let r = self.ok("tools/call", json!({ "name": name, "arguments": arguments }));
        (r["isError"] == json!(true), r["content"][0]["text"].as_str().unwrap().to_owned())
    }

    /// The `view.event` names sent since the last look.
    fn events(&mut self) -> Vec<String> {
        let sent = self.server.outbox().take();
        sent.iter()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .filter(|m| m["method"] == "view.event")
            .map(|m| m["params"]["name"].as_str().unwrap().to_owned())
            .collect()
    }
}

#[test]
fn the_views_add_list_update_and_remove_events() {
    let mut f = fixture();
    assert_eq!(f.ok("list", json!({})), json!({ "events": [], "more": 0, "version": "", "problem": null }));
    let added = f.ok("add", json!({ "title": "Dentist", "date": "2026-12-21", "start": "09:00", "end": "09:30" }));
    assert_eq!(
        added,
        json!({ "id": "ev_1", "title": "Dentist", "date": "2026-12-21", "start": "09:00", "end": "09:30" })
    );
    assert_eq!(f.events(), [CHANGED]);
    f.ok("add", json!({ "title": "Holiday", "date": "2026-12-25", "note": "Family" }));

    let listed = f.ok("list", json!({ "from": "2026-12-20", "to": "2026-12-22" }));
    assert_eq!(listed["events"].as_array().unwrap().len(), 1);
    assert_eq!(listed["version"].as_str().unwrap().len(), 12);

    let changed = f.ok("update", json!({ "id": "ev_1", "title": "Dentist", "date": "2026-12-22" }));
    assert_eq!(changed, json!({ "id": "ev_1", "title": "Dentist", "date": "2026-12-22" }));
    let removed = f.ok("remove", json!({ "id": "ev_2" }));
    assert_eq!(removed["title"], "Holiday");
    assert_eq!(f.events(), [CHANGED, CHANGED, CHANGED]);

    let text = std::fs::read_to_string(f.dir.join(crate::store::FILE)).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        file,
        json!({ "version": 1, "events": [{ "id": "ev_1", "title": "Dentist", "date": "2026-12-22" }] })
    );
}

#[test]
fn bad_calls_are_refused_with_the_reason() {
    let mut f = fixture();
    let (code, why) = f.error("add", json!({ "title": "A", "date": "2026-02-30" }));
    assert_eq!(code, papote_plugin_sdk::rpc::HANDLER_FAILED);
    assert!(why.contains("not a day"), "{why}");
    assert!(
        f.error("add", json!({ "title": "A", "date": "2026-02-03", "colour": "red" }))
            .1
            .contains("colour")
    );
    assert!(f.error("update", json!({ "title": "A", "date": "2026-02-03" })).1.contains("id"));
    assert!(
        f.error("update", json!({ "id": "nope", "title": "A", "date": "2026-02-03" }))
            .1
            .contains("no event nope")
    );
    assert!(f.error("remove", json!({ "id": "nope" })).1.contains("no event nope"));
    assert!(f.error("remove", json!({ "id": "a", "more": 1 })).1.contains("more"));
    let (code, why) = f.error("list", json!({ "from": "2026-12-31", "to": "2026-12-01" }));
    assert_eq!(code, papote_plugin_sdk::rpc::INVALID_PARAMS);
    assert!(why.contains("is after"), "{why}");
    assert!(f.error("list", json!({ "from": "tomorrow" })).1.contains("not a day"));
    assert_eq!(f.error("nope", json!({})).0, papote_plugin_sdk::rpc::METHOD_NOT_FOUND);
    assert!(f.events().is_empty());
}

#[test]
fn an_unreadable_file_is_reported_and_never_written_over() {
    let mut f = fixture();
    std::fs::write(f.dir.join(crate::store::FILE), "{ broken").unwrap();
    let listed = f.ok("list", json!({}));
    assert!(listed["problem"].as_str().unwrap().contains("not valid JSON"));
    assert!(f.error("add", json!({ "title": "A", "date": "2026-02-03" })).1.contains("left as it is"));
    assert_eq!(std::fs::read_to_string(f.dir.join(crate::store::FILE)).unwrap(), "{ broken");
    let (failed, text) = f.tool("list_events", json!({ "from": "2026-01-01", "to": "2026-12-31" }));
    assert!(failed && text.contains("cannot be read"), "{text}");
}

#[test]
fn the_assistant_has_four_tools() {
    let mut f = fixture();
    let tools = f.ok("tools/list", json!({}));
    let names: Vec<&str> = tools["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["list_events", "add_event", "update_event", "remove_event"]);

    assert_eq!(
        f.tool("list_events", json!({ "from": "2026-12-01", "to": "2026-12-31" })),
        (false, "No event in that range.".into())
    );
    let (failed, text) = f.tool(
        "add_event",
        json!({ "title": "Call Ana", "date": "2026-12-23", "start": "18:00", "note": "Ask about the trip" }),
    );
    assert!(!failed);
    assert_eq!(text, "Added: 2026-12-23 18:00: Call Ana (id ev_1) — Ask about the trip");
    f.tool("add_event", json!({ "title": "Market", "date": "2026-12-20" }));
    let (_, text) = f.tool("list_events", json!({ "from": "2026-12-01", "to": "2026-12-31" }));
    assert_eq!(
        text,
        "2026-12-20 all day: Market (id ev_2)\n2026-12-23 18:00: Call Ana (id ev_1) — Ask about the trip"
    );
    let (_, text) = f.tool(
        "update_event",
        json!({ "id": "ev_2", "title": "Market", "date": "2026-12-20", "start": "08:00", "end": "10:00" }),
    );
    assert_eq!(text, "Changed: 2026-12-20 08:00–10:00: Market (id ev_2)");
    let (_, text) = f.tool("remove_event", json!({ "id": "ev_1" }));
    assert!(text.starts_with("Removed: 2026-12-23"), "{text}");
    assert_eq!(f.events(), [CHANGED, CHANGED, CHANGED, CHANGED]);

    let (failed, text) = f.tool("list_events", json!({ "from": "2026-12-01" }));
    assert!(failed && text.contains("to"), "{text}");
    let (failed, text) = f.tool("nope", json!({}));
    assert!(failed && text.contains("Unknown tool nope"), "{text}");
}

#[test]
fn a_repeating_event_is_listed_on_each_day_and_changed_by_day_or_whole() {
    let mut f = fixture();
    let repeat = json!({ "every": "weekly", "until": "2027-01-04" });
    f.ok("add", json!({ "title": "Standup", "date": "2026-12-14", "start": "09:00", "repeat": repeat }));
    let days = |f: &mut Fixture| -> Vec<String> {
        let listed = f.ok("list", json!({ "from": "2026-12-01", "to": "2027-01-31" }));
        listed["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| format!("{} {}", e["id"].as_str().unwrap(), e["date"].as_str().unwrap()))
            .collect()
    };
    assert_eq!(days(&mut f), ["ev_1 2026-12-14", "ev_1 2026-12-21", "ev_1 2026-12-28", "ev_1 2027-01-04"]);
    let listed = f.ok("list", json!({ "from": "2026-12-21", "to": "2026-12-21" }));
    assert_eq!(listed["events"][0]["first"], "2026-12-14");
    assert_eq!(listed["events"][0]["repeat"], repeat);

    // Only one day: skipped, and another event takes its place.
    let moved = f.ok(
        "update",
        json!({ "id": "ev_1", "occurrence": "2026-12-21", "title": "Standup", "date": "2026-12-22", "start": "10:00" }),
    );
    assert_eq!(moved["id"], "ev_2");
    let removed = f.ok("remove", json!({ "id": "ev_1", "occurrence": "2026-12-28" }));
    assert_eq!(removed["date"], "2026-12-28");
    assert_eq!(days(&mut f), ["ev_1 2026-12-14", "ev_2 2026-12-22", "ev_1 2027-01-04"]);
    assert!(
        f.error("remove", json!({ "id": "ev_1", "occurrence": "2026-12-28" }))
            .1
            .contains("does not fall on")
    );
    assert!(f.error("remove", json!({ "id": "ev_1", "occurrence": "someday" })).1.contains("not a day"));

    // The whole series: a new rule; deleting it leaves the day moved out of it.
    f.ok(
        "update",
        json!({ "id": "ev_1", "title": "Standup", "date": "2026-12-14", "repeat": { "every": "daily", "count": 2 } }),
    );
    assert_eq!(days(&mut f), ["ev_1 2026-12-14", "ev_1 2026-12-15", "ev_2 2026-12-22"]);
    f.ok("remove", json!({ "id": "ev_1" }));
    assert_eq!(days(&mut f), ["ev_2 2026-12-22"]);
}

#[test]
fn the_assistant_plans_repeating_events() {
    let mut f = fixture();
    let tools = f.ok("tools/list", json!({}));
    assert_eq!(tools["tools"][1]["inputSchema"]["properties"]["repeat"]["required"], json!(["every"]));
    assert!(tools["tools"][2]["inputSchema"]["properties"]["occurrence"].is_object());
    let (failed, text) = f.tool(
        "add_event",
        json!({ "title": "Rent", "date": "2026-12-31", "repeat": { "every": "monthly", "count": 3 } }),
    );
    assert!(!failed, "{text}");
    assert_eq!(text, "Added: 2026-12-31 all day: Rent (id ev_1, repeats monthly, 3 times)");
    let (_, text) = f.tool("list_events", json!({ "from": "2027-01-01", "to": "2027-12-31" }));
    assert_eq!(
        text,
        "2027-01-31 all day: Rent (id ev_1, repeats monthly, 3 times)\n2027-03-31 all day: Rent (id ev_1, repeats monthly, 3 times)"
    );
    let (_, text) = f.tool("remove_event", json!({ "id": "ev_1", "occurrence": "2027-01-31" }));
    assert!(text.starts_with("Removed: 2027-01-31 all day: Rent"), "{text}");
    let (failed, text) = f.tool(
        "update_event",
        json!({ "id": "ev_1", "occurrence": "2027-03-31", "title": "Rent", "date": "2027-03-30", "repeat": { "every": "daily" } }),
    );
    assert!(failed && text.contains("cannot repeat"), "{text}");
    let (failed, text) = f.tool("add_event", json!({ "title": "X", "date": "2026-12-31", "repeat": { "every": "hourly" } }));
    assert!(failed && text.contains("every must be"), "{text}");
}

#[test]
fn a_long_list_is_cut_for_the_assistant() {
    let mut f = fixture();
    let mut book = Book::default();
    for i in 0..(MAX_LISTED + 3) {
        let fields = Fields {
            title: format!("E{i}"),
            date: "2026-12-19".into(),
            start: None,
            end: None,
            note: None,
            repeat: None,
        };
        book.add(format!("e{i}"), fields).unwrap();
    }
    std::fs::write(f.dir.join(crate::store::FILE), book.to_text()).unwrap();
    let (_, text) = f.tool("list_events", json!({ "from": "2026-12-19", "to": "2026-12-19" }));
    assert_eq!(text.lines().count(), MAX_LISTED + 1);
    assert!(text.ends_with("…and 3 more: ask for a shorter range."));
}

/// Writes a calendar of `series` events repeating every day from 2026-11-29, each with `note`.
fn write_daily(f: &Fixture, series: usize, note: Option<&str>) {
    let mut book = Book::default();
    for i in 0..series {
        let fields = Fields {
            title: format!("Daily {i:03}"),
            date: "2026-11-29".into(),
            start: None,
            end: None,
            note: note.map(str::to_owned),
            repeat: Some(Repeat::read(&json!({ "every": "daily" }), "2026-11-29").unwrap()),
        };
        book.add(format!("d{i}"), fields).unwrap();
    }
    std::fs::write(f.dir.join(crate::store::FILE), book.to_text()).unwrap();
}

/// The six weeks the Calendar tab reads for December 2026: 42 days.
const SIX_WEEKS: (&str, &str) = ("2026-11-29", "2027-01-09");

#[test]
fn a_list_holds_at_most_max_occurrences_and_counts_the_later_ones() {
    let mut f = fixture();
    write_daily(&f, 200, None);
    let listed = f.ok("list", json!({ "from": SIX_WEEKS.0, "to": SIX_WEEKS.1 }));
    let events = listed["events"].as_array().unwrap();
    assert_eq!(events.len(), MAX_OCCURRENCES);
    assert_eq!(listed["more"], json!(200 * 42 - MAX_OCCURRENCES));
    // The first days are kept, whole: 25 days of 200 events.
    assert_eq!(events[0]["date"], "2026-11-29");
    assert_eq!(events[MAX_OCCURRENCES - 1]["date"], "2026-12-23");
    // A range that fits is whole, and says so.
    let listed = f.ok("list", json!({ "from": "2026-12-01", "to": "2026-12-07" }));
    assert_eq!((listed["events"].as_array().unwrap().len(), &listed["more"]), (1400, &json!(0)));
    // The Assistant is told of all it does not see.
    let (failed, text) = f.tool("list_events", json!({ "from": SIX_WEEKS.0, "to": SIX_WEEKS.1 }));
    assert!(!failed);
    assert_eq!(text.lines().count(), MAX_LISTED + 1);
    assert!(text.ends_with(&format!("…and {} more: ask for a shorter range.", 200 * 42 - MAX_LISTED)));
}

#[test]
fn a_list_of_long_notes_stays_well_under_the_answer_limit() {
    let mut f = fixture();
    // 50 series of 2,000-character notes over 42 days: 4.4 MB if every day carried its note.
    write_daily(&f, 50, Some(&"n".repeat(event::MAX_NOTE)));
    let line = json!({ "jsonrpc": "2.0", "id": 1, "method": "list", "params": { "from": SIX_WEEKS.0, "to": SIX_WEEKS.1 } }).to_string();
    let answer = f.server.handle(&line).unwrap();
    assert!(answer.len() <= MAX_LIST_BYTES + 1024, "{} bytes", answer.len());
    let listed: Value = serde_json::from_str(&answer).unwrap();
    let (events, more) = (listed["result"]["events"].as_array().unwrap(), listed["result"]["more"].as_u64().unwrap());
    assert!(more > 0 && events.len() > 900, "{} listed, {more} more", events.len());
    assert_eq!(events.len() as u64 + more, 50 * 42);
    assert_eq!(events[0]["note"].as_str().unwrap().len(), event::MAX_NOTE);
}
