//! How a push reaches its push service: one `POST`, behind a trait so the sender's rules
//! (retries, removals, the checks before each try) are tested on paused time with a fake, and
//! the real dial ([`HttpTransport`]) against a local fake push service.
//!
//! The real dial is [`papote_oauth::pinned`]'s: it resolves the name itself and connects only
//! to an address judged (public, or the policy's local one), follows no redirect, uses no proxy
//! of the system (Papote's outbound clients never do) and speaks HTTP/1.1. One deadline covers
//! the whole request: connecting, sending, the answer's head and its body, read to at most
//! [`MAX_ANSWER`] bytes.

use async_trait::async_trait;
use reqwest::header::{self, HeaderValue};
use std::time::Duration;
use url::Url;

/// Most bytes of a push service's answer read.
pub const MAX_ANSWER: usize = 4096;

/// One push to send.
pub struct PushRequest {
    /// The endpoint, checked.
    pub url: Url,
    /// `Authorization: vapid t=…, k=…`; sent as a sensitive header.
    pub authorization: String,
    /// `TTL`: how long, in seconds, the push service keeps it for a device that is away.
    pub ttl: u32,
    /// `Urgency`: `high` or `normal`.
    pub urgency: &'static str,
    /// The encrypted body.
    pub body: Vec<u8>,
}

/// What a push service answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    /// Its status, and its `Retry-After` in seconds when it gave one.
    Status {
        /// The HTTP status.
        code: u16,
        /// `Retry-After`, when it is a number of seconds.
        retry_after: Option<Duration>,
    },
    /// The address rules refused every address its name resolved to.
    Refused,
    /// No answer: no connection, a reset, or the deadline passed.
    Failed,
}

/// Sends one push.
#[async_trait]
pub trait PushTransport: Send + Sync {
    /// Posts `request` and says what came back.
    async fn post(&self, request: PushRequest) -> Reply;
}

/// The real dial.
pub struct HttpTransport {
    client: reqwest::Client,
    deadline: Duration,
}

impl HttpTransport {
    /// A dial reaching public addresses and `confirmed`, connecting within `connect`, each
    /// request whole within `deadline`.
    pub fn new(
        confirmed: Option<std::net::IpAddr>,
        connect: Duration,
        deadline: Duration,
    ) -> Result<Self, String> {
        let client =
            papote_oauth::pinned::http_client(confirmed, connect).map_err(|e| e.to_string())?;
        Ok(Self { client, deadline })
    }
}

#[async_trait]
impl PushTransport for HttpTransport {
    async fn post(&self, request: PushRequest) -> Reply {
        let Ok(mut authorization) = HeaderValue::from_str(&request.authorization) else {
            return Reply::Refused;
        };
        authorization.set_sensitive(true);
        let send = self
            .client
            .post(request.url)
            .header(header::AUTHORIZATION, authorization)
            .header("TTL", request.ttl.to_string())
            .header("Urgency", request.urgency)
            .header(header::CONTENT_ENCODING, "aes128gcm")
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .body(request.body);
        let whole = async {
            let response = match send.send().await {
                Ok(r) => r,
                Err(e) => {
                    return match papote_oauth::pinned::send_fault(&e) {
                        papote_oauth::OAuthError::Refused(_)
                        | papote_oauth::OAuthError::LocalAddress { .. } => Reply::Refused,
                        _ => Reply::Failed,
                    };
                }
            };
            let code = response.status().as_u16();
            let retry_after = retry_after(response.headers().get(header::RETRY_AFTER));
            // Read to its end (capped), so the deadline covers the answer whole.
            let _ = papote_oauth::pinned::read_capped(response, MAX_ANSWER).await;
            Reply::Status { code, retry_after }
        };
        tokio::time::timeout(self.deadline, whole)
            .await
            .unwrap_or(Reply::Failed)
    }
}

/// A `Retry-After` given in seconds; a date or anything else reads as none.
pub fn retry_after(value: Option<&HeaderValue>) -> Option<Duration> {
    let text = value?.to_str().ok()?.trim();
    text.parse::<u64>().ok().map(Duration::from_secs)
}

#[cfg(test)]
#[path = "transport_tests.rs"]
mod tests;
