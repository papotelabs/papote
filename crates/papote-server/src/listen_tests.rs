use super::*;

#[test]
fn the_host_of_a_loopback_listen_is_the_address_bound() {
    assert_eq!(
        loopback_host("127.0.0.1".parse().unwrap(), 7420),
        "127.0.0.1:7420"
    );
    assert_eq!(
        loopback_host("127.0.0.2".parse().unwrap(), 7420),
        "127.0.0.2:7420"
    );
    assert_eq!(loopback_host("::1".parse().unwrap(), 7420), "[::1]:7420");
    assert_eq!(
        loopback_host("::ffff:127.0.0.2".parse().unwrap(), 7420),
        "[::ffff:127.0.0.2]:7420"
    );
    // Nothing to be reached by: the loopback name.
    assert_eq!(
        loopback_host("0.0.0.0".parse().unwrap(), 7420),
        "127.0.0.1:7420"
    );
    assert_eq!(loopback_host("::".parse().unwrap(), 7420), "[::1]:7420");
}

#[test]
fn a_peer_of_this_machine_closed_for_not_being_a_proxy_is_said_once_and_others_each_time() {
    let ip = |text: &str| text.parse::<IpAddr>().unwrap();
    let mut said = false;
    // The image's health probe, every 30 s: one line for as long as the server runs.
    let first = closed_peer_note(ip("127.0.0.1"), &mut said).unwrap();
    assert!(first.contains("once") && first.contains("--trusted-proxy"));
    for local in ["127.0.0.1", "::1", "127.0.0.9", "::ffff:127.0.0.1"] {
        assert_eq!(closed_peer_note(ip(local), &mut said), None, "{local}");
    }
    // A peer from beyond this machine always has its line (the throttle bounds those).
    for _ in 0..3 {
        assert_eq!(closed_peer_note(ip("203.0.113.9"), &mut said), Some(""));
        assert_eq!(closed_peer_note(ip("2001:db8::1"), &mut said), Some(""));
    }
    // And it does not use up the one line of this machine's own.
    let mut said = false;
    assert_eq!(closed_peer_note(ip("203.0.113.9"), &mut said), Some(""));
    assert!(closed_peer_note(ip("::1"), &mut said).is_some());
}

#[test]
fn a_front_for_another_loopback_address_answers_to_it() {
    let mut network = Network::local(7420);
    network.listen = "127.0.0.2:7420".parse().unwrap();
    let token = Token::parse(&"a".repeat(64)).unwrap();
    let front = build_front(&network, token, Vec::new(), 7420).unwrap();
    assert_eq!(front.gate.host, "127.0.0.2:7420");
}
