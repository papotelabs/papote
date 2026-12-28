//! What `--trusted-proxy` names: one address or a range (`10.0.0.0/8`, `172.30.0.2/32`,
//! `fd00::/8`), matched by a prefix of the address's bits.

use std::net::IpAddr;
use std::str::FromStr;

/// A peer address that may be a trusted proxy.
pub trait Trusts {
    /// Whether `ip` is covered.
    fn covers(&self, ip: IpAddr) -> bool;
}

/// A bare address is an exact one (an IPv4-mapped IPv6 address is the IPv4 one), never its
/// prefix: a neighbour in a proxy's /64 is no proxy.
impl Trusts for IpAddr {
    fn covers(&self, ip: IpAddr) -> bool {
        self.to_canonical() == ip.to_canonical()
    }
}

/// An address and how many of its leading bits must match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProxyRange {
    net: IpAddr,
    prefix: u32,
}

impl ProxyRange {
    /// Just `ip`.
    pub fn exact(ip: IpAddr) -> Self {
        let net = ip.to_canonical();
        let prefix = bits(net).1;
        Self { net, prefix }
    }
}

impl From<IpAddr> for ProxyRange {
    fn from(ip: IpAddr) -> Self {
        Self::exact(ip)
    }
}

/// The address as a number, and how many bits it has.
fn bits(ip: IpAddr) -> (u128, u32) {
    match ip {
        IpAddr::V4(v4) => (u128::from(u32::from(v4)), 32),
        IpAddr::V6(v6) => (u128::from(v6), 128),
    }
}

impl Trusts for ProxyRange {
    fn covers(&self, ip: IpAddr) -> bool {
        let (net, width) = bits(self.net);
        let (other, other_width) = bits(ip.to_canonical());
        if width != other_width {
            return false;
        }
        // The host bits are the ones that may differ; a /0 leaves all of them (a shift of the
        // whole width, which `checked_shr` refuses for a u128).
        let host = width - self.prefix;
        (net ^ other).checked_shr(host).unwrap_or(0) == 0
    }
}

impl FromStr for ProxyRange {
    type Err = String;

    /// `ip` or `ip/prefix`; the error names the text.
    fn from_str(text: &str) -> Result<Self, String> {
        let bad = || {
            format!(
                "--trusted-proxy takes an IP address or a range such as 10.0.0.0/8, not {text:?}"
            )
        };
        let (addr, len) = match text.split_once('/') {
            Some((addr, len)) => (addr, Some(len)),
            None => (text, None),
        };
        let ip: IpAddr = addr.parse().map_err(|_| bad())?;
        let Some(len) = len else {
            return Ok(Self::exact(ip));
        };
        if len.is_empty() || !len.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad());
        }
        let len: u32 = len.parse().map_err(|_| bad())?;
        // A mapped IPv4 address with a prefix that reaches into its IPv4 part is that IPv4 range.
        let (ip, len) = match ip {
            IpAddr::V6(v6) if len >= 96 && v6.to_ipv4_mapped().is_some() => {
                (ip.to_canonical(), len - 96)
            }
            other => (other, len),
        };
        // A /0 would trust every peer there is: no proxy is that.
        if len == 0 || len > bits(ip).1 {
            return Err(bad());
        }
        // Host bits set in the address are ignored: `10.1.2.3/8` is `10.0.0.0/8`.
        let (value, width) = bits(ip);
        let host = width - len;
        let masked = value
            .checked_shr(host)
            .unwrap_or(0)
            .checked_shl(host)
            .unwrap_or(0);
        let net = match ip {
            IpAddr::V4(_) => IpAddr::from(u32::try_from(masked).unwrap_or(0).to_be_bytes()),
            IpAddr::V6(_) => IpAddr::from(masked.to_be_bytes()),
        };
        Ok(Self { net, prefix: len })
    }
}
