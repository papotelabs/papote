//! Where the server listens and what it serves on that port: the flags `--listen`,
//! `--tls-cert`, `--tls-key`, `--behind-tls-proxy`, `--public-origin`, `--trusted-proxy` and
//! `--shell-dir`, checked together (an unsafe mix is refused at start with what to do).

use crate::proxy_range::ProxyRange;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;

/// The origin the browser shell is served from (`https://host[:port]`), normalised: lowercase,
/// the scheme's default port left out, as a browser writes `Origin` and `Host`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicOrigin {
    https: bool,
    host: String,
    port: Option<u16>,
}

impl PublicOrigin {
    /// Reads `https://host[:port]` (`http://` too, which [`RawNetwork::finish`] allows only on
    /// a loopback listen). A path, query, user name or non-ASCII host is refused.
    pub fn parse(text: &str) -> Result<Self, String> {
        let shown = "--public-origin must be https://host[:port] (no path, query or user name)";
        let t = text.trim();
        let (https, rest) = match (t.strip_prefix("https://"), t.strip_prefix("http://")) {
            (Some(r), _) => (true, r),
            (None, Some(r)) => (false, r),
            _ => return Err(format!("{shown}; got a value without https://")),
        };
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        if rest.is_empty() || rest.contains(['/', '?', '#', '@', '\\', ' ']) {
            return Err(shown.into());
        }
        let (host, port) = split_authority(rest).ok_or_else(|| shown.to_owned())?;
        let default = if https { 443 } else { 80 };
        Ok(Self {
            https,
            host,
            port: port.filter(|p| *p != default),
        })
    }

    /// `https://host[:port]`: the exact `Origin` the browser sends.
    pub fn origin(&self) -> String {
        format!(
            "{}://{}",
            if self.https { "https" } else { "http" },
            self.authority()
        )
    }

    /// `host[:port]`: the exact `Host` the browser sends.
    pub fn authority(&self) -> String {
        match self.port {
            Some(p) => format!("{}:{p}", self.host),
            None => self.host.clone(),
        }
    }

    /// `wss://host[:port]` (`ws://` for an `http://` origin): where the shell connects.
    pub fn socket_origin(&self) -> String {
        format!(
            "{}://{}",
            if self.https { "wss" } else { "ws" },
            self.authority()
        )
    }

    /// The host alone, lowercase (an IPv6 address in brackets).
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Whether the origin is `https://`.
    pub fn is_https(&self) -> bool {
        self.https
    }
}

/// `host[:port]` with the host lowercased: a domain, an IPv4 or a bracketed IPv6.
fn split_authority(text: &str) -> Option<(String, Option<u16>)> {
    let (host, port_text) = if let Some(inner) = text.strip_prefix('[') {
        let (addr, after) = inner.split_once(']')?;
        let addr: Ipv6Addr = addr.parse().ok()?;
        let port = match after {
            "" => None,
            other => Some(other.strip_prefix(':')?),
        };
        (format!("[{addr}]"), port)
    } else {
        let (host, port) = match text.split_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (text, None),
        };
        (check_host(host)?, port)
    };
    let port = match port_text {
        None => None,
        Some(p) if p.bytes().all(|b| b.is_ascii_digit()) => {
            Some(p.parse::<u16>().ok().filter(|p| *p != 0)?)
        }
        Some(_) => return None,
    };
    Some((host, port))
}

/// The normalised host: a lowercase name (labels of 1 to 63 letters, digits or inner hyphens,
/// at most 253 bytes in all, a last label that is not a number) or a dotted-quad IPv4. Mirrors
/// `check_host` of the desktop app (`papote-app`'s `remote_address.rs`), which has no crate in
/// common with this one: keep the two alike.
fn check_host(host: &str) -> Option<String> {
    if host.is_empty() || host.len() > 253 {
        return None;
    }
    if host.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return check_ipv4(host);
    }
    let host = host.to_ascii_lowercase();
    let label_ok = |l: &str| {
        (1..=63).contains(&l.len())
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    // A last label of digits only would be read as a number (`1.2.3.4`, `0x7f.1`), not a name.
    let numeric_tld = host
        .rsplit('.')
        .next()
        .is_some_and(|l| l.bytes().all(|b| b.is_ascii_digit()) || l.starts_with("0x"));
    (host.split('.').all(label_ok) && !numeric_tld).then_some(host)
}

/// Four plain decimal parts (no leading zero: some parsers read it as octal), not `0.0.0.0`.
fn check_ipv4(host: &str) -> Option<String> {
    let parts: Vec<&str> = host.split('.').collect();
    let plain = |p: &&str| (1..=3).contains(&p.len()) && (*p == "0" || !p.starts_with('0'));
    if parts.len() != 4 || !parts.iter().all(plain) {
        return None;
    }
    let ip: Ipv4Addr = host.parse().ok()?;
    (!ip.is_unspecified()).then(|| ip.to_string())
}

/// The certificate chain and private key files of `--tls-cert` and `--tls-key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsFiles {
    /// PEM certificate chain.
    pub cert: PathBuf,
    /// PEM private key.
    pub key: PathBuf,
}

/// The listening setup, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// Where to bind.
    pub listen: SocketAddr,
    /// Serve TLS with these files.
    pub tls: Option<TlsFiles>,
    /// A TLS proxy in front terminates TLS: the listener speaks plain HTTP.
    pub behind_tls_proxy: bool,
    /// The origin the shell is served from.
    pub public_origin: Option<PublicOrigin>,
    /// Peers whose `X-Forwarded-For` is read: addresses and ranges.
    pub trusted_proxies: Vec<ProxyRange>,
    /// The built shell served over HTTP.
    pub shell_dir: Option<PathBuf>,
}

impl Network {
    /// The local sidecar: `127.0.0.1:port`, plain, nothing served over HTTP.
    pub fn local(port: u16) -> Self {
        Self {
            listen: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
            tls: None,
            behind_tls_proxy: false,
            public_origin: None,
            trusted_proxies: Vec::new(),
            shell_dir: None,
        }
    }

    /// Listening beyond this machine ("remote mode").
    pub fn is_remote(&self) -> bool {
        !self.listen.ip().is_loopback()
    }

    /// Whether any remote-backend option is in use: a listen address beyond loopback, TLS, a TLS
    /// proxy, a public origin, a trusted proxy or the shell's folder. What the experimental
    /// `remoteBackend` flag gates ([`crate::experimental::check_remote_backend`]); the local
    /// sidecar (`127.0.0.1`, none of these) is never it.
    pub fn uses_remote_options(&self) -> bool {
        self.is_remote()
            || self.tls.is_some()
            || self.behind_tls_proxy
            || self.public_origin.is_some()
            || !self.trusted_proxies.is_empty()
            || self.shell_dir.is_some()
    }

    /// Whether only the trusted proxies may connect: a TLS proxy terminates TLS and the port
    /// speaks clear text beyond this machine, so a key sent by anyone else would travel in the
    /// clear.
    pub fn proxy_peers_only(&self) -> bool {
        self.behind_tls_proxy && self.is_remote()
    }

    /// Whether answers carry `Strict-Transport-Security`: TLS here or in front.
    pub fn hsts(&self) -> bool {
        self.tls.is_some() || self.behind_tls_proxy
    }

    /// A short description for the boot log: the mode, never a path to a key's content.
    pub fn describe(&self) -> &'static str {
        match (&self.tls, self.behind_tls_proxy) {
            (Some(_), _) => "TLS",
            (None, true) => "plain HTTP behind a TLS proxy",
            (None, false) => "plain, loopback only",
        }
    }
}

/// The flags as typed, before the checks.
#[derive(Debug, Clone, Default)]
pub struct RawNetwork {
    /// `--listen`.
    pub listen: Option<String>,
    /// `--tls-cert`.
    pub tls_cert: Option<PathBuf>,
    /// `--tls-key`.
    pub tls_key: Option<PathBuf>,
    /// `--behind-tls-proxy`.
    pub behind_tls_proxy: bool,
    /// `--public-origin`.
    pub public_origin: Option<String>,
    /// Each `--trusted-proxy`.
    pub trusted_proxies: Vec<String>,
    /// `--shell-dir`.
    pub shell_dir: Option<PathBuf>,
}

impl RawNetwork {
    /// Whether any flag of this group was given.
    pub fn is_empty(&self) -> bool {
        self.listen.is_none()
            && self.tls_cert.is_none()
            && self.tls_key.is_none()
            && !self.behind_tls_proxy
            && self.public_origin.is_none()
            && self.trusted_proxies.is_empty()
            && self.shell_dir.is_none()
    }

    /// Checks the flags together. `port` is `--port` when given: it and `--listen` are two ways
    /// to say one thing, so both is an error.
    pub fn finish(self, port: Option<u16>) -> Result<Network, String> {
        let listen = match (self.listen.as_deref(), port) {
            (Some(_), Some(_)) => {
                return Err("give --listen <ip>:<port> or --port <n>, not both".into());
            }
            (Some(text), None) => text.parse::<SocketAddr>().map_err(|_| {
                format!(
                    "--listen takes <ip>:<port> (such as 0.0.0.0:7420 or [::]:7420), not {text:?}"
                )
            })?,
            (None, port) => Network::local(port.unwrap_or(0)).listen,
        };
        let loopback = listen.ip().is_loopback();
        let tls = match (self.tls_cert, self.tls_key) {
            (Some(cert), Some(key)) => Some(TlsFiles { cert, key }),
            (None, None) => None,
            (Some(_), None) => return Err("--tls-cert needs --tls-key too".into()),
            (None, Some(_)) => return Err("--tls-key needs --tls-cert too".into()),
        };
        if tls.is_some() && self.behind_tls_proxy {
            return Err(
                "--behind-tls-proxy says a proxy terminates TLS: drop it, or drop --tls-cert and --tls-key"
                    .into(),
            );
        }
        if !loopback && tls.is_none() && !self.behind_tls_proxy {
            return Err(format!(
                "refusing to listen on {listen} without TLS: give --tls-cert and --tls-key, or \
                 --behind-tls-proxy when a TLS proxy in front terminates it, or listen on 127.0.0.1"
            ));
        }
        let public_origin = self
            .public_origin
            .as_deref()
            .map(PublicOrigin::parse)
            .transpose()?;
        // On loopback too once TLS is served here or in front: such a server is reached from
        // beyond this machine, and its checks (the one Host and Origin, a key that is not weak,
        // the seats of an address) hang on the public origin.
        if (!loopback || tls.is_some() || self.behind_tls_proxy) && public_origin.is_none() {
            return Err(
                "--public-origin https://<host>[:<port>] is required when listening beyond \
                 127.0.0.1, with --tls-cert or with --behind-tls-proxy: it is the address people \
                 open, and the only Host and Origin accepted"
                    .into(),
            );
        }
        if public_origin.as_ref().is_some_and(|o| !o.is_https()) && !loopback {
            return Err(
                "an http:// --public-origin is accepted only with a loopback --listen: use https://".into(),
            );
        }
        let trusted_proxies = self
            .trusted_proxies
            .iter()
            .map(|t| t.parse::<ProxyRange>())
            .collect::<Result<Vec<_>, _>>()?;
        // On loopback too: every client then comes from the proxy's address, and without it
        // they would all share the seats and the failed sign-ins of one address.
        if self.behind_tls_proxy && trusted_proxies.is_empty() {
            return Err(format!(
                "--behind-tls-proxy on {listen} needs --trusted-proxy <ip or range> (such as \
                 172.30.0.2 or 10.0.0.0/8; 127.0.0.1 for a proxy on this machine): without its \
                 address every client would count as the proxy and share one allowance, and \
                 beyond this machine the port speaks clear text, so only the proxy may reach it"
            ));
        }
        if let Some(dir) = self.shell_dir.as_ref().filter(|d| !d.is_dir()) {
            return Err(format!(
                "--shell-dir {} is not a folder: give the built shell (shell/dist)",
                dir.display()
            ));
        }
        Ok(Network {
            listen,
            tls,
            behind_tls_proxy: self.behind_tls_proxy,
            public_origin,
            trusted_proxies,
            shell_dir: self.shell_dir,
        })
    }
}

#[cfg(test)]
#[path = "network_tests.rs"]
mod tests;
