//! Which push endpoints the server sends to. The endpoint comes from the browser, so from the
//! client: it is checked at `push.subscribe` and again before every send, and the connection
//! goes only to an address judged ([`papote_oauth::pinned`]: public, never private, loopback,
//! link-local, unique-local, shared (CGNAT), multicast or an IPv4 address carried in IPv6).
//!
//! An endpoint must be `https` on its default port, with no user, password or fragment, at most
//! [`MAX_ENDPOINT`] bytes, its host a name (never an address) of a push service Papote knows:
//! `fcm.googleapis.com`, a name under `push.services.mozilla.com`, `push.apple.com` or
//! `notify.windows.com`, matched on a label boundary (`evilpush.apple.com` is not one).
//!
//! [`PushPolicy::with_local_service`] also lets through `http` to one loopback address: the
//! tests' fake push service. It is set by the code that builds the server (a port of
//! [`crate::Stores`]), never by a flag or an environment variable.

use std::net::IpAddr;
use url::{Host, Url};

/// Longest endpoint taken, in bytes.
pub const MAX_ENDPOINT: usize = 2048;

/// The push services Papote sends to: an exact name, or every name under a domain.
const KNOWN: [Known; 4] = [
    Known::Exact("fcm.googleapis.com"),
    Known::Under("push.services.mozilla.com"),
    Known::Under("push.apple.com"),
    Known::Under("notify.windows.com"),
];

#[derive(Debug, Clone, Copy)]
enum Known {
    Exact(&'static str),
    Under(&'static str),
}

impl Known {
    fn takes(self, host: &str) -> bool {
        match self {
            Self::Exact(name) => host == name,
            Self::Under(domain) => host
                .strip_suffix(domain)
                .and_then(|rest| rest.strip_suffix('.'))
                .is_some_and(|label| !label.is_empty() && !label.ends_with('.')),
        }
    }
}

/// Why an endpoint is refused. Its words name the host at most, never the endpoint.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EndpointRefusal {
    /// Not an endpoint Papote sends to, for the reason given.
    #[error("the push endpoint is refused: {0}")]
    Malformed(&'static str),
    /// A push service Papote does not know.
    #[error("this browser's push service ({host}) is not one Papote knows")]
    UnknownService {
        /// Its host.
        host: String,
    },
}

/// The endpoints a server sends to, and the address its dial may reach beyond public ones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PushPolicy {
    local: Option<IpAddr>,
}

impl PushPolicy {
    /// The known push services over https, public addresses only.
    pub fn public() -> Self {
        Self::default()
    }

    /// Also `http://<local>:<port>`, a fake push service of a test on this machine, and its
    /// address for the dial.
    pub fn with_local_service(local: IpAddr) -> Self {
        Self { local: Some(local) }
    }

    /// The address the dial may reach beyond public ones: the local service's, if any.
    pub fn confirmed(&self) -> Option<IpAddr> {
        self.local
    }

    /// The endpoint as a URL when the server may send to it.
    pub fn check(&self, endpoint: &str) -> Result<Url, EndpointRefusal> {
        use EndpointRefusal::Malformed;
        if endpoint.len() > MAX_ENDPOINT {
            return Err(Malformed("it is too long"));
        }
        let url = Url::parse(endpoint).map_err(|_| Malformed("it is not an address"))?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err(Malformed("it holds a user name or a password"));
        }
        if url.fragment().is_some() {
            return Err(Malformed("it holds a fragment"));
        }
        let literal = match url.host() {
            Some(Host::Domain(_)) => None,
            Some(Host::Ipv4(v4)) => Some(IpAddr::V4(v4)),
            Some(Host::Ipv6(v6)) => Some(IpAddr::V6(v6)),
            None => return Err(Malformed("it has no host")),
        };
        if let Some(address) = literal {
            return match self.local {
                Some(local) if local == address && url.scheme() == "http" => Ok(url),
                _ => Err(Malformed(
                    "its host is an address, not a push service's name",
                )),
            };
        }
        if url.scheme() != "https" {
            return Err(Malformed("it is not https"));
        }
        if url.port().is_some() {
            return Err(Malformed("it names a port"));
        }
        let host = url.host_str().unwrap_or_default();
        if KNOWN.iter().any(|k| k.takes(host)) {
            Ok(url)
        } else {
            Err(EndpointRefusal::UnknownService {
                host: host.to_owned(),
            })
        }
    }
}

/// The host of an endpoint, for a log line: never its path, which identifies the browser.
pub fn host_of(url: &Url) -> String {
    match url.port() {
        Some(port) => format!("{}:{port}", url.host_str().unwrap_or_default()),
        None => url.host_str().unwrap_or_default().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(endpoint: &str) -> EndpointRefusal {
        PushPolicy::public().check(endpoint).unwrap_err()
    }

    #[test]
    fn the_known_push_services_pass() {
        for ok in [
            "https://fcm.googleapis.com/fcm/send/abc:def",
            "https://updates.push.services.mozilla.com/wpush/v2/gAAA",
            "https://other.push.services.mozilla.com/wpush/v1/x",
            "https://web.push.apple.com/QOm9",
            "https://wns2-par02p.notify.windows.com/w/?token=BQYAAA",
            "https://FCM.googleapis.com:443/fcm/send/x",
        ] {
            assert!(PushPolicy::public().check(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn look_alikes_and_unknown_services_are_refused_naming_only_the_host() {
        for (bad, host) in [
            ("https://evilpush.apple.com/x", "evilpush.apple.com"),
            ("https://push.apple.com/x", "push.apple.com"),
            (
                "https://push.apple.com.evil.test/x",
                "push.apple.com.evil.test",
            ),
            (
                "https://fcm.googleapis.com.evil.test/x",
                "fcm.googleapis.com.evil.test",
            ),
            ("https://x.fcm.googleapis.com/x", "x.fcm.googleapis.com"),
            (
                "https://notify.windows.com.evil/x",
                "notify.windows.com.evil",
            ),
            ("https://example.com/push/secret-path", "example.com"),
        ] {
            let refusal = refused(bad);
            assert_eq!(
                refusal,
                EndpointRefusal::UnknownService { host: host.into() },
                "{bad}"
            );
            assert!(!refusal.to_string().contains("/x"));
            assert!(!refusal.to_string().contains("secret-path"));
        }
    }

    #[test]
    fn scheme_port_user_fragment_length_and_addresses_are_refused() {
        for bad in [
            "http://fcm.googleapis.com/fcm/send/x",
            "ftp://fcm.googleapis.com/x",
            "https://fcm.googleapis.com:8443/x",
            "https://user:pw@fcm.googleapis.com/x",
            "https://user@fcm.googleapis.com/x",
            "https://fcm.googleapis.com/x#frag",
            "https://fcm.googleapis.com./x",
            "https://127.0.0.1/x",
            "https://10.0.0.1/x",
            "https://[::1]/x",
            "https://[::ffff:127.0.0.1]/x",
            "https://100.64.0.1/x",
            "https://169.254.169.254/x",
            "not an address",
            "data:text/plain,hi",
        ] {
            assert!(PushPolicy::public().check(bad).is_err(), "{bad}");
        }
        let long = format!("https://fcm.googleapis.com/{}", "a".repeat(MAX_ENDPOINT));
        assert!(matches!(refused(&long), EndpointRefusal::Malformed(_)));
    }

    #[test]
    fn a_local_service_is_let_through_only_by_the_policy_that_names_it() {
        let local = IpAddr::from([127, 0, 0, 1]);
        let policy = PushPolicy::with_local_service(local);
        assert!(policy.check("http://127.0.0.1:4100/push/1").is_ok());
        assert!(policy.check("http://127.0.0.2:4100/push/1").is_err());
        assert!(
            PushPolicy::public()
                .check("http://127.0.0.1:4100/push/1")
                .is_err()
        );
        assert_eq!(policy.confirmed(), Some(local));
        assert_eq!(PushPolicy::public().confirmed(), None);
        let url = policy.check("http://127.0.0.1:4100/push/1").unwrap();
        assert_eq!(host_of(&url), "127.0.0.1:4100");
    }
}
