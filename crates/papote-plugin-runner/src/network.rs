//! `wasi:http` for the component (wiki: Plugin sandbox › `wasi:http`): every outgoing request,
//! each redirect included (the SDK follows them, so each hop comes here), is checked against
//! `permissions.network`; the name is resolved once and an internal address refused unless the
//! grant names it; the connection goes to the address checked ([`papote_proxy::dial`]), never
//! to a name resolved again by a client library. `secret:` header values are resolved here,
//! alone or after a scheme word (`Bearer secret:git/token`), so the component never holds them.
//! A request goes out with the method and the body the component gave it (a POST with JSON as
//! a GET). Each request is reported (`activity`) with the bytes of its response.
//!
//! A secret travels only over TLS, or in clear to this machine's loopback (a local server, a
//! test's fake): a request in clear with a `secret:` header to any other host is refused before
//! the secret is read, and again after the lookup when the name led off loopback, so nothing is
//! sent. Connecting (the lookup, TCP, the TLS and HTTP handshakes) shares one budget, the
//! request's connect timeout: a stalled TLS handshake ends as a connection timeout.
//!
//! An account reference (`Bearer account:google/me@gmail.com`) is swapped for the account's
//! token only over TLS to one of its provider's API hosts, refused before anything else
//! otherwise, even to loopback; the account grant implies that host for the request, and the
//! core checks the grant when it gives the token ([`crate::network_accounts`]). A `401` to such
//! a request is reported (`account.rejected`), so the token is renewed before its next use.
//!
//! A refusal reaches the component as `internal-error` with a message it can read (`refused
//! by the Papote sandbox: …`): `http-request-denied` carries no text, and the prototype showed
//! a JavaScript plugin then only sees a generic host error.

use std::net::IpAddr;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};

use http_body_util::BodyExt;
use hyper::body::{Body, Bytes, Frame};
use papote_core::plugin::accounts::AccountReference;
use papote_core::plugin::activity::{ActivityInterface, ActivityOutcome};
use papote_core::plugin::grant_desk::GrantAskAnswer;
use papote_core::plugin::network::{Reach, granting};
use papote_core::plugin::sandbox::NetworkScheme;
use papote_core::plugin::secrets::header_reference;
use papote_proxy::dial::{DialError, dial};
use tokio::time::{Instant, timeout, timeout_at};
use wasmtime_wasi_http::bindings::http::types::ErrorCode;
use wasmtime_wasi_http::body::{HyperIncomingBody, HyperOutgoingBody};
use wasmtime_wasi_http::io::TokioIo;
use wasmtime_wasi_http::types::{
    HostFutureIncomingResponse, IncomingResponse, OutgoingRequestConfig,
};

use crate::broker::Broker;
use crate::network_accounts::{
    account_reference, account_references, check_hosts, implied_entry, report_words,
};

/// The prefix of a refusal's message, so a plugin (and its SDK) can tell it from a failure.
pub const REFUSED: &str = "refused by the Papote sandbox: ";

/// Sends `request` in a task of its own, as wasmtime-wasi-http expects of a send hook.
pub fn send(
    broker: Arc<Broker>,
    request: hyper::Request<HyperOutgoingBody>,
    config: OutgoingRequestConfig,
) -> HostFutureIncomingResponse {
    let task = tokio::spawn(async move { Ok(send_checked(&broker, request, config).await) });
    HostFutureIncomingResponse::pending(task.into())
}

/// The target as reported: scheme, host, port and path, without the query (which may hold
/// anything).
fn target(scheme: &str, host: &str, port: u16, uri: &hyper::Uri) -> String {
    format!("{scheme}://{host}:{port}{}", uri.path())
}

/// The item of reaching `scheme://host[:port]`, the port written only when it is not the
/// scheme's default (`network:https://quay.io`).
fn origin_item(scheme: &str, host: &str, port: u16) -> String {
    let default = if scheme == "https" { 443 } else { 80 };
    let host = host.to_ascii_lowercase();
    if port == default {
        format!("network:{scheme}://{host}")
    } else {
        format!("network:{scheme}://{host}:{port}")
    }
}

/// Checks, resolves secrets, connects to the checked address and sends.
pub async fn send_checked(
    broker: &Arc<Broker>,
    mut request: hyper::Request<HyperOutgoingBody>,
    config: OutgoingRequestConfig,
) -> Result<IncomingResponse, ErrorCode> {
    let (scheme, name) = if config.use_tls {
        (NetworkScheme::Https, "https")
    } else {
        (NetworkScheme::Http, "http")
    };
    let uri = request.uri().clone();
    let Some(host) = uri.host().map(str::to_owned) else {
        return Err(ErrorCode::HttpRequestUriInvalid);
    };
    let port = uri
        .port_u16()
        .unwrap_or(if config.use_tls { 443 } else { 80 });
    let target = target(name, &host, port, &uri);
    let refuse = |why: String| {
        broker.report(
            ActivityInterface::Http,
            target.clone(),
            ActivityOutcome::Refused,
            0,
            Some(why.clone()),
        );
        ErrorCode::InternalError(Some(format!("{REFUSED}{why}")))
    };
    let fail = |why: String, code: ErrorCode| {
        broker.report(
            ActivityInterface::Http,
            target.clone(),
            ActivityOutcome::Failed,
            0,
            Some(why),
        );
        code
    };
    // Before the grant is asked for: a request refused anyway raises no card. An account goes
    // only over TLS to one of its provider's API hosts, checked on each hop.
    let accounts = account_references(request.headers())
        .and_then(|a| check_hosts(&a, config.use_tls, &host, port).map(|()| a))
        .map_err(|e| refuse(e.sentence()))?;
    let in_clear_with_secret = !config.use_tls
        && request
            .headers()
            .values()
            .any(|v| v.to_str().ok().and_then(header_reference).is_some());
    if in_clear_with_secret && !loopback_host(&host) {
        return Err(refuse(clear_refusal(&host, port, None)));
    }
    // An account grant implies its API host for the requests that carry its reference; the
    // core refuses the token when the account is not granted, or the person's Blocked list
    // covers the host (the runner holds the Granted entries only).
    let mut granted = if accounts.is_empty() {
        granting(&broker.network(), Reach::Request(scheme), &host, port).cloned()
    } else {
        Some(implied_entry(&host))
    };
    if granted.is_none() {
        // Not listed: the access waits while the agent's approval level and the person answer
        // (wiki: Permissions and approval levels › 5, step ③).
        match broker.ask_grant(&origin_item(name, &host, port)).await {
            GrantAskAnswer::Granted => {
                granted = granting(&broker.network(), Reach::Request(scheme), &host, port).cloned();
            }
            GrantAskAnswer::Refused { message } => {
                // The answer was given: no card of the sandbox's own follows.
                return Err(refuse(message));
            }
            GrantAskAnswer::Unavailable => {}
        }
    }
    let Some(entry) = granted else {
        let why = format!("{name}://{host}:{port} is not in the plugin's network grant");
        broker.report_not_granted(ActivityInterface::Http, target.clone(), why.clone());
        return Err(ErrorCode::InternalError(Some(format!("{REFUSED}{why}"))));
    };
    resolve_headers(broker, request.headers_mut(), &host, &refuse, &fail).await?;
    // One budget from here to a connection ready to send: the grant and the secrets, which may
    // wait on the person, are not in it.
    let deadline = Instant::now() + config.connect_timeout;
    let (stream, address) = match timeout_at(deadline, dial(&entry.host, &host, port)).await {
        Err(_) => {
            return Err(fail(
                "connecting timed out".into(),
                ErrorCode::ConnectionTimeout,
            ));
        }
        Ok(Err(e @ DialError::Internal { .. })) => return Err(refuse(e.to_string())),
        Ok(Err(e @ DialError::NotFound(_))) => {
            return Err(fail(e.to_string(), ErrorCode::DestinationNotFound));
        }
        Ok(Err(e)) => return Err(fail(e.to_string(), ErrorCode::ConnectionRefused)),
        Ok(Ok(connected)) => connected,
    };
    // The name said loopback; the address it resolved to decides. Nothing was written yet.
    if in_clear_with_secret && !loopback_address(address.ip()) {
        drop(stream);
        return Err(refuse(clear_refusal(&host, port, Some(address.ip()))));
    }

    let (mut sender, worker) = if config.use_tls {
        let tls = match timeout_at(deadline, tls(&host, stream)).await {
            Err(_) => {
                return Err(fail(
                    format!("the TLS handshake with {host} timed out"),
                    ErrorCode::ConnectionTimeout,
                ));
            }
            Ok(tls) => tls.map_err(|why| fail(why, ErrorCode::TlsProtocolError))?,
        };
        handshake(TokioIo::new(tls), deadline).await
    } else {
        handshake(TokioIo::new(stream), deadline).await
    }
    .map_err(|code| fail(format!("{code:?}"), code))?;

    // The connection is to the origin: the request line holds only the path and query.
    let path = uri.path_and_query().map(|p| p.as_str()).unwrap_or("/");
    *request.uri_mut() = hyper::Uri::builder()
        .path_and_query(path)
        .build()
        .map_err(|_| ErrorCode::HttpRequestUriInvalid)?;
    let response = timeout(config.first_byte_timeout, sender.send_request(request))
        .await
        .map_err(|_| fail("no answer in time".into(), ErrorCode::ConnectionReadTimeout))?
        .map_err(|e| {
            let code = wasmtime_wasi_http::hyper_request_error(e);
            fail(format!("{code:?}"), code)
        })?;
    let (parts, body) = response.into_parts();
    // The provider refused the token: renewed before its next use (one report per account
    // every 30 s at most). The SDK retries a GET.
    if parts.status == hyper::StatusCode::UNAUTHORIZED {
        for account in &accounts {
            broker.account_rejected(account.target());
        }
    }
    let body = Counted {
        inner: body
            .map_err(wasmtime_wasi_http::hyper_response_error)
            .boxed(),
        bytes: 0,
        report: Some((broker.clone(), target.clone(), report_words(&accounts))),
    };
    Ok(IncomingResponse {
        resp: hyper::Response::from_parts(parts, body.boxed()),
        worker: Some(worker),
        between_bytes_timeout: config.between_bytes_timeout,
    })
}

/// Swaps each reference in `headers` for its value, the header then marked sensitive: a secret
/// (reported by [`Broker::resolve`]), or the token of an account, asked of the core for `host`
/// (whose scheme and host were checked already; the core checks the grant and the host again).
/// `refuse` and `fail` report the request and give the component's error. A value is in no
/// message: one that cannot be a header is named, never shown.
pub(crate) async fn resolve_headers(
    broker: &Arc<Broker>,
    headers: &mut hyper::HeaderMap,
    host: &str,
    refuse: &(dyn Fn(String) -> ErrorCode + Sync),
    fail: &(dyn Fn(String, ErrorCode) -> ErrorCode + Sync),
) -> Result<(), ErrorCode> {
    for (name, value) in headers.iter_mut() {
        let Ok(text) = value.to_str() else { continue };
        // A reference alone, or after a scheme word (`Bearer secret:git/token`), which stays.
        let Some((scheme, reference)) = header_reference(text) else {
            continue;
        };
        let (resolved, what) = if let Some((_, account)) = account_reference(text) {
            // A token is filled only as `Authorization: Bearer <token>`: an API that echoes a
            // header (`x-debug`, `set-cookie`…) would hand it back to the component.
            let bearer = scheme.trim().is_empty() || scheme.trim().eq_ignore_ascii_case("bearer");
            if name != hyper::header::AUTHORIZATION || !bearer {
                return Err(refuse(format!(
                    "an account's token goes only in the Authorization header, as \
                     `Bearer <token>`: not in {name}; nothing was sent"
                )));
            }
            let account = AccountReference::parse(account).map_err(|e| refuse(e.sentence()))?;
            let token = broker.account_token(&account, host).await.map_err(refuse)?;
            (format!("Bearer {token}"), "an account's token")
        } else {
            // `resolve` reports the secret's own refusal or read.
            // Not reported again as a refused request: one event, one line.
            let secret = broker
                .resolve(reference)
                .await
                .map_err(|why| ErrorCode::InternalError(Some(format!("{REFUSED}{why}"))))?;
            (format!("{scheme}{secret}"), "a secret")
        };
        let mut header = hyper::header::HeaderValue::from_str(&resolved).map_err(|_| {
            fail(
                format!("{what} is not a valid header value"),
                ErrorCode::HttpRequestHeaderSize(None),
            )
        })?;
        header.set_sensitive(true);
        *value = header;
    }
    Ok(())
}

/// Whether `host`, as the URL writes it, names this machine's loopback: `localhost` or a name
/// under it (RFC 6761), or a loopback address (`127.0.0.0/8`, `::1`, either mapped). A name is
/// only a first answer: the address it resolves to is checked again ([`loopback_address`]).
fn loopback_host(host: &str) -> bool {
    let bare = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return loopback_address(ip);
    }
    let name = bare.strip_suffix('.').unwrap_or(bare).to_ascii_lowercase();
    name == "localhost" || name.ends_with(".localhost")
}

/// Whether `ip` is a loopback address, an IPv4 one written as IPv6 (`::ffff:127.0.0.1`) included.
fn loopback_address(ip: IpAddr) -> bool {
    ip.to_canonical().is_loopback()
}

/// Why a request in clear that carries a secret is refused: to `host`, or to the address it
/// resolved to.
fn clear_refusal(host: &str, port: u16, resolved: Option<IpAddr>) -> String {
    let to = match resolved {
        Some(ip) => format!("http://{host}:{port}, which resolved to {ip},"),
        None => format!("http://{host}:{port}"),
    };
    format!(
        "a secret is sent only over https, or in clear to a loopback address: {to} is not one; \
         nothing was sent"
    )
}

/// An HTTP/1 connection over `io`, its driver in a task that ends with the response.
async fn handshake<T>(
    io: T,
    deadline: Instant,
) -> Result<
    (
        hyper::client::conn::http1::SendRequest<HyperOutgoingBody>,
        wasmtime_wasi::runtime::AbortOnDropJoinHandle<()>,
    ),
    ErrorCode,
>
where
    T: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static,
{
    let (sender, connection) = timeout_at(deadline, hyper::client::conn::http1::handshake(io))
        .await
        .map_err(|_| ErrorCode::ConnectionTimeout)?
        .map_err(wasmtime_wasi_http::hyper_request_error)?;
    let worker = tokio::spawn(async move {
        if let Err(e) = connection.await {
            eprintln!("runner: an HTTP connection ended: {e}");
        }
    });
    Ok((sender, worker.into()))
}

/// TLS to `host` over `stream`, checked against the web's root certificates (those
/// wasmtime-wasi-http's own client uses) for the name the grant allowed.
async fn tls(
    host: &str,
    stream: tokio::net::TcpStream,
) -> Result<tokio_rustls::client::TlsStream<tokio::net::TcpStream>, String> {
    let config = tls_config()?;
    let name = rustls::pki_types::ServerName::try_from(host.to_owned())
        .map_err(|e| format!("{host} is not a TLS name: {e}"))?;
    tokio_rustls::TlsConnector::from(config)
        .connect(name, stream)
        .await
        .map_err(|e| format!("TLS with {host}: {e}"))
}

/// The TLS client configuration, built at the first HTTPS request and shared by every one after
/// (redirects included): the roots and the provider never change while the runner runs, and a
/// runner serves one plugin, so this is once per broker.
fn tls_config() -> Result<Arc<rustls::ClientConfig>, String> {
    static CONFIG: OnceLock<Result<Arc<rustls::ClientConfig>, String>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let roots = rustls::RootCertStore {
                roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
            };
            let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
            let config = rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .map_err(|e| e.to_string())?
                .with_root_certificates(roots)
                .with_no_client_auth();
            Ok(Arc::new(config))
        })
        .clone()
}

/// A response body that counts what the component reads of it and reports the request once
/// it is dropped (read to its end or abandoned), with the accounts it used, if any.
struct Counted {
    inner: HyperIncomingBody,
    bytes: u64,
    report: Option<(Arc<Broker>, String, Option<String>)>,
}

impl Body for Counted {
    type Data = Bytes;
    type Error = ErrorCode;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, ErrorCode>>> {
        let polled = Pin::new(&mut self.inner).poll_frame(cx);
        if let Poll::Ready(Some(Ok(frame))) = &polled
            && let Some(data) = frame.data_ref()
        {
            self.bytes += data.len() as u64;
        }
        polled
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> hyper::body::SizeHint {
        self.inner.size_hint()
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        if let Some((broker, target, accounts)) = self.report.take() {
            broker.report(
                ActivityInterface::Http,
                target,
                ActivityOutcome::Allowed,
                self.bytes,
                accounts,
            );
        }
    }
}

#[cfg(test)]
#[path = "network_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "network_transport_tests.rs"]
mod transport_tests;

#[cfg(test)]
#[path = "network_account_tests.rs"]
mod account_tests;
