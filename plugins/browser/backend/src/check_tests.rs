// A failed unwrap here is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::{BROWSER_CHECK, CHECK_TIMEOUT_MS, KEPT, MAX_URL, Thumbnails, kind_of};
use crate::plugin::{Browser, Core};
use papote_plugin_sdk::{Outbox, Plugin};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// What the stand-in core was asked, and what it answers.
#[derive(Default)]
struct Seen {
    requests: Vec<(String, Value)>,
    answer: Option<Result<String, String>>,
}

struct FakeCore(Rc<RefCell<Seen>>);

impl Core for FakeCore {
    fn request(&mut self, method: &str, params: &str) -> Result<String, String> {
        let mut seen = self.0.borrow_mut();
        seen.requests.push((method.into(), serde_json::from_str(params).unwrap()));
        seen.answer.clone().unwrap_or_else(|| Ok("{}".into()))
    }

    fn settings(&mut self) -> Result<String, String> {
        Err("no host".into())
    }
}

fn browser(answer: Result<Value, &str>) -> (Browser, Rc<RefCell<Seen>>) {
    let seen = Rc::new(RefCell::new(Seen { answer: Some(answer.map(|v| v.to_string()).map_err(str::to_owned)), ..Seen::default() }));
    (Browser::with_core(Box::new(FakeCore(seen.clone()))), seen)
}

fn checked(thumbnail: Option<Value>) -> Value {
    let mut answer = json!({
        "url": "http://localhost:5173/home",
        "status": 200,
        "elapsedMs": 412,
        "title": "Home",
        "problems": { "consoleErrors": 1, "exceptions": 0, "failedRequests": 2, "blockedRequests": 0 },
    });
    if let Some(t) = thumbnail {
        answer["thumbnail"] = t;
    }
    answer
}

fn picture() -> Value {
    json!({ "mimeType": "image/png", "width": 320, "height": 200, "data": "iVBORw0KGgo=" })
}

#[test]
fn a_check_asks_the_core_with_a_thumbnail_and_a_deadline_under_a_calls() {
    let (mut b, seen) = browser(Ok(checked(None)));
    let answer = b.check(&json!({ "url": "  http://localhost:5173/  " })).unwrap();
    assert_eq!(answer["status"], 200);
    assert!(answer.get("thumbnail").is_none());
    let (method, params) = &seen.borrow().requests[0];
    assert_eq!(method, BROWSER_CHECK);
    assert_eq!(params, &json!({ "v": 1, "url": "http://localhost:5173/", "thumbnail": true, "timeoutMs": CHECK_TIMEOUT_MS }));
}

// Under the 15 s a view's call has, so the panel hears why a check failed.
const _: () = assert!(CHECK_TIMEOUT_MS < 15_000);

#[test]
fn the_picture_stays_in_the_backend_and_the_panel_gets_its_size_and_rev() {
    let (mut b, _) = browser(Ok(checked(Some(picture()))));
    let url = json!({ "url": "http://localhost:5173/" });
    let answer = b.check(&url).unwrap();
    assert_eq!(answer["thumbnail"], json!({ "width": 320, "height": 200, "rev": 1 }));
    assert_eq!(b.thumbnail(&url).unwrap(), json!({ "mime": "image/png", "data": "iVBORw0KGgo=" }));
    assert_eq!(b.check(&url).unwrap()["thumbnail"]["rev"], 2);
    assert!(b.thumbnail(&json!({ "url": "http://localhost:1/" })).is_err());
}

#[test]
fn a_check_without_a_picture_forgets_the_last_one() {
    let (mut b, seen) = browser(Ok(checked(Some(picture()))));
    let url = json!({ "url": "http://localhost:5173/" });
    b.check(&url).unwrap();
    seen.borrow_mut().answer = Some(Ok(checked(Some(json!({ "mimeType": "text/html", "data": "x", "width": 1, "height": 1 }))).to_string()));
    assert!(b.check(&url).unwrap().get("thumbnail").is_none());
    assert!(b.thumbnail(&url).is_err());
}

#[test]
fn a_refusal_names_its_kind_in_the_data() {
    let why =
        "browser.check: example.com is not checked: a check reaches localhost, 127.0.0.1, [::1] and the hosts of the Browser plugin's setting allowedHosts";
    let (mut b, _) = browser(Err(why));
    let error = b.check(&json!({ "url": "https://example.com" })).unwrap_err();
    assert_eq!(error.code, -32002);
    assert_eq!(error.message, why);
    assert_eq!(error.data, Some(json!({ "kind": "host", "message": why })));
}

#[test]
fn the_kinds_come_from_the_cores_words() {
    assert_eq!(kind_of("browser.check: another check of this plugin runs now; try again once it ends"), "busy");
    assert_eq!(kind_of("browser.check: 192.168.1.4 is a private network address: an agent's page opens one only when…"), "host");
    assert_eq!(kind_of("browser.check: http://localhost:9/ did not answer within 10000 ms"), "timeout");
    assert_eq!(kind_of("browser.check: http://localhost:9/ did not finish loading within 10 s; `read` and `logs` show how far it got"), "timeout");
    assert_eq!(kind_of("browser.check: the page closed while it loaded"), "failed");
    assert_eq!(kind_of("browser.check: net::ERR_CONNECTION_REFUSED"), "failed");
}

#[test]
fn only_web_addresses_are_checked_and_the_core_is_not_asked_otherwise() {
    let (mut b, seen) = browser(Ok(checked(None)));
    for url in
        [json!("file:///C:/x"), json!(""), json!("javascript:alert(1)"), json!(42), json!(format!("http://h/{}", "a".repeat(2048))), json!("http://h/\u{7}")]
    {
        let error = b.check(&json!({ "url": url })).unwrap_err();
        assert_eq!(error.code, -32602, "{url}");
    }
    assert!(seen.borrow().requests.is_empty());
}

/// An `http` address of exactly `chars` characters, its path made of `fill`.
fn address_of_length(chars: usize, fill: char) -> String {
    let head = "http://h/";
    format!("{head}{}", fill.to_string().repeat(chars - head.len()))
}

#[test]
fn a_url_of_2048_characters_is_checked_and_one_more_is_not() {
    for fill in ['a', 'é', '日'] {
        let (mut b, seen) = browser(Ok(checked(None)));
        let longest = address_of_length(MAX_URL, fill);
        assert!(b.check(&json!({ "url": longest })).is_ok(), "{fill}");
        assert_eq!(seen.borrow().requests[0].1["url"], longest);
        let error = b.check(&json!({ "url": address_of_length(MAX_URL + 1, fill) })).unwrap_err();
        assert_eq!(error.code, -32602, "{fill}");
        assert!(error.message.contains("at most 2048 characters"), "{}", error.message);
        assert_eq!(seen.borrow().requests.len(), 1);
    }
}

#[test]
fn the_spaces_around_a_url_do_not_count_toward_its_length() {
    let (mut b, seen) = browser(Ok(checked(None)));
    let longest = address_of_length(MAX_URL, 'a');
    assert!(b.check(&json!({ "url": format!("   {longest}\t") })).is_ok());
    assert_eq!(seen.borrow().requests[0].1["url"], longest);
}

#[test]
fn a_web_scheme_is_read_whatever_its_case_and_nothing_else_is() {
    let (mut b, seen) = browser(Ok(checked(None)));
    for url in ["HTTP://localhost/", "Https://localhost/"] {
        assert!(b.check(&json!({ "url": url })).is_ok(), "{url}");
    }
    for url in ["localhost:5173", "http:/localhost", "ws://localhost/", "about:blank", " ", "http://a\tb/", "http://a/\u{9f}"] {
        assert_eq!(b.check(&json!({ "url": url })).unwrap_err().code, -32602, "{url:?}");
    }
    assert!(b.check(&json!({})).is_err());
    assert_eq!(seen.borrow().requests.len(), 2);
}

#[test]
fn each_kind_of_refusal_reaches_the_panel_in_the_data() {
    for (why, kind) in [
        ("browser.check: another check of this plugin runs now; try again once it ends", "busy"),
        ("browser.check: 10.0.0.1 is a private network address", "host"),
        ("browser.check: http://localhost:9/ did not answer within 10000 ms", "timeout"),
        ("browser.check: net::ERR_CONNECTION_REFUSED", "failed"),
        ("", "failed"),
    ] {
        let (mut b, _) = browser(Err(why));
        let error = b.check(&json!({ "url": "http://localhost:9/" })).unwrap_err();
        assert_eq!(error.code, -32002, "{kind}");
        assert_eq!(error.data, Some(json!({ "kind": kind, "message": why })), "{kind}");
    }
}

#[test]
fn a_core_answer_that_is_not_json_is_a_failed_check() {
    let seen = Rc::new(RefCell::new(Seen { answer: Some(Ok("not json".into())), ..Seen::default() }));
    let mut b = Browser::with_core(Box::new(FakeCore(seen)));
    let error = b.check(&json!({ "url": "http://localhost/" })).unwrap_err();
    assert_eq!(error.code, -32002);
    assert!(error.message.starts_with("browser.check: the core's answer is not JSON"), "{}", error.message);
    assert_eq!(error.data.unwrap()["kind"], "failed");
}

#[test]
fn a_malformed_picture_is_not_kept() {
    for thumbnail in [
        json!({ "mimeType": "image/png", "data": "", "width": 1, "height": 1 }),
        json!({ "mimeType": "image/png", "data": "AA==", "width": -1, "height": 1 }),
        json!({ "mimeType": "image/png", "data": "AA==", "width": 1 }),
        json!({ "data": "AA==", "width": 1, "height": 1 }),
        json!("iVBORw0KGgo="),
    ] {
        let (mut b, _) = browser(Ok(checked(Some(thumbnail.clone()))));
        let url = json!({ "url": "http://localhost/" });
        assert!(b.check(&url).unwrap().get("thumbnail").is_none(), "{thumbnail}");
        assert!(b.thumbnail(&url).is_err(), "{thumbnail}");
    }
}

#[test]
fn a_thumbnail_is_found_by_its_url_trimmed_and_never_without_one() {
    let (mut b, _) = browser(Ok(checked(Some(picture()))));
    b.check(&json!({ "url": "http://localhost/" })).unwrap();
    assert!(b.thumbnail(&json!({ "url": " http://localhost/ " })).is_ok());
    for params in [json!({}), json!({ "url": 5 }), json!({ "url": "http://localhost" })] {
        let error = b.thumbnail(&params).unwrap_err();
        assert_eq!(error.code, -32002, "{params}");
        assert!(error.message.contains("check it again"), "{}", error.message);
    }
}

#[test]
fn a_few_urls_pictures_are_kept_the_oldest_dropped() {
    let mut t = Thumbnails::default();
    for i in 0..=KEPT {
        t.keep(&format!("http://localhost/{i}"), json!({ "mime": "image/png", "data": "AA==" }));
    }
    assert!(t.get("http://localhost/0").is_none());
    assert!(t.get(&format!("http://localhost/{KEPT}")).is_some());
}

#[test]
fn the_panels_calls_reach_the_handlers_through_the_plugin_entry() {
    let (mut b, _) = browser(Ok(checked(Some(picture()))));
    let mut out = Outbox::default();
    let answer = b.handle("url.check", &json!({ "url": "http://localhost:5173/" }), &mut out).unwrap();
    assert_eq!(answer["title"], "Home");
    let image = b.handle("url.thumbnail", &json!({ "url": "http://localhost:5173/" }), &mut out).unwrap();
    assert_eq!(image["mime"], "image/png");
}
