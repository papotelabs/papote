//! Connecting to a granted `host:port` the way the sandbox requires (wiki: Plugin sandbox ›
//! `wasi:http`): the name is resolved once, each address is judged
//! ([`papote_core::plugin::network::address_allowed`]), and the connection goes to the address
//! judged, so the name cannot change between the check and the connection. Shared by the core
//! proxy and the plugin runner's `wasi:http`.

use papote_core::plugin::network::address_allowed;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::TcpStream;

/// How long a connection may take to open.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// Why a granted target could not be reached.
#[derive(Debug, thiserror::Error)]
pub enum DialError {
    /// The name resolved to nothing.
    #[error("{0} does not resolve to an address")]
    NotFound(String),
    /// Every address it resolved to is internal and the grant does not name it.
    #[error(
        "{host} resolves to {address}, a loopback, link-local or private address, which the \
         grant does not name"
    )]
    Internal {
        /// The name.
        host: String,
        /// The first address refused.
        address: std::net::IpAddr,
    },
    /// No allowed address answered.
    #[error("cannot connect to {target}: {why}")]
    Unreachable {
        /// `host:port`.
        target: String,
        /// The last error.
        why: String,
    },
}

impl DialError {
    /// Whether this is a refusal of the sandbox (not a failure of the network).
    pub fn is_refusal(&self) -> bool {
        matches!(self, Self::Internal { .. })
    }
}

/// Resolves `host`, keeps the addresses `granted` (the host as the grant writes it) allows,
/// and connects to the first that answers. Returns the stream and the address connected to.
pub async fn dial(
    granted: &str,
    host: &str,
    port: u16,
) -> Result<(TcpStream, SocketAddr), DialError> {
    let target = format!("{host}:{port}");
    let bare = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    let addresses: Vec<SocketAddr> = tokio::net::lookup_host((bare, port))
        .await
        .map_err(|_| DialError::NotFound(host.to_owned()))?
        .collect();
    let (allowed, refused): (Vec<SocketAddr>, Vec<SocketAddr>) = addresses
        .into_iter()
        .partition(|a| address_allowed(granted, a.ip()));
    match (allowed.is_empty(), refused.first()) {
        (true, Some(address)) => Err(DialError::Internal {
            host: host.to_owned(),
            address: address.ip(),
        }),
        (true, None) => Err(DialError::NotFound(host.to_owned())),
        (false, _) => connect_any(&target, &allowed).await,
    }
}

async fn connect_any(
    target: &str,
    addresses: &[SocketAddr],
) -> Result<(TcpStream, SocketAddr), DialError> {
    let mut why = String::from("no address");
    for address in addresses {
        match tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(address)).await {
            Ok(Ok(stream)) => return Ok((stream, *address)),
            Ok(Err(e)) => why = e.to_string(),
            Err(_) => why = "timed out".into(),
        }
    }
    Err(DialError::Unreachable {
        target: target.to_owned(),
        why,
    })
}
