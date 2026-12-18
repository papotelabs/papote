//! The client id a sign-in uses (wiki: External MCP servers › OAuth 2.1, Registration): the one
//! the person typed for the link (**Advanced**), else one got by dynamic registration
//! (RFC 7591) when the authorization server offers it, else none, and the sign-in stops with
//! words for the person. Papote registers as a public client (`token_endpoint_auth_method:
//! none`) and keeps no client secret.

use super::discovery::AuthServerMetadata;
use crate::fault::Fault;
use papote_core::link::Link;
use papote_oauth::net::{OAuthNet, oauth_error};
use serde_json::{Value, json};

/// What a sign-in says when the server offers no registration and no client id was typed.
pub const NEEDS_CLIENT_ID: &str = "this server needs a client id: ask its owner for one";

/// Longest client id accepted from a registration.
const MAX_CLIENT_ID: usize = 1024;

/// The client id to sign `link` in with at `server`, registering Papote with `redirect_uri`
/// when the person typed none. A registration is made at each sign-in: its redirect address
/// holds the port of this sign-in's listener.
pub(crate) async fn client_id(
    net: &OAuthNet,
    link: &Link,
    server: &AuthServerMetadata,
    redirect_uri: &str,
) -> Result<String, Fault> {
    if let Some(typed) = &link.client_id {
        return Ok(typed.clone());
    }
    let Some(endpoint) = &server.registration_endpoint else {
        return Err(Fault::Words(NEEDS_CLIENT_ID.into()));
    };
    let asked = json!({
        "client_name": "Papote",
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    let reply = net.post_json(endpoint, &asked).await?;
    if !(200..300).contains(&reply.status) {
        let why = oauth_error(&reply.body).unwrap_or_else(|| format!("{}", reply.status));
        return Err(Fault::Words(format!(
            "the authorization server refused to register Papote: {why}"
        )));
    }
    reply
        .body
        .get("client_id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty() && id.len() <= MAX_CLIENT_ID)
        .filter(|id| id.chars().all(|c| c.is_ascii_graphic()))
        .map(str::to_owned)
        .ok_or_else(|| {
            Fault::Words("the authorization server's registration gave no usable client id".into())
        })
}
