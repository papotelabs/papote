//! Discovery (wiki: External MCP servers › OAuth 2.1): the server's protected resource metadata
//! (RFC 9728), from the challenge's `resource_metadata` or else its well-known addresses (the
//! path-aware one, then the root one), names its authorization server; that server's metadata
//! is read by RFC 8414 and by OpenID Connect discovery, both tried. Every address is fetched
//! through [`OAuthNet`]: `https`, public, no redirect.

use crate::fault::{Fault, server_words};
use papote_oauth::Endpoints;
use papote_oauth::net::{FlowReply, OAuthNet};
use serde_json::Value;
use url::Url;

/// What the protected resource says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceMetadata {
    /// The first of its `authorization_servers`: the issuer Papote signs in with.
    pub authorization_server: Url,
    /// Its `scopes_supported`.
    pub scopes_supported: Vec<String>,
}

/// An authorization server's metadata, as far as Papote uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthServerMetadata {
    /// Its `issuer`, as written: the `iss` of a callback is compared with it byte for byte.
    pub issuer: String,
    /// Where the browser goes to sign in.
    pub authorization_endpoint: Url,
    /// Where codes and refresh tokens are exchanged.
    pub token_endpoint: Url,
    /// Where Papote registers itself (RFC 7591), when it offers that.
    pub registration_endpoint: Option<Url>,
    /// Its `scopes_supported`.
    pub scopes_supported: Vec<String>,
    /// `authorization_response_iss_parameter_supported` (RFC 9207): a callback without `iss`
    /// is then refused.
    pub iss_in_response: bool,
}

impl AuthServerMetadata {
    /// The endpoints a sign-in at this server uses.
    pub fn endpoints(&self) -> Endpoints {
        Endpoints {
            authorize: self.authorization_endpoint.clone(),
            token: self.token_endpoint.clone(),
            issuer: self.issuer.clone(),
            iss_in_response: self.iss_in_response,
        }
    }
}

/// Both documents of one server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discovered {
    /// The resource's.
    pub resource: ResourceMetadata,
    /// Its authorization server's.
    pub server: AuthServerMetadata,
}

/// Reads the metadata of the server at `server_url`, starting from `resource_metadata` (the
/// challenge's) when there is one.
pub(crate) async fn discover(
    net: &OAuthNet,
    server_url: &str,
    resource_metadata: Option<&Url>,
) -> Result<Discovered, Fault> {
    let server = Url::parse(server_url).map_err(|_| Fault::Words("not an address".into()))?;
    let resource = resource_metadata_of(net, &server, resource_metadata).await?;
    let auth = auth_server_metadata(net, &resource.authorization_server).await?;
    Ok(Discovered {
        resource,
        server: auth,
    })
}

/// The resource metadata: the challenge's address first, then the well-known ones.
async fn resource_metadata_of(
    net: &OAuthNet,
    server: &Url,
    named: Option<&Url>,
) -> Result<ResourceMetadata, Fault> {
    let mut tried = named.into_iter().cloned().collect::<Vec<_>>();
    tried.extend(well_known(server, "oauth-protected-resource"));
    let body = first_document(net, &tried, "protected resource metadata").await?;
    read_resource(&body, server)
}

/// The well-known addresses of `name` for `base`: with `base`'s path inserted after the
/// well-known part when it has one (RFC 8414 § 3.1, RFC 9728 § 3.1), then at the root.
pub(crate) fn well_known(base: &Url, name: &str) -> Vec<Url> {
    let path = base.path().trim_end_matches('/');
    let mut origin = base.clone();
    origin.set_query(None);
    origin.set_fragment(None);
    let at = |p: &str| {
        let mut url = origin.clone();
        url.set_path(p);
        url
    };
    let mut found = Vec::new();
    if !path.is_empty() {
        found.push(at(&format!("/.well-known/{name}{path}")));
    }
    found.push(at(&format!("/.well-known/{name}")));
    found
}

/// The authorization server's addresses to try: RFC 8414's, then OpenID's inserted and
/// appended forms.
pub(crate) fn auth_server_addresses(issuer: &Url) -> Vec<Url> {
    let path = issuer.path().trim_end_matches('/');
    let mut found = well_known(issuer, "oauth-authorization-server");
    found.truncate(1);
    if path.is_empty() {
        found.extend(well_known(issuer, "openid-configuration"));
    } else {
        found.extend(
            well_known(issuer, "openid-configuration")
                .into_iter()
                .take(1),
        );
        let mut appended = issuer.clone();
        appended.set_path(&format!("{path}/.well-known/openid-configuration"));
        found.push(appended);
    }
    found
}

/// The first of `urls` that answers a JSON object. A refusal by the address rules (or a
/// timeout, a network failure) ends the search: a sign-in never falls back past it.
async fn first_document(net: &OAuthNet, urls: &[Url], what: &str) -> Result<Value, Fault> {
    for url in urls {
        match net.get(url).await? {
            FlowReply { status, body } if (200..300).contains(&status) && body.is_object() => {
                return Ok(body);
            }
            _ => continue,
        }
    }
    let shown: Vec<String> = urls.iter().map(|u| server_words(u.as_str())).collect();
    Err(Fault::Words(format!(
        "the server publishes no {what}: Papote tried {}",
        shown.join(", ")
    )))
}

fn read_resource(body: &Value, server: &Url) -> Result<ResourceMetadata, Fault> {
    let resource = body
        .get("resource")
        .and_then(Value::as_str)
        .ok_or_else(|| Fault::Words("the server's metadata names no resource".into()))?;
    if !covers(resource, server) {
        return Err(Fault::Words(format!(
            "the server's metadata is for {}, not for this link's address",
            server_words(resource)
        )));
    }
    let first = body
        .get("authorization_servers")
        .and_then(Value::as_array)
        .and_then(|list| list.first())
        .and_then(Value::as_str)
        .ok_or_else(|| {
            Fault::Words("the server's metadata names no authorization server".into())
        })?;
    Ok(ResourceMetadata {
        authorization_server: address(first, "authorization server")?,
        scopes_supported: strings(body, "scopes_supported"),
    })
}

/// Whether the metadata's `resource` is the server's address or a part of it above (the same
/// origin, a path that is a whole-segment beginning of the server's): servers often name
/// their origin. Trailing slashes do not count.
fn covers(resource: &str, server: &Url) -> bool {
    let resource = resource.trim_end_matches('/');
    let server = server.as_str().trim_end_matches('/');
    server == resource
        || server
            .strip_prefix(resource)
            .is_some_and(|rest| rest.starts_with('/'))
}

async fn auth_server_metadata(net: &OAuthNet, issuer: &Url) -> Result<AuthServerMetadata, Fault> {
    let tried = auth_server_addresses(issuer);
    let body = first_document(net, &tried, "authorization server metadata").await?;
    read_auth_server(&body, issuer)
}

fn read_auth_server(body: &Value, issuer: &Url) -> Result<AuthServerMetadata, Fault> {
    let named = body
        .get("issuer")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if named.trim_end_matches('/') != issuer.as_str().trim_end_matches('/') {
        return Err(Fault::Words(format!(
            "the authorization server's metadata names another issuer ({}): Papote refuses it",
            server_words(named)
        )));
    }
    let endpoint = |key: &str| {
        let text = body.get(key).and_then(Value::as_str).ok_or_else(|| {
            Fault::Words(format!("the authorization server's metadata has no {key}"))
        })?;
        address(text, key)
    };
    let methods = body
        .get("code_challenge_methods_supported")
        .and_then(Value::as_array);
    if !methods.is_some_and(|m| m.iter().any(|v| v.as_str() == Some("S256"))) {
        return Err(Fault::Words(
            "the authorization server does not offer PKCE with S256, which Papote needs".into(),
        ));
    }
    let registration = match body.get("registration_endpoint").and_then(Value::as_str) {
        Some(text) => Some(address(text, "registration_endpoint")?),
        None => None,
    };
    Ok(AuthServerMetadata {
        issuer: named.to_owned(),
        authorization_endpoint: endpoint("authorization_endpoint")?,
        token_endpoint: endpoint("token_endpoint")?,
        registration_endpoint: registration,
        scopes_supported: strings(body, "scopes_supported"),
        iss_in_response: body
            .get("authorization_response_iss_parameter_supported")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

/// An address a document names; its rules are judged when it is fetched or opened.
fn address(text: &str, what: &str) -> Result<Url, Fault> {
    Url::parse(text).map_err(|_| {
        Fault::Words(format!(
            "the server's metadata gives a {what} that is not an address: {}",
            server_words(text)
        ))
    })
}

fn strings(body: &Value, key: &str) -> Vec<String> {
    body.get(key)
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn strs(urls: Vec<Url>) -> Vec<String> {
        urls.into_iter().map(String::from).collect()
    }

    #[test]
    fn well_known_addresses_take_the_path_then_the_root() {
        assert_eq!(
            strs(well_known(
                &url("https://mcp.example/v1/mcp/"),
                "oauth-protected-resource"
            )),
            [
                "https://mcp.example/.well-known/oauth-protected-resource/v1/mcp",
                "https://mcp.example/.well-known/oauth-protected-resource",
            ]
        );
        assert_eq!(
            strs(well_known(
                &url("https://mcp.example"),
                "oauth-protected-resource"
            )),
            ["https://mcp.example/.well-known/oauth-protected-resource"]
        );
        assert_eq!(
            strs(auth_server_addresses(&url("https://auth.example/tenant1"))),
            [
                "https://auth.example/.well-known/oauth-authorization-server/tenant1",
                "https://auth.example/.well-known/openid-configuration/tenant1",
                "https://auth.example/tenant1/.well-known/openid-configuration",
            ]
        );
        assert_eq!(
            strs(auth_server_addresses(&url("https://auth.example/"))),
            [
                "https://auth.example/.well-known/oauth-authorization-server",
                "https://auth.example/.well-known/openid-configuration",
            ]
        );
    }

    #[test]
    fn the_resource_named_must_cover_the_server() {
        let server = url("https://mcp.example/v1/mcp");
        assert!(covers("https://mcp.example/v1/mcp/", &server));
        assert!(covers("https://mcp.example", &server));
        assert!(covers("https://mcp.example/v1", &server));
        assert!(!covers("https://mcp.example/v", &server));
        assert!(!covers("https://other.example", &server));
    }

    #[test]
    fn resource_metadata_needs_a_matching_resource() {
        let server = url("https://mcp.example/v1/mcp");
        let ok = serde_json::json!({
            "resource": "https://mcp.example/v1/mcp",
            "authorization_servers": ["https://auth.example"],
        });
        assert_eq!(
            read_resource(&ok, &server).unwrap().authorization_server,
            url("https://auth.example")
        );
        let missing = serde_json::json!({"authorization_servers": ["https://auth.example"]});
        assert!(read_resource(&missing, &server).is_err());
        let other = serde_json::json!({
            "resource": "https://other.example",
            "authorization_servers": ["https://auth.example"],
        });
        assert!(read_resource(&other, &server).is_err());
    }

    #[test]
    fn auth_server_metadata_needs_s256() {
        let issuer = url("https://auth.example");
        let doc = |methods: Option<Value>| {
            let mut body = serde_json::json!({
                "issuer": "https://auth.example",
                "authorization_endpoint": "https://auth.example/authorize",
                "token_endpoint": "https://auth.example/token",
            });
            if let Some(m) = methods {
                body["code_challenge_methods_supported"] = m;
            }
            body
        };
        let ok = read_auth_server(&doc(Some(serde_json::json!(["plain", "S256"]))), &issuer);
        assert!(ok.is_ok());
        assert!(read_auth_server(&doc(None), &issuer).is_err());
        assert!(read_auth_server(&doc(Some(serde_json::json!(["plain"]))), &issuer).is_err());
    }
}
