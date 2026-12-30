//! The sites of a page's log entries, from the CDP events a page sends: what a tab shared for one
//! site answers, and what it never does.

use crate::client::Event;
use crate::page_log::{MAX_ENTRIES, PageLog};
use papote_core::plugin::browser::{LogEntry, Problems};
use serde_json::{Value, json};

/// The main frame's id.
const MAIN: &str = "F";

fn record(log: &mut PageLog, method: &str, params: Value) {
    let event = Event {
        method: method.into(),
        params,
    };
    log.record(&event, MAIN);
}

/// The main frame commits `url`, loaded by `loader`, and its default context `context` is made.
fn commit(log: &mut PageLog, url: &str, loader: &str, context: i64) {
    let doc = json!({ "requestId": loader, "loaderId": loader, "frameId": MAIN,
        "type": "Document", "request": { "url": url, "method": "GET" } });
    record(log, "Network.requestWillBeSent", doc);
    let frame = json!({ "frame": { "id": MAIN, "loaderId": loader, "url": url } });
    record(log, "Page.frameNavigated", frame);
    let origin = url.trim_end_matches('/');
    let context = json!({ "context": { "id": context, "origin": origin,
        "uniqueId": format!("{loader}-{context}"),
        "auxData": { "frameId": MAIN, "isDefault": true } } });
    record(log, "Runtime.executionContextCreated", context);
}

fn console(log: &mut PageLog, context: i64, level: &str, text: &str) {
    let params = json!({ "type": level, "executionContextId": context,
        "args": [{ "type": "string", "value": text }] });
    record(log, "Runtime.consoleAPICalled", params);
}

/// A request `id` of frame `frame`'s document `loader`, of CDP type `kind`.
fn request(log: &mut PageLog, id: &str, frame: &str, loader: &str, kind: &str, url: &str) {
    let params = json!({ "requestId": id, "loaderId": loader, "frameId": frame, "type": kind,
        "request": { "url": url, "method": "GET" } });
    record(log, "Network.requestWillBeSent", params);
}

fn fails(log: &mut PageLog, id: &str) {
    let params = json!({ "requestId": id, "errorText": "net::ERR_FAILED" });
    record(log, "Network.loadingFailed", params);
}

/// What an entry says: a console line or an exception's text, a request's address.
fn said(logs: &[LogEntry]) -> Vec<String> {
    logs.iter()
        .map(|e| match e {
            LogEntry::Console { text, .. } | LogEntry::Exception { text, .. } => text.clone(),
            LogEntry::FailedRequest { url, .. } | LogEntry::BlockedRequest { url, .. } => {
                url.clone()
            }
        })
        .collect()
}

fn shared(log: &PageLog, site: &str) -> Vec<String> {
    said(&log.logs_in(Some(site)).entries)
}

#[test]
fn a_shared_site_reads_its_own_entries_and_counts_and_never_the_site_before() {
    let mut log = PageLog::new();
    commit(&mut log, "https://private.test/", "LP", 1);
    console(&mut log, 1, "error", "private-secret");
    request(
        &mut log,
        "r1",
        MAIN,
        "LP",
        "Fetch",
        "https://api.private.test/me",
    );
    // The person follows a link to a.test: the old page's line and request end afterwards.
    commit(&mut log, "https://a.test/", "LA", 2);
    console(&mut log, 1, "error", "private-late");
    let thrown =
        json!({ "exceptionDetails": { "text": "private-thrown", "executionContextId": 1 } });
    record(&mut log, "Runtime.exceptionThrown", thrown);
    fails(&mut log, "r1");
    // a.test's own: a line, a frame of another host (the page's, since the page was shared),
    // a sub-resource of a CDN.
    console(&mut log, 2, "log", "a-line");
    record(
        &mut log,
        "Page.frameAttached",
        json!({ "frameId": "K", "parentFrameId": MAIN }),
    );
    let frame_context = json!({ "context": { "id": 3, "origin": "https://widget.test",
        "auxData": { "frameId": "K", "isDefault": true } } });
    record(&mut log, "Runtime.executionContextCreated", frame_context);
    console(&mut log, 3, "error", "frame-line");
    request(
        &mut log,
        "r2",
        MAIN,
        "LA",
        "Image",
        "https://cdn.test/a.png",
    );
    fails(&mut log, "r2");
    request(
        &mut log,
        "r3",
        "K",
        "LK",
        "Script",
        "https://widget.test/w.js",
    );
    fails(&mut log, "r3");
    // A line of a context never seen, and dialogs of a.test and of another document.
    console(&mut log, 99, "error", "nobody-knows");
    log.dialog("alert", "a-dialog", "accepted", "https://a.test/");
    log.dialog("alert", "old-dialog", "accepted", "https://private.test/");

    assert_eq!(
        shared(&log, "a.test"),
        [
            "a-line",
            "frame-line",
            "https://cdn.test/a.png",
            "https://widget.test/w.js",
            "alert \"a-dialog\": accepted"
        ]
    );
    assert_eq!(
        log.problems_in(Some("a.test")),
        Problems {
            console_errors: 1,
            exceptions: 0,
            failed_requests: 2,
            blocked_requests: 0
        }
    );
    assert_eq!(log.logs_in(Some("a.test")).dropped, 0);
    // The person's view and an agent's own page: everything, counted for the page.
    let all = said(&log.logs_in(None).entries);
    for text in [
        "private-secret",
        "private-late",
        "nobody-knows",
        "old-dialog",
    ] {
        assert!(all.iter().any(|t| t.contains(text)), "{text}: {all:?}");
    }
    assert_eq!(log.problems_in(None).console_errors, 4);
    assert_eq!(
        shared(&log, "private.test"),
        [
            "private-secret",
            "private-late",
            "private-thrown",
            "https://api.private.test/me"
        ]
    );
}

#[test]
fn a_document_request_is_its_own_addresss_never_the_site_the_tab_is_on() {
    let mut log = PageLog::new();
    commit(&mut log, "https://a.test/", "LA", 1);
    // A navigation to b.test that fails: the tab stays on a.test, the address is b.test's.
    request(
        &mut log,
        "LB",
        MAIN,
        "LB",
        "Document",
        "https://b.test/private?token=x",
    );
    fails(&mut log, "LB");
    // A redirect from a.test to c.test answered 500: the failing address is c.test's.
    request(&mut log, "LR", MAIN, "LR", "Document", "https://a.test/go");
    request(
        &mut log,
        "LR",
        MAIN,
        "LR",
        "Document",
        "https://c.test/landing",
    );
    let answered = json!({ "requestId": "LR", "loaderId": "LR", "frameId": MAIN,
        "type": "Document", "response": { "url": "https://c.test/landing", "status": 500 } });
    record(&mut log, "Network.responseReceived", answered);
    assert_eq!(shared(&log, "a.test"), Vec::<String>::new());
    assert_eq!(log.problems_in(Some("a.test")), Problems::default());
    assert_eq!(shared(&log, "b.test"), ["https://b.test/private?token=x"]);
    assert_eq!(shared(&log, "c.test"), ["https://c.test/landing"]);
}

#[test]
fn a_move_within_one_site_keeps_the_old_pages_lines_and_about_blank_has_none() {
    let mut log = PageLog::new();
    commit(&mut log, "https://a.test/one", "L1", 1);
    commit(&mut log, "https://a.test/two", "L2", 2);
    console(&mut log, 1, "error", "one-late");
    console(&mut log, 2, "log", "two");
    commit(&mut log, "about:blank", "L3", 3);
    console(&mut log, 3, "error", "blank");
    assert_eq!(shared(&log, "a.test"), ["one-late", "two"]);
    assert_eq!(log.problems_in(Some("a.test")).console_errors, 1);
    // No site is "": `about:blank`'s line is the person's alone.
    assert_eq!(shared(&log, ""), Vec::<String>::new());
    assert_eq!(log.logs_in(None).entries.len(), 3);
}

#[test]
fn entries_dropped_are_counted_for_their_own_site() {
    let mut log = PageLog::new();
    commit(&mut log, "https://private.test/", "LP", 1);
    for _ in 0..MAX_ENTRIES {
        console(&mut log, 1, "log", "private");
    }
    commit(&mut log, "https://a.test/", "LA", 2);
    for _ in 0..3 {
        console(&mut log, 2, "log", "a");
    }
    let a = log.logs_in(Some("a.test"));
    assert_eq!(
        (a.entries.len(), a.dropped),
        (3, 0),
        "private's drops are not a.test's"
    );
    assert_eq!(log.logs_in(None).dropped, 3);
    assert_eq!(log.logs_in(Some("private.test")).dropped, 3);
    for _ in 0..MAX_ENTRIES {
        console(&mut log, 2, "log", "a");
    }
    let a = log.logs_in(Some("a.test"));
    assert_eq!((a.entries.len(), a.dropped), (MAX_ENTRIES, 3));
}

#[test]
fn an_open_starts_the_log_again_and_keeps_what_ties_the_document_to_its_site() {
    let mut log = PageLog::new();
    commit(&mut log, "https://a.test/", "LA", 1);
    console(&mut log, 1, "error", "before");
    // An `open` of `https://a.test/#part`: the same document, so no commit nor context follows.
    log.reset();
    console(&mut log, 1, "error", "after");
    request(&mut log, "r1", MAIN, "LA", "Fetch", "https://a.test/api");
    fails(&mut log, "r1");
    assert_eq!(shared(&log, "a.test"), ["after", "https://a.test/api"]);
    let counted = log.problems_in(Some("a.test"));
    assert_eq!(
        (counted.console_errors, counted.failed_requests),
        (1, 1),
        "counted from the open on"
    );
    assert_eq!(
        said(&log.logs_in(None).entries),
        ["after", "https://a.test/api"]
    );
}

/// Context `id` (`unique` across processes) is destroyed.
fn destroyed(log: &mut PageLog, id: i64, unique: &str) {
    let params = json!({ "executionContextId": id, "executionContextUniqueId": unique });
    record(log, "Runtime.executionContextDestroyed", params);
}

#[test]
fn a_context_id_two_live_contexts_share_is_withheld_and_a_gone_one_is_forgotten() {
    let mut log = PageLog::new();
    commit(&mut log, "https://private.test/", "LP", 1);
    // A move to another site, in a new process whose first context has the same id.
    commit(&mut log, "https://a.test/", "LA", 1);
    console(&mut log, 1, "error", "either-page");
    // The old page's context is gone: the id is the new page's alone.
    destroyed(&mut log, 1, "LP-1");
    console(&mut log, 1, "log", "a-own");
    // Gone too: what it logs after has no site.
    destroyed(&mut log, 1, "LA-1");
    console(&mut log, 1, "error", "after-gone");
    // Every context cleared at once (a main-frame navigation): none is kept.
    commit(&mut log, "https://a.test/two", "L2", 2);
    record(&mut log, "Runtime.executionContextsCleared", json!({}));
    console(&mut log, 2, "error", "after-cleared");

    assert_eq!(shared(&log, "a.test"), ["a-own"]);
    assert_eq!(shared(&log, "private.test"), Vec::<String>::new());
    assert_eq!(log.problems_in(Some("a.test")).console_errors, 0);
    // The person still reads every line.
    assert_eq!(log.logs_in(None).entries.len(), 4);
}

#[test]
fn many_frames_never_push_out_the_main_frames_context() {
    let mut log = PageLog::new();
    commit(&mut log, "https://a.test/", "LA", 1);
    for n in 0..2000 {
        let frame = format!("K{n}");
        let attached = json!({ "frameId": frame, "parentFrameId": MAIN });
        record(&mut log, "Page.frameAttached", attached);
        let context = json!({ "context": { "id": 100 + n, "origin": "https://ad.test",
            "uniqueId": format!("K-{n}"), "auxData": { "frameId": frame } } });
        record(&mut log, "Runtime.executionContextCreated", context);
    }
    console(&mut log, 1, "log", "main-line");
    console(&mut log, 2099, "log", "newest-frame-line");
    assert_eq!(shared(&log, "a.test"), ["main-line", "newest-frame-line"]);
}
