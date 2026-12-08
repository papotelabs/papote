//! The render frame's loader: what it serves and the policy it carries.

use super::*;
use tauri::http::Request;

fn get(path: &str) -> Response<Cow<'static, [u8]>> {
    let request = Request::builder()
        .method("GET")
        .uri(format!("http://papote-frame.localhost{path}"))
        .body(Vec::new())
        .unwrap();
    respond(&request, None)
}

#[test]
fn serves_the_page_and_its_script_and_nothing_else() {
    let page = get("/");
    assert_eq!(page.status(), StatusCode::OK);
    assert!(
        page.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
    assert!(
        std::str::from_utf8(page.body())
            .unwrap()
            .contains(r#"<script src="loader.js">"#)
    );
    let script = get("/loader.js");
    assert_eq!(script.status(), StatusCode::OK);
    assert!(
        script.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/javascript")
    );
    for path in [
        "/other.js",
        "/../main.rs",
        "/loader.js/x",
        "/plugins/diagrams/draw.js",
    ] {
        assert_eq!(get(path).status(), StatusCode::NOT_FOUND, "{path}");
    }
    assert_eq!(answer("POST", "/").0, StatusCode::METHOD_NOT_ALLOWED);
}

#[test]
fn every_answer_is_sandboxed_and_reaches_nothing() {
    for path in ["/", "/loader.js", "/missing"] {
        let response = get(path);
        let csp = response.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .to_owned();
        assert!(csp.starts_with("sandbox allow-scripts;"), "{csp}");
        assert!(!csp.contains("allow-same-origin"), "{csp}");
        assert!(csp.contains("default-src 'none'"), "{csp}");
        assert!(!csp.contains("connect-src"), "{csp}");
        assert!(!csp.contains("unsafe-eval"), "{csp}");
        assert!(
            csp.contains("frame-ancestors http://tauri.localhost"),
            "{csp}"
        );
        assert_eq!(
            response.headers()[header::X_CONTENT_TYPE_OPTIONS],
            "nosniff"
        );
    }
}

#[test]
fn the_loader_speaks_only_to_its_parent() {
    let loader = std::str::from_utf8(answer("GET", "/loader.js").2).unwrap();
    assert!(loader.contains("event.source !== window.parent"));
    assert!(loader.contains("Object.isFrozen(Object.prototype)"));
    assert!(!loader.contains("eval(") && !loader.contains("new Function"));
}

#[test]
fn the_dev_server_may_frame_the_loader_only_when_named() {
    let ancestors = |csp: &str| csp.split("frame-ancestors ").nth(1).map(str::to_owned);
    let built = ancestors(&policy(None)).unwrap_or_default();
    assert_eq!(
        built,
        "http://tauri.localhost https://tauri.localhost tauri://localhost"
    );
    let dev = ancestors(&policy(Some("http://127.0.0.1:1430"))).unwrap_or_default();
    assert_eq!(dev, format!("{built} http://127.0.0.1:1430"));
}
