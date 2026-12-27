use super::*;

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
