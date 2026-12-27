//! The remote backend's command line, every unsafe or malformed mix of flags refused with what
//! to do, and what building the front door reads at start (a missing certificate, a shell folder
//! with no page) failing the start rather than the first request.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_cert;
use papote_server::auth::Token;
use papote_server::config::{self, Args};
use papote_server::network::{Network, PublicOrigin, RawNetwork};
use std::path::PathBuf;

const KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn parse(extra: &[&str]) -> Result<Args, String> {
    let mut all = vec!["--data-dir".to_owned(), "d".to_owned()];
    all.extend(extra.iter().map(|s| (*s).to_owned()));
    config::parse(all, None)
}

fn refused(extra: &[&str]) -> String {
    match parse(extra) {
        Err(e) => e,
        Ok(a) => panic!("{extra:?} was accepted as {:?}", a.network),
    }
}

fn dir_with_pems() -> (tempfile::TempDir, String, String) {
    let cert = remote_cert::make();
    let dir = tempfile::tempdir().unwrap();
    let c = dir.path().join("c.pem");
    let k = dir.path().join("k.pem");
    std::fs::copy(&cert.files.cert, &c).unwrap();
    std::fs::copy(&cert.files.key, &k).unwrap();
    let (c, k) = (c.display().to_string(), k.display().to_string());
    (dir, c, k)
}

#[test]
fn a_listen_beyond_this_machine_is_never_accepted_in_clear() {
    for listen in [
        "0.0.0.0:7420",
        "[::]:7420",
        "192.168.1.5:7420",
        "10.0.0.1:1",
        "[::ffff:127.0.0.1]:7420",
        "[fe80::1]:7420",
        "0.0.0.0:0",
        "8.8.8.8:443",
    ] {
        let e = refused(&["--listen", listen, "--public-origin", "https://p.example"]);
        assert!(e.contains("TLS"), "{listen}: {e}");
        assert!(
            e.contains("--behind-tls-proxy"),
            "{listen}: says what to do: {e}"
        );
    }
    // Loopback needs nothing, in either family and anywhere in 127/8.
    for listen in [
        "127.0.0.1:7420",
        "[::1]:7420",
        "127.9.9.9:80",
        "127.0.0.1:0",
    ] {
        let a = parse(&["--listen", listen]).unwrap();
        assert!(!a.network.is_remote(), "{listen}");
        assert!(!a.network.hsts());
    }
}

#[test]
fn listen_values_that_are_not_an_address_and_a_port_are_refused() {
    for listen in [
        "",
        "7420",
        ":7420",
        "0.0.0.0",
        "localhost:7420",
        "example.com:443",
        "0.0.0.0:99999",
        "0.0.0.0:-1",
        "0.0.0.0:0x10",
        " 0.0.0.0:7420",
        "0.0.0.0:7420 ",
        "0.0.0.0:7420\n",
        "[::]",
        "::1:7420",
        "[fe80::1%eth0]:7420",
        "0.0.0.0:7420;--tls-cert",
        "http://0.0.0.0:7420",
        "1.2.3:7420",
        "0.0.0.0:7420:1",
    ] {
        let e = refused(&["--listen", listen]);
        assert!(e.contains("--listen takes"), "{listen:?}: {e}");
    }
    assert!(refused(&["--listen"]).contains("needs a value"));
    // Two ways to say one thing, in either order.
    assert!(refused(&["--listen", "127.0.0.1:1", "--port", "2"]).contains("not both"));
    assert!(refused(&["--port", "2", "--listen", "127.0.0.1:1"]).contains("not both"));
}

#[test]
fn tls_and_proxy_flags_in_every_unsafe_combination() {
    let (_dir, c, k) = dir_with_pems();
    let public = ["--public-origin", "https://p.example"];
    let on = |extra: &[&str]| {
        let mut all = vec!["--listen", "0.0.0.0:7420"];
        all.extend(public);
        all.extend(extra);
        parse(&all)
    };
    assert!(on(&["--tls-cert", &c]).unwrap_err().contains("--tls-key"));
    assert!(on(&["--tls-key", &k]).unwrap_err().contains("--tls-cert"));
    assert!(
        on(&["--tls-cert", &c, "--tls-key", &k, "--behind-tls-proxy"])
            .unwrap_err()
            .contains("--behind-tls-proxy")
    );
    assert!(on(&["--behind-tls-proxy", "--tls-key", &k, "--tls-cert", &c]).is_err());
    assert!(on(&[]).unwrap_err().contains("without TLS"));
    let tls = on(&["--tls-cert", &c, "--tls-key", &k]).unwrap();
    assert!(tls.network.hsts() && tls.network.is_remote());
    // Beyond loopback the proxy flag needs the proxy's address (see network_tests).
    assert!(
        on(&["--behind-tls-proxy"])
            .unwrap_err()
            .contains("--trusted-proxy")
    );
    let proxy = on(&["--behind-tls-proxy", "--trusted-proxy", "10.0.0.0/8"]).unwrap();
    assert!(proxy.network.behind_tls_proxy && proxy.network.tls.is_none() && proxy.network.hsts());
    // On loopback too, TLS or the proxy flag needs the public origin (the weak-key check and
    // the seats of an address hang on it), and the proxy flag the proxy's address (every client
    // would be 127.0.0.1 otherwise).
    assert!(refused(&["--behind-tls-proxy"]).contains("--public-origin"));
    assert!(refused(&["--tls-cert", &c, "--tls-key", &k]).contains("--public-origin"));
    let local = |extra: &[&str]| {
        let mut all = public.to_vec();
        all.extend(extra);
        parse(&all)
    };
    assert!(
        local(&["--behind-tls-proxy"])
            .unwrap_err()
            .contains("--trusted-proxy")
    );
    assert!(local(&["--behind-tls-proxy", "--trusted-proxy", "127.0.0.1"]).is_ok());
    assert!(local(&["--tls-cert", &c, "--tls-key", &k]).is_ok());
    // A value-taking flag at the end of the line is a refusal, not a panic.
    for flag in [
        "--tls-cert",
        "--tls-key",
        "--public-origin",
        "--trusted-proxy",
        "--shell-dir",
    ] {
        assert!(refused(&[flag]).contains("needs a value"), "{flag}");
    }
    // The flags are exact: no `=`, no case, no prefix.
    for flag in [
        "--behind-tls-proxy=true",
        "--Behind-Tls-Proxy",
        "--behind-tls",
        "--tls",
        "--listen=0.0.0.0:1",
    ] {
        assert!(parse(&[flag]).is_err(), "{flag}");
    }
}

#[test]
fn a_public_origin_is_a_bare_https_origin_and_required_beyond_loopback() {
    let remote = |origin: Option<&str>| {
        let mut all = vec![
            "--listen",
            "0.0.0.0:7420",
            "--behind-tls-proxy",
            "--trusted-proxy",
            "10.0.0.1",
        ];
        if let Some(o) = origin {
            all.extend(["--public-origin", o]);
        }
        parse(&all)
    };
    assert!(remote(None).unwrap_err().contains("--public-origin"));
    assert!(
        remote(Some("http://p.example"))
            .unwrap_err()
            .contains("loopback")
    );
    for bad in [
        "",
        "p.example",
        "//p.example",
        "ftp://p.example",
        "wss://p.example",
        "https://",
        "https:///",
        "https://p.example/path",
        "https://p.example//",
        "https://p.example/?q=1",
        "https://p.example?q=1",
        "https://p.example#x",
        "https://user@p.example",
        "https://user:pw@p.example",
        "https://p.example@evil.example",
        "https://p.example\\evil",
        "https://p example",
        "https://p.example:",
        "https://p.example:0",
        "https://p.example:65536",
        "https://p.example:-1",
        "https://p.example:443:1",
        "https://p.example.",
        "https://.p.example",
        "https://-p.example",
        "https://p.example-",
        "https://p_x.example",
        "https://bücher.example",
        "https://p.example\r\nHost: evil",
        "https://[::1",
        "https://[::1]x",
        "https://[::1]:",
        "https://[zz]",
        "https://[1.2.3.4]",
        "https://[::1]]",
    ] {
        assert!(remote(Some(bad)).is_err(), "{bad:?} was accepted");
    }
    // The accepted ones are written the way a browser writes Host and Origin.
    for (given, origin, authority) in [
        ("https://P.Example", "https://p.example", "p.example"),
        ("https://p.example/", "https://p.example", "p.example"),
        ("https://p.example:443", "https://p.example", "p.example"),
        (
            "https://p.example:8443",
            "https://p.example:8443",
            "p.example:8443",
        ),
        ("  https://p.example  ", "https://p.example", "p.example"),
        (
            "https://10.1.2.3:7420",
            "https://10.1.2.3:7420",
            "10.1.2.3:7420",
        ),
        (
            "https://[2001:DB8::1]:7420",
            "https://[2001:db8::1]:7420",
            "[2001:db8::1]:7420",
        ),
    ] {
        let p = PublicOrigin::parse(given).unwrap();
        assert_eq!(
            (p.origin(), p.authority()),
            (origin.to_owned(), authority.to_owned()),
            "{given}"
        );
    }
    let wss = PublicOrigin::parse("https://p.example:8443")
        .unwrap()
        .socket_origin();
    assert_eq!(wss, "wss://p.example:8443");
}

/// A host that no browser could ever send is a start that can never serve: refused at start, as
/// the desktop app refuses the same names. `network.rs` checks the characters but not the labels.
#[test]
fn a_public_origin_host_must_be_a_valid_name() {
    let long_label = format!("https://{}.example", "a".repeat(64));
    let long_host = format!("https://{}.example", ["a"; 130].join("."));
    for bad in [
        "https://p..example",
        "https://a.b..c",
        "https://p.example..",
        "https://1.2.3",
        "https://0x7f.1",
        "https://p.1",
        &long_label,
        &long_host,
    ] {
        assert!(PublicOrigin::parse(bad).is_err(), "{bad:?} was accepted");
    }
}

#[test]
fn an_http_public_origin_is_for_loopback_only() {
    let a = parse(&[
        "--listen",
        "127.0.0.1:7420",
        "--public-origin",
        "http://127.0.0.1:7420",
    ])
    .unwrap();
    assert!(a.network.public_origin.is_some());
    for listen in ["0.0.0.0:7420", "[::]:7420", "192.168.0.2:1"] {
        let e = refused(&[
            "--listen",
            listen,
            "--behind-tls-proxy",
            "--public-origin",
            "http://p.example",
        ]);
        assert!(e.contains("https://"), "{listen}: {e}");
    }
}

#[test]
fn trusted_proxies_are_addresses_and_nothing_else() {
    for bad in [
        "",
        "localhost",
        "1.2.3.4/33",
        "1.2.3.4:80",
        "1.2.3",
        "::1%1",
        "[::1]",
        " 1.2.3.4",
        "1.2.3.4,5.6.7.8",
        "*",
        "0.0.0.0/0",
    ] {
        let e = refused(&["--trusted-proxy", bad]);
        assert!(e.contains("--trusted-proxy"), "{bad:?}: {e}");
    }
    let a = parse(&[
        "--trusted-proxy",
        "10.0.0.1",
        "--trusted-proxy",
        "::1",
        "--trusted-proxy",
        "10.0.0.1",
    ])
    .unwrap();
    assert_eq!(a.network.trusted_proxies.len(), 3);
}

#[test]
fn the_shell_dir_must_be_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("f");
    std::fs::write(&file, "x").unwrap();
    for bad in [
        file.display().to_string(),
        dir.path().join("none").display().to_string(),
        String::new(),
    ] {
        let e = refused(&["--shell-dir", &bad]);
        assert!(e.contains("--shell-dir"), "{bad:?}: {e}");
    }
    assert!(
        parse(&["--shell-dir", &dir.path().display().to_string()]).is_ok(),
        "checked again at start"
    );
}

#[test]
fn the_last_flag_wins_but_the_final_mix_is_what_is_checked() {
    // `--listen` twice: the later one is what is checked (and is refused here).
    let e = refused(&["--listen", "127.0.0.1:1", "--listen", "0.0.0.0:2"]);
    assert!(e.contains("TLS"), "{e}");
    let a = parse(&["--listen", "0.0.0.0:2", "--listen", "127.0.0.1:1"]).unwrap();
    assert_eq!(a.port, 1);
    // `finish` on its own, the way the binary reaches it.
    let raw = RawNetwork {
        listen: Some("0.0.0.0:1".into()),
        behind_tls_proxy: true,
        ..RawNetwork::default()
    };
    assert!(
        raw.clone()
            .finish(None)
            .unwrap_err()
            .contains("--public-origin")
    );
    assert!(!raw.is_empty());
    assert!(RawNetwork::default().is_empty());
}

fn build(network: &Network) -> Result<(), String> {
    papote_server::build_front(network, Token::parse(KEY).unwrap(), Vec::new(), 7420).map(|_| ())
}

fn remote_network(dir: &std::path::Path, cert: &str, key: &str, shell: Option<PathBuf>) -> Network {
    Network {
        listen: "0.0.0.0:7420".parse().unwrap(),
        tls: Some(papote_server::network::TlsFiles {
            cert: dir.join(cert),
            key: dir.join(key),
        }),
        behind_tls_proxy: false,
        public_origin: Some(PublicOrigin::parse("https://p.example").unwrap()),
        trusted_proxies: Vec::new(),
        shell_dir: shell,
    }
}

#[test]
fn building_the_front_door_fails_at_start_for_what_is_missing() {
    let (dir, _, _) = dir_with_pems();
    let shell = tempfile::tempdir().unwrap();
    let page = shell.path().join("index.html");
    // Everything there: it builds.
    std::fs::write(&page, "x").unwrap();
    assert!(
        build(&remote_network(
            dir.path(),
            "c.pem",
            "k.pem",
            Some(shell.path().into())
        ))
        .is_ok()
    );
    // A missing certificate or key names its flag; a folder with no page says so.
    let e = build(&remote_network(dir.path(), "none.pem", "k.pem", None)).unwrap_err();
    assert!(e.contains("--tls-cert"), "{e}");
    let e = build(&remote_network(dir.path(), "c.pem", "none.pem", None)).unwrap_err();
    assert!(e.contains("--tls-key"), "{e}");
    std::fs::remove_file(&page).unwrap();
    let e = build(&remote_network(
        dir.path(),
        "c.pem",
        "k.pem",
        Some(shell.path().into()),
    ))
    .unwrap_err();
    assert!(e.contains("--shell-dir") && e.contains("index.html"), "{e}");
    let e = build(&remote_network(
        dir.path(),
        "c.pem",
        "k.pem",
        Some(dir.path().join("gone")),
    ))
    .unwrap_err();
    assert!(e.contains("--shell-dir"), "{e}");
    // No error holds the key's text.
    let key_pem = std::fs::read_to_string(dir.path().join("k.pem")).unwrap();
    let e = build(&remote_network(dir.path(), "k.pem", "k.pem", None)).unwrap_err();
    assert!(!e.contains(key_pem.lines().nth(1).unwrap()));
}

#[test]
fn a_token_the_operator_may_have_mangled_is_refused_without_being_shown() {
    for bad in [
        "".to_owned(),
        "\n".to_owned(),
        KEY.to_uppercase(),
        format!("{KEY}{KEY}0"),
        KEY[..31].to_owned(),
        format!("0x{KEY}"),
        format!("\"{KEY}\""),
        format!("{} {}", &KEY[..32], &KEY[32..]),
        format!("\u{feff}\u{feff}{KEY}"),
    ] {
        let e = Token::parse(&bad).unwrap_err().to_string();
        assert!(
            !e.contains(&bad) || bad.is_empty() || bad == "\n",
            "the refusal repeats what was typed"
        );
    }
    // Trimmed like the line read from stdin: CRLF and spaces around it are not part of it.
    for good in [
        format!("{KEY}\r\n"),
        format!("  {KEY}\t\n"),
        format!("{KEY}\n"),
        // A key file saved by Notepad starts with a byte order mark, as the app reads it.
        format!("\u{feff}{KEY}\r\n"),
    ] {
        assert!(Token::parse(&good).is_ok());
    }
    // A second line is not the key: stdin's first line only is read, so a pasted two-liner fails.
    assert!(Token::parse(&format!("{KEY}\n{KEY}")).is_err());
}
