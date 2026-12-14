use super::*;

#[test]
fn splits_an_address_into_scheme_authority_and_path() {
    assert_eq!(
        split("https://status.claude.com/api/v2/summary.json"),
        Ok((true, "status.claude.com", "/api/v2/summary.json"))
    );
    assert_eq!(
        split("http://localhost:8080?x=1#top"),
        Ok((false, "localhost:8080", "?x=1"))
    );
    assert_eq!(split("HTTPS://a.b"), Ok((true, "a.b", "/")));
    assert_eq!(
        split("ftp://a.b/x").unwrap_err(),
        "not an http or https address: ftp://a.b/x"
    );
    assert_eq!(
        split("https:///x").unwrap_err(),
        "no host in the address: https:///x"
    );
}

#[test]
fn resolves_each_form_of_location() {
    let base = "https://a.com/v2/list?page=1";
    assert_eq!(resolve(base, "http://b.com/x"), Ok("http://b.com/x".into()));
    assert_eq!(resolve(base, "//c.com/y"), Ok("https://c.com/y".into()));
    assert_eq!(resolve(base, "/root"), Ok("https://a.com/root".into()));
    assert_eq!(
        resolve(base, "?page=2"),
        Ok("https://a.com/v2/list?page=2".into())
    );
    assert_eq!(
        resolve(base, "item/3"),
        Ok("https://a.com/v2/item/3".into())
    );
    assert_eq!(resolve("https://a.com", "x"), Ok("https://a.com/x".into()));
    // A query-only base: the root is its folder, never glued onto the host.
    assert_eq!(
        resolve("https://a.com?x=1", "next"),
        Ok("https://a.com/next".into())
    );
    assert_eq!(
        resolve("https://a.com?x=1", "?y=2"),
        Ok("https://a.com/?y=2".into())
    );
}

#[test]
fn a_hop_to_another_origin_drops_credentials_and_https_never_goes_to_http() {
    let headers = vec![
        ("accept".to_owned(), b"application/json".to_vec()),
        ("authorization".to_owned(), b"Bearer x".to_vec()),
        ("x-api-key".to_owned(), b"secret:demo/key".to_vec()),
        ("x-token".to_owned(), b"token secret:demo/key".to_vec()),
    ];
    let (to, kept) = next_hop("https://a.com/x", "/y", &headers).unwrap();
    assert_eq!((to.as_str(), kept.len()), ("https://a.com/y", 4));
    let (to, kept) = next_hop("https://a.com/x", "https://A.com:443/y", &headers).unwrap();
    assert_eq!((to.as_str(), kept.len()), ("https://A.com:443/y", 1));
    let (_, kept) = next_hop("https://a.com/x", "https://b.com/y", &headers).unwrap();
    assert_eq!(kept, headers[..1]);
    assert_eq!(
        next_hop("https://a.com/x", "http://a.com/y", &headers).unwrap_err(),
        "a redirect from https to http is not followed: http://a.com/y"
    );
    assert!(next_hop("http://a.com/x", "https://a.com/y", &headers).is_ok());
}

#[test]
fn a_total_budget_cuts_each_phase_to_what_is_left_and_ends_when_spent() {
    let s = Duration::from_secs;
    // Without a total, the phase keeps its own timeout, however long the request has run.
    assert_eq!(phase_wait(s(10), None, s(100)), Some(s(10)));
    // With one, a phase never waits past it, and the redirect hops share it.
    assert_eq!(phase_wait(s(10), Some(s(12)), s(0)), Some(s(10)));
    assert_eq!(phase_wait(s(10), Some(s(12)), s(5)), Some(s(7)));
    assert_eq!(phase_wait(s(10), Some(s(12)), s(12)), None);
    assert_eq!(phase_wait(s(10), Some(s(12)), s(13)), None);
    let get = Get::new("https://a.com");
    assert_eq!(get.parts.total, None);
    assert_eq!(get.total_timeout(s(12)).parts.total, Some(s(12)));
}

#[test]
fn the_wait_for_the_head_is_what_is_left_of_the_total_not_a_fresh_phase() {
    let s = Duration::from_secs;
    // A 9 s connect within a 15 s total: the head may wait 6 s more, not the 10 s a fresh
    // first-byte phase would give (the request would then end after 19 s, past its total).
    assert_eq!(total_left(s(15), s(9)), Some(s(6)));
    assert!(total_left(s(15), s(9)) < phase_wait(s(10), None, s(9)));
    // Once spent, there is nothing left to wait for.
    assert_eq!(total_left(s(15), s(15)), None);
    assert_eq!(total_left(s(15), s(16)), None);
    assert_eq!(total_left(s(15), s(0)), Some(s(15)));
}

#[test]
fn builds_a_get_and_reads_a_response() {
    let get = Get::new("https://a.com")
        .header("Accept", "application/json")
        .timeout(Duration::from_millis(1500))
        .max_bytes(10)
        .follow_redirects(3);
    assert_eq!(get.url(), "https://a.com");
    assert_eq!(
        get.parts.headers,
        [("accept".to_owned(), b"application/json".to_vec())]
    );
    assert_eq!((get.parts.max_bytes, get.redirects), (10, 3));
    assert_eq!(duration_words(get.parts.timeout), "1500 ms");
    assert_eq!(duration_words(Duration::from_secs(10)), "10 s");
    let response = Response {
        status: 302,
        headers: vec![("location".into(), b"/x".to_vec())],
        body: Vec::new(),
    };
    assert_eq!(response.header("Location"), Some("/x"));
    assert!(is_redirect(response.status) && !is_redirect(304));
}

#[test]
fn builds_a_post_with_a_get_s_bounds_and_its_body() {
    let post = Post::new("https://api.github.com/repos/acme/app/pulls");
    let get = Get::new("https://a.com");
    assert_eq!(
        (post.parts.timeout, post.parts.total, post.parts.max_bytes),
        (get.parts.timeout, get.parts.total, get.parts.max_bytes)
    );
    assert!(post.body.is_empty() && post.parts.headers.is_empty());
    let json = serde_json::json!({ "title": "Fix", "draft": false });
    let post = post
        .header("Authorization", "Bearer secret:git/token")
        .header("Content-Type", "text/plain")
        .timeout(Duration::from_secs(5))
        .total_timeout(Duration::from_secs(20))
        .max_bytes(4096)
        .body("plain")
        .json(&json);
    assert_eq!(post.url(), "https://api.github.com/repos/acme/app/pulls");
    assert_eq!(serde_json::from_slice(&post.body).ok(), Some(json));
    // The reference goes to the runner as written; `json` replaced the content type.
    assert_eq!(
        post.parts.headers,
        [
            (
                "authorization".to_owned(),
                b"Bearer secret:git/token".to_vec()
            ),
            ("content-type".to_owned(), b"application/json".to_vec()),
        ]
    );
    assert_eq!(
        (post.parts.timeout, post.parts.total, post.parts.max_bytes),
        (Duration::from_secs(5), Some(Duration::from_secs(20)), 4096)
    );
    assert_eq!(post.clone().body(vec![1, 2, 3]).body, [1, 2, 3]);
}

#[test]
fn a_post_is_sent_with_the_true_length_of_its_body() {
    let headers = vec![
        ("content-length".to_owned(), b"999".to_vec()),
        ("accept".to_owned(), b"application/json".to_vec()),
    ];
    assert_eq!(
        with_length(&headers, 29),
        [
            ("accept".to_owned(), b"application/json".to_vec()),
            ("content-length".to_owned(), b"29".to_vec()),
        ]
    );
    assert_eq!(
        with_length(&[], 0),
        [("content-length".to_owned(), b"0".to_vec())]
    );
}
