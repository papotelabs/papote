//! How the OAuth flow reaches the addresses an outside server names (wiki: External MCP servers
//! › OAuth 2.1, Network rules): metadata documents, the registration and token endpoints. Every
//! one is untrusted: it must be `https`, its host a public address (a literal one judged here,
//! a name judged at each connection by the pinned dial, [`crate::pinned`]), and it **never**
//! gets a link's local-address confirmation, so a document naming `http://127.0.0.1:…` or a
//! private address is refused. No redirect is followed, a reply is held to
//! [`MAX_METADATA_BODY`] and each request to [`FLOW_TIMEOUT`].

use crate::OAuthError;
use crate::pinned::{http_client, read_capped, send_fault};
use crate::words::server_words;
use papote_core::link::check::check_address;
use papote_core::secret_store::SecretText;
use reqwest::header;
use serde_json::Value;
use std::net::IpAddr;
use std::time::Duration;
use url::{Host, Url};

/// Longest reply of a metadata document, a registration or a token endpoint.
pub const MAX_METADATA_BODY: usize = 64 * 1024;
/// Longest wait for one request of the flow, connecting included.
pub const FLOW_TIMEOUT: Duration = Duration::from_secs(10);

/// The way to the flow's addresses. Cheap to clone; a client is made for each request, the
/// flow's requests being few.
#[derive(Debug, Clone, Default)]
pub struct OAuthNet {
    /// The one address of this computer the tests' fake servers listen on: `http` to it is let
    /// through. Always `None` outside tests.
    loopback: Option<IpAddr>,
}

/// A reply of the flow: its status and its body as JSON (`Null` when it is not JSON).
#[derive(Debug)]
pub struct FlowReply {
    /// The HTTP status.
    pub status: u16,
    /// The body read as JSON.
    pub body: Value,
}

impl OAuthNet {
    /// The strict way: `https` and public addresses only.
    pub fn new() -> Self {
        Self::default()
    }

    /// A way that also reaches `http://127.0.0.1`, for the fake servers of the tests (this
    /// crate's, and its callers' with the `test-support` feature).
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_tests() -> Self {
        Self {
            loopback: Some(IpAddr::from([127, 0, 0, 1])),
        }
    }

    /// Whether `url` may be fetched by the flow, in words for the person when not.
    pub fn check(&self, url: &Url) -> Result<(), OAuthError> {
        check_flow_url(url, self.loopback).map_err(OAuthError::Words)
    }

    /// `GET url`, `Accept: application/json`.
    pub async fn get(&self, url: &Url) -> Result<FlowReply, OAuthError> {
        self.check(url)?;
        let request = self
            .client()?
            .get(url.as_str())
            .header(header::ACCEPT, "application/json");
        self.send(request).await
    }

    /// `POST url` with a form body of `pairs`.
    pub async fn post_form(
        &self,
        url: &Url,
        pairs: &[(&str, &str)],
    ) -> Result<FlowReply, OAuthError> {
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
    pub async fn post_json(&self, url: &Url, body: &Value) -> Result<FlowReply, OAuthError> {
        self.check(url)?;
        let request = self
            .client()?
            .post(url.as_str())
            .header(header::ACCEPT, "application/json")
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.to_string());
        self.send(request).await
    }

    /// `GET url` with `Authorization: Bearer <token>`, the header marked sensitive: a
    /// provider's identity endpoint, called with the token just received.
    pub async fn get_bearer(&self, url: &Url, token: &SecretText) -> Result<FlowReply, OAuthError> {
        self.check(url)?;
        let request = self
            .client()?
            .get(url.as_str())
            .header(header::ACCEPT, "application/json")
            .header(header::AUTHORIZATION, bearer(token)?);
        self.send(request).await
    }

    /// `DELETE url` with `Authorization: Bearer <token>`, the header marked sensitive: a
    /// provider's revoke that is not RFC 7009 (Meta's `DELETE /me/permissions`).
    pub async fn delete_bearer(
        &self,
        url: &Url,
        token: &SecretText,
    ) -> Result<FlowReply, OAuthError> {
        self.check(url)?;
        let request = self
            .client()?
            .delete(url.as_str())
            .header(header::ACCEPT, "application/json")
            .header(header::AUTHORIZATION, bearer(token)?);
        self.send(request).await
    }

    fn client(&self) -> Result<reqwest::Client, OAuthError> {
        http_client(self.loopback, FLOW_TIMEOUT)
    }

    async fn send(&self, request: reqwest::RequestBuilder) -> Result<FlowReply, OAuthError> {
        let work = async {
            let response = request.send().await.map_err(|e| flow_fault(&e))?;
            let status = response.status();
            if status.is_redirection() {
                return Err(OAuthError::Words(format!(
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
            .unwrap_or(Err(OAuthError::Timeout(FLOW_TIMEOUT)))
    }
}

/// The `Authorization` value of `token`, marked sensitive so it is never shown by a `Debug` of
/// the request. Its words never quote the token.
fn bearer(token: &SecretText) -> Result<header::HeaderValue, OAuthError> {
    let mut value = header::HeaderValue::from_str(&format!("Bearer {}", token.expose()))
        .map_err(|_| OAuthError::Words("the access token cannot be sent as a header".into()))?;
    value.set_sensitive(true);
    Ok(value)
}

/// A failed send, the address rules' refusal included, never offered for confirming: the
/// flow's addresses get no local-address confirmation.
fn flow_fault(error: &reqwest::Error) -> OAuthError {
    match send_fault(error) {
        OAuthError::LocalAddress { words, .. } | OAuthError::Refused(words) => OAuthError::Words(
            format!("the sign-in cannot use it: {words}; a sign-in only reaches public addresses"),
        ),
        other => other,
    }
}

/// Whether the flow may fetch `url`: `https`, no user or password, no fragment, and a literal
/// host public (or, in tests, `loopback`, over `http` too).
pub fn check_flow_url(url: &Url, loopback: Option<IpAddr>) -> Result<(), String> {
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
pub fn oauth_error(body: &Value) -> Option<String> {
    let error = body.get("error").and_then(Value::as_str)?;
    let described = body.get("error_description").and_then(Value::as_str);
    Some(match described {
        Some(text) => server_words(&format!("{error}: {text}")),
        None => server_words(error),
    })
}
