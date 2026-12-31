//! A fake OAuth world on one `127.0.0.1` server, for the OAuth tests: an MCP endpoint at
//! `/mcp`, its protected resource metadata, an authorization server (issuer: the server's own
//! address) with its metadata, registration and token endpoints. What each part answers is the
//! test's to choose ([`World`]); the addresses are written from the request's `Host`.

use super::server::{Answer, FakeServer, Seen};
use super::*;
use crate::oauth::SignInChallenge;
use papote_core::link::OAuthTokens;
use papote_core::link::id::LinkSecret;
use papote_core::link::oauth::{read_tokens, save_tokens};
use papote_core::link::{LinkSecrets, McpClient};
use papote_core::time::Timestamp;
use std::future::Future;

type Handler = Arc<dyn Fn(&Seen) -> Answer + Send + Sync>;

/// What the fake world answers.
#[derive(Clone)]
pub struct World {
    /// The protected resource metadata is only at the root well-known address.
    pub resource_at_root_only: bool,
    /// The authorization server's metadata is only at OpenID's address.
    pub openid_only: bool,
    /// It offers dynamic registration.
    pub registration: bool,
    /// What the metadata names as the authorization server; `None` for the server itself.
    pub authorization_server: Option<String>,
    /// The `WWW-Authenticate` of a `401`, `{base}` replaced with the server's address.
    pub challenge: String,
    /// The MCP endpoint's answer to a request that carries a token.
    pub mcp: Handler,
    /// The token endpoint's answer.
    pub token: Handler,
}

impl Default for World {
    fn default() -> Self {
        Self {
            resource_at_root_only: false,
            openid_only: false,
            registration: true,
            authorization_server: None,
            challenge: r#"Bearer resource_metadata="{base}/.well-known/oauth-protected-resource/mcp", scope="read""#.into(),
            mcp: Arc::new(|seen| accept_token(seen, "at-1")),
            token: Arc::new(|_| tokens("at-1", Some("rt-1"), Some(3600))),
        }
    }
}

/// `http://127.0.0.1:<port>`, from the request.
pub fn base(seen: &Seen) -> String {
    format!("http://{}", seen.header("host").unwrap_or_default())
}

/// A token endpoint's success.
pub fn tokens(access: &str, refresh: Option<&str>, expires_in: Option<u64>) -> Answer {
    let mut body = json!({ "access_token": access, "token_type": "Bearer", "scope": "read" });
    if let Some(r) = refresh {
        body["refresh_token"] = json!(r);
    }
    if let Some(e) = expires_in {
        body["expires_in"] = json!(e);
    }
    Answer::Json(200, body, Vec::new())
}

/// The MCP endpoint: a modern `tools/list` answer for `Bearer <access>`, a `401` otherwise.
pub fn accept_token(seen: &Seen, access: &str) -> Answer {
    if seen.header("authorization") == Some(format!("Bearer {access}").as_str()) {
        result(seen, one_tool())
    } else {
        unauthorized(seen, r#"Bearer error="invalid_token""#)
    }
}

/// A `401` with `challenge`.
pub fn unauthorized(seen: &Seen, challenge: &str) -> Answer {
    let challenge = challenge.replace("{base}", &base(seen));
    Answer::Json(401, json!({}), vec![("www-authenticate", challenge)])
}

impl World {
    /// The server answering as this world says.
    pub async fn start(self) -> FakeServer {
        FakeServer::start(move |seen| self.answer(seen)).await
    }

    fn answer(&self, seen: &Seen) -> Answer {
        let base = base(seen);
        let path = seen.path.split('?').next().unwrap_or_default();
        let missing = || Answer::Raw(404, "text/plain", b"no".to_vec(), Vec::new());
        match path {
            "/mcp" if seen.header("authorization").is_none() => unauthorized(seen, &self.challenge),
            "/mcp" => (self.mcp)(seen),
            "/.well-known/oauth-protected-resource/mcp" if self.resource_at_root_only => missing(),
            "/.well-known/oauth-protected-resource/mcp"
            | "/.well-known/oauth-protected-resource" => {
                let server = self.authorization_server.clone().unwrap_or(base.clone());
                let body = json!({ "resource": format!("{base}/mcp"),
                    "authorization_servers": [server], "scopes_supported": ["read", "write"] });
                Answer::Json(200, body, Vec::new())
            }
            "/.well-known/oauth-authorization-server" if self.openid_only => missing(),
            "/.well-known/oauth-authorization-server" | "/.well-known/openid-configuration" => {
                let mut body = json!({
                    "issuer": base,
                    "authorization_endpoint": format!("{base}/authorize"),
                    "token_endpoint": format!("{base}/token"),
                    "code_challenge_methods_supported": ["S256"],
                });
                if self.registration {
                    body["registration_endpoint"] = json!(format!("{base}/register"));
                }
                Answer::Json(200, body, Vec::new())
            }
            "/register" => Answer::Json(201, json!({ "client_id": "reg-1" }), Vec::new()),
            "/token" => (self.token)(seen),
            _ => missing(),
        }
    }
}

/// A link of kind OAuth to `server`'s `/mcp`, in the modern era.
pub fn oauth_link(server: &FakeServer) -> Link {
    let mut link = local_link(&server.url);
    link.auth = LinkAuth::OAuth;
    link.protocol = Some(LinkProtocol {
        era: Era::Modern,
        version: "2026-07-28".into(),
    });
    link
}

/// The client of the OAuth tests and its secrets.
pub fn oauth_client() -> (HttpMcpClient, Arc<FakeLinkSecrets>) {
    let secrets = no_secrets();
    (
        HttpMcpClient::for_oauth_tests(limits(), secrets.clone()),
        secrets,
    )
}

/// A secret store that counts how often it handed out tokens whose access token is `stale`:
/// a request that read them is on its way to renewing them, so a test waits on the count
/// rather than on time.
pub struct StaleReads {
    /// The store itself, for [`signed_in`] and [`saved`].
    pub inner: Arc<FakeLinkSecrets>,
    stale: String,
    count: tokio::sync::watch::Sender<usize>,
}

impl StaleReads {
    /// A store holding nothing yet, counting the reads of tokens carrying `stale`.
    pub fn new(stale: &str) -> Arc<Self> {
        Arc::new(Self {
            inner: no_secrets(),
            stale: format!("\"{stale}\""),
            count: tokio::sync::watch::channel(0).0,
        })
    }

    /// Done once the stale tokens were read `reads` times.
    pub fn reached(&self, reads: usize) -> impl Future<Output = ()> + Send + 'static {
        let mut count = self.count.subscribe();
        async move {
            // The sender lives as long as the store, which the client holds past this wait.
            let _ = count.wait_for(|n| *n >= reads).await;
        }
    }
}

#[async_trait::async_trait]
impl LinkSecrets for StaleReads {
    async fn get(
        &self,
        link: &LinkId,
        secret: LinkSecret,
    ) -> Result<Option<SecretText>, LinkError> {
        let found = self.inner.get(link, secret).await?;
        if found
            .as_ref()
            .is_some_and(|v| v.expose().contains(&self.stale))
        {
            self.count.send_modify(|n| *n += 1);
        }
        Ok(found)
    }

    async fn put(
        &self,
        link: &LinkId,
        secret: LinkSecret,
        value: Option<&SecretText>,
    ) -> Result<(), LinkError> {
        self.inner.put(link, secret, value).await
    }

    async fn which_set(&self, link: &LinkId) -> Result<Vec<LinkSecret>, LinkError> {
        self.inner.which_set(link).await
    }

    async fn values_to_hide(&self) -> Vec<SecretText> {
        self.inner.values_to_hide().await
    }
}

/// Saved tokens of `link` at `server`: `access`, renewable with `refresh`, expiring
/// `expires_in_ms` from now (`None`: unknown).
pub async fn signed_in(
    secrets: &FakeLinkSecrets,
    link: &Link,
    server: &FakeServer,
    access: &str,
    refresh: Option<&str>,
    expires_in_ms: Option<i64>,
) {
    let tokens = tokens_of(link, server, access, refresh, expires_in_ms);
    save_tokens(secrets, &link.id, &tokens).await.unwrap();
}

/// Tokens of `link` at `server`, as [`signed_in`] saves them.
pub fn tokens_of(
    link: &Link,
    server: &FakeServer,
    access: &str,
    refresh: Option<&str>,
    expires_in_ms: Option<i64>,
) -> OAuthTokens {
    let base = format!("http://127.0.0.1:{}", server.port);
    OAuthTokens {
        access_token: SecretText::new(access),
        refresh_token: refresh.map(SecretText::new),
        expires_at: expires_in_ms.map(|ms| Timestamp(crate::oauth::now().0 + ms)),
        scopes: vec!["read".into()],
        scopes_wanted: Vec::new(),
        issuer: base.clone(),
        token_endpoint: format!("{base}/token"),
        client_id: "reg-1".into(),
        resource: Some(crate::oauth::resource_of(&link.url)),
        subject: None,
        client: None,
        client_auth: Default::default(),
    }
}

/// `link`'s saved tokens.
pub async fn saved(secrets: &FakeLinkSecrets, link: &Link) -> OAuthTokens {
    read_tokens(secrets, &link.id).await.unwrap().unwrap()
}

/// The challenge `client` reads from `link`'s server.
pub async fn challenge_of(client: &HttpMcpClient, link: &Link) -> SignInChallenge {
    match client.fetch_challenge(link).await.unwrap() {
        crate::oauth::ChallengeOutcome::SignIn(c) => c,
        other => panic!("a sign-in was expected: {other:?}"),
    }
}

/// Lists `link`'s tools with `client`.
pub async fn list(client: &HttpMcpClient, link: &Link) -> Result<Value, LinkError> {
    client.list_tools(link, None).await
}

pub use papote_core::link::LinkError;
pub use papote_core::secret_store::SecretText;
