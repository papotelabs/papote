//! `browser.check`'s params and host rules: only http and https, local hosts and the listed
//! ones; any other host refused at once with words that say how to allow it.

use super::*;
use serde_json::json;

fn parse(params: Value) -> Result<CheckParams, BrowserFailure> {
    CheckParams::parse(&params)
}

#[test]
fn params_are_read_with_their_defaults() {
    let params = parse(json!({ "url": " http://localhost:1420/ ", "v": 1 }));
    assert_eq!(
        params,
        Ok(CheckParams {
            url: "http://localhost:1420/".into(),
            thumbnail: false,
            timeout_ms: None,
        })
    );
    let params = parse(json!({ "url": "http://localhost/", "thumbnail": true, "timeoutMs": 500 }));
    let params = params.unwrap_or_else(|e| panic!("{e}"));
    assert!(params.thumbnail);
    assert_eq!(params.timeout(), Duration::from_millis(500));
    let default = parse(json!({ "url": "http://localhost/" })).map(|p| p.timeout());
    assert_eq!(default, Ok(Duration::from_secs(15)));
}

#[test]
fn bad_params_are_invalid() {
    for params in [
        json!("http://localhost/"),
        json!({}),
        json!({ "url": "" }),
        json!({ "url": "http://localhost/a\u{7}b" }),
        json!({ "url": "http://localhost/", "v": 2 }),
        json!({ "url": "http://localhost/", "owner": "person" }),
        json!({ "url": "http://localhost/", "timeoutMs": 0 }),
        json!({ "url": "http://localhost/", "timeoutMs": 15_001 }),
        json!({ "url": "http://localhost/", "width": 400 }),
    ] {
        let parsed = parse(params.clone());
        assert!(
            matches!(&parsed, Err(BrowserFailure::Invalid(why)) if why.starts_with("browser.check: ")),
            "{params}: {parsed:?}"
        );
    }
}

#[test]
fn local_and_listed_hosts_are_checked() {
    let rules = OriginRules::new(["status.example.com", "10.0.0.5"]);
    for url in [
        "http://localhost:1420/",
        "https://127.0.0.1/health",
        "http://[::1]:8080/",
        "https://status.example.com/",
        "http://10.0.0.5/",
    ] {
        assert_eq!(check_url(&rules, url), Ok(()), "{url}");
    }
}

#[test]
fn any_other_host_is_refused_at_once_saying_how_to_allow_it() {
    let rules = OriginRules::new(["status.example.com"]);
    let refused = check_url(&rules, "https://example.org/")
        .err()
        .unwrap_or_default();
    assert!(
        refused.contains("example.org is not checked") && refused.contains(ALLOWED_HOSTS),
        "{refused}"
    );
    let private = check_url(&rules, "http://192.168.1.10/")
        .err()
        .unwrap_or_default();
    assert!(private.contains("private network address"), "{private}");
}

#[test]
fn only_http_and_https_are_checked() {
    // `file:` too, even listed: a check reads an HTTP answer.
    let rules = OriginRules::new(["file:"]);
    for url in [
        "file:///C:/secret.txt",
        "ftp://localhost/",
        "javascript:alert(1)",
        "about:blank",
        "data:text/html,hi",
        "localhost:1420",
    ] {
        let refused = check_url(&rules, url).err().unwrap_or_default();
        assert!(
            refused.contains("not an http or https address"),
            "{url}: {refused}"
        );
    }
}
