//! The authorize request and the checks of its callback (wiki: External MCP servers › OAuth
//! 2.1, Request, Checks): the address the browser opens (code flow, PKCE `S256`, the
//! `resource` parameter, a random `state`), and the pure function that reads the callback's
//! query: `state` byte-equal, the `iss` of RFC 9207 byte-equal with the issuer recorded, then an
//! `error` in words for the person, else the code. A mismatch shows nothing the response says.

use crate::OAuthError;
use crate::pkce::{code_challenge, new_state, new_verifier};
use crate::words::server_words;
use papote_core::link::LinkError;
use papote_core::secret_store::SecretText;
use url::Url;

/// The authorization server's endpoints a sign-in uses, however they were found (an MCP
/// server's discovery, a provider's catalogue).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    /// The authorization endpoint, which the browser opens.
    pub authorize: Url,
    /// Where the code is exchanged and the tokens refreshed.
    pub token: Url,
    /// The authorization server's issuer.
    pub issuer: String,
    /// Whether the issuer said it puts `iss` in its responses (RFC 9207).
    pub iss_in_response: bool,
}

/// What the browser opens, and what the callback and the token request are checked against.
/// Kept by the server for the one sign-in, in memory; the verifier is never shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizeRequest {
    /// The address to open in the browser: the authorization endpoint with its parameters.
    pub url: Url,
    /// The `state` sent; the callback must carry it back unchanged.
    pub state: String,
    /// The PKCE verifier, sent only to the token endpoint.
    pub verifier: SecretText,
    /// The issuer recorded from the metadata.
    pub issuer: String,
    /// Whether the issuer said it puts `iss` in its responses (RFC 9207).
    pub iss_in_response: bool,
    /// Where the code is exchanged.
    pub token_endpoint: Url,
    /// The client id sent.
    pub client_id: String,
    /// The `redirect_uri` sent, sent again with the code.
    pub redirect_uri: String,
    /// The `resource` sent: an MCP link's URL without a trailing slash.
    pub resource: String,
    /// The scopes asked for; empty when none was.
    pub scopes: Vec<String>,
}

impl AuthorizeRequest {
    /// The request of a sign-in at `endpoints`, for `client_id`, back to `redirect_uri`, for
    /// `resource`, asking for `scopes`. A new verifier and state each time.
    pub fn new(
        endpoints: &Endpoints,
        client_id: String,
        redirect_uri: String,
        resource: String,
        scopes: Vec<String>,
    ) -> Result<Self, OAuthError> {
        let verifier = new_verifier()?;
        let state = new_state()?;
        let mut url = endpoints.authorize.clone();
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("response_type", "code")
                .append_pair("client_id", &client_id)
                .append_pair("redirect_uri", &redirect_uri)
                .append_pair("code_challenge", &code_challenge(verifier.expose()))
                .append_pair("code_challenge_method", "S256")
                .append_pair("state", &state)
                .append_pair("resource", &resource);
            if !scopes.is_empty() {
                query.append_pair("scope", &scopes.join(" "));
            }
        }
        Ok(Self {
            url,
            state,
            verifier,
            issuer: endpoints.issuer.clone(),
            iss_in_response: endpoints.iss_in_response,
            token_endpoint: endpoints.token.clone(),
            client_id,
            redirect_uri,
            resource,
            scopes,
        })
    }
}

/// What a callback that does not belong to this sign-in is refused with: nothing of it shown.
pub const CALLBACK_MISMATCH: &str =
    "the browser's answer does not belong to this sign-in, so Papote ignored it: sign in again";

/// The code of a callback whose query is `query` (without the `?`), once it passed the checks
/// against `request`: `state`, then `iss`, then an `error`. The code is secret: it goes only
/// to the token endpoint.
pub fn check_callback(request: &AuthorizeRequest, query: &str) -> Result<SecretText, LinkError> {
    let mismatch = || LinkError::Failed(CALLBACK_MISMATCH.into());
    let mut params: Vec<(String, String)> = Vec::new();
    for (name, value) in url::form_urlencoded::parse(query.as_bytes()) {
        if params.iter().any(|(n, _)| *n == name) {
            return Err(mismatch());
        }
        params.push((name.into_owned(), value.into_owned()));
    }
    let get = |name: &str| {
        params
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    };
    if get("state").map(str::as_bytes) != Some(request.state.as_bytes()) {
        return Err(mismatch());
    }
    match get("iss") {
        Some(iss) if iss.as_bytes() != request.issuer.as_bytes() => return Err(mismatch()),
        None if request.iss_in_response => return Err(mismatch()),
        _ => {}
    }
    if let Some(error) = get("error") {
        return Err(LinkError::Failed(match error {
            "access_denied" => "the sign-in was cancelled in the browser".into(),
            other => {
                let said = match get("error_description") {
                    Some(text) => format!("{other}: {text}"),
                    None => other.to_owned(),
                };
                format!(
                    "the authorization server refused the sign-in: {}",
                    server_words(&said)
                )
            }
        }));
    }
    get("code")
        .filter(|c| !c.is_empty())
        .map(SecretText::new)
        .ok_or_else(|| {
            LinkError::Failed("the browser's answer holds no code: sign in again".into())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(iss_in_response: bool) -> Endpoints {
        let url = |t: &str| Url::parse(t).unwrap();
        Endpoints {
            authorize: url("https://auth.example/authorize?tenant=a"),
            token: url("https://auth.example/token"),
            issuer: "https://auth.example".into(),
            iss_in_response,
        }
    }

    fn request(iss_in_response: bool) -> AuthorizeRequest {
        AuthorizeRequest::new(
            &found(iss_in_response),
            "papote-1".into(),
            "http://127.0.0.1:5123/callback".into(),
            "https://mcp.example/mcp".into(),
            vec!["read".into(), "write".into()],
        )
        .unwrap()
    }

    fn query(pairs: &[(&str, &str)]) -> String {
        url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs)
            .finish()
    }

    #[test]
    fn the_authorize_address_carries_every_parameter() {
        let r = request(false);
        let pairs: Vec<(String, String)> = r.url.query_pairs().into_owned().collect();
        let get = |n: &str| pairs.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
        assert_eq!(get("tenant"), Some("a"), "the endpoint's own query is kept");
        assert_eq!(get("response_type"), Some("code"));
        assert_eq!(get("client_id"), Some("papote-1"));
        assert_eq!(get("redirect_uri"), Some("http://127.0.0.1:5123/callback"));
        assert_eq!(get("code_challenge_method"), Some("S256"));
        assert_eq!(
            get("code_challenge"),
            Some(code_challenge(r.verifier.expose()).as_str())
        );
        assert_eq!(get("state"), Some(r.state.as_str()));
        assert_eq!(get("resource"), Some("https://mcp.example/mcp"));
        assert_eq!(get("scope"), Some("read write"));
        assert!(
            !r.url.as_str().contains(r.verifier.expose()),
            "never the verifier"
        );
        let none = AuthorizeRequest::new(&found(false), "c".into(), "r".into(), "s".into(), vec![])
            .unwrap();
        assert!(!none.url.query_pairs().any(|(k, _)| k == "scope"));
    }

    #[test]
    fn a_callback_is_checked_before_its_code_is_used() {
        let r = request(false);
        let ok = query(&[
            ("code", "c-1"),
            ("state", &r.state),
            ("iss", "https://auth.example"),
        ]);
        assert_eq!(check_callback(&r, &ok).unwrap().expose(), "c-1");
        let no_iss = query(&[("code", "c-1"), ("state", &r.state)]);
        assert!(check_callback(&r, &no_iss).is_ok(), "iss not promised");

        let mismatch = Err(LinkError::Failed(CALLBACK_MISMATCH.into()));
        let wrong_state = query(&[("code", "c-1"), ("state", "other"), ("error", "x")]);
        assert_eq!(check_callback(&r, &wrong_state), mismatch);
        let wrong_iss = query(&[("code", "c"), ("state", &r.state), ("iss", "https://evil")]);
        assert_eq!(check_callback(&r, &wrong_iss), mismatch);
        let twice = format!("{ok}&state=x");
        assert_eq!(check_callback(&r, &twice), mismatch);
        assert_eq!(check_callback(&request(true), &no_iss), mismatch);

        let denied = query(&[("error", "access_denied"), ("state", &r.state)]);
        assert_eq!(
            check_callback(&r, &denied),
            Err(LinkError::Failed(
                "the sign-in was cancelled in the browser".into()
            ))
        );
        let other = query(&[("error", "server_error"), ("state", &r.state)]);
        let words = check_callback(&r, &other).unwrap_err().to_string();
        assert!(
            words.ends_with("refused the sign-in: server_error"),
            "{words}"
        );
        let no_code = query(&[("state", &r.state)]);
        assert!(check_callback(&r, &no_code).is_err());
    }
}
