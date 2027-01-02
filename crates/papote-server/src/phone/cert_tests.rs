// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;

fn der_of(pem: &str) -> Vec<u8> {
    CertificateDer::from_pem_slice(pem.as_bytes())
        .unwrap()
        .as_ref()
        .to_vec()
}

#[test]
fn the_certificate_names_every_address_it_was_made_for() {
    let ips = [Ipv4Addr::new(192, 168, 1, 20), Ipv4Addr::new(10, 0, 0, 7)];
    let made = generate(&ips).unwrap();
    assert_eq!(san_ips(&der_of(&made.cert_pem)), ips);
    // A list long enough for a two-byte length is read back whole too.
    let many: Vec<Ipv4Addr> = (1..=40).map(|n| Ipv4Addr::new(10, 1, 0, n)).collect();
    let made = generate(&many).unwrap();
    assert_eq!(san_ips(&der_of(&made.cert_pem)), many);
}

#[test]
fn no_address_makes_no_certificate() {
    assert!(generate(&[]).is_err());
    assert!(san_ips(b"not a certificate").is_empty());
}

#[test]
fn the_pair_is_usable_for_tls_and_each_one_is_new() {
    let a = generate(&[Ipv4Addr::new(192, 168, 1, 20)]).unwrap();
    let b = generate(&[Ipv4Addr::new(192, 168, 1, 20)]).unwrap();
    assert_ne!(a.cert_pem, b.cert_pem);
    let dir = tempfile::tempdir().unwrap();
    let files = crate::network::TlsFiles {
        cert: dir.path().join("c.pem"),
        key: dir.path().join("k.pem"),
    };
    std::fs::write(&files.cert, &a.cert_pem).unwrap();
    std::fs::write(&files.key, &a.key_pem).unwrap();
    assert!(crate::tls::acceptor(&files).is_ok());
    // The key of the other certificate does not fit this one.
    std::fs::write(&files.key, &b.key_pem).unwrap();
    assert!(crate::tls::acceptor(&files).is_err());
    assert!(!format!("{a:?}").contains("PRIVATE"));
}

#[test]
fn the_fingerprint_is_the_sha256_of_the_certificate_in_pairs() {
    let text = fingerprint(b"abc");
    assert_eq!(text.split(':').count(), 32);
    assert!(text.starts_with("BA:78:16:BF"), "SHA-256 of abc: {text}");
}

#[test]
fn the_lan_addresses_are_never_loopback() {
    assert!(lan_ipv4s().iter().all(|ip| !ip.is_loopback()));
}
