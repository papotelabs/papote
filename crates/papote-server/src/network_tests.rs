use super::*;
use crate::config::parse;

fn args(list: &[&str]) -> Vec<String> {
    let mut all = vec!["--data-dir".to_owned(), "d".to_owned()];
    all.extend(list.iter().map(|s| (*s).to_owned()));
    all
}

fn refused(list: &[&str]) -> String {
    parse(args(list), None).unwrap_err()
}

#[test]
fn the_default_is_the_local_sidecar() {
    let a = parse(args(&[]), None).unwrap();
    assert_eq!(a.network, Network::local(0));
    assert!(!a.network.is_remote() && !a.network.hsts());
    let p = parse(args(&["--port", "4100"]), None).unwrap();
    assert_eq!(
        (p.port, p.network.listen),
        (4100, "127.0.0.1:4100".parse().unwrap())
    );
}

#[test]
fn listen_on_loopback_needs_nothing_else() {
    for listen in ["127.0.0.1:7420", "[::1]:7420", "127.0.0.2:0"] {
        let a = parse(args(&["--listen", listen]), None).unwrap();
        assert!(!a.network.is_remote(), "{listen}");
        assert_eq!(a.port, a.network.listen.port());
    }
}

#[test]
fn a_remote_listen_without_tls_or_the_proxy_flag_is_refused() {
    for listen in [
        "0.0.0.0:7420",
        "192.0.2.10:7420",
        "[::]:7420",
        "[::ffff:127.0.0.1]:7420",
    ] {
        let e = refused(&["--listen", listen, "--public-origin", "https://p.example"]);
        assert!(
            e.contains("without TLS") && e.contains("--behind-tls-proxy"),
            "{listen}: {e}"
        );
    }
}

#[test]
fn tls_needs_both_files_and_excludes_the_proxy_flag() {
    assert!(refused(&["--tls-cert", "c.pem"]).contains("--tls-key"));
    assert!(refused(&["--tls-key", "k.pem"]).contains("--tls-cert"));
    let e = refused(&["--tls-cert", "c", "--tls-key", "k", "--behind-tls-proxy"]);
    assert!(e.contains("--behind-tls-proxy"), "{e}");
}

#[test]
fn a_remote_listen_needs_a_public_origin() {
    let tls = [
        "--listen",
        "0.0.0.0:7420",
        "--tls-cert",
        "c",
        "--tls-key",
        "k",
    ];
    assert!(refused(&tls).contains("--public-origin"));
    let mut ok = tls.to_vec();
    ok.extend(["--public-origin", "https://p.example:8443"]);
    let n = parse(args(&ok), None).unwrap().network;
    assert!(n.is_remote() && n.hsts() && n.tls.is_some());
    assert_eq!(n.public_origin.unwrap().origin(), "https://p.example:8443");
    let proxy = parse(
        args(&[
            "--listen",
            "0.0.0.0:7420",
            "--behind-tls-proxy",
            "--public-origin",
            "https://p.example",
        ]),
        None,
    )
    .unwrap();
    assert!(proxy.network.hsts() && proxy.network.tls.is_none());
    assert_eq!(proxy.network.describe(), "plain HTTP behind a TLS proxy");
}

#[test]
fn an_http_public_origin_is_for_loopback_only() {
    let e = refused(&[
        "--listen",
        "0.0.0.0:1",
        "--behind-tls-proxy",
        "--public-origin",
        "http://p.example",
    ]);
    assert!(e.contains("loopback"), "{e}");
    let n = parse(
        args(&[
            "--listen",
            "127.0.0.1:7420",
            "--public-origin",
            "http://127.0.0.1:7420",
        ]),
        None,
    )
    .unwrap();
    assert!(!n.network.public_origin.unwrap().is_https());
}

#[test]
fn listen_and_port_are_two_ways_to_say_one_thing() {
    let e = refused(&["--listen", "127.0.0.1:1", "--port", "2"]);
    assert!(e.contains("not both"), "{e}");
    assert!(refused(&["--listen", "localhost:80"]).contains("<ip>:<port>"));
    assert!(refused(&["--listen", "0.0.0.0"]).contains("<ip>:<port>"));
}

#[test]
fn trusted_proxies_are_addresses() {
    let a = parse(
        args(&["--trusted-proxy", "10.0.0.1", "--trusted-proxy", "fd00::1"]),
        None,
    )
    .unwrap();
    assert_eq!(a.network.trusted_proxies.len(), 2);
    assert!(refused(&["--trusted-proxy", "proxy.local"]).contains("IP address"));
}

#[test]
fn the_shell_dir_must_be_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let given = dir.path().to_str().unwrap();
    let a = parse(args(&["--shell-dir", given]), None).unwrap();
    assert_eq!(a.network.shell_dir.as_deref(), Some(dir.path()));
    let missing = dir.path().join("nope");
    assert!(refused(&["--shell-dir", missing.to_str().unwrap()]).contains("not a folder"));
}

#[test]
fn public_origins_are_normalised_or_refused() {
    let ok = |t: &str| PublicOrigin::parse(t).unwrap();
    assert_eq!(
        ok("https://Papote.Example.COM").origin(),
        "https://papote.example.com"
    );
    assert_eq!(
        ok("https://papote.example.com/").authority(),
        "papote.example.com"
    );
    assert_eq!(
        ok("https://papote.example.com:443").authority(),
        "papote.example.com"
    );
    assert_eq!(ok("http://127.0.0.1:80").authority(), "127.0.0.1");
    assert_eq!(ok("https://[::1]:8443").origin(), "https://[::1]:8443");
    assert_eq!(
        ok("https://p.example:8443").socket_origin(),
        "wss://p.example:8443"
    );
    assert_eq!(
        ok("http://127.0.0.1:7420").socket_origin(),
        "ws://127.0.0.1:7420"
    );
    for bad in [
        "papote.example.com",
        "ftp://p.example",
        "https://",
        "https://p.example/path",
        "https://p.example?x=1",
        "https://u@p.example",
        "https://p.example:0",
        "https://p.example:99999",
        "https://p.example:",
        "https://p.example:+80",
        "https://p exam.ple",
        "https://-p.example",
        "https://p.example.",
        "https://pé.example",
        "https://[::1",
        "https://a:b:c",
    ] {
        assert!(PublicOrigin::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn host_names_are_checked_label_by_label() {
    let long_label = format!("https://{}.example", "a".repeat(64));
    let long_host = format!("https://{}.example", ["a"; 130].join("."));
    for bad in [
        "https://p..example",
        "https://1.2.3",
        "https://0x7f.1",
        "https://p.1",
        "https://-p.example",
        "https://p-.example",
        "https://0.0.0.0",
        "https://01.2.3.4",
        long_label.as_str(),
        long_host.as_str(),
    ] {
        assert!(PublicOrigin::parse(bad).is_err(), "{bad}");
    }
    let edge = format!("https://{}.example", "a".repeat(63));
    for good in ["https://P.Example:8443", "https://1.2.3.4", edge.as_str()] {
        assert!(PublicOrigin::parse(good).is_ok(), "{good}");
    }
    let p = PublicOrigin::parse("https://P.Example:8443").unwrap();
    assert_eq!(p.origin(), "https://p.example:8443");
}

#[test]
fn the_flags_are_accepted_by_release_builds_and_allow_origin_stays_debug_only() {
    let a = parse(args(&["--behind-tls-proxy"]), None).unwrap();
    assert!(a.network.behind_tls_proxy);
    assert!(RawNetwork::default().is_empty());
}
