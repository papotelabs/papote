//! Network: the HTTP calls (`POST /chat/completions`, `GET /models`), their auth and extra
//! headers, retries before an answer starts, error responses, and the streamed body as SSE
//! frames.

use crate::config::CompatConfig;
use crate::errors::{error_from_body, retryable, scrub};
use crate::sse::SseDecoder;
use async_trait::async_trait;
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use papote_core::provider::{Network, ProviderError, ProviderErrorKind, RawFrame, RawStream};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;
use std::time::Duration;

/// The data of the frame that ends a chat-completions stream.
pub(crate) const DONE: &str = "[DONE]";

/// The HTTP layer over `reqwest`, for one service. Cheap to clone (the client is shared): a
/// provider keeps a clone to list the service's models with [`CompatNetwork::list_models`]
/// while its [`papote_core::provider::LayeredProvider`] owns the other.
#[derive(Clone)]
pub struct CompatNetwork {
    pub(crate) client: reqwest::Client,
    pub(crate) config: CompatConfig,
    headers: HeaderMap,
}

impl std::fmt::Debug for CompatNetwork {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompatNetwork")
            .field("config", &self.config)
            .finish()
    }
}

impl CompatNetwork {
    /// A client with connect and read timeouts (no total timeout: answers stream for long).
    /// Fails when an extra header's name or value is not valid HTTP, or names
    /// `authorization`, which the key sets.
    pub fn new(config: CompatConfig) -> Result<Self, ProviderError> {
        let mut headers = HeaderMap::new();
        for (name, value) in &config.extra_headers {
            let name = HeaderName::from_bytes(name.as_bytes())
                .ok()
                .filter(|n| *n != reqwest::header::AUTHORIZATION)
                .ok_or_else(|| other(format!("the extra header `{name}` is not allowed")))?;
            let mut value = HeaderValue::from_str(value).map_err(|_| {
                other(format!(
                    "the extra header `{name}` has a value HTTP refuses"
                ))
            })?;
            // A header's value may be a secret (an organization token): kept out of debug output.
            value.set_sensitive(true);
            headers.insert(name, value);
        }
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| other(e.to_string()))?;
        Ok(Self {
            client,
            config,
            headers,
        })
    }

    /// Its configuration.
    pub fn config(&self) -> &CompatConfig {
        &self.config
    }

    /// The key to send: `None` when none is set and the service wants none
    /// (`key_required` off); else the `authentication` error that says how to set one.
    fn key(&self) -> Result<Option<&str>, ProviderError> {
        match self.config.key() {
            Some(key) => Ok(Some(key)),
            None if !self.config.key_required => Ok(None),
            None => Err(ProviderError::new(
                ProviderErrorKind::Authentication,
                self.config.missing_key_message.clone(),
            )),
        }
    }

    /// Text without the key, for an error.
    pub(crate) fn scrubbed(&self, text: &str) -> String {
        scrub(text, self.config.key())
    }

    /// Sends the request `build` makes, with the key and the extra headers, until it gets a
    /// success. A server error is retried up to `max_retries` times; a failed send is retried
    /// only when the request never left (no connection) unless `idempotent`, as a
    /// chat-completions call that timed out may be running and billed. Any other answer
    /// becomes its [`ProviderError`], with the wait a `Retry-After` asked for.
    pub(crate) async fn send(
        &self,
        idempotent: bool,
        build: impl Fn(&reqwest::Client) -> reqwest::RequestBuilder,
    ) -> Result<reqwest::Response, ProviderError> {
        let key = self.key()?;
        let mut attempt = 0;
        loop {
            let mut request = build(&self.client).headers(self.headers.clone());
            if let Some(key) = key {
                request = request.bearer_auth(key);
            }
            let sent = request.send().await;
            let response = match sent {
                Ok(r) => r,
                Err(e) if attempt < self.config.max_retries && resend(&e, idempotent) => {
                    attempt += 1;
                    tokio::time::sleep(backoff(self.config.first_backoff, attempt)).await;
                    continue;
                }
                Err(e) => {
                    let text = self.scrubbed(&e.to_string());
                    return Err(ProviderError::new(ProviderErrorKind::Unavailable, text));
                }
            };
            let status = response.status().as_u16();
            if response.status().is_success() {
                return Ok(response);
            }
            if retryable(status) && attempt < self.config.max_retries {
                attempt += 1;
                tokio::time::sleep(backoff(self.config.first_backoff, attempt)).await;
                continue;
            }
            return Err(self.http_error(status, response).await);
        }
    }

    /// The error a failed answer says: its kind from the status and body, the key scrubbed,
    /// and the wait of a `Retry-After` given in seconds.
    async fn http_error(&self, status: u16, response: reqwest::Response) -> ProviderError {
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u32>().ok());
        let (text, exceeded) = read_capped(Box::pin(response.bytes_stream()), MAX_ERROR_BODY).await;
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
        error.message = self.scrubbed(&error.message);
        error.retry_after_seconds = retry_after;
        error
    }
}

fn other(text: impl Into<String>) -> ProviderError {
    ProviderError::new(ProviderErrorKind::Other, text)
}

#[async_trait]
impl Network for CompatNetwork {
    async fn open(&self, body: Value) -> Result<Box<dyn RawStream>, ProviderError> {
        let url = self.config.url("chat/completions");
        let response = self
            .send(false, |client| {
                client
                    .post(&url)
                    .header("accept", "text/event-stream")
                    .json(&body)
            })
            .await?;
        Ok(Box::new(SseStream {
            body: response.bytes_stream().boxed(),
            decoder: SseDecoder::default(),
            ended: false,
            done: false,
            key: self.config.key().map(str::to_owned),
        }))
    }
}

/// Whether a request that failed with `e` may be sent again: when it never reached the API
/// (no connection, a connect timeout included), or any failure of an `idempotent` one. A read
/// timeout waiting for a chat completion's headers comes after the request was sent; the API
/// may be answering it, and a second one would be billed too.
fn resend(e: &reqwest::Error, idempotent: bool) -> bool {
    e.is_connect() || (idempotent && (e.is_timeout() || e.is_request()))
}

/// The most of an error response's body that is read. A real error is a few hundred bytes; a
/// compromised endpoint or a proxy could stream without end, and the read timeout restarts with
/// every chunk.
const MAX_ERROR_BODY: usize = 64 * 1024;

/// The bytes of `body` up to `limit`, and whether there were more (then the rest is not read
/// and the bytes are those before the chunk that crossed the limit). A transport error ends
/// the read with what came before it.
pub(crate) async fn read_capped<S, E>(mut body: S, limit: usize) -> (Vec<u8>, bool)
where
    S: futures_util::Stream<Item = Result<bytes::Bytes, E>> + Unpin,
{
    let mut out = Vec::new();
    while let Some(Ok(chunk)) = body.next().await {
        if out.len() + chunk.len() > limit {
            return (out, true);
        }
        out.extend_from_slice(&chunk);
    }
    (out, false)
}

/// The longest wait between two retries, however many are configured.
const MAX_BACKOFF: Duration = Duration::from_secs(60);

/// The wait before retry number `attempt` (from 1): `first` doubled each time, capped at
/// [`MAX_BACKOFF`] so a large `max_retries` neither overflows nor waits for hours.
fn backoff(first: Duration, attempt: u32) -> Duration {
    let factor = 2u32
        .checked_pow(attempt.saturating_sub(1))
        .unwrap_or(u32::MAX);
    first
        .checked_mul(factor)
        .unwrap_or(MAX_BACKOFF)
        .min(MAX_BACKOFF)
}

/// The frames of one streamed answer. It ends at `data: [DONE]`, giving that frame to the
/// parser and reading no further, so a server that keeps the connection open after it does
/// not hold the turn.
struct SseStream {
    body: BoxStream<'static, reqwest::Result<bytes::Bytes>>,
    decoder: SseDecoder,
    /// The body is over (or failed): only what the decoder holds is left.
    ended: bool,
    /// `[DONE]` was given: nothing more.
    done: bool,
    key: Option<String>,
}

impl SseStream {
    /// The frame without the key (an error chunk may echo it), noting `[DONE]`.
    fn give(&mut self, mut frame: RawFrame) -> RawFrame {
        if let Some(key) = self.key.as_deref().filter(|k| frame.data.contains(*k)) {
            frame.data = scrub(&frame.data, Some(key));
        }
        if frame.data.trim() == DONE {
            self.done = true;
        }
        frame
    }
}

#[async_trait]
impl RawStream for SseStream {
    async fn next_frame(&mut self) -> Option<Result<RawFrame, ProviderError>> {
        loop {
            if self.done {
                return None;
            }
            match self.decoder.next_frame() {
                Ok(Some(frame)) => return Some(Ok(self.give(frame))),
                Ok(None) => {}
                Err(e) => {
                    self.ended = true;
                    self.done = true;
                    return Some(Err(ProviderError::new(
                        ProviderErrorKind::Unavailable,
                        e.to_string(),
                    )));
                }
            }
            if self.ended {
                self.done = true;
                return self.decoder.finish().map(|f| Ok(self.give(f)));
            }
            match self.body.next().await {
                Some(Ok(chunk)) => self.decoder.push(&chunk),
                Some(Err(e)) => {
                    self.ended = true;
                    self.done = true;
                    let text = scrub(&e.to_string(), self.key.as_deref());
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
mod tests {
    use super::*;

    fn stream_of(chunks: Vec<&'static [u8]>, endless: bool) -> SseStream {
        let head = futures_util::stream::iter(
            chunks
                .into_iter()
                .map(|c| Ok::<_, reqwest::Error>(bytes::Bytes::from_static(c))),
        );
        let body = if endless {
            head.chain(futures_util::stream::pending()).boxed()
        } else {
            head.boxed()
        };
        SseStream {
            body,
            decoder: SseDecoder::default(),
            ended: false,
            done: false,
            key: Some("sk-k".into()),
        }
    }

    #[tokio::test]
    async fn the_stream_stops_at_done_even_when_the_server_holds_on() {
        let mut s = stream_of(vec![b"data: {\"a\":\"sk-k\"}\n\ndata: [DONE]\n\n"], true);
        let first = s.next_frame().await.unwrap().unwrap();
        assert_eq!(first.data, "{\"a\":\"[redacted]\"}", "the key is scrubbed");
        assert_eq!(s.next_frame().await.unwrap().unwrap().data, DONE);
        let next = tokio::time::timeout(Duration::from_secs(2), s.next_frame()).await;
        assert!(matches!(next, Ok(None)), "nothing read after [DONE]");
    }

    #[tokio::test]
    async fn a_stream_with_an_event_that_never_ends_fails_instead_of_growing() {
        let endless = futures_util::stream::repeat_with(|| {
            Ok::<_, reqwest::Error>(bytes::Bytes::from_static(&[b'x'; 65536]))
        });
        let mut stream = stream_of(Vec::new(), false);
        stream.body = endless.boxed();
        let error = stream.next_frame().await.unwrap().unwrap_err();
        assert_eq!(error.kind, ProviderErrorKind::Unavailable);
        assert!(error.message.contains("4 MiB"), "{}", error.message);
        assert!(
            stream.next_frame().await.is_none(),
            "nothing after the error"
        );
    }

    #[tokio::test]
    async fn an_error_body_is_read_up_to_its_cap_and_no_further() {
        let endless = futures_util::stream::repeat_with(|| {
            Ok::<_, ()>(bytes::Bytes::from_static(&[b'x'; 4096]))
        });
        let (body, exceeded) = read_capped(Box::pin(endless), MAX_ERROR_BODY).await;
        assert!(exceeded && body.len() <= MAX_ERROR_BODY);
    }

    #[test]
    fn extra_headers_are_checked_when_built() {
        let with = |name: &str, value: &str| {
            let mut c = CompatConfig::new("http://127.0.0.1:9", Some("k".into()));
            c.extra_headers.insert(name.into(), value.into());
            CompatNetwork::new(c).map(|_| ())
        };
        assert!(with("x-client", "papote").is_ok());
        assert!(with("Authorization", "Bearer other").is_err());
        assert!(with("bad name", "v").is_err());
        assert!(with("x-client", "line\nbreak").is_err());
    }

    #[test]
    fn the_backoff_doubles_then_stays_at_its_cap() {
        let first = Duration::from_millis(500);
        assert_eq!(backoff(first, 1), first);
        assert_eq!(backoff(first, 2), Duration::from_secs(1));
        assert_eq!(backoff(first, 8), MAX_BACKOFF);
        assert_eq!(backoff(first, u32::MAX), MAX_BACKOFF);
    }
}
