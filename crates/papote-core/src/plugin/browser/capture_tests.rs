use super::super::{BROWSER_AUDIT, BROWSER_SCREENSHOT, BrowserFailure, BrowserRequest};
use super::*;
use serde_json::{Value, json};

fn parse(method: &str, params: Value) -> Result<BrowserRequest, BrowserFailure> {
    BrowserRequest::parse(method, &params)
}

fn shot(params: Value) -> ScreenshotParams {
    match parse(BROWSER_SCREENSHOT, params) {
        Ok(BrowserRequest::Screenshot(p)) => p,
        other => panic!("not a screenshot: {other:?}"),
    }
}

fn invalid(method: &str, params: Value) -> String {
    match parse(method, params) {
        Err(BrowserFailure::Invalid(why)) => why,
        other => panic!("{method} should be refused as invalid, got {other:?}"),
    }
}

#[test]
fn a_screenshot_takes_the_window_the_page_or_one_element() {
    assert_eq!(shot(json!({})).target(), ShotTarget::Viewport);
    assert_eq!(
        shot(json!({ "fullPage": true, "v": 1 })).target(),
        ShotTarget::FullPage
    );
    assert_eq!(
        shot(json!({ "selector": "#card" })).target(),
        ShotTarget::Element(Locator::Selector("#card".into()))
    );
    assert_eq!(
        shot(json!({ "text": "Send" })).target(),
        ShotTarget::Element(Locator::Text("Send".into()))
    );
    let request = parse(BROWSER_SCREENSHOT, json!({})).expect("parses");
    assert_eq!(request.method(), BROWSER_SCREENSHOT);
}

#[test]
fn a_screenshot_names_one_thing() {
    let why = invalid(BROWSER_SCREENSHOT, json!({ "selector": "a", "text": "b" }));
    assert!(why.contains("not both"), "{why}");
    let why = invalid(
        BROWSER_SCREENSHOT,
        json!({ "selector": "a", "fullPage": true }),
    );
    assert!(why.contains("fullPage"), "{why}");
    let why = invalid(BROWSER_SCREENSHOT, json!({ "selector": "" }));
    assert!(why.contains("1 to"), "{why}");
    let why = invalid(BROWSER_SCREENSHOT, json!({ "format": "png" }));
    assert!(why.contains("unknown field"), "{why}");
    let why = invalid(BROWSER_SCREENSHOT, json!({ "owner": "person" }));
    assert!(why.contains("not a plugin's to name"), "{why}");
}

#[test]
fn an_audit_takes_a_part_and_tags() {
    let Ok(BrowserRequest::Audit(audit)) = parse(
        BROWSER_AUDIT,
        json!({ "selector": "main", "tags": ["wcag2aa", "best-practice", "EN-301-549"] }),
    ) else {
        panic!("not an audit")
    };
    assert_eq!(audit.selector.as_deref(), Some("main"));
    assert_eq!(audit.tags.len(), 3);
    assert_eq!(
        parse(BROWSER_AUDIT, json!({})).expect("parses").method(),
        BROWSER_AUDIT
    );
    let why = invalid(BROWSER_AUDIT, json!({ "tags": ["wcag2aa'); alert(1"] }));
    assert!(why.contains("not an axe tag"), "{why}");
    let why = invalid(BROWSER_AUDIT, json!({ "tags": [""] }));
    assert!(why.contains("not an axe tag"), "{why}");
    let many: Vec<String> = (0..17).map(|n| format!("t{n}")).collect();
    let why = invalid(BROWSER_AUDIT, json!({ "tags": many }));
    assert!(why.contains("at most 16"), "{why}");
    let why = invalid(BROWSER_AUDIT, json!({ "rules": ["image-alt"] }));
    assert!(why.contains("unknown field"), "{why}");
}

#[test]
fn a_screenshot_fits_the_image_limits_and_a_plugin_line() {
    let limits = crate::attachment::ImageLimits::default();
    assert!(SCREENSHOT_MAX_BYTES <= limits.max_bytes);
    assert!(SCREENSHOT_MAX_SIDE <= limits.max_side);
    // As base64 inside a tool result, with room for the text beside it.
    let encoded = SCREENSHOT_MAX_BYTES.div_ceil(3) * 4;
    assert!(encoded + 256 * 1024 < crate::plugin::mcp::MAX_LINE);
}

#[test]
fn a_screenshot_serializes_as_a_plugin_relays_it() {
    let answer = Screenshot {
        url: "http://localhost:1430/".into(),
        title: "Papote".into(),
        of: ShotOf::FullPage,
        element: None,
        mime_type: "image/png".into(),
        data: "iVBORw==".into(),
        width: 1280,
        height: 800,
        bytes: 6,
        scale: 1.0,
        cut: false,
        path: "C:/data/browser/screenshots/person/1.png".into(),
        saved_to: None,
    };
    let wire = serde_json::to_value(super::super::BrowserAnswer::Screenshot(answer.clone()))
        .expect("serializes");
    assert_eq!(wire["of"], "fullPage");
    assert_eq!(wire["mimeType"], "image/png");
    assert!(wire.get("element").is_none());
    assert!(wire.get("savedTo").is_none());
    let saved = Screenshot {
        saved_to: Some("qa/a.png".into()),
        ..answer
    };
    let wire =
        serde_json::to_value(super::super::BrowserAnswer::Screenshot(saved)).expect("serializes");
    assert_eq!(wire["savedTo"], "qa/a.png");
}

#[test]
fn save_to_is_checked_for_its_form() {
    let ok = shot(json!({ "saveTo": ".papote/qa/runs/r1/login-error.png" }));
    assert_eq!(
        ok.save_to.as_deref(),
        Some(".papote/qa/runs/r1/login-error.png")
    );
    assert_eq!(
        shot(json!({ "saveTo": "a/b.JPEG" })).target(),
        ShotTarget::Viewport
    );
    assert_eq!(shot(json!({})).save_to, None);
    for (bad, why) in [
        ("/tmp/x.png", "relative"),
        ("C:\\x.png", "relative"),
        ("../x.png", "`..`"),
        ("a/../../x.png", "`..`"),
        ("", "empty"),
        ("x.gif", "ending in"),
        ("x", "ending in"),
    ] {
        let message = invalid(BROWSER_SCREENSHOT, json!({ "saveTo": bad }));
        assert!(message.contains(why), "{bad}: {message}");
    }
}
