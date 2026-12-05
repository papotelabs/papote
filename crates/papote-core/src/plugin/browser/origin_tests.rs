use super::*;
use serde_json::json;

fn ask(host: &str) -> Verdict {
    Verdict::Ask(host.to_owned())
}

fn refused(v: Verdict) -> String {
    match v {
        Verdict::Refused(why) => why,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn local_hosts_open_without_asking_on_any_port() {
    let rules = OriginRules::default();
    for url in [
        "http://localhost:1430/w/dev/files",
        "https://LOCALHOST/",
        "http://localhost./",
        "http://127.0.0.1:5173/",
        "http://[::1]:8080/x",
        "about:blank",
    ] {
        assert_eq!(rules.check_open(url), Verdict::Allowed, "{url}");
    }
}

#[test]
fn another_public_host_is_asked_and_named_lower_case() {
    let rules = OriginRules::default();
    assert_eq!(
        rules.check_open("https://Docs.Stripe.com/api/checkout"),
        ask("docs.stripe.com")
    );
    assert_eq!(
        rules.check_open("http://93.184.215.14/"),
        ask("93.184.215.14")
    );
    assert_eq!(
        rules.check_open("http://[2606:4700::1111]/"),
        ask("[2606:4700::1111]")
    );
}

#[test]
fn private_ranges_and_names_are_refused_unless_named() {
    let rules = OriginRules::default();
    for url in [
        "http://10.0.0.5/",
        "http://172.16.3.4/",
        "http://192.168.1.20:8080/",
        "http://169.254.169.254/latest/meta-data",
        "http://100.64.0.1/",
        "http://127.0.0.2/",
        "http://0.0.0.0:3000/",
        // Forms the browser reads as private addresses.
        "http://0x7f.2/",
        "http://2130706434/",
        "http://[fd00::1]/",
        "http://[fe80::1]/",
        "http://[::ffff:192.168.0.1]/",
        "http://router/",
        "http://build.internal/",
        "http://printer.local/",
        "http://app.localhost/",
        "http://nas.home.arpa/",
    ] {
        let why = refused(rules.check_open(url));
        assert!(why.contains("private network address"), "{url}: {why}");
        assert!(why.contains("allowedHosts"), "{why}");
    }
    let named = OriginRules::new(["192.168.1.20", "build.internal:8443", "fd00::1"]);
    assert_eq!(
        named.check_open("http://192.168.1.20:8080/"),
        Verdict::Allowed
    );
    assert_eq!(
        named.check_open("https://build.internal/"),
        Verdict::Allowed
    );
    assert_eq!(named.check_open("http://[fd00::1]:9000/"), Verdict::Allowed);
    assert!(matches!(
        named.check_open("http://192.168.1.21/"),
        Verdict::Refused(_)
    ));
}

#[test]
fn file_is_refused_unless_the_setting_names_it_and_other_schemes_always() {
    let rules = OriginRules::default();
    assert!(refused(rules.check_open("file:///C:/site/index.html")).contains("file:"));
    let files = OriginRules::new(["file:"]);
    assert_eq!(
        files.check_open("file:///C:/site/index.html"),
        Verdict::Allowed
    );
    for url in [
        "chrome://settings",
        "edge://settings/privacy",
        "javascript:alert(1)",
        "data:text/html,<p>hi</p>",
        "view-source:http://localhost/",
        "ftp://example.com/",
    ] {
        assert!(
            matches!(files.check_open(url), Verdict::Refused(_)),
            "{url}"
        );
    }
    assert!(matches!(rules.check_open("not a url"), Verdict::Refused(_)));
}

#[test]
fn allowed_and_lent_hosts_match_whole_without_subdomains() {
    let mut rules = OriginRules::new(["Example.com", "*.wild.org", "https://x.org", ""]);
    assert_eq!(rules.check_open("https://example.com/a"), Verdict::Allowed);
    assert_eq!(
        rules.check_open("https://docs.example.com/"),
        ask("docs.example.com")
    );
    assert_eq!(rules.check_open("https://a.wild.org/"), ask("a.wild.org"));
    assert_eq!(rules.check_open("https://x.org/"), ask("x.org"));
    rules.lend("docs.stripe.com");
    assert_eq!(
        rules.check_open("https://docs.stripe.com/x"),
        Verdict::Allowed
    );
}

#[test]
fn the_pages_own_requests_reach_any_public_host_but_no_private_one() {
    let rules = OriginRules::new(["cdn.example.com"]);
    assert_eq!(rules.check_request("http://127.0.0.1:9/app.js"), Ok(()));
    assert_eq!(rules.check_request("https://cdn.example.com/a.css"), Ok(()));
    assert_eq!(rules.check_request("data:image/png;base64,AAAA"), Ok(()));
    assert_eq!(rules.check_request("blob:http://localhost/1-2"), Ok(()));
    // A host `open` would ask about: the approved page reaches it by itself.
    assert_eq!(
        rules.check_request("https://fonts.example.net/f.woff2"),
        Ok(())
    );
    assert_eq!(rules.check_request("http://8.8.8.8/"), Ok(()));
    for refused in [
        "http://10.1.2.3/",
        "http://169.254.169.254/latest/meta-data",
        "http://127.0.0.2/",
        "http://router/",
        "http://nas.local/",
        "http://[fd00::1]/",
        "file:///etc/passwd",
    ] {
        assert!(rules.check_request(refused).is_err(), "{refused}");
    }
    // Listed, a private address goes.
    let listed = OriginRules::new(["10.1.2.3"]);
    assert_eq!(listed.check_request("http://10.1.2.3/"), Ok(()));
    assert_eq!(
        PageAccess::Unrestricted.check_request("http://10.1.2.3/"),
        Ok(())
    );
    let limited = PageAccess::Limited(rules);
    assert!(limited.check_request("http://10.1.2.3/").is_err());
    assert!(limited.marks_content() && !PageAccess::Unrestricted.marks_content());
}

#[test]
fn entries_are_trimmed_lower_cased_and_stripped_of_ports() {
    assert_eq!(
        host_entry(" Staging.Example.com:8443 "),
        Some(HostEntry::Host("staging.example.com".into()))
    );
    assert_eq!(
        host_entry("[::1]:80"),
        Some(HostEntry::Host("[::1]".into()))
    );
    assert_eq!(host_entry("::1"), Some(HostEntry::Host("[::1]".into())));
    assert_eq!(host_entry("FILE:"), Some(HostEntry::Files));
    for bad in [
        "*",
        "*.x.org",
        "http://x.org",
        "x.org/a",
        "u@x.org",
        "a b",
        "",
    ] {
        assert_eq!(host_entry(bad), None, "{bad}");
    }
}

#[test]
fn the_setting_is_a_list_or_one_comma_separated_string() {
    let list = OriginRules::from_settings(&json!({ "allowedHosts": ["a.org", "file:"] }));
    assert_eq!(list.check_open("https://a.org/"), Verdict::Allowed);
    assert_eq!(list.check_open("file:///x"), Verdict::Allowed);
    let text = OriginRules::from_settings(&json!({ "allowedHosts": "a.org, b.org" }));
    assert_eq!(text.check_open("https://b.org/"), Verdict::Allowed);
    let none = OriginRules::from_settings(&json!({}));
    assert_eq!(none, OriginRules::default());
}
