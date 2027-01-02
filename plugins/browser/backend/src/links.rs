//! The `browser:` scheme's resolver (`shell.link`, handler `resolveLink`; wiki: Browser plugin,
//! piece 14). `browser:<url>` opens the address in the person's page in the Browser tab;
//! `browser:agent:<conversation id>` opens the watch view of that conversation's page. A link
//! never loads anything itself: it names a route of the tab, and the tab asks for the page.
//! The chip's title is the host, never the page's own title, which is page content.

use crate::plugin::address_of;
use serde_json::{Value, json};

/// The id of the Browser tab in `plugin.json`.
const TAB: &str = "browser";
/// The chip's icon, a Lucide name.
const ICON: &str = "globe";

/// `resolveLink { workspace, links }`: one result a link, in order.
pub fn resolve(params: &Value) -> Value {
    let workspace = params["workspace"].as_str().unwrap_or_default();
    let results: Vec<Value> = params["links"].as_array().map(|links| links.iter().map(|l| one(workspace, l.as_str())).collect()).unwrap_or_default();
    json!({ "results": results })
}

fn invalid(message: &str) -> Value {
    json!({ "error": "invalid", "message": message })
}

fn one(workspace: &str, link: Option<&str>) -> Value {
    let Some(rest) = link.and_then(|l| l.strip_prefix("browser:")) else {
        return invalid("Not a browser: link.");
    };
    let rest = rest.trim();
    if let Some(id) = rest.strip_prefix("agent:") {
        return agent(workspace, id.trim());
    }
    let url = address_of(rest);
    match host_of(&url) {
        Some(host) => json!({
            "title": host,
            "icon": ICON,
            "route": format!("/w/{workspace}/{TAB}?open={}", encoded(&url)),
        }),
        None => invalid("A browser: link names an http or https address."),
    }
}

fn agent(workspace: &str, id: &str) -> Value {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if id.is_empty() || !id.chars().all(plain) {
        return invalid("A browser:agent: link names a conversation.");
    }
    let short: String = id.chars().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect();
    json!({
        "title": format!("Agent {short}"),
        "icon": ICON,
        "route": format!("/w/{workspace}/{TAB}?agent={id}"),
    })
}

/// The host (with its port) of an `http:` or `https:` address, else none: `file:`, `javascript:`
/// and every other scheme are not for a link, and neither is an address with a space or a
/// control character, nor one with a `\`, which a browser reads as `/` in an http address
/// (`https://evil.test\@good.test/` opens evil.test): the title could name another host.
pub fn host_of(url: &str) -> Option<String> {
    if url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') {
        return None;
    }
    let (scheme, after) = url.split_once("://")?;
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")) {
        return None;
    }
    let authority = after.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    is_host(host).then(|| host.to_owned())
}

/// A host name or a bracketed IPv6 address, with an optional numeric port: what `javascript:x`
/// becomes once `address_of` puts a scheme before it (`https://javascript:x`) is not one.
pub fn is_host(host: &str) -> bool {
    let (name, port) = match host.strip_prefix('[') {
        Some(inner) => match inner.split_once(']') {
            Some((address, rest)) if !address.is_empty() && address.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.') => {
                (None, if rest.is_empty() { None } else { Some(rest.strip_prefix(':').unwrap_or("x")) })
            }
            _ => return false,
        },
        None => match host.rsplit_once(':') {
            Some((name, port)) => (Some(name), Some(port)),
            None => (Some(host), None),
        },
    };
    let name_ok = name.is_none_or(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.' || !c.is_ascii()));
    let port_ok = port.is_none_or(|p| !p.is_empty() && p.len() <= 5 && p.chars().all(|c| c.is_ascii_digit()));
    name_ok && port_ok
}

/// `text` percent-encoded for a query value.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_of(link: &str) -> Value {
        resolve(&json!({ "workspace": "dev", "links": [link] }))["results"][0].clone()
    }

    #[test]
    fn a_url_opens_in_the_tab_titled_by_its_host() {
        let r = one_of("browser:http://localhost:1430/w/dev/files?x=1#a");
        assert_eq!(r["title"], "localhost:1430");
        assert_eq!(r["route"], "/w/dev/browser?open=http%3A%2F%2Flocalhost%3A1430%2Fw%2Fdev%2Ffiles%3Fx%3D1%23a");
    }

    #[test]
    fn an_address_without_a_scheme_gets_one() {
        assert_eq!(one_of("browser:docs.rs")["title"], "docs.rs");
        assert_eq!(one_of("browser:localhost:5173")["route"], "/w/dev/browser?open=http%3A%2F%2Flocalhost%3A5173");
    }

    #[test]
    fn the_title_is_never_a_userinfo() {
        assert_eq!(one_of("browser:https://user:pw@evil.test/x")["title"], "evil.test");
    }

    #[test]
    fn a_backslash_never_lets_the_title_name_a_host_the_link_does_not_open() {
        // A browser reads `\` as `/` in an http address: this opens evil.test, not good.test.
        for link in ["browser:https://evil.test\\@good.test/", "browser:http://evil.test\\.good.test/", "browser:good.test\\x"] {
            assert_eq!(one_of(link)["error"], "invalid", "{link}");
        }
    }

    #[test]
    fn other_schemes_are_invalid() {
        for link in ["browser:file:///C:/x", "browser:javascript:alert(1)", "browser:ftp://h/", "browser:", "browser:http://", "browser:https://a b/"] {
            assert_eq!(one_of(link)["error"], "invalid", "{link}");
        }
        assert_eq!(one_of("wiki:x")["error"], "invalid");
        for link in ["browser:data:text/html,x", "browser:http://h:80x/", "browser:http://[zz]/"] {
            assert_eq!(one_of(link)["error"], "invalid", "{link}");
        }
    }

    #[test]
    fn hosts_with_ports_and_ipv6_are_kept() {
        assert_eq!(one_of("browser:http://[::1]:8080/x")["title"], "[::1]:8080");
        assert_eq!(one_of("browser:https://xn--bcher-kva.example:443")["title"], "xn--bcher-kva.example:443");
        assert_eq!(one_of("browser:127.0.0.1:3000")["title"], "127.0.0.1:3000");
    }

    #[test]
    fn the_agent_form_opens_the_watch_view() {
        let r = one_of("browser:agent:c_abc123def");
        assert_eq!(r["route"], "/w/dev/browser?agent=c_abc123def");
        assert_eq!(r["title"], "Agent 123def");
        assert_eq!(one_of("browser:agent:../x")["error"], "invalid");
        assert_eq!(one_of("browser:agent:")["error"], "invalid");
    }

    #[test]
    fn results_keep_the_order_of_the_links() {
        let r = resolve(&json!({ "workspace": "dev", "links": ["browser:a.test", "nope", "browser:b.test"] }));
        let titles: Vec<&Value> = r["results"].as_array().unwrap().iter().map(|x| &x["title"]).collect();
        assert_eq!(titles, [&json!("a.test"), &Value::Null, &json!("b.test")]);
    }
}
