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
fn a_front_for_another_loopback_address_answers_to_it() {
    let mut network = Network::local(7420);
    network.listen = "127.0.0.2:7420".parse().unwrap();
    let token = Token::parse(&"a".repeat(64)).unwrap();
    let front = build_front(&network, token, Vec::new(), 7420).unwrap();
    assert_eq!(front.gate.host, "127.0.0.2:7420");
}
