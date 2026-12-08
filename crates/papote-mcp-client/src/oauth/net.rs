//! How the OAuth flow reaches the addresses an outside server names (wiki: External MCP servers
//! › OAuth 2.1, Network rules): the resource metadata, the authorization server's metadata, its
//! registration and token endpoints. Every one is untrusted: it must be `https`, its host a
//! public address (a literal one judged here, a name judged at each connection by the pinned
//! dial, [`crate::pinned`]), and it **never** gets the link's local-address confirmation, so a
//! metadata document naming `http://127.0.0.1:…` or a private address is refused. No redirect
//! is followed, a reply is held to [`MAX_METADATA_BODY`] and each request to [`FLOW_TIMEOUT`].

use crate::fault::{Fault, server_words};
use crate::limits::Limits;
use crate::pinned::{http_client, send_fault};
use crate::transport::read_capped;
use papote_core::link::check::check_address;
use reqwest::header;
use serde_json::Value;
use std::net::IpAddr;
use std::time::Duration;
use url::{Host, Url};

/// Longest reply of a metadata document, a registration or a token endpoint.
pub(crate) const MAX_METADATA_BODY: usize = 64 * 1024;
/// Longest wait for one request of the flow, connecting included.
pub(crate) const FLOW_TIMEOUT: Duration = Duration::from_secs(10);

/// The way to the flow's addresses. Cheap to clone; a client is made for each request, the
/// flow's requests being few.
#[derive(Debug, Clone, Default)]
pub(crate) struct OAuthNet {
    /// The one address of this computer the tests' fake servers listen on: `http` to it is let
    /// through. Always `None` outside the crate's tests.
    loopback: Option<IpAddr>,
}

/// A reply of the flow: its status and its body as JSON (`Null` when it is not JSON).
pub(crate) struct FlowReply {
    pub(crate) status: u16,
    pub(crate) body: Value,
}

impl OAuthNet {
    /// The strict way: `https` and public addresses only.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// A way that also reaches `http://127.0.0.1`, for the fake servers of the tests.
    #[cfg(test)]
    pub(crate) fn for_tests() -> Self {
        Self {
            loopback: Some(IpAddr::from([127, 0, 0, 1])),
        }
    }

    /// Whether `url` may be fetched by the flow, in words for the person when not.
    pub(crate) fn check(&self, url: &Url) -> Result<(), Fault> {
        check_flow_url(url, self.loopback).map_err(Fault::Words)
    }

    /// `GET url`, `Accept: application/json`.
    pub(crate) async fn get(&self, url: &Url) -> Result<FlowReply, Fault> {
        self.check(url)?;
        let request = self
            .client()?
            .get(url.as_str())
            .header(header::ACCEPT, "application/json");
        self.send(request).await
    }

    /// `POST url` with a form body of `pairs`.
    pub(crate) async fn post_form(
        &self,
        url: &Url,
        pairs: &[(&str, &str)],
    ) -> Result<FlowReply, Fault> {
        self.check(url)?;
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs)
            .finish();
        let request = self
            .client()?
            .post(url.as_str())
            .header(header::ACCEPT, "application/json")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body);
        self.send(request).await
    }

    /// `POST url` with `body` as JSON.
    pub(crate) async fn post_json(&self, url: &Url, body: &Value) -> Result<FlowReply, Fault> {
        self.check(url)?;
        let request = self
            .client()?
            .post(url.as_str())
            .header(header::ACCEPT, "application/json")
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.to_string());
        self.send(request).await
    }

    fn client(&self) -> Result<reqwest::Client, Fault> {
        let limits = Limits {
            connect: FLOW_TIMEOUT,
            ..Limits::default()
        };
        http_client(self.loopback, &limits)
    }

    async fn send(&self, request: reqwest::RequestBuilder) -> Result<FlowReply, Fault> {
        let work = async {
            let response = request.send().await.map_err(|e| flow_fault(&e))?;
            let status = response.status();
            if status.is_redirection() {
                return Err(Fault::Words(format!(
                    "the sign-in's server redirected ({}): Papote follows no redirect",
                    status.as_u16()
                )));
            }
            let body = read_capped(response, MAX_METADATA_BODY).await?;
            Ok(FlowReply {
                status: status.as_u16(),
                body: serde_json::from_slice(&body).unwrap_or(Value::Null),
            })
        };
        tokio::time::timeout(FLOW_TIMEOUT, work)
            .await
            .unwrap_or(Err(Fault::Timeout(FLOW_TIMEOUT)))
    }
}

/// A failed send, the address rules' refusal included, never offered for confirming: the
/// flow's addresses get no local-address confirmation.
fn flow_fault(error: &reqwest::Error) -> Fault {
    match send_fault(error) {
        Fault::LocalAddress { words, .. } | Fault::Refused(words) => Fault::Words(format!(
            "the sign-in cannot use it: {words}; a sign-in only reaches public addresses"
        )),
        other => other,
    }
}

/// Whether the flow may fetch `url`: `https`, no user or password, no fragment, and a literal
/// host public (or, in tests, `loopback`, over `http` too).
pub(crate) fn check_flow_url(url: &Url, loopback: Option<IpAddr>) -> Result<(), String> {
    let shown = server_words(url.as_str());
    let local_http = url.scheme() == "http" && loopback.is_some();
    if url.scheme() != "https" && !local_http {
        return Err(format!(
            "the sign-in names {shown}, which is not an https address: Papote refuses it"
        ));
    }
    if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return Err(format!(
            "the sign-in names {shown}, an address with a user, a password or a fragment: \
             Papote refuses it"
        ));
    }
    let literal = match url.host() {
        Some(Host::Ipv4(v4)) => Some(IpAddr::V4(v4)),
        Some(Host::Ipv6(v6)) => Some(IpAddr::V6(v6)),
        Some(Host::Domain(_)) => None,
        None => return Err(format!("the sign-in names {shown}, which has no host")),
    };
    if let Some(address) = literal {
        check_address(address, loopback).map_err(|_| {
            format!(
                "the sign-in names {shown}, an address on this computer or your network: a \
                 sign-in only reaches public addresses"
            )
        })?;
    }
    Ok(())
}

/// The OAuth error of a reply (`error`, and `error_description` when given), in the server's
/// words made safe; `None` when it names none.
pub(crate) fn oauth_error(body: &Value) -> Option<String> {
    let error = body.get("error").and_then(Value::as_str)?;
    let described = body.get("error_description").and_then(Value::as_str);
    Some(match described {
        Some(text) => server_words(&format!("{error}: {text}")),
        None => server_words(error),
    })
}
