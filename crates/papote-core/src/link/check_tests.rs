use super::*;
use crate::link::id::LinkId;
use std::net::{Ipv4Addr, Ipv6Addr};

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

#[test]
fn a_public_https_address_passes() {
    assert!(check_url("https://mcp.acme.example/mcp", None).is_ok());
    assert!(check_url("https://8.8.8.8/mcp", None).is_ok());
    assert!(check_url("https://mcp.acme.example:8443/v1/mcp", None).is_ok());
}

#[test]
fn a_key_in_the_address_is_refused_with_the_sentence() {
    for bad in [
        "https://user@mcp.example/mcp",
        "https://user:pw@mcp.example/mcp",
        "https://mcp.example/mcp?key=abc",
        "https://mcp.example/mcp#frag",
    ] {
        let e = check_url(bad, None).unwrap_err();
        assert!(e.contains("bearer token or a header"), "{bad}: {e}");
    }
}

#[test]
fn other_schemes_and_long_addresses_are_refused() {
    assert!(check_url("ftp://mcp.example/", None).is_err());
    assert!(check_url("not a url", None).is_err());
    let long = format!("https://mcp.example/{}", "a".repeat(MAX_LINK_URL));
    assert!(check_url(&long, None).unwrap_err().contains("2000"));
}

#[test]
fn a_local_address_needs_that_exact_confirmation() {
    let lan = "https://10.0.0.5:8080/mcp";
    assert!(check_url(lan, None).unwrap_err().contains("confirm"));
    assert!(check_url(lan, Some(ip("10.0.0.6"))).is_err());
    assert!(check_url(lan, Some(ip("10.0.0.5"))).is_ok());
    // The same address written as IPv4 in IPv6 is the same address.
    assert!(check_url("https://[::ffff:10.0.0.5]/mcp", Some(ip("10.0.0.5"))).is_ok());
}

#[test]
fn link_local_is_never_reached() {
    let metadata = "https://169.254.169.254/latest";
    assert!(
        check_url(metadata, None)
            .unwrap_err()
            .contains("link-local")
    );
    assert!(check_url(metadata, Some(ip("169.254.169.254"))).is_err());
    assert!(check_url("https://[fe80::1]/mcp", Some(ip("fe80::1"))).is_err());
    assert!(is_link_local(IpAddr::V6(
        Ipv4Addr::new(169, 254, 1, 1).to_ipv6_mapped()
    )));
    assert!(!is_link_local(IpAddr::V6(Ipv6Addr::LOCALHOST)));
    assert!(check_local_address(ip("169.254.0.1")).is_err());
}

#[test]
fn http_only_to_this_computer_once_confirmed() {
    let loopback = Some(ip("127.0.0.1"));
    assert!(check_url("http://127.0.0.1:3000/mcp", loopback).is_ok());
    assert!(check_url("http://localhost:3000/mcp", loopback).is_ok());
    assert!(check_url("http://[::1]:3000/mcp", Some(ip("::1"))).is_ok());
    assert!(check_url("http://localhost:3000/mcp", None).is_err());
    assert!(check_url("http://127.0.0.1:3000/mcp", None).is_err());
    // Private, confirmed, still not in clear.
    let e = check_url("http://10.0.0.5/mcp", Some(ip("10.0.0.5"))).unwrap_err();
    assert!(e.contains("https://"), "{e}");
    assert!(check_url("http://mcp.example/mcp", None).is_err());
}

#[test]
fn names_and_headers() {
    assert!(check_name("Acme search").is_ok());
    assert!(check_name(&"é".repeat(60)).is_ok());
    for bad in ["", "  ", "two\nlines", "a\u{202E}b", &"a".repeat(61)] {
        assert!(check_name(bad).is_err(), "{bad:?}");
    }
    assert!(check_header_name("X-Api-Key").is_ok());
    for bad in [
        "",
        "X Api",
        "X_Api",
        "Authorization",
        "content-TYPE",
        "Mcp-Session-Id",
        "MCP-Protocol-Version",
        "Mcp-Param-Region",
        &"h".repeat(65),
    ] {
        assert!(check_header_name(bad).is_err(), "{bad:?}");
    }
    assert!(check_header_value("abc 123").is_ok());
    for bad in ["", " ", "a\nb", "é"] {
        assert!(check_header_value(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_record_is_checked_whole() {
    let id = LinkId::parse("acme").unwrap();
    let url = "https://mcp.acme.example/mcp".to_owned();
    let mut link = Link::new(id, "Acme".into(), url, LinkAuth::Header);
    assert!(check_link(&link).unwrap_err().contains("needs its name"));
    link.header_name = Some("X-Api-Key".into());
    assert!(check_link(&link).is_ok());
    link.auth = LinkAuth::Bearer;
    assert!(check_link(&link).is_err(), "a header name without a header");
    link.header_name = None;
    link.call_timeout_seconds = 4;
    assert!(check_link(&link).unwrap_err().contains("5 to 600"));
    link.call_timeout_seconds = 600;
    assert!(check_link(&link).is_ok());
}

#[test]
fn an_address_a_name_resolves_to_is_judged_against_the_confirmation() {
    assert!(check_address(ip("93.184.216.34"), None).is_ok());
    assert!(check_address(ip("127.0.0.1"), None).is_err());
    assert!(check_address(ip("127.0.0.1"), Some(ip("127.0.0.1"))).is_ok());
    assert!(check_address(ip("::ffff:127.0.0.1"), Some(ip("127.0.0.1"))).is_ok());
    assert!(check_address(ip("127.0.0.2"), Some(ip("127.0.0.1"))).is_err());
    assert!(check_address(ip("::1"), Some(ip("127.0.0.1"))).is_err());
    assert!(check_address(ip("169.254.169.254"), Some(ip("169.254.169.254"))).is_err());
    assert!(check_address(ip("10.0.0.5"), Some(ip("10.0.0.5"))).is_ok());
}

#[test]
fn a_client_id_is_typed_for_oauth_only() {
    assert!(check_client_id("papote-desktop").is_ok());
    assert!(check_client_id("a b").is_ok(), "spaces inside");
    for bad in ["", " x", "x ", "a\tb", "é", &"x".repeat(201)] {
        assert!(check_client_id(bad).is_err(), "{bad:?}");
    }
    let id = LinkId::parse("acme").unwrap();
    let url = "https://mcp.acme.example/mcp".to_owned();
    let mut link = Link::new(id, "Acme".into(), url, LinkAuth::OAuth);
    link.client_id = Some("papote".into());
    assert!(check_link(&link).is_ok());
    let mut bearer = link.clone();
    bearer.auth = LinkAuth::Bearer;
    assert_eq!(
        check_link_field(&bearer).unwrap_err().0,
        LinkField::ClientId
    );
    link.client_id = Some(" papote".into());
    assert_eq!(check_link_field(&link).unwrap_err().0, LinkField::ClientId);
}
