use super::*;
use serde_json::json;

fn link(title: &str, url: &str) -> Option<EndLink> {
    link_of(&json!({ "ok": true, "removed": true, "link": { "title": title, "url": url } }))
}

#[test]
fn a_valid_link_is_kept() {
    let got = link(
        "Pull request #42",
        "https://github.com/papotelabs/papote/pull/42",
    );
    assert_eq!(
        got,
        Some(EndLink {
            title: "Pull request #42".into(),
            url: "https://github.com/papotelabs/papote/pull/42".into(),
        })
    );
}

#[test]
fn an_absent_or_null_link_is_none() {
    assert_eq!(link_of(&json!({ "ok": true, "removed": true })), None);
    assert_eq!(
        link_of(&json!({ "ok": true, "removed": true, "link": null })),
        None
    );
}

#[test]
fn a_link_out_of_shape_is_dropped() {
    for bad in [
        json!({ "link": "https://example.com" }),
        json!({ "link": { "url": "https://example.com" } }),
        json!({ "link": { "title": "PR" } }),
        json!({ "link": { "title": 3, "url": "https://example.com" } }),
        json!({ "link": { "title": "PR", "url": 3 } }),
    ] {
        assert_eq!(link_of(&bad), None, "{bad}");
    }
}

#[test]
fn an_empty_title_drops_the_link_and_a_long_one_is_cut_to_one_line() {
    assert_eq!(link("", "https://example.com/"), None);
    assert_eq!(link("   ", "https://example.com/"), None);
    assert_eq!(link("\nsecond line", "https://example.com/"), None);
    let long = link(&"t".repeat(500), "https://example.com/").unwrap();
    assert_eq!(long.title.chars().count(), MAX_LINK_TITLE);
    let lines = link("  PR #7 \nmore", "https://example.com/").unwrap();
    assert_eq!(lines.title, "PR #7");
}

#[test]
fn only_an_https_address_with_a_host_and_no_credentials_is_kept() {
    for bad in [
        "javascript:alert(1)",
        "JavaScript:alert(1)",
        "http://example.com/pr/1",
        "file:///C:/Windows/win.ini",
        "data:text/html,hi",
        "ftp://example.com/",
        "mailto:a@example.com",
        "not a url",
        "/relative/path",
        "https://",
        "https://user:pass@example.com/",
        "https://user@example.com/",
        "",
    ] {
        assert_eq!(link("PR", bad), None, "{bad}");
    }
}

#[test]
fn an_address_is_normalised_and_bounded() {
    let got = link("PR", "HTTPS://Example.COM/a b").unwrap();
    assert_eq!(got.url, "https://example.com/a%20b");
    let room = MAX_LINK_URL - "https://example.com/".len();
    let longest = format!("https://example.com/{}", "a".repeat(room));
    assert_eq!(link("PR", &longest).map(|l| l.url), Some(longest.clone()));
    assert_eq!(link("PR", &format!("{longest}a")), None);
    // Inner spaces (outer ones are trimmed by the parser) become `%20`.
    let grows = format!("https://example.com/{}x", " ".repeat(room - 1));
    assert_eq!(link("PR", &grows), None, "too long once percent-encoded");
}
