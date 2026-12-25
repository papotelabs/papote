use super::*;

#[test]
fn the_write_of_a_static_answer_grows_with_its_size_to_a_cap() {
    let secs = |len: u64| write_limit(len).as_secs();
    assert_eq!(secs(0), 30);
    assert_eq!(secs(16 * 1024 - 1), 30);
    assert_eq!(secs(16 * 1024), 31);
    // A 2 MB shell bundle on a 1 Mbit/s link takes about 16 s: well inside.
    assert!(secs(2 * 1024 * 1024) >= 30 + 128);
    assert!(write_limit(2 * 1024 * 1024) > PRE_AUTH_DEADLINE);
    // The longest file served (64 MiB) is capped at five minutes, and so is anything above.
    assert_eq!(secs(64 * 1024 * 1024), 300);
    assert_eq!(secs(u64::MAX), 300);
}

#[test]
fn the_policy_takes_no_script_image_or_video_from_another_site() {
    let csp = content_security_policy("wss://papote.example.com");
    let directive = |name: &str| {
        csp.split(';')
            .map(str::trim)
            .find_map(|d| d.strip_prefix(name))
            .map(|v| v.trim().to_owned())
    };
    assert_eq!(directive("script-src").as_deref(), Some("'self'"));
    assert_eq!(directive("img-src").as_deref(), Some("'self' data: blob:"));
    assert_eq!(directive("media-src").as_deref(), Some("'self' data:"));
    assert_eq!(directive("worker-src").as_deref(), Some("'self' blob:"));
    assert!(!csp.contains("https:") && !csp.contains("http:"));
    assert!(directive("connect-src").is_some_and(|c| c.contains("wss://papote.example.com")));
}

#[test]
fn the_head_and_the_handshake_have_shorter_limits_than_the_whole() {
    for limits in [Limits::remote(), Limits::local()] {
        assert!(limits.head_deadline < limits.tls_deadline);
        assert!(limits.tls_deadline < limits.deadline);
        assert_eq!(limits.seats, 256);
    }
    assert_eq!(Limits::remote().per_ip_seats, 8);
}
