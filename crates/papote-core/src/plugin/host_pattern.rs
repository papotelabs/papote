//! The one wildcard a network grant may hold: a leading `*.` label, `https://*.<domain>[:port]`
//! or `http://*.<domain>[:port]` (wiki: Plugin sandbox › The proxy and its credential; Plugin
//! manifest › `network`). Pure and lexical, like [`super::network`], which matches with it.
//!
//! **Why a wildcard at all.** A download a plugin was granted often answers with a redirect to a
//! host it cannot know ahead: GitHub Actions logs and attachments go to
//! `<x>.actions.githubusercontent.com`, Azure blob storage to `<account>.blob.core.windows.net`.
//! The runner and the proxy check every hop, so without a wildcard such a redirect is refused.
//!
//! **Why one or more labels.** Those redirect hosts vary in depth as well as in name
//! (`a.githubusercontent.com`, `x.actions.githubusercontent.com`), so `*.` matches any number of
//! labels, at least one, under the domain; never the bare domain, which an exact entry names.
//!
//! **What is refused.** `*` anywhere but as the whole first label, a bare `*`, `https://*`, a
//! domain of one label (`*.com`), one whose last label is a number (an address, not a name),
//! and a public suffix (`*.co.uk`, `*.github.io`): anyone can register a name under one, so the
//! grant would reach hosts whoever wrote the manifest controls. `tcp://` takes no wildcard:
//! `wasi:sockets` is checked by address, and an address has no name to match.
//!
//! Hosts are compared in ASCII, lower case: a manifest writes an internationalised name in its
//! punycode form (`xn--…`), as the rest of the grant does.

use std::net::IpAddr;

/// What starts a wildcard host.
pub const WILDCARD: &str = "*.";

/// Public suffixes of more than one label, under which anyone may register a name: a common
/// subset of the Public Suffix List's ICANN section (second-level domains of country codes), and
/// shared-hosting domains of its private section where each account gets its own subdomain.
/// One-label suffixes (`com`, `uk`) are refused by the two-label rule already.
///
/// Not the whole list: Papote does not ship the Public Suffix List. `githubusercontent.com`,
/// which that list names (for cookie isolation, not for registration), is left out on purpose:
/// its subdomains are GitHub's own.
const PUBLIC_SUFFIXES: &[&str] = &[
    // ICANN: second-level domains of country codes.
    "ac.uk",
    "co.uk",
    "gov.uk",
    "ltd.uk",
    "me.uk",
    "net.uk",
    "nhs.uk",
    "org.uk",
    "plc.uk",
    "police.uk",
    "sch.uk",
    "asn.au",
    "com.au",
    "edu.au",
    "gov.au",
    "id.au",
    "net.au",
    "org.au",
    "ac.nz",
    "co.nz",
    "geek.nz",
    "govt.nz",
    "net.nz",
    "org.nz",
    "school.nz",
    "ac.jp",
    "ad.jp",
    "co.jp",
    "ed.jp",
    "go.jp",
    "gr.jp",
    "lg.jp",
    "ne.jp",
    "or.jp",
    "ac.kr",
    "co.kr",
    "go.kr",
    "ne.kr",
    "or.kr",
    "re.kr",
    "ac.cn",
    "com.cn",
    "edu.cn",
    "gov.cn",
    "net.cn",
    "org.cn",
    "com.hk",
    "edu.hk",
    "gov.hk",
    "net.hk",
    "org.hk",
    "com.tw",
    "edu.tw",
    "gov.tw",
    "net.tw",
    "org.tw",
    "com.sg",
    "edu.sg",
    "gov.sg",
    "net.sg",
    "org.sg",
    "com.my",
    "edu.my",
    "gov.my",
    "net.my",
    "org.my",
    "ac.in",
    "co.in",
    "edu.in",
    "firm.in",
    "gen.in",
    "gov.in",
    "ind.in",
    "net.in",
    "org.in",
    "res.in",
    "ac.za",
    "co.za",
    "gov.za",
    "net.za",
    "org.za",
    "web.za",
    "com.br",
    "edu.br",
    "gov.br",
    "net.br",
    "org.br",
    "com.mx",
    "edu.mx",
    "gob.mx",
    "net.mx",
    "org.mx",
    "com.ar",
    "edu.ar",
    "gob.ar",
    "net.ar",
    "org.ar",
    "com.tr",
    "edu.tr",
    "gen.tr",
    "gov.tr",
    "net.tr",
    "org.tr",
    "ac.il",
    "co.il",
    "gov.il",
    "net.il",
    "org.il",
    "ac.id",
    "co.id",
    "go.id",
    "net.id",
    "or.id",
    "web.id",
    "ac.th",
    "co.th",
    "go.th",
    "in.th",
    "or.th",
    "com.ua",
    "net.ua",
    "org.ua",
    "com.ru",
    "net.ru",
    "org.ru",
    "com.pl",
    "net.pl",
    "org.pl",
    "com.es",
    "nom.es",
    "org.es",
    "com.pt",
    "org.pt",
    "com.co",
    "net.co",
    "org.co",
    "com.pe",
    "com.ph",
    "com.pk",
    "com.vn",
    "com.eg",
    "com.sa",
    "com.ng",
    "co.ke",
    // Private: one subdomain per account.
    "appspot.com",
    "azurestaticapps.net",
    "azurewebsites.net",
    "blogspot.com",
    "cloudfront.net",
    "duckdns.org",
    "firebaseapp.com",
    "fly.dev",
    "github.io",
    "gitlab.io",
    "glitch.me",
    "herokuapp.com",
    "netlify.app",
    "ngrok-free.app",
    "ngrok.io",
    "onrender.com",
    "pages.dev",
    "repl.co",
    "trycloudflare.com",
    "vercel.app",
    "web.app",
    "workers.dev",
];

/// The domain of a wildcard host (`githubusercontent.com` for `*.githubusercontent.com`), or
/// `None` for an exact host.
pub fn wildcard_domain(host: &str) -> Option<&str> {
    host.strip_prefix(WILDCARD)
}

/// Checks a wildcard host as written in a grant, port left out: `*.` then a domain of two
/// labels or more, lower-case letters, digits and `-`, that is not a public suffix.
///
/// # Errors
/// A sentence naming the host and the rule it breaks.
pub fn check_wildcard_host(host: &str) -> Result<(), String> {
    let misplaced = || {
        format!(
            "{host:?}: the only wildcard is a whole first label, `*.`, as in *.example.com \
             (not `*` alone, nor `*` inside a name)"
        )
    };
    let domain = wildcard_domain(host).ok_or_else(misplaced)?;
    if domain.contains('*') {
        return Err(misplaced());
    }
    if domain.len() > 253 {
        return Err(format!("{host:?}: the domain is over 253 characters"));
    }
    let labels: Vec<&str> = domain.split('.').collect();
    if let Some(bad) = labels.iter().find(|l| !plain_label(l)) {
        return Err(format!(
            "{host:?}: {bad:?} is not a label: lower-case letters, digits and `-`, not at either \
             end, 63 characters at most"
        ));
    }
    if labels.len() < 2 {
        return Err(format!(
            "{host:?}: the domain after `*.` needs two labels or more (*.example.com)"
        ));
    }
    if labels
        .last()
        .is_some_and(|l| l.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(format!(
            "{host:?}: a wildcard names the hosts of a domain, not of an address"
        ));
    }
    if PUBLIC_SUFFIXES.contains(&domain) {
        return Err(format!(
            "{host:?}: {domain} is a public suffix, under which anyone can register a name: \
             name a domain under it (*.example.{domain})"
        ));
    }
    Ok(())
}

/// Checks a network entry that holds a `*`: `https://*.<domain>[:port]` or
/// `http://*.<domain>[:port]`. `None` when it holds none: an exact entry, which
/// [`super::permissions::check_network`] checks itself.
pub fn check_wildcard_entry(grant: &str) -> Option<Result<(), String>> {
    if !grant.contains('*') {
        return None;
    }
    let Some(rest) = grant
        .strip_prefix("https://")
        .or_else(|| grant.strip_prefix("http://"))
    else {
        return Some(Err(if grant.starts_with("tcp://") {
            format!(
                "permissions.network: {grant:?}: tcp:// takes no wildcard: wasi:sockets checks \
                 each address, which has no name to match"
            )
        } else {
            format!(
                "permissions.network: {grant:?}: a wildcard entry is https://*.<domain>[:port] \
                 or http://*.<domain>[:port]"
            )
        }));
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    };
    if let Some(port) = port
        && !port.parse::<u16>().is_ok_and(|n| n > 0)
    {
        return Some(Err(format!(
            "permissions.network: {grant:?}: {port:?} is not a port (a wildcard entry takes one)"
        )));
    }
    Some(check_wildcard_host(host).map_err(|e| format!("permissions.network: {e}")))
}

/// A DNS label as a grant writes it.
fn plain_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether the host `pattern` of a grant names `host`; both already lower case without a
/// trailing dot. An exact pattern names that host only. `*.<domain>` names every host one or
/// more labels under the domain, never the domain itself, never an address, and never a name
/// with an empty label or a character no host name has (a host comes from a request line, so
/// `evil.com/x.githubusercontent.com` must not end in the domain and pass).
pub fn host_matches(pattern: &str, host: &str) -> bool {
    let Some(domain) = wildcard_domain(pattern) else {
        return pattern == host;
    };
    let Some(sub) = host
        .strip_suffix(domain)
        .and_then(|rest| rest.strip_suffix('.'))
    else {
        return false;
    };
    !sub.is_empty()
        && sub.split('.').all(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        && host.parse::<IpAddr>().is_err()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wildcard_is_a_leading_label_over_a_domain_that_is_no_public_suffix() {
        for good in [
            "*.githubusercontent.com",
            "*.actions.githubusercontent.com",
            "*.blob.core.windows.net",
            "*.example.co.uk",
            "*.xn--bcher-kva.example",
        ] {
            assert_eq!(check_wildcard_host(good), Ok(()), "{good}");
        }
        let fault = |host: &str| check_wildcard_host(host).unwrap_err();
        for misplaced in ["*", "a*.example.com", "*.ex*ample.com", "*.*.example.com"] {
            assert!(
                fault(misplaced).contains("whole first label"),
                "{misplaced}"
            );
        }
        assert!(fault("*.").contains("not a label"));
        assert!(fault("example.com").contains("whole first label"));
        assert!(fault("*.com").contains("two labels"));
        assert!(fault("*.co.uk").contains("public suffix"));
        assert!(fault("*.github.io").contains("public suffix"));
        assert!(fault("*.0.1").contains("address"));
        assert!(fault("*.example..com").contains("not a label"));
        assert!(fault("*.-x.example.com").contains("not a label"));
        assert!(fault("*.Example.com").contains("not a label"));
        assert!(fault("*.exa_mple.com").contains("not a label"));
    }

    #[test]
    fn a_wildcard_matches_one_label_or_more_under_its_domain_and_never_the_domain() {
        let p = "*.githubusercontent.com";
        assert!(host_matches(p, "a.githubusercontent.com"));
        assert!(host_matches(p, "x.actions.githubusercontent.com"));
        assert!(host_matches(p, "pipelines_1.actions.githubusercontent.com"));
        assert!(!host_matches(p, "githubusercontent.com"), "the bare domain");
        assert!(!host_matches(p, "evilgithubusercontent.com"), "a sibling");
        assert!(
            !host_matches(p, "githubusercontent.com.evil.net"),
            "a suffix trick"
        );
        assert!(!host_matches(p, ".githubusercontent.com"));
        assert!(!host_matches(p, "a..githubusercontent.com"));
        assert!(!host_matches(p, "evil.com/x.githubusercontent.com"));
        assert!(!host_matches(p, "evil.com@x.githubusercontent.com"));
        // An exact pattern is the host itself, as before.
        assert!(host_matches("example.org", "example.org"));
        assert!(!host_matches("example.org", "a.example.org"));
    }
}
