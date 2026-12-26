use super::*;

#[test]
fn random_hex_is_twice_as_long_as_its_bytes_and_differs_each_time() {
    let a = random_hex(8).unwrap();
    assert_eq!(a.len(), 16);
    assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_ne!(a, random_hex(8).unwrap());
    assert_eq!(random_hex(0).as_deref(), Some(""));
}
