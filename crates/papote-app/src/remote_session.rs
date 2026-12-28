//! The session of a remote backend. The access key is long-lived and never leaves this process's
//! Rust side: the app trades it for a session at the server (`POST /papote/session`), and only
//! the session reaches the webview, which uses it as the WebSocket's credential. A session is
//! kept in memory (never on disk) with its expiry, checked with `GET /papote/session` before it is
//! handed out again, and traded again when the server no longer knows it or it is about to expire.
//!
//! Calls at once wait for each other, so a reconnect storm posts the key once. After the server
//! refused the key (`wrong-key`) it is not posted again until the setting changes or the person
//! asks ([`Sessions::forget`], `retry`): a wrong key retried in a loop would get the person's own
//! address blocked. A `too-many` answer is not asked again until its `Retry-After` has passed.
//!
//! The requests go to `https` only, follow no redirect, give up after 15 seconds and check the
//! server's certificate against the OS's root certificates, with no way to relax that.

use crate::error_chain::with_cause;
use crate::remote_address::{AccessKey, Address};
use reqwest::header::{CONTENT_TYPE, ORIGIN, RETRY_AFTER};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use zeroize::{Zeroize, Zeroizing};

/// The server's session endpoint.
const SESSION_PATH: &str = "/papote/session";
/// How long a request waits for the server.
const TIMEOUT: Duration = Duration::from_secs(15);
/// A session this close to its expiry is traded again rather than handed out.
const RENEW_BEFORE: Duration = Duration::from_secs(60);
/// A session the server confirmed this recently is not asked about again.
const FRESH: Duration = Duration::from_secs(5);
/// The most of an answer read: a session is a few dozen bytes.
const MAX_BODY: usize = 4096;
/// The longest a session is believed to live, whatever the server says.
const MAX_LIFE: u64 = 30 * 24 * 3600;

/// What a failed `launch` of a remote backend is, for the shell to tell apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// The server refused the access key (401).
    WrongKey,
    /// The server says too many attempts (429).
    TooMany,
    /// The server could not be reached: no connection, a bad certificate, no answer in time.
    Unreachable,
    /// The server answered something else than what was expected.
    Unexpected,
    /// The setting cannot be used (see `message`): no key, another address's key, a bad address.
    Broken,
}

/// What `launch` answers when a remote backend gives no session:
/// `{"kind": "...", "message": "...", "retryAfterS": 30}` (`retryAfterS` only for `too-many`
/// when the server said). Never holds the key or a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteError {
    /// Which failure.
    pub kind: Kind,
    /// A sentence for the person.
    pub message: String,
    /// For `too-many`: the seconds the server asks to wait, when it said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_s: Option<u64>,
}

impl RemoteError {
    /// A failure of `kind` saying `message`.
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            retry_after_s: None,
        }
    }

    /// The setting cannot be used, for the reason `why`.
    pub fn broken(why: impl Into<String>) -> Self {
        Self::new(Kind::Broken, why)
    }
}

/// A session held, with its expiry.
struct Held {
    token: Zeroizing<String>,
    expires: Instant,
    /// When the server last said it is live (or granted it).
    checked: Instant,
}

impl fmt::Debug for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Held([hidden])")
    }
}

#[derive(Debug, Default)]
struct State {
    held: Option<Held>,
    /// The server refused the key: nothing is posted until [`Sessions::forget`] or `retry`.
    refused: Option<RemoteError>,
    /// The server asked to wait: nothing is posted before then.
    cooling: Option<(Instant, RemoteError)>,
}

/// How the key is got when a trade needs it: read off the async threads, only when needed.
pub type KeyLoader = Box<dyn FnOnce() -> Result<AccessKey, String> + Send>;

/// The session of the remote backend the app runs with.
#[derive(Debug)]
pub struct Sessions {
    client: OnceLock<Result<reqwest::Client, String>>,
    /// Tests only: where the requests go instead of the address's origin.
    base: Option<String>,
    https_only: bool,
    fresh: Duration,
    state: tokio::sync::Mutex<State>,
}

impl Default for Sessions {
    fn default() -> Self {
        Self {
            client: OnceLock::new(),
            base: None,
            https_only: true,
            fresh: FRESH,
            state: tokio::sync::Mutex::default(),
        }
    }
}

enum Check {
    Live,
    Dead,
    /// The server could not say (a network failure, another status): the session is kept.
    Unknown,
}

impl Sessions {
    /// Sessions that trade at `base` (`http://127.0.0.1:port`) instead of the address, with a
    /// session confirmed again at every call when `fresh` is zero. For tests.
    #[cfg(test)]
    pub fn for_tests(base: &str, fresh: Duration) -> Self {
        Self {
            base: Some(base.to_owned()),
            https_only: false,
            fresh,
            ..Self::default()
        }
    }

    /// Forgets the session and any refusal: the setting changed, or the person asks to try again.
    pub async fn forget(&self) {
        *self.state.lock().await = State::default();
    }

    /// A session for the backend at `address`: the one held when the server still knows it, else
    /// a new one traded for the key `load_key` gets. With `retry`, a refusal or a wait is not
    /// remembered.
    pub async fn session(
        &self,
        address: &Address,
        load_key: KeyLoader,
        retry: bool,
    ) -> Result<Zeroizing<String>, RemoteError> {
        let mut state = self.state.lock().await;
        if retry {
            state.refused = None;
            state.cooling = None;
        }
        if let Some(refused) = &state.refused {
            return Err(refused.clone());
        }
        if let Some((until, error)) = &state.cooling {
            let left = until.saturating_duration_since(Instant::now());
            if !left.is_zero() {
                let mut error = error.clone();
                error.retry_after_s = Some(left.as_secs() + 1);
                return Err(error);
            }
            state.cooling = None;
        }
        if let Some(held) = state.held.take()
            && held.expires.saturating_duration_since(Instant::now()) > RENEW_BEFORE
        {
            if held.checked.elapsed() < self.fresh {
                return Ok(self.keep(&mut state, held));
            }
            match self.check(address, &held.token).await {
                Check::Live => {
                    let live = Held {
                        checked: Instant::now(),
                        ..held
                    };
                    return Ok(self.keep(&mut state, live));
                }
                Check::Unknown => return Ok(self.keep(&mut state, held)),
                Check::Dead => {}
            }
        }
        let key = tokio::task::spawn_blocking(load_key)
            .await
            .map_err(|_| RemoteError::broken("Reading the access key failed."))?
            .map_err(RemoteError::broken)?;
        match self.trade(address, &key).await {
            Ok(held) => Ok(self.keep(&mut state, held)),
            Err(error) => {
                match error.kind {
                    Kind::WrongKey => state.refused = Some(error.clone()),
                    Kind::TooMany => {
                        let wait = Duration::from_secs(error.retry_after_s.unwrap_or(0));
                        state.cooling = Some((Instant::now() + wait, error.clone()));
                    }
                    _ => {}
                }
                Err(error)
            }
        }
    }

    /// Holds `held` and answers its token.
    fn keep(&self, state: &mut State, held: Held) -> Zeroizing<String> {
        let token = held.token.clone();
        state.held = Some(held);
        token
    }

    fn client(&self) -> Result<&reqwest::Client, RemoteError> {
        self.client
            .get_or_init(|| {
                let mut client = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(TIMEOUT)
                    .https_only(self.https_only);
                // A test's server is on this machine: the system's proxy has no business with it.
                if !self.https_only {
                    client = client.no_proxy();
                }
                client.build().map_err(|e| with_cause(&e))
            })
            .as_ref()
            .map_err(|why| {
                RemoteError::new(
                    Kind::Unexpected,
                    format!("No HTTPS client could be made: {why}."),
                )
            })
    }

    fn url(&self, address: &Address) -> String {
        let base = self.base.clone().unwrap_or_else(|| address.https());
        format!("{base}{SESSION_PATH}")
    }

    /// Asks the server whether `token` is live.
    async fn check(&self, address: &Address, token: &str) -> Check {
        let Ok(client) = self.client() else {
            return Check::Unknown;
        };
        let sent = client
            .get(self.url(address))
            .header(ORIGIN, address.https())
            .bearer_auth(token)
            .send()
            .await;
        match sent.map(|r| r.status().as_u16()) {
            Ok(200) => Check::Live,
            Ok(401) => Check::Dead,
            _ => Check::Unknown,
        }
    }

    /// Posts the key and reads the session granted.
    async fn trade(&self, address: &Address, key: &AccessKey) -> Result<Held, RemoteError> {
        let client = self.client()?;
        // Hex only: nothing to escape.
        let body = Zeroizing::new(format!("{{\"key\":\"{}\"}}", key.expose()));
        let response = client
            .post(self.url(address))
            .header(ORIGIN, address.https())
            .header(CONTENT_TYPE, "application/json")
            .body(body.as_str().to_owned())
            .send()
            .await
            .map_err(|e| {
                RemoteError::new(
                    Kind::Unreachable,
                    format!(
                        "Could not reach {address}: {}.",
                        with_cause(&e.without_url())
                    ),
                )
            })?;
        let unexpected = |status: u16| {
            RemoteError::new(
                Kind::Unexpected,
                format!("{address} answered {status} to the session request."),
            )
        };
        match response.status().as_u16() {
            200 => {}
            401 => {
                return Err(RemoteError::new(
                    Kind::WrongKey,
                    format!("{address} refused the access key: type the access key again."),
                ));
            }
            429 => {
                let wait = response
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.trim().parse::<u64>().ok());
                return Err(RemoteError {
                    retry_after_s: wait,
                    ..RemoteError::new(
                        Kind::TooMany,
                        format!(
                            "{address} says there were too many attempts: wait, then try again."
                        ),
                    )
                });
            }
            other => return Err(unexpected(other)),
        }
        let bytes = Zeroizing::new(
            read_limited(response)
                .await
                .ok_or_else(|| unexpected(200))?,
        );
        parse_grant(&bytes).ok_or_else(|| unexpected(200))
    }
}

/// The body of `response`, at most [`MAX_BODY`] bytes; `None` when it is longer or fails.
async fn read_limited(mut response: reqwest::Response) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BODY {
            body.zeroize();
            return None;
        }
    }
    Some(body)
}

/// The session in the server's answer, `{"session":"<64 hex>","expiresIn":<seconds>}`.
fn parse_grant(bytes: &[u8]) -> Option<Held> {
    #[derive(Deserialize)]
    struct Grant {
        session: String,
        #[serde(rename = "expiresIn")]
        expires_in: u64,
    }
    let grant: Grant = serde_json::from_slice(bytes).ok()?;
    let token = Zeroizing::new(grant.session);
    let hex = token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit());
    if !hex || grant.expires_in == 0 {
        return None;
    }
    let now = Instant::now();
    Some(Held {
        token,
        expires: now.checked_add(Duration::from_secs(grant.expires_in.min(MAX_LIFE)))?,
        checked: now,
    })
}

#[cfg(test)]
#[path = "remote_session_tests.rs"]
mod tests;
