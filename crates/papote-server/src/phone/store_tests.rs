// Test helpers panic on a broken setup: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;

fn ip(last: u8) -> Ipv4Addr {
    Ipv4Addr::new(192, 168, 1, last)
}

#[test]
fn the_access_key_is_strong_made_once_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let files = PhoneFiles::new(dir.path());
    let first = files.access_key().unwrap();
    assert_eq!(first.expose().len(), 64);
    assert!(!first.is_plainly_not_random());
    let again = PhoneFiles::new(dir.path()).access_key().unwrap();
    assert!(first == again, "the key is the same at the next read");
    let other = tempfile::tempdir().unwrap();
    let elsewhere = PhoneFiles::new(other.path()).access_key().unwrap();
    assert!(first != elsewhere, "another folder gets another key");
}

#[test]
fn a_damaged_or_weak_key_file_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let files = PhoneFiles::new(dir.path());
    let file = dir.path().join("phone-access-key");
    std::fs::write(&file, "not a key").unwrap();
    assert_eq!(files.access_key().unwrap().expose().len(), 64);
    std::fs::write(&file, "0".repeat(64)).unwrap();
    assert!(!files.access_key().unwrap().is_plainly_not_random());
}

#[cfg(unix)]
#[test]
fn the_key_files_are_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let files = PhoneFiles::new(dir.path());
    files.access_key().unwrap();
    files.tls(&[ip(5)]).unwrap();
    for name in ["phone-access-key", "phone-key.pem"] {
        let mode = std::fs::metadata(dir.path().join(name))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "{name} is readable by others");
    }
}

#[test]
fn the_certificate_is_kept_until_the_addresses_change() {
    let dir = tempfile::tempdir().unwrap();
    let files = PhoneFiles::new(dir.path());
    let first = files.tls(&[ip(5), ip(6)]).unwrap();
    let same = files.tls(&[ip(6), ip(5)]).unwrap();
    assert_eq!(first.fingerprint, same.fingerprint, "same addresses: kept");
    let changed = files.tls(&[ip(5), ip(7)]).unwrap();
    assert_ne!(first.fingerprint, changed.fingerprint, "new addresses: new");
    let der = CertificateDer::from_pem_file(&changed.files.cert).unwrap();
    assert_eq!(cert::san_ips(der.as_ref()), vec![ip(5), ip(7)]);
}

#[test]
fn a_certificate_whose_key_does_not_fit_is_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let files = PhoneFiles::new(dir.path());
    let first = files.tls(&[ip(5)]).unwrap();
    let stranger = cert::generate(&[ip(5)]).unwrap();
    std::fs::write(&first.files.key, stranger.key_pem).unwrap();
    let next = files.tls(&[ip(5)]).unwrap();
    assert_ne!(first.fingerprint, next.fingerprint);
    assert!(crate::tls::acceptor(&next.files).is_ok());
}

#[test]
fn the_port_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let files = PhoneFiles::new(dir.path());
    assert_eq!(files.port(), None);
    files.save_port(43210).unwrap();
    assert_eq!(PhoneFiles::new(dir.path()).port(), Some(43210));
    std::fs::write(dir.path().join("phone.json"), "{ broken").unwrap();
    assert_eq!(files.port(), None);
}
