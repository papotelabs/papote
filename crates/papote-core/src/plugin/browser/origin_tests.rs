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

#[test]
fn ipv6_forms_carrying_a_private_ipv4_address_are_private() {
    let rules = OriginRules::default();
    for url in [
        // NAT64 of 10.0.0.1, 6to4 of 192.168.1.1, IPv4-compatible 10.0.0.1, Teredo of 10.0.0.1.
        "http://[64:ff9b::a00:1]/",
        "http://[2002:c0a8:101::1]/",
        "http://[::a00:1]/",
        "http://[2001:0:4136:e378:8000:63bf:f5ff:fffe]/",
    ] {
        let why = refused(rules.check_open(url));
        assert!(why.contains("private network address"), "{url}: {why}");
        assert!(rules.check_request(url).is_err(), "{url}");
    }
    // The same forms around a public address are public.
    assert_eq!(
        rules.check_open("http://[64:ff9b::5db8:d822]/"),
        ask("[64:ff9b::5db8:d822]")
    );
    assert_eq!(
        rules.check_open("http://[2002:5db8:d822::1]/"),
        ask("[2002:5db8:d822::1]")
    );
}

#[test]
fn a_trailing_dot_an_upper_case_scheme_and_srcdoc_read_as_expected() {
    let rules = OriginRules::new(["example.com"]);
    assert_eq!(rules.check_open("HTTPS://Example.com./a"), Verdict::Allowed);
    assert_eq!(
        rules.check_open("https://docs.example.com./"),
        ask("docs.example.com")
    );
    assert_eq!(rules.check_request("about:srcdoc"), Ok(()));
    assert!(matches!(
        rules.check_open("about:srcdoc"),
        Verdict::Refused(_)
    ));
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

#[test]
fn each_class_of_local_address_is_local() {
    for local in [
        // Loopback.
        "127.0.0.1",
        "127.8.9.10",
        "::1",
        // Private.
        "10.0.0.1",
        "172.16.0.1",
        "172.31.255.254",
        "192.168.1.1",
        "fc00::1",
        "fd12:3456::1",
        // Link-local, the metadata address among them.
        "169.254.1.1",
        "169.254.169.254",
        "fe80::1",
        // An IPv6 form of a private IPv4 address.
        "::ffff:10.0.0.1",
        "64:ff9b::a9fe:a9fe",
    ] {
        assert!(is_local_address(ip(local)), "{local}");
    }
    for public in ["93.184.215.14", "172.32.0.1", "2606:4700::1111", "fbff::1"] {
        assert!(!is_local_address(ip(public)), "{public}");
    }
}

#[test]
fn a_public_name_resolving_to_a_local_address_is_refused() {
    let rules = OriginRules::default();
    for (url, address) in [
        ("http://10.0.0.1.nip.io/", "10.0.0.1"),
        ("http://192-168-1-1.sslip.io/", "192.168.1.1"),
        ("http://router.example.net/", "172.16.4.1"),
        (
            "http://meta.example.net/latest/meta-data",
            "169.254.169.254",
        ),
        ("http://localtest.me:8080/", "127.0.0.1"),
        ("http://v6.example.net/", "::1"),
        ("http://ula.example.net/", "fd00::1"),
        ("http://link.example.net/", "fe80::1"),
    ] {
        let resolved = [ip("93.184.215.14"), ip(address)];
        let why = refused(rules.check_open_resolved(url, &resolved));
        assert!(why.contains("resolves to"), "{url}: {why}");
        assert!(why.contains("allowedHosts"), "{why}");
        assert!(
            rules.check_request_resolved(url, &resolved).is_err(),
            "{url}"
        );
        // By its text alone, the name is public: asked for `open`, let through for requests.
        assert!(matches!(rules.check_open(url), Verdict::Ask(_)), "{url}");
        assert_eq!(rules.check_request(url), Ok(()), "{url}");
    }
    // A public address goes as the text says.
    let public = [ip("93.184.215.14"), ip("2606:4700::1111")];
    assert_eq!(
        rules.check_open_resolved("https://docs.stripe.com/", &public),
        ask("docs.stripe.com")
    );
    assert_eq!(
        rules.check_request_resolved("https://cdn.example.com/a.js", &public),
        Ok(())
    );
}

#[test]
fn a_local_resolution_goes_when_the_setting_names_the_host_or_the_address() {
    let resolved = [ip("10.0.0.5")];
    let by_name = OriginRules::new(["build.example.com"]);
    assert_eq!(
        by_name.check_open_resolved("https://build.example.com/", &resolved),
        Verdict::Allowed
    );
    let by_address = OriginRules::new(["10.0.0.5"]);
    assert_eq!(
        by_address.check_request_resolved("https://build.example.com/", &resolved),
        Ok(())
    );
    // Lent once on the look of its name, it is not named: still refused.
    let mut lent = OriginRules::default();
    lent.lend("10.0.0.5.nip.io");
    assert_eq!(lent.check_open("http://10.0.0.5.nip.io/"), Verdict::Allowed);
    assert!(matches!(
        lent.check_open_resolved("http://10.0.0.5.nip.io/", &resolved),
        Verdict::Refused(_)
    ));
    // Local hosts need no resolving; a refusal of the text stands whatever the addresses.
    let rules = OriginRules::default();
    assert_eq!(
        rules.check_open_resolved("http://localhost:5173/", &[ip("127.0.0.1")]),
        Verdict::Allowed
    );
    assert!(matches!(
        rules.check_open_resolved("http://router/", &[ip("93.184.215.14")]),
        Verdict::Refused(_)
    ));
}

#[test]
fn only_a_name_the_rules_let_through_is_to_be_resolved() {
    let mut rules = OriginRules::new(["build.example.com"]);
    rules.lend("docs.stripe.com");
    let name = |url: &str| rules.name_to_resolve(url);
    assert_eq!(name("https://Example.org./x"), Some("example.org".into()));
    assert_eq!(
        name("https://docs.stripe.com/"),
        Some("docs.stripe.com".into())
    );
    for none in [
        "http://localhost:1420/",
        "https://build.example.com/",
        "http://93.184.215.14/",
        "http://[2606:4700::1111]/",
        "http://router/",
        "http://nas.local/",
        "file:///C:/x",
        "data:text/plain,x",
        "not a url",
    ] {
        assert_eq!(name(none), None, "{none}");
    }
    let limited = PageAccess::Limited(rules.clone());
    assert_eq!(
        limited.name_to_resolve("https://a.org/"),
        Some("a.org".into())
    );
    assert_eq!(
        PageAccess::Unrestricted.name_to_resolve("https://a.org/"),
        None
    );
    assert!(
        limited
            .check_request_resolved("https://a.org/", &[ip("10.0.0.1")])
            .is_err()
    );
    assert_eq!(
        PageAccess::Unrestricted.check_request_resolved("https://a.org/", &[ip("10.0.0.1")]),
        Ok(())
    );
}

#[test]
fn a_host_always_allowed_on_a_card_is_still_judged_by_its_addresses() {
    let private = [ip("10.0.0.5")];
    let entry = carded_entry("build.example.com");
    assert_eq!(entry, "build.example.com (from a card)");
    let settings = json!({ "allowedHosts": [entry, "typed.example.com"] });
    let rules = OriginRules::from_settings(&settings);
    // It opens without asking, but its name is resolved and a private address refused.
    let url = "https://build.example.com/";
    assert_eq!(rules.check_open(url), Verdict::Allowed);
    assert_eq!(rules.name_to_resolve(url), Some("build.example.com".into()));
    let why = refused(rules.check_open_resolved(url, &private));
    assert!(why.contains("resolves to 10.0.0.5"), "{why}");
    assert!(rules.check_request_resolved(url, &private).is_err());
    // A host typed by hand, or saved before cards marked theirs, may lead anywhere.
    let typed = "https://typed.example.com/";
    assert_eq!(rules.name_to_resolve(typed), None);
    assert_eq!(rules.check_open_resolved(typed, &private), Verdict::Allowed);
    // A private address marked as a card's is refused by its text alone.
    let marked = OriginRules::new(["10.0.0.5 (from a card)", "nas (From a card)"]);
    assert!(matches!(
        marked.check_open("http://10.0.0.5/"),
        Verdict::Refused(_)
    ));
    assert!(matches!(
        marked.check_open("http://nas/"),
        Verdict::Refused(_)
    ));
    // The entry reads whatever its case and port; a card never adds files.
    assert_eq!(
        host_entry(" Build.Example.com:8443  (from a card) "),
        Some(HostEntry::Carded("build.example.com".into()))
    );
    assert_eq!(host_entry("file: (from a card)"), None);
    assert_eq!(host_entry("(from a card)"), None);
}
