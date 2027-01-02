use super::*;
use serde_json::{Value, json};

const CONV: &str = "c_01HZX3K9Q4M7T2B8C5D6E7F8G9";

fn parse(method: &str, params: Value) -> Result<BrowserRequest, BrowserFailure> {
    BrowserRequest::parse(method, &params)
}

fn invalid(method: &str, params: Value) -> String {
    match parse(method, params) {
        Err(BrowserFailure::Invalid(why)) => why,
        other => panic!("{method} should be refused as invalid, got {other:?}"),
    }
}

fn conversation() -> PageOwner {
    PageOwner::Conversation(ConversationId::parse(CONV).expect("a valid id"))
}

#[test]
fn the_owner_is_never_the_plugins_to_name() {
    assert_eq!(
        parse(BROWSER_STATUS, json!({})).expect("status"),
        BrowserRequest::Status
    );
    for owner in [json!("person"), json!({ "conversation": CONV })] {
        let why = invalid(BROWSER_STATUS, json!({ "owner": owner }));
        assert!(why.contains("not a plugin's to name"), "{why}");
    }
    assert_eq!(
        serde_json::to_value(conversation()).expect("serializes"),
        json!({ "conversation": CONV })
    );
    assert!(invalid(BROWSER_STATUS, json!([])).contains("must be an object"));
}

#[test]
fn the_version_is_checked_when_given() {
    assert!(parse(BROWSER_STATUS, json!({ "v": 1 })).is_ok());
    let why = invalid(BROWSER_STATUS, json!({ "v": 2 }));
    assert!(why.contains("version 1"), "{why}");
}

#[test]
fn an_unknown_method_or_field_is_refused() {
    let why = invalid("browser.drag", json!({}));
    assert!(why.contains("browser.drag"), "{why}");
    let why = invalid(BROWSER_LOGS, json!({ "since": 3 }));
    assert!(why.contains("since"), "{why}");
    let why = invalid(BROWSER_OPEN, json!({ "url": "x", "wait": 1 }));
    assert!(why.contains("wait"), "{why}");
}

#[test]
fn open_takes_a_url_a_size_local_storage_and_a_timeout() {
    let params = json!({
        "url": "  http://localhost:1430/  ", "width": 800,
        "localStorage": { "app.width": "560" }, "timeoutMs": 5000,
    });
    let request = parse(BROWSER_OPEN, params).expect("valid");
    let BrowserRequest::Open(open) = request else {
        panic!("an open")
    };
    assert_eq!(open.url, "http://localhost:1430/", "trimmed");
    assert_eq!((open.width, open.height), (Some(800), None));
    assert_eq!(
        open.local_storage.get("app.width").map(String::as_str),
        Some("560")
    );
    assert_eq!(open.timeout_ms(), 5000);

    let request = parse(BROWSER_OPEN, json!({ "url": "a" })).expect("ok");
    assert!(
        matches!(request, BrowserRequest::Open(o) if o.timeout_ms() == DEFAULT_OPEN_TIMEOUT_MS)
    );
}

#[test]
fn open_refuses_what_is_out_of_bounds() {
    let open = |extra: Value| {
        let mut params = json!({ "url": "http://localhost/" });
        if let (Some(p), Value::Object(extra)) = (params.as_object_mut(), extra) {
            p.extend(extra);
        }
        invalid(BROWSER_OPEN, params)
    };
    assert!(open(json!({ "url": " " })).contains("url"));
    assert!(open(json!({ "url": "http://a/\u{7}" })).contains("control"));
    assert!(open(json!({ "url": "x".repeat(MAX_URL + 1) })).contains("url"));
    assert!(open(json!({ "width": 100 })).contains("width 100"));
    assert!(open(json!({ "height": 5000 })).contains("height 5000"));
    assert!(open(json!({ "timeoutMs": 0 })).contains("timeoutMs"));
    assert!(open(json!({ "timeoutMs": MAX_OPEN_TIMEOUT_MS + 1 })).contains("timeoutMs"));
    // A wait as long as the tool call's own limit would end the call, and restart the
    // plugin, before the page's own timeout could answer (request.rs asserts the margin).
    assert!(open(json!({ "timeoutMs": 100_000 })).contains("timeoutMs"));
    assert!(open(json!({ "localStorage": { "": "v" } })).contains("empty"));
    let many: serde_json::Map<String, Value> = (0..=MAX_LOCAL_STORAGE)
        .map(|i| (format!("k{i}"), json!("v")))
        .collect();
    assert!(open(json!({ "localStorage": many })).contains("entries"));
    assert!(open(json!({ "localStorage": { "k": "v".repeat(1 << 20) } })).contains("MiB"));
    assert!(open(json!({ "localStorage": { "k": 1 } })).contains("string"));
}

#[test]
fn read_comes_in_three_forms_the_selector_for_text_only() {
    let form = |params: Value| match parse(BROWSER_READ, params) {
        Ok(BrowserRequest::Read(read)) => read,
        other => panic!("a read, got {other:?}"),
    };
    assert_eq!(form(json!({})).form, ReadForm::Text);
    assert_eq!(
        form(json!({ "as": "accessibility" })).form,
        ReadForm::Accessibility
    );
    assert_eq!(form(json!({ "as": "scroll" })).form, ReadForm::Scroll);
    let read = form(json!({ "selector": "main" }));
    assert_eq!(read.selector.as_deref(), Some("main"));

    let why = invalid(BROWSER_READ, json!({ "as": "scroll", "selector": "a" }));
    assert!(why.contains("text"), "{why}");
    assert!(invalid(BROWSER_READ, json!({ "as": "html" })).contains("html"));
    assert!(invalid(BROWSER_READ, json!({ "selector": "" })).contains("selector"));
}

#[test]
fn wait_for_takes_exactly_one_target() {
    let request = parse(BROWSER_WAIT_FOR, json!({ "text": "Done" })).expect("text");
    let BrowserRequest::WaitFor(wait) = request else {
        panic!("a wait")
    };
    assert_eq!(wait.target, WaitTarget::Text("Done".into()));
    assert_eq!(wait.timeout_ms(), DEFAULT_WAIT_MS);
    let request = parse(
        BROWSER_WAIT_FOR,
        json!({ "selector": "#ok", "timeoutMs": 500 }),
    )
    .expect("selector");
    assert!(matches!(request, BrowserRequest::WaitFor(w)
        if w.target == WaitTarget::Selector("#ok".into()) && w.timeout_ms() == 500));

    let both = json!({ "text": "a", "selector": "b" });
    assert!(invalid(BROWSER_WAIT_FOR, both).contains("exactly one"));
    assert!(invalid(BROWSER_WAIT_FOR, json!({})).contains("exactly one"));
    let unknown = json!({ "text": "a", "visible": true });
    assert!(invalid(BROWSER_WAIT_FOR, unknown).contains("visible"));
    let long = json!({ "text": "a", "timeoutMs": MAX_WAIT_MS + 1 });
    assert!(invalid(BROWSER_WAIT_FOR, long).contains("timeoutMs"));
    assert!(invalid(BROWSER_WAIT_FOR, json!({ "text": "" })).contains("text"));
}

#[test]
fn resize_needs_both_sides_in_bounds() {
    let request = parse(BROWSER_RESIZE, json!({ "width": 375, "height": 667 })).expect("valid");
    assert_eq!(
        request,
        BrowserRequest::Resize(Size {
            width: 375,
            height: 667
        })
    );
    assert!(invalid(BROWSER_RESIZE, json!({ "width": 375 })).contains("height"));
    let small = json!({ "width": 10, "height": 667 });
    assert!(invalid(BROWSER_RESIZE, small).contains("width 10"));
}

#[test]
fn each_request_names_its_method() {
    for method in [
        BROWSER_STATUS,
        BROWSER_LOGS,
        BROWSER_READ,
        BROWSER_WAIT_FOR,
        BROWSER_RESIZE,
        BROWSER_OPEN,
        BROWSER_CLICK,
        BROWSER_TYPE,
        BROWSER_PRESS,
        BROWSER_WHEEL,
    ] {
        let params = match method {
            BROWSER_WAIT_FOR | BROWSER_CLICK => json!({ "text": "a" }),
            BROWSER_TYPE => json!({ "label": "Name", "text": "a" }),
            BROWSER_PRESS => json!({ "key": "a" }),
            BROWSER_WHEEL => json!({ "x": 1, "y": 1, "deltaY": 100 }),
            BROWSER_RESIZE => json!({ "width": 400, "height": 400 }),
            BROWSER_OPEN => json!({ "url": "a" }),
            _ => json!({}),
        };
        let request = parse(method, params).expect("valid");
        assert_eq!(request.method(), method);
        assert!(method.starts_with(BROWSER_PREFIX));
    }
}

#[test]
fn answers_are_written_as_the_inner_answer() {
    let answer = BrowserAnswer::Opened(Opened {
        url: "http://localhost/".into(),
        status: Some(200),
        title: "T".into(),
        size: Size::default(),
        problems: Problems {
            console_errors: 1,
            exceptions: 0,
            failed_requests: 2,
            blocked_requests: 3,
        },
        notice: None,
    });
    assert_eq!(
        serde_json::to_value(answer).expect("serializes"),
        json!({
            "url": "http://localhost/", "status": 200, "title": "T",
            "size": { "width": 1280, "height": 800 },
            "problems": { "consoleErrors": 1, "exceptions": 0, "failedRequests": 2,
                "blockedRequests": 3 },
        })
    );
    let entry = LogEntry::FailedRequest {
        url: "http://localhost/x".into(),
        method: "GET".into(),
        status: Some(404),
        error: None,
        at_ms: 5,
    };
    assert_eq!(
        serde_json::to_value(entry).expect("serializes"),
        json!({ "kind": "failedRequest", "url": "http://localhost/x", "method": "GET",
                "status": 404, "error": null, "atMs": 5 })
    );
}

#[test]
fn a_temporary_profile_is_said_by_the_engine_and_by_an_open() {
    let opened = Opened {
        url: "about:blank".into(),
        status: None,
        title: String::new(),
        size: Size::default(),
        problems: Problems::default(),
        notice: Some("on a temporary profile".into()),
    };
    let written = serde_json::to_value(&opened).expect("serializes");
    assert_eq!(written["notice"], "on a temporary profile");
    // An answer of a core without the field reads as one with nothing to say.
    let old = json!({ "url": "about:blank", "status": null, "title": "",
        "size": { "width": 1280, "height": 800 },
        "problems": { "consoleErrors": 0, "exceptions": 0, "failedRequests": 0 } });
    let read: Opened = serde_json::from_value(old).expect("reads");
    assert_eq!(read.notice, None);

    let engine = EngineState {
        browser: "Microsoft Edge".into(),
        product: "HeadlessEdg/1".into(),
        temporary_profile: true,
    };
    assert_eq!(
        serde_json::to_value(engine).expect("serializes"),
        json!({ "browser": "Microsoft Edge", "product": "HeadlessEdg/1",
                "temporaryProfile": true })
    );
    let old = json!({ "browser": "Microsoft Edge", "product": "HeadlessEdg/1" });
    let read: EngineState = serde_json::from_value(old).expect("reads");
    assert!(!read.temporary_profile);
}

#[test]
fn click_names_one_element_by_selector_or_text() {
    let click = |params: Value| match parse(BROWSER_CLICK, params) {
        Ok(BrowserRequest::Click(click)) => click,
        other => panic!("a click, got {other:?}"),
    };
    let by_text = click(json!({ "text": "Send the form" }));
    assert_eq!(
        by_text.locator(),
        Some(Locator::Text("Send the form".into()))
    );
    assert_eq!(by_text.button, MouseButton::Left);
    let right = click(json!({ "selector": "#menu", "button": "right" }));
    assert_eq!(right.locator(), Some(Locator::Selector("#menu".into())));
    assert_eq!(right.button, MouseButton::Right);

    assert!(invalid(BROWSER_CLICK, json!({})).contains("selector"));
    let both = json!({ "selector": "a", "text": "b" });
    assert!(invalid(BROWSER_CLICK, both).contains("not both"));
    assert!(invalid(BROWSER_CLICK, json!({ "text": "" })).contains("text"));
    let thumb = json!({ "text": "a", "button": "thumb" });
    assert!(invalid(BROWSER_CLICK, thumb).contains("thumb"));
}

#[test]
fn type_replaces_by_default_and_can_append() {
    let typed = |params: Value| match parse(BROWSER_TYPE, params) {
        Ok(BrowserRequest::Type(typed)) => typed,
        other => panic!("a type, got {other:?}"),
    };
    let replace = typed(json!({ "label": "Name", "text": "Ada" }));
    assert_eq!(replace.locator(), Some(Locator::Label("Name".into())));
    assert!(replace.clear() && !replace.submit);
    let append = typed(json!({ "selector": "#n", "text": "!", "clear": false, "submit": true }));
    assert!(!append.clear() && append.submit);
    // Emptying a field is typing nothing over it.
    assert!(typed(json!({ "selector": "#n", "text": "" })).clear());

    let nothing = json!({ "selector": "#n", "text": "", "clear": false });
    assert!(invalid(BROWSER_TYPE, nothing).contains("nothing to do"));
    assert!(invalid(BROWSER_TYPE, json!({ "selector": "#n" })).contains("text"));
    let by_text = json!({ "text": "Name", "selector": "#n", "value": "x" });
    assert!(invalid(BROWSER_TYPE, by_text).contains("value"));
    let long = json!({ "selector": "#n", "text": "x".repeat(MAX_TYPED + 1) });
    assert!(invalid(BROWSER_TYPE, long).contains("characters"));
}

#[test]
fn press_takes_one_key_its_modifiers_and_a_hold() {
    let request = parse(
        BROWSER_PRESS,
        json!({ "key": "s", "modifiers": ["Control", "Shift"], "holdMs": 400, "selector": "body" }),
    )
    .expect("valid");
    let BrowserRequest::Press(press) = request else {
        panic!("a press")
    };
    assert_eq!(press.modifiers, [Modifier::Control, Modifier::Shift]);
    assert_eq!(press.hold_ms(), 400);
    assert_eq!(press.locator(), Some(Locator::Selector("body".into())));
    let tap = parse(BROWSER_PRESS, json!({ "key": "Enter" })).expect("valid");
    assert!(
        matches!(tap, BrowserRequest::Press(p) if p.hold_ms() == DEFAULT_HOLD_MS && p.locator().is_none())
    );

    assert!(invalid(BROWSER_PRESS, json!({ "key": "" })).contains("key"));
    let twice = json!({ "key": "a", "modifiers": ["Alt", "Alt"] });
    assert!(invalid(BROWSER_PRESS, twice).contains("twice"));
    let long = json!({ "key": "a", "holdMs": MAX_HOLD_MS + 1 });
    assert!(invalid(BROWSER_PRESS, long).contains("holdMs"));
    let hyper = json!({ "key": "a", "modifiers": ["Hyper"] });
    assert!(invalid(BROWSER_PRESS, hyper).contains("Hyper"));
}

#[test]
fn wheel_goes_at_an_element_or_a_point_with_deltas() {
    let wheel = |params: Value| match parse(BROWSER_WHEEL, params) {
        Ok(BrowserRequest::Wheel(wheel)) => wheel,
        other => panic!("a wheel, got {other:?}"),
    };
    let at_list = wheel(json!({ "selector": "#list", "deltaY": 120 }));
    assert_eq!(
        at_list.at(),
        Some(WheelAt::Element(Locator::Selector("#list".into())))
    );
    assert_eq!(at_list.steps(), DEFAULT_WHEEL_STEPS);
    let at_point = wheel(json!({ "x": 10.5, "y": 20, "deltaX": -40, "steps": 5 }));
    assert_eq!(at_point.at(), Some(WheelAt::Point { x: 10.5, y: 20.0 }));
    assert_eq!(at_point.steps(), 5);

    let wheel_why = |params: Value| invalid(BROWSER_WHEEL, params);
    assert!(wheel_why(json!({ "deltaY": 1 })).contains("x"));
    assert!(wheel_why(json!({ "x": 1, "deltaY": 1 })).contains("x"));
    assert!(wheel_why(json!({ "x": 1, "y": 1, "text": "a", "deltaY": 1 })).contains("x"));
    assert!(wheel_why(json!({ "x": -1, "y": 1, "deltaY": 1 })).contains("0 or more"));
    assert!(wheel_why(json!({ "x": 1, "y": 1 })).contains("not 0"));
    assert!(wheel_why(json!({ "x": 1, "y": 1, "deltaY": MAX_DELTA + 1 })).contains("deltaY"));
    let many = json!({ "x": 1, "y": 1, "deltaY": 1, "steps": MAX_WHEEL_STEPS + 1 });
    assert!(wheel_why(many).contains("steps"));
}

#[test]
fn input_answers_are_written_in_camel_case() {
    let answer = BrowserAnswer::Pressed(Pressed {
        key: "A".into(),
        code: "KeyA".into(),
        to: "the page (body)".into(),
        held_ms: 52,
        url: "http://localhost/".into(),
        problems: Problems::default(),
    });
    let value = serde_json::to_value(answer).expect("serializes");
    assert_eq!(value["heldMs"], 52);
    assert_eq!(value["problems"]["consoleErrors"], 0);
    let scrolled = Scrolled {
        selector: "#list".into(),
        before: ScrollOffset {
            top: 0.0,
            left: 0.0,
        },
        after: ScrollOffset {
            top: 300.0,
            left: 0.0,
        },
    };
    assert_eq!(
        serde_json::to_value(scrolled).expect("serializes"),
        json!({ "selector": "#list", "before": { "top": 0.0, "left": 0.0 },
                "after": { "top": 300.0, "left": 0.0 } })
    );
}

#[test]
fn history_takes_no_field_and_navigate_one_action() {
    assert_eq!(
        parse(BROWSER_HISTORY, json!({ "v": 1 })).expect("history"),
        BrowserRequest::History
    );
    let why = invalid(BROWSER_HISTORY, json!({ "limit": 3 }));
    assert!(why.contains("limit"), "{why}");
    let why = invalid(BROWSER_STATUS, json!({ "page": 1 }));
    assert!(why.contains("page"), "{why}");
    assert_eq!(
        parse(BROWSER_NAVIGATE, json!({ "action": "back" })).expect("back"),
        BrowserRequest::Navigate(NavigateParams {
            action: NavigateAction::Back
        })
    );
    invalid(BROWSER_NAVIGATE, json!({ "action": "home" }));
    invalid(BROWSER_NAVIGATE, json!({}));
    let why = invalid(
        BROWSER_NAVIGATE,
        json!({ "action": "reload", "hard": true }),
    );
    assert!(why.contains("hard"), "{why}");
}
