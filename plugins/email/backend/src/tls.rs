//! An IMAP server's connection: TCP, then TLS inside the plugin, with rustls and RustCrypto's
//! pure-Rust provider (ring and aws-lc need a C compiler for wasm32) and Mozilla's root
//! certificates compiled in. The client never signs (no client certificate), so the provider's
//! private-key code is never reached; it only verifies the server's signatures.
//!
//! Compiled natively as well, so the tests check the configuration and, when asked
//! (`cargo test -- --ignored`), a real handshake.

use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

/// A TLS stream to a mail server.
pub type TlsStream = StreamOwned<ClientConnection, TcpStream>;

/// The client configuration: TLS 1.3 and 1.2, Mozilla's roots, no client certificate.
pub fn client_config() -> Result<Arc<ClientConfig>, String> {
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let config = ClientConfig::builder_with_provider(Arc::new(rustls_rustcrypto::provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS: {e}"))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// A TLS connection to `host:port` with `config`, the certificate checked against `host`. The
/// handshake runs on the first read or write.
pub fn connect(config: Arc<ClientConfig>, host: &str, port: u16) -> Result<TlsStream, String> {
    let name = ServerName::try_from(host.to_owned())
        .map_err(|e| format!("{host} is not a name a certificate can be checked against: {e}"))?;
    let addresses: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|e| lookup_words(host, port, &e.to_string()))?
        .collect();
    let tcp = connect_any(&addresses, CONNECT_TIMEOUT).map_err(|e| {
        format!(
            "could not reach {host}:{port} ({e}). If Papote refused it, the person allows {} \
             for the Email plugin.",
            crate::preset::tcp_item(host, port)
        )
    })?;
    // Bounds a server that stops answering; a sandbox that cannot set it keeps the call's own limit.
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(30)));
    let connection = ClientConnection::new(config, name).map_err(|e| format!("TLS: {e}"))?;
    Ok(StreamOwned::new(connection, tcp))
}

/// The longest wait for one address to accept the connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// The first of `addresses` that accepts a connection within `timeout` each; the last error when
/// none does. A sandbox whose sockets cannot time a connect out falls back to a plain connect.
pub(crate) fn connect_any(
    addresses: &[SocketAddr],
    timeout: Duration,
) -> std::io::Result<TcpStream> {
    let mut last = std::io::Error::new(std::io::ErrorKind::NotFound, "no address");
    for address in addresses {
        match TcpStream::connect_timeout(address, timeout) {
            Ok(tcp) => return Ok(tcp),
            Err(e) if e.kind() == std::io::ErrorKind::Unsupported => {
                match TcpStream::connect(address) {
                    Ok(tcp) => return Ok(tcp),
                    Err(e) => last = e,
                }
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Why a name did not resolve: inside Papote's sandbox, lookups work only once the plugin holds
/// a `tcp://` grant, so the likely way out is to grant this server: that one item, by name
/// (for Gmail, `network:tcp://imap.gmail.com:993`, which the manifest declares), so one card
/// covers every address the name resolves to.
pub(crate) fn lookup_words(host: &str, port: u16, error: &str) -> String {
    format!(
        "could not look up {host} ({error}). Papote lets a plugin look up a mail server's name \
         only once it holds a tcp:// grant: the agent asks for the item {} with \
         papote.request_permission (plugin email), then calls again.",
        crate::preset::tcp_item(host, port)
    )
}

#[cfg(test)]
#[path = "tls_tests.rs"]
mod tests;
