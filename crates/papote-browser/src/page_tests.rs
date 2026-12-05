use super::*;
use crate::page_log::{MAX_ENTRIES, MAX_ENTRY_TEXT};
use papote_core::plugin::browser::{LogEntry, Problems};

fn event(method: &str, params: Value) -> Event {
    Event {
        method: method.into(),
        params,
    }
}

#[test]
fn console_errors_exceptions_and_failed_requests_are_logged_and_counted() {
    let mut log = PageLog::new();
    let events = [
        event(
            "Runtime.consoleAPICalled",
            json!({ "type": "error", "args": [
                { "type": "string", "value": "boom" },
                { "type": "number", "value": 3 },
                { "type": "object", "description": "Object" },
            ] }),
        ),
        event(
            "Runtime.consoleAPICalled",
            json!({ "type": "log", "args": [{ "type": "string", "value": "hi" }] }),
        ),
        event(
            "Runtime.exceptionThrown",
            json!({ "exceptionDetails": { "text": "Uncaught", "url": "http://h/a.js",
                "lineNumber": 4, "exception": { "description": "Error: bad\n    at a.js:5" } } }),
        ),
        event(
            "Network.requestWillBeSent",
            json!({ "requestId": "1", "request": { "url": "http://h/missing.css", "method": "GET" } }),
        ),
        event(
            "Network.responseReceived",
            json!({ "requestId": "1", "type": "Stylesheet", "loaderId": "L",
                "response": { "url": "http://h/missing.css", "status": 404 } }),
        ),
        event(
            "Network.requestWillBeSent",
            json!({ "requestId": "2", "request": { "url": "http://down/x", "method": "POST" } }),
        ),
        event(
            "Network.loadingFailed",
            json!({ "requestId": "2", "errorText": "net::ERR_CONNECTION_REFUSED" }),
        ),
        event(
            "Network.loadingFailed",
            json!({ "requestId": "3", "errorText": "net::ERR_ABORTED", "canceled": true }),
        ),
    ];
    for e in &events {
        assert_eq!(log.record(e, "F"), None);
    }
    assert_eq!(
        log.problems(),
        Problems {
            console_errors: 1,
            exceptions: 1,
            failed_requests: 2,
            blocked_requests: 0
        }
    );
    let entries = log.logs().entries;
    assert_eq!(entries.len(), 5, "the cancelled request is not a failure");
    assert!(matches!(&entries[0], LogEntry::Console { level, text, .. }
        if level == "error" && text == "boom 3 Object"));
    assert!(matches!(&entries[2], LogEntry::Exception { text, .. }
        if text.starts_with("Error: bad") && text.ends_with("(http://h/a.js:5)")));
    assert!(
        matches!(&entries[3], LogEntry::FailedRequest { url, status: Some(404), error: None, .. }
        if url == "http://h/missing.css")
    );
    assert!(
        matches!(&entries[4], LogEntry::FailedRequest { method, status: None, error: Some(e), .. }
        if method == "POST" && e == "net::ERR_CONNECTION_REFUSED")
    );

    log.reset();
    assert_eq!(log.problems(), Problems::default());
    assert!(log.logs().entries.is_empty());
}

#[test]
fn a_main_frame_load_and_its_document_status_are_told() {
    let mut log = PageLog::new();
    let doc = event(
        "Network.responseReceived",
        json!({ "requestId": "L", "type": "Document", "loaderId": "L",
            "response": { "url": "http://h/final", "status": 200 } }),
    );
    assert_eq!(log.record(&doc, "F"), None);
    assert_eq!(log.document_status("L"), Some(200));
    let child = event(
        "Page.lifecycleEvent",
        json!({ "frameId": "child", "loaderId": "C", "name": "load" }),
    );
    assert_eq!(log.record(&child, "F"), None);
    let other = event(
        "Page.lifecycleEvent",
        json!({ "frameId": "F", "loaderId": "L", "name": "DOMContentLoaded" }),
    );
    assert_eq!(log.record(&other, "F"), None);
    let load = event(
        "Page.lifecycleEvent",
        json!({ "frameId": "F", "loaderId": "L", "name": "load" }),
    );
    assert_eq!(log.record(&load, "F").as_deref(), Some("L"));
}

#[test]
fn the_log_keeps_its_newest_entries_and_counts_the_dropped() {
    let mut log = PageLog::new();
    let call = event(
        "Runtime.consoleAPICalled",
        json!({ "type": "log", "args": [{ "type": "string", "value": "x".repeat(MAX_ENTRY_TEXT + 5) }] }),
    );
    for _ in 0..MAX_ENTRIES + 3 {
        log.record(&call, "F");
    }
    let logs = log.logs();
    assert_eq!((logs.entries.len(), logs.dropped), (MAX_ENTRIES, 3));
    assert!(matches!(&logs.entries[0], LogEntry::Console { text, .. }
        if text.chars().count() == MAX_ENTRY_TEXT + 1 && text.ends_with('…')));
}

#[test]
fn a_blocked_request_is_logged_and_counted_once() {
    let mut log = PageLog::new();
    log.blocked(
        "http://10.0.0.1/x.png",
        "GET",
        "10.0.0.1 is a private network address",
        Some("7.1"),
    );
    // The browser then reports the failure it was told to give: not a failed request.
    log.record(
        &event(
            "Network.loadingFailed",
            json!({ "requestId": "7.1", "errorText": "net::ERR_BLOCKED_BY_CLIENT" }),
        ),
        "main",
    );
    let problems = log.problems();
    assert_eq!(
        (problems.blocked_requests, problems.failed_requests),
        (1, 0)
    );
    let entries = log.logs().entries;
    assert_eq!(entries.len(), 1);
    assert!(
        matches!(&entries[0], LogEntry::BlockedRequest { url, method, reason, .. }
            if url == "http://10.0.0.1/x.png" && method == "GET" && reason.contains("private")),
        "{entries:?}"
    );
    assert_eq!(
        log.last_blocked().map(|(url, _)| url.as_str()),
        Some("http://10.0.0.1/x.png")
    );
}
