use super::*;
use rustls::{NamedGroup, SupportedCipherSuite};

#[test]
fn the_config_offers_tls_1_3_and_1_2_with_the_usual_groups_and_no_client_certificate() {
    let config = client_config().expect("the provider builds");
    let provider = config.crypto_provider();
    let suites = &provider.cipher_suites;
    assert!(
        suites
            .iter()
            .any(|s| matches!(s, SupportedCipherSuite::Tls13(_)))
    );
    assert!(
        suites
            .iter()
            .any(|s| matches!(s, SupportedCipherSuite::Tls12(_)))
    );
    let groups: Vec<NamedGroup> = provider.kx_groups.iter().map(|g| g.name()).collect();
    for wanted in [
        NamedGroup::X25519,
        NamedGroup::secp256r1,
        NamedGroup::secp384r1,
    ] {
        assert!(groups.contains(&wanted), "{wanted:?} missing: {groups:?}");
    }
    assert!(!config.client_auth_cert_resolver.has_certs());
}

#[test]
fn a_host_that_is_no_certificate_name_is_refused_before_any_connection() {
    let config = client_config().unwrap();
    let error = connect(config, "not a host!", 993).expect_err("refused");
    assert!(
        error.contains("not a name a certificate can be checked against"),
        "{error}"
    );
}

#[test]
fn a_lookup_failure_names_the_grant_to_ask_for() {
    let words = lookup_words("mail.example.org", 993, "no such host");
    assert!(
        words.contains("network:tcp://mail.example.org:993"),
        "{words}"
    );
    assert!(words.contains("papote.request_permission"), "{words}");
}

#[test]
fn a_connect_reaches_a_listening_address_and_reports_a_closed_one() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let open = listener.local_addr().unwrap();
    assert!(connect_any(&[open], Duration::from_secs(5)).is_ok());
    drop(listener);
    assert!(connect_any(&[open], Duration::from_secs(5)).is_err());
    assert!(connect_any(&[], Duration::from_secs(5)).is_err());
}

/// A real handshake with a public IMAP server, then its greeting. Needs the network:
/// `cargo test -- --ignored`.
#[test]
#[ignore = "reaches imap.gmail.com over the network"]
fn a_real_server_shakes_hands_and_greets() {
    let stream = connect(client_config().unwrap(), "imap.gmail.com", 993).expect("connected");
    crate::imap::Session::start(Box::new(stream)).expect("the greeting is * OK");
}

/// A certificate for another name is refused. Needs the network: `cargo test -- --ignored`.
#[test]
#[ignore = "reaches wrong.host.badssl.com over the network"]
fn a_certificate_for_another_name_is_refused() {
    use std::io::Read;
    let mut stream =
        connect(client_config().unwrap(), "wrong.host.badssl.com", 443).expect("connected");
    let error = stream.read(&mut [0; 16]).expect_err("refused");
    assert!(error.to_string().contains("certificate"), "{error}");
}
