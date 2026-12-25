//! A renewed certificate and key are picked up without a restart: new connections use them, one
//! that is not usable is said and the old pair stays, a running connection is never touched. The
//! swap is made by calling the reload directly with new files, not by waiting for its timer.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::remote_cert::{self, TestCert};
use crate::remote_harness::{Pinned, provider};
use papote_server::network::TlsFiles;
use papote_server::tls::{Reload, TlsHandle};
use rustls::pki_types::ServerName;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

type Client = tokio_rustls::client::TlsStream<DuplexStream>;
type Server = tokio_rustls::server::TlsStream<DuplexStream>;

/// A handshake with what the handle serves now, the client taking only the certificate `expect`:
/// both ends when it passed, `None` when either refused.
async fn connect(handle: &TlsHandle, expect: &[u8]) -> Option<(Client, Server)> {
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned(expect.to_vec())))
        .with_no_client_auth();
    let (near, far) = tokio::io::duplex(64 * 1024);
    let acceptor = handle.current();
    let server = tokio::spawn(async move { acceptor.accept(far).await });
    let name = ServerName::try_from("127.0.0.1").unwrap();
    let client = tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(name, near)
        .await;
    match (client, server.await.unwrap()) {
        (Ok(c), Ok(s)) => Some((c, s)),
        _ => None,
    }
}

/// Writes `cert` and `key` over the files and gives both a modified time of their own, so the
/// change shows whatever the file system's clock grain is.
fn install(files: &TlsFiles, cert: &str, key: &str, generation: u64) {
    let at = SystemTime::now() + Duration::from_secs(60 * generation);
    for (path, text) in [(&files.cert, cert), (&files.key, key)] {
        std::fs::write(path, text).unwrap();
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(at).unwrap();
    }
}

fn pems(c: &TestCert) -> (String, String) {
    (
        std::fs::read_to_string(&c.files.cert).unwrap(),
        std::fs::read_to_string(&c.files.key).unwrap(),
    )
}

#[tokio::test]
async fn a_renewed_pair_serves_new_connections_and_leaves_the_running_one_alone() {
    let (a, b) = (remote_cert::make(), remote_cert::make());
    let handle = TlsHandle::open(&a.files).unwrap();
    assert_eq!(handle.reload_if_changed(), Reload::Unchanged);
    let (mut running, mut served) = connect(&handle, &a.cert_der).await.expect("the first pair");
    assert!(connect(&handle, &b.cert_der).await.is_none());

    let (cert, key) = pems(&b);
    install(&a.files, &cert, &key, 1);
    assert_eq!(handle.reload_if_changed(), Reload::Swapped);
    assert_eq!(handle.reload_if_changed(), Reload::Unchanged, "nothing new");
    assert!(
        connect(&handle, &b.cert_der).await.is_some(),
        "the renewed pair"
    );
    assert!(
        connect(&handle, &a.cert_der).await.is_none(),
        "not the old one"
    );

    // The connection made before the swap goes on, on its own session.
    running.write_all(b"ping").await.unwrap();
    running.flush().await.unwrap();
    let mut got = [0u8; 4];
    served.read_exact(&mut got).await.unwrap();
    assert_eq!(&got, b"ping");
}

#[tokio::test]
async fn files_that_are_not_usable_are_said_once_and_the_old_pair_stays() {
    let (a, b, c) = (
        remote_cert::make(),
        remote_cert::make(),
        remote_cert::make(),
    );
    let handle = TlsHandle::open(&a.files).unwrap();
    let (a_cert, a_key) = pems(&a);
    let (b_cert, b_key) = pems(&b);
    let (c_cert, c_key) = pems(&c);
    let key_body = a_key.lines().nth(1).unwrap().to_owned();
    let still_a = || async { connect(&handle, &a.cert_der).await.is_some() };

    // Not PEM at all, or half written.
    install(&a.files, "not a certificate\n", &a_key, 1);
    let Reload::Kept(why) = handle.reload_if_changed() else {
        panic!("garbage was taken for a certificate");
    };
    assert!(why.contains("--tls-cert"));
    assert!(!why.contains(&key_body), "the message shows the key");
    assert!(still_a().await);
    assert_eq!(handle.reload_if_changed(), Reload::Unchanged, "said once");
    install(&a.files, &a_cert[..a_cert.len() / 2], &a_key, 2);
    assert!(matches!(handle.reload_if_changed(), Reload::Kept(_)));
    assert!(still_a().await);

    // A certificate with the key of another: they do not fit, and nothing changes.
    install(&a.files, &b_cert, &a_key, 3);
    let Reload::Kept(why) = handle.reload_if_changed() else {
        panic!("a certificate and a key that do not fit were taken");
    };
    assert!(why.contains("do not fit together"));
    assert!(still_a().await);

    // The key follows the certificate by a moment (a renewal writes them one after the other):
    // the pair is complete at the second look, and swaps then.
    install(&a.files, &b_cert, &b_key, 4);
    assert_eq!(handle.reload_if_changed(), Reload::Swapped);
    assert!(connect(&handle, &b.cert_der).await.is_some());
    install(&a.files, &c_cert, &c_key, 5);
    assert_eq!(handle.reload_if_changed(), Reload::Swapped);
    assert!(connect(&handle, &c.cert_der).await.is_some());
    // A file that is gone for a moment (a rename in progress) keeps the pair too.
    std::fs::remove_file(&a.files.key).unwrap();
    assert!(matches!(handle.reload_if_changed(), Reload::Kept(_)));
    assert!(connect(&handle, &c.cert_der).await.is_some());
}

#[tokio::test]
async fn the_watch_picks_up_a_renewal_on_its_own() {
    let (a, b) = (remote_cert::make(), remote_cert::make());
    let handle = Arc::new(TlsHandle::open(&a.files).unwrap());
    let watching = tokio::spawn(handle.clone().watch(Duration::from_millis(20)));
    let (cert, key) = pems(&b);
    install(&a.files, &cert, &key, 1);
    let renewed = async {
        while connect(&handle, &b.cert_der).await.is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let took = tokio::time::timeout(Duration::from_secs(30), renewed).await;
    watching.abort();
    assert!(took.is_ok(), "the renewed certificate was never taken");
}

#[cfg(unix)]
#[test]
fn a_key_file_that_others_can_read_is_warned_about_and_a_private_one_is_not() {
    use papote_server::tls::key_mode_warning;
    use std::os::unix::fs::PermissionsExt;
    let a = remote_cert::make();
    let key = &a.files.key;
    let key_body = std::fs::read_to_string(key)
        .unwrap()
        .lines()
        .nth(1)
        .unwrap()
        .to_owned();
    for (mode, warned) in [
        (0o600, false),
        (0o400, false),
        (0o640, true),
        (0o604, true),
        (0o644, true),
    ] {
        std::fs::set_permissions(key, std::fs::Permissions::from_mode(mode)).unwrap();
        let warning = key_mode_warning(key);
        assert_eq!(warning.is_some(), warned, "mode {mode:o}");
        assert!(warning.is_none_or(|w| w.contains("--tls-key") && !w.contains(&key_body)));
    }
    // A key that is group-readable still starts the server: a warning, never a refusal.
    std::fs::set_permissions(key, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(TlsHandle::open(&a.files).is_ok());
}
