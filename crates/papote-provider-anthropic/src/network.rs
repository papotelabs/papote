//! Network: the HTTP calls to the Messages and Models APIs, the key resolved at each call,
//! retries before the stream starts ([`crate::retry`]), and the response body as SSE frames.
//!
//! Cancellation is dropping: the engine races each await against its stop, and a dropped
//! [`Network::open`] or stream drops its `reqwest` request, which closes the connection so the
//! API stops generating (and billing).

use crate::errors::{error_from_body, scrub};
use crate::key::KeySource;
use crate::models::{ModelInfo, parse_page};
use crate::retry::{MAX_BACKOFF, asked_wait, backoff, resend, should_retry, wait_seconds};
use crate::sse::SseDecoder;
use async_trait::async_trait;
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use papote_core::provider::{Network, ProviderError, ProviderErrorKind, RawFrame, RawStream};
use papote_core::secret_store::SecretText;
use serde_json::Value;
use std::time::Duration;

/// The API version header sent with every call.
pub const ANTHROPIC_VERSION: &str = "2023-06-01";

/// Where and how to call the API.
#[derive(Clone, Debug)]
pub struct NetworkConfig {
    /// `https://api.anthropic.com` in production; a local server in tests.
    pub base_url: String,
    /// Where the key is read at each call; none found makes the call fail with
    /// `authentication` before anything is sent. Its `Debug` shows no key.
    pub key: KeySource,
    /// Tries after the first, before the stream starts (rate limits, overload, server errors,
    /// no connection).
    pub max_retries: u32,
    /// First wait between tries when the API names none; doubled each time.
    pub first_backoff: Duration,
}

/// The HTTP layer over `reqwest`.
pub struct AnthropicNetwork {
    client: reqwest::Client,
    config: NetworkConfig,
}

/// The most of an error response's body that is read. A real error is a few hundred bytes; a
/// compromised endpoint or a proxy could stream without end, and the read timeout restarts with
/// every chunk.
const MAX_ERROR_BODY: usize = 64 * 1024;

/// The most of one page of the model list that is read.
const MAX_MODELS_BODY: usize = 1024 * 1024;

/// The most pages of the model list followed (1000 models each).
const MAX_MODEL_PAGES: usize = 10;

impl AnthropicNetwork {
    /// A client with connect and read timeouts (no total timeout: answers stream for long).
    pub fn new(config: NetworkConfig) -> Result<Self, ProviderError> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| ProviderError::new(ProviderErrorKind::Other, e.to_string()))?;
        Ok(Self { client, config })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.config.base_url.trim_end_matches('/'))
    }

    /// The models the key may use, every page (`GET /v1/models`). One try: the catalog asks
    /// again later when it fails.
    pub async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        let key = self.config.key.key().await?;
        let mut models = Vec::new();
        let mut after: Option<String> = None;
        for _ in 0..MAX_MODEL_PAGES {
            let mut query = vec![("limit", "1000".to_owned())];
            if let Some(id) = after.take() {
                query.push(("after_id", id));
            }
            let response = self
                .client
                .get(self.url("/v1/models"))
                .query(&query)
                .header("x-api-key", key.expose())
                .header("anthropic-version", ANTHROPIC_VERSION)
                .send()
                .await
                .map_err(|e| unavailable(e, &key))?;
            if !response.status().is_success() {
                return Err(error_of(response, &key, None).await);
            }
            let (body, exceeded) = read_capped(response.bytes_stream(), MAX_MODELS_BODY).await;
            if exceeded {
                return Err(ProviderError::new(
                    ProviderErrorKind::Other,
                    "the model list is longer than 1 MiB and was dropped",
                ));
            }
            let parsed: Value = serde_json::from_slice(&body).map_err(|_| {
                ProviderError::new(ProviderErrorKind::Other, "the model list is not JSON")
            })?;
            let page = parse_page(&parsed)?;
            models.extend(page.models);
            match page.next {
                Some(next) => after = Some(next),
                None => break,
            }
        }
        Ok(models)
    }
}

#[async_trait]
impl Network for AnthropicNetwork {
    async fn open(&self, body: Value) -> Result<Box<dyn RawStream>, ProviderError> {
        let key = self.config.key.key().await?;
        let url = self.url("/v1/messages");
        let mut attempt = 0;
        loop {
            let sent = self
                .client
                .post(&url)
                .header("x-api-key", key.expose())
                .header("anthropic-version", ANTHROPIC_VERSION)
                .header("accept", "text/event-stream")
                .json(&body)
                .send()
                .await;
            let response = match sent {
                Ok(r) => r,
                Err(e) if attempt < self.config.max_retries && resend(&e) => {
                    attempt += 1;
                    tokio::time::sleep(backoff(self.config.first_backoff, attempt)).await;
                    continue;
                }
                Err(e) => return Err(unavailable(e, &key)),
            };
            if response.status().is_success() {
                return Ok(Box::new(SseStream {
                    body: response.bytes_stream().boxed(),
                    decoder: SseDecoder::default(),
                    ended: false,
                    key: Some(key),
                }));
            }
            let status = response.status().as_u16();
            let asked = asked_wait(response.headers());
            if attempt < self.config.max_retries && should_retry(status, response.headers()) {
                let wait = asked.unwrap_or_else(|| backoff(self.config.first_backoff, attempt + 1));
                // A wait longer than the cap is the person's to take: the card says it.
                if wait <= MAX_BACKOFF {
                    attempt += 1;
                    drop(response);
                    tokio::time::sleep(wait).await;
                    continue;
                }
            }
            return Err(error_of(response, &key, asked).await);
        }
    }
}

/// A transport failure, the key removed from its text.
fn unavailable(e: impl std::fmt::Display, key: &SecretText) -> ProviderError {
    let text = scrub(&e.to_string(), Some(key.expose()));
    ProviderError::new(ProviderErrorKind::Unavailable, text)
}

/// The error a failed answer says: its body's kind and message, its request id, the wait it
/// asked for; the key removed.
async fn error_of(
    response: reqwest::Response,
    key: &SecretText,
    asked: Option<Duration>,
) -> ProviderError {
    let status = response.status().as_u16();
    let request_id = response
        .headers()
        .get("request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| v.len() <= 128 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .map(str::to_owned);
    let (text, exceeded) = read_capped(response.bytes_stream(), MAX_ERROR_BODY).await;
    // A cut-off body is not JSON: when it was too long the status alone says the kind.
    let parsed: Value = if exceeded {
        Value::Null
    } else {
        serde_json::from_slice(&text).unwrap_or(Value::Null)
    };
    let mut error = error_from_body(Some(status), &parsed);
    if exceeded {
        error.message = format!(
            "{}: the error response is longer than {} KiB and was dropped",
            error.message,
            MAX_ERROR_BODY / 1024
        );
    }
    if let Some(id) = request_id {
        error.message = format!("{} (request {id})", error.message);
    }
    error.message = scrub(&error.message, Some(key.expose()));
    error.retry_after_seconds = asked.map(wait_seconds);
    error
}

/// The bytes of `body` up to `limit`, and whether there were more (then the rest is not read
/// and the bytes are those before the chunk that crossed the limit). A transport error ends
/// the read with what came before it.
async fn read_capped<S, E>(body: S, limit: usize) -> (Vec<u8>, bool)
where
    S: futures_util::Stream<Item = Result<bytes::Bytes, E>>,
{
    let mut body = std::pin::pin!(body);
    let mut out = Vec::new();
    while let Some(Ok(chunk)) = body.next().await {
        if out.len() + chunk.len() > limit {
            return (out, true);
        }
        out.extend_from_slice(&chunk);
    }
    (out, false)
}

struct SseStream {
    body: BoxStream<'static, reqwest::Result<bytes::Bytes>>,
    decoder: SseDecoder,
    ended: bool,
    key: Option<SecretText>,
}

impl SseStream {
    fn key(&self) -> Option<&str> {
        self.key.as_ref().map(SecretText::expose)
    }

    /// The frame without the key: an `error` event may echo it, and the parser that turns
    /// it into an error message does not know the key.
    fn scrubbed(&self, mut frame: RawFrame) -> RawFrame {
        if let Some(key) = self.key().filter(|k| frame.data.contains(*k)) {
            frame.data = scrub(&frame.data, Some(key));
        }
        frame
    }
}

#[async_trait]
impl RawStream for SseStream {
    async fn next_frame(&mut self) -> Option<Result<RawFrame, ProviderError>> {
        loop {
            match self.decoder.next_frame() {
                Ok(Some(frame)) => return Some(Ok(self.scrubbed(frame))),
                Ok(None) => {}
                Err(e) => {
                    self.ended = true;
                    return Some(Err(ProviderError::new(
                        ProviderErrorKind::Unavailable,
                        e.to_string(),
                    )));
                }
            }
            if self.ended {
                return self.decoder.finish().map(|f| Ok(self.scrubbed(f)));
            }
            match self.body.next().await {
                Some(Ok(chunk)) => self.decoder.push(&chunk),
                Some(Err(e)) => {
                    self.ended = true;
                    let text = scrub(&e.to_string(), self.key());
                    return Some(Err(ProviderError::new(
                        ProviderErrorKind::Unavailable,
                        text,
                    )));
                }
                None => self.ended = true,
            }
        }
    }
}

#[cfg(test)]
#[path = "network_tests.rs"]
mod tests;
