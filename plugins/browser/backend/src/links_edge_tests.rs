//! The edges of the `browser:` links (links.rs): what `host_of` takes as the chip's title with a
//! userinfo, a non-ASCII host, a port at its bounds, an IPv6 address and a control character.

use crate::links::{host_of, resolve};
use serde_json::{Value, json};

fn one_of(link: &str) -> Value {
    resolve(&json!({ "workspace": "dev", "links": [link] }))["results"][0].clone()
}

fn title(link: &str) -> Value {
    one_of(link)["title"].clone()
}

fn is_invalid(link: &str) -> bool {
    one_of(link)["error"] == "invalid"
}

#[test]
fn the_host_after_the_last_at_sign_is_the_title() {
    for (link, host) in [
        ("browser:https://user@a.test/", "a.test"),
        ("browser:https://a@b@c.test/x", "c.test"),
        ("browser:https://@a.test/", "a.test"),
        ("browser:http://user:pw@[::1]:8080/", "[::1]:8080"),
        ("browser:http://user:pw@localhost:3000/?u=x@y", "localhost:3000"),
    ] {
        assert_eq!(title(link), host, "{link}");
    }
}

#[test]
fn a_userinfo_with_no_host_after_it_is_invalid() {
    for link in ["browser:https://user@/x", "browser:https://user@", "browser:https://user@a.test:99x/"] {
        assert!(is_invalid(link), "{link}");
    }
}

#[test]
fn the_route_carries_the_whole_address_the_userinfo_included() {
    assert_eq!(one_of("browser:https://user@a.test/")["route"], "/w/dev/browser?open=https%3A%2F%2Fuser%40a.test%2F");
}

#[test]
fn a_non_ascii_host_is_kept_and_its_bytes_encoded_in_the_route() {
    let r = one_of("browser:https://bücher.example/");
    assert_eq!(r["title"], "bücher.example");
    assert_eq!(r["route"], "/w/dev/browser?open=https%3A%2F%2Fb%C3%BCcher.example%2F");
    assert_eq!(title("browser:bücher.example"), "bücher.example");
    assert_eq!(title("browser:https://日本.example:8080/"), "日本.example:8080");
    assert_eq!(title("browser:https://a.test/é?q=ü"), "a.test");
}

#[test]
fn ports_of_one_to_five_digits_are_kept() {
    for (link, host) in [
        ("browser:http://localhost:1/", "localhost:1"),
        ("browser:http://localhost:0/", "localhost:0"),
        ("browser:http://localhost:65535/", "localhost:65535"),
        ("browser:https://a.test:443", "a.test:443"),
    ] {
        assert_eq!(title(link), host, "{link}");
    }
}

#[test]
fn a_port_empty_signed_too_long_or_not_ascii_digits_is_invalid() {
    for link in [
        "browser:http://localhost:/",
        "browser:http://localhost:123456/",
        "browser:http://localhost:-1/",
        "browser:http://localhost:+80/",
        "browser:http://localhost:8\u{FF10}/",
        "browser:http://localhost:80:80/",
        "browser:http://:80/",
    ] {
        assert!(is_invalid(link), "{link}");
    }
}

#[test]
fn an_ipv6_address_is_kept_with_or_without_a_port() {
    for (link, host) in [
        ("browser:http://[::1]/", "[::1]"),
        ("browser:http://[::1]", "[::1]"),
        ("browser:http://[2001:db8::1]:443/x", "[2001:db8::1]:443"),
        ("browser:http://[::ffff:127.0.0.1]:80/", "[::ffff:127.0.0.1]:80"),
        ("browser:[::1]", "[::1]"),
        ("browser:[::1]:5173/app", "[::1]:5173"),
    ] {
        assert_eq!(title(link), host, "{link}");
    }
    assert_eq!(one_of("browser:[::1]:5173")["route"], "/w/dev/browser?open=http%3A%2F%2F%5B%3A%3A1%5D%3A5173");
}

#[test]
fn a_malformed_ipv6_address_is_invalid() {
    for link in [
        "browser:http://[::1]:/",
        "browser:http://[::1]x/",
        "browser:http://[::1]:x/",
        "browser:http://[]/",
        "browser:http://[::1/",
        "browser:http://::1/",
        "browser:http://[fe80::1%25eth0]/",
        "browser:http://[::1]:1234567/",
    ] {
        assert!(is_invalid(link), "{link}");
    }
}

#[test]
fn a_control_character_or_inner_space_anywhere_is_invalid() {
    for link in [
        "browser:https://a.test/\u{0}",
        "browser:https://a.test/\u{1b}[31m",
        "browser:https://a.test/\u{7f}",
        "browser:https://a.test/a\u{85}b",
        "browser:https://a.test/a\tb",
        "browser:https://a.\ntest/",
        "browser:https://a.test/\r\nx",
        "browser:https://a.test/a\u{a0}b",
    ] {
        assert!(is_invalid(link), "{link:?}");
    }
}

#[test]
fn spaces_around_the_address_are_trimmed() {
    assert_eq!(title("browser:  https://a.test/  "), "a.test");
    assert_eq!(title("browser:\thttps://a.test/\n"), "a.test");
}

#[test]
fn the_scheme_is_read_whatever_its_case() {
    assert_eq!(title("browser:HTTPS://a.test/"), "a.test");
    assert_eq!(title("browser:Http://localhost:1/"), "localhost:1");
}

#[test]
fn host_of_stops_at_the_path_query_or_fragment() {
    assert_eq!(host_of("https://a.test?x=1").as_deref(), Some("a.test"));
    assert_eq!(host_of("https://a.test#f").as_deref(), Some("a.test"));
    assert_eq!(host_of("https://a.test/p").as_deref(), Some("a.test"));
    assert_eq!(host_of("a.test"), None);
    assert_eq!(host_of("mailto://a.test"), None);
    assert_eq!(host_of(""), None);
}
