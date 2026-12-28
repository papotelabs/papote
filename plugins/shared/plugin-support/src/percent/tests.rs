//! Decoding what a route's segment holds.

use super::*;

#[test]
fn escapes_become_their_bytes() {
    assert_eq!(percent_decoded("auth/Sign%20in"), "auth/Sign in");
    assert_eq!(percent_decoded("caf%C3%A9%2f%2F"), "café//");
}

#[test]
fn a_percent_without_two_hex_digits_is_kept() {
    assert_eq!(percent_decoded("100%"), "100%");
    assert_eq!(percent_decoded("5%x1 and %4"), "5%x1 and %4");
}

#[test]
fn bytes_that_are_not_utf8_once_decoded_leave_the_text_as_it_was() {
    assert_eq!(percent_decoded("a%FFb"), "a%FFb");
}
