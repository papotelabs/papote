//! The self-signed certificate of the phone listener ([`crate::phone`]): a P-256 key from
//! aws-lc-rs and a minimal X.509 v3 certificate written in DER (the repository has no
//! certificate crate), whose subject alternative names are the machine's LAN IPv4 addresses.
//! Also how those addresses are found and how a certificate's names and fingerprint are read.

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};

/// A certificate and its private key, both as PEM text. The key's text is never shown by
/// `Debug`.
pub struct CertPair {
    /// The certificate (PEM).
    pub cert_pem: String,
    /// The PKCS#8 private key (PEM).
    pub key_pem: String,
}

impl std::fmt::Debug for CertPair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CertPair([hidden])")
    }
}

/// The machine's IPv4 addresses on the networks a phone may be on: the source address the
/// system would use to reach a few private and public destinations (nothing is sent: a UDP
/// socket only looks a route up). Loopback, link-local and unspecified addresses are left out.
pub fn lan_ipv4s() -> Vec<Ipv4Addr> {
    let mut found: Vec<Ipv4Addr> = Vec::new();
    for target in ["192.168.0.1:9", "10.0.0.1:9", "172.16.0.1:9", "8.8.8.8:9"] {
        let Ok(socket) = UdpSocket::bind("0.0.0.0:0") else {
            continue;
        };
        if socket.connect(target).is_err() {
            continue;
        }
        if let Ok(SocketAddr::V4(local)) = socket.local_addr() {
            let ip = *local.ip();
            let usable = !(ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_link_local()
                || ip.is_multicast()
                || ip.is_broadcast());
            if usable && !found.contains(&ip) {
                found.push(ip);
            }
        }
    }
    found
}

fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let len = content.len();
    if len < 128 {
        out.push(len as u8);
    } else if len < 256 {
        out.extend([0x81, len as u8]);
    } else {
        out.extend([0x82, (len >> 8) as u8, len as u8]);
    }
    out.extend_from_slice(content);
    out
}

/// Reads one DER element: its tag, its content and what follows it.
fn read_tlv(bytes: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = bytes.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (len, rest) = match first {
        n if n < 0x80 => (usize::from(n), rest),
        0x81 => {
            let (&n, rest) = rest.split_first()?;
            (usize::from(n), rest)
        }
        0x82 => {
            let (len, rest) = rest.split_at_checked(2)?;
            ((usize::from(len[0]) << 8) | usize::from(len[1]), rest)
        }
        _ => return None,
    };
    let (content, rest) = rest.split_at_checked(len)?;
    Some((tag, content, rest))
}

fn pem(label: &str, der: &[u8]) -> String {
    let body = STANDARD.encode(der);
    let lines: Vec<&str> = body
        .as_bytes()
        .chunks(64)
        .filter_map(|c| std::str::from_utf8(c).ok())
        .collect();
    format!(
        "-----BEGIN {label}-----\n{}\n-----END {label}-----\n",
        lines.join("\n")
    )
}

/// Makes a key and a certificate valid for `ips` (each an IP subject alternative name),
/// from 2020 to the end of 2049. Fails when `ips` is empty or the system has no randomness.
pub fn generate(ips: &[Ipv4Addr]) -> Result<CertPair, String> {
    if ips.is_empty() {
        return Err("no address to make a certificate for".into());
    }
    let rng = SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng)
        .map_err(|_| "a certificate key could not be made".to_owned())?;
    let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref())
        .map_err(|_| "the certificate key is not usable".to_owned())?;
    let sig_alg = tlv(
        0x30,
        &tlv(0x06, &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02]),
    );
    let spki = {
        let alg = [
            tlv(0x06, &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01]),
            tlv(0x06, &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07]),
        ]
        .concat();
        let point = [&[0u8][..], pair.public_key().as_ref()].concat();
        tlv(0x30, &[tlv(0x30, &alg), tlv(0x03, &point)].concat())
    };
    let name = {
        let cn = [tlv(0x06, &[0x55, 0x04, 0x03]), tlv(0x0c, b"papote-phone")].concat();
        tlv(0x30, &tlv(0x31, &tlv(0x30, &cn)))
    };
    let validity = tlv(
        0x30,
        &[tlv(0x17, b"200101000000Z"), tlv(0x17, b"491231000000Z")].concat(),
    );
    // A positive serial of 8 random bytes (the first one below 0x80, never 0).
    let mut serial = [0u8; 8];
    getrandom::fill(&mut serial).map_err(|_| "the system has no randomness".to_owned())?;
    serial[0] = (serial[0] & 0x7f).max(1);
    // subjectAltName: one iPAddress per address.
    let names: Vec<u8> = ips.iter().flat_map(|ip| tlv(0x87, &ip.octets())).collect();
    let ext = tlv(
        0x30,
        &[
            tlv(0x06, &[0x55, 0x1d, 0x11]),
            tlv(0x04, &tlv(0x30, &names)),
        ]
        .concat(),
    );
    let tbs = tlv(
        0x30,
        &[
            tlv(0xa0, &tlv(0x02, &[2])),
            tlv(0x02, &serial),
            sig_alg.clone(),
            name.clone(),
            validity,
            name,
            spki,
            tlv(0xa3, &tlv(0x30, &ext)),
        ]
        .concat(),
    );
    let signature = pair
        .sign(&rng, &tbs)
        .map_err(|_| "the certificate could not be signed".to_owned())?;
    let cert = tlv(
        0x30,
        &[
            tbs,
            sig_alg,
            tlv(0x03, &[&[0u8][..], signature.as_ref()].concat()),
        ]
        .concat(),
    );
    Ok(CertPair {
        cert_pem: pem("CERTIFICATE", &cert),
        key_pem: pem("PRIVATE KEY", pkcs8.as_ref()),
    })
}

/// The IPv4 subject alternative names of a certificate (DER), in the order written; empty when
/// it has none or is not read as made by [`generate`].
pub fn san_ips(der: &[u8]) -> Vec<Ipv4Addr> {
    // The extension's OID (2.5.29.17), then its OCTET STRING holding a SEQUENCE of names.
    const OID: [u8; 5] = [0x06, 0x03, 0x55, 0x1d, 0x11];
    let Some(at) = der.windows(OID.len()).position(|w| w == OID) else {
        return Vec::new();
    };
    let parsed = read_tlv(&der[at + OID.len()..])
        .filter(|(tag, _, _)| *tag == 0x04)
        .and_then(|(_, octets, _)| read_tlv(octets))
        .filter(|(tag, _, _)| *tag == 0x30);
    let mut rest = parsed.map_or(&[][..], |(_, names, _)| names);
    let mut ips = Vec::new();
    while let Some((tag, content, after)) = read_tlv(rest) {
        if let (0x87, [a, b, c, d]) = (tag, content) {
            ips.push(Ipv4Addr::new(*a, *b, *c, *d));
        }
        rest = after;
    }
    ips
}

/// The SHA-256 of a certificate (DER), as uppercase hex pairs separated by colons: how a browser
/// shows a certificate's fingerprint.
pub fn fingerprint(der: &[u8]) -> String {
    let sum = digest(&SHA256, der);
    let pairs: Vec<String> = sum.as_ref().iter().map(|b| format!("{b:02X}")).collect();
    pairs.join(":")
}

#[cfg(test)]
#[path = "cert_tests.rs"]
mod tests;
