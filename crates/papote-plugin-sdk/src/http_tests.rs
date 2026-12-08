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
    ];
    let (to, kept) = next_hop("https://a.com/x", "/y", &headers).unwrap();
    assert_eq!((to.as_str(), kept.len()), ("https://a.com/y", 3));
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
    assert_eq!(get.total, None);
    assert_eq!(get.total_timeout(s(12)).total, Some(s(12)));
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
        get.headers,
        [("accept".to_owned(), b"application/json".to_vec())]
    );
    assert_eq!((get.max_bytes, get.redirects), (10, 3));
    assert_eq!(duration_words(get.timeout), "1500 ms");
    assert_eq!(duration_words(Duration::from_secs(10)), "10 s");
    let response = Response {
        status: 302,
        headers: vec![("location".into(), b"/x".to_vec())],
        body: Vec::new(),
    };
    assert_eq!(response.header("Location"), Some("/x"));
    assert!(is_redirect(response.status) && !is_redirect(304));
}
