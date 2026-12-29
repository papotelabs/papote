//! The credentials taken out of URLs, and the cost of doing it on hostile text.

use std::time::Instant;

use super::*;

#[test]
fn credentials_are_taken_out_of_urls() {
    assert_eq!(redact("fatal: https://ada:tok3n@github.com/o/r.git not found"), "fatal: https://github.com/o/r.git not found");
    assert_eq!(redact("https://x-access-token@host/r"), "https://host/r");
    assert_eq!(redact("no url here"), "no url here");
    assert_eq!(redact("ssh://git@host:22/r and https://a@b/c"), "ssh://host:22/r and https://b/c");
}

#[test]
fn redact_is_linear_on_hostile_text() {
    let started = Instant::now();
    let text = "://@".repeat(200_000);
    assert!(redact(&text).len() <= text.len());
    assert!(redact(&"://a:b@".repeat(100_000)).len() < 700_000);
    assert!(started.elapsed().as_secs() < 5, "took {:?}", started.elapsed());
    assert_eq!(redact("fatal: https://user:pass@host/x failed"), "fatal: https://host/x failed");
    assert_eq!(redact("fatal: https://user:pass@host/x"), "fatal: https://host/x");
}
