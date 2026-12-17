//! Network: the HTTP call to the Messages API, its auth header, retries before the stream
//! starts, and the response body as SSE frames.

use crate::errors::{error_from_body, retryable, scrub};
use crate::sse::SseDecoder;
use async_trait::async_trait;
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use papote_core::provider::{
    Network, ProviderError, ProviderErrorKind, RawFrame, RawStream, StoredKey,
};
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

/// The API version header sent with every call.
pub const ANTHROPIC_VERSION: &str = "2023-06-01";

/// Where and how to call the API.
#[derive(Clone)]
pub struct NetworkConfig {
    /// `https://api.anthropic.com` in production; a local server in tests.
    pub base_url: String,
    /// The key of the environment; it wins over `stored_key`. With neither, every call fails
    /// with `authentication`.
    pub api_key: Option<String>,
    /// Where a key the person saved is read, at each call, when `api_key` is `None`.
    pub stored_key: Option<Arc<dyn StoredKey>>,
    /// Retries on overload or server errors, before the stream starts.
    pub max_retries: u32,
    /// First wait between retries; doubled each time.
    pub first_backoff: Duration,
}

impl std::fmt::Debug for NetworkConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the key.
        f.debug_struct("NetworkConfig")
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "[set]"))
            .field("stored_key", &self.stored_key.as_ref().map(|_| "[store]"))
            .field("max_retries", &self.max_retries)
            .finish()
    }
}

/// The HTTP layer over `reqwest`.
pub struct AnthropicNetwork {
    client: reqwest::Client,
    config: NetworkConfig,
}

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

    fn unavailable(e: impl std::fmt::Display, key: &str) -> ProviderError {
        let text = scrub(&e.to_string(), Some(key));
        ProviderError::new(ProviderErrorKind::Unavailable, text)
    }

    /// The key to send now: the environment's, else the one saved (read now).
    async fn key(&self) -> Result<String, ProviderError> {
        if let Some(key) = &self.config.api_key {
            return Ok(key.clone());
        }
        if let Some(stored) = &self.config.stored_key
            && let Some(key) = stored.read().await?.filter(|k| !k.trim().is_empty())
        {
            return Ok(key);
        }
        Err(ProviderError::new(
            ProviderErrorKind::Authentication,
            "no Anthropic API key: set ANTHROPIC_API_KEY before starting Papote, or save a key \
             in Settings › Providers & models",
        ))
    }
}

#[async_trait]
impl Network for AnthropicNetwork {
    async fn open(&self, body: Value) -> Result<Box<dyn RawStream>, ProviderError> {
        let key = self.key().await?;
        let key = key.as_str();
        let url = format!("{}/v1/messages", self.config.base_url.trim_end_matches('/'));
        let mut attempt = 0;
        loop {
            let sent = self
                .client
                .post(&url)
                .header("x-api-key", key)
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
                Err(e) => return Err(Self::unavailable(e, key)),
            };
            let status = response.status().as_u16();
            if response.status().is_success() {
                return Ok(Box::new(SseStream {
                    body: response.bytes_stream().boxed(),
                    decoder: SseDecoder::default(),
                    ended: false,
                    key: Some(key.to_owned()),
                }));
            }
            if retryable(status) && attempt < self.config.max_retries {
                attempt += 1;
                tokio::time::sleep(backoff(self.config.first_backoff, attempt)).await;
                continue;
            }
            let retry_after = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<u32>().ok());
            let body = Box::pin(response.bytes_stream());
            let (text, exceeded) = read_capped(body, MAX_ERROR_BODY).await;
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
            error.message = scrub(&error.message, Some(key));
            error.retry_after_seconds = retry_after;
            return Err(error);
        }
    }
}

/// Whether a request that failed with `e` may be sent again: only when it never reached the
/// API (no connection, a connect timeout included). A read timeout waiting for the headers
/// comes after the request was sent; the API may be answering it, and a second one would be
/// billed too.
fn resend(e: &reqwest::Error) -> bool {
    e.is_connect()
}

/// The most of an error response's body that is read. A real error is a few hundred bytes; a
/// compromised endpoint or a proxy could stream without end, and the read timeout restarts with
/// every chunk.
const MAX_ERROR_BODY: usize = 64 * 1024;

/// The bytes of `body` up to `limit`, and whether there were more (then the rest is not read
/// and the bytes are those before the chunk that crossed the limit). A transport error ends
/// the read with what came before it.
async fn read_capped<S, E>(mut body: S, limit: usize) -> (Vec<u8>, bool)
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

struct SseStream {
    body: BoxStream<'static, reqwest::Result<bytes::Bytes>>,
    decoder: SseDecoder,
    ended: bool,
    key: Option<String>,
}

impl SseStream {
    /// The frame without the key: an `error` event may echo it, and the parser that turns
    /// it into an error message does not know the key.
    fn scrubbed(&self, mut frame: RawFrame) -> RawFrame {
        if let Some(key) = self.key.as_deref().filter(|k| frame.data.contains(*k)) {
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

    fn chunks(
        sizes: &[usize],
    ) -> impl futures_util::Stream<Item = Result<bytes::Bytes, ()>> + Unpin {
        futures_util::stream::iter(
            sizes
                .iter()
                .map(|n| Ok(bytes::Bytes::from(vec![b'e'; *n])))
                .collect::<Vec<_>>(),
        )
    }

    #[tokio::test]
    async fn an_error_body_is_read_up_to_its_cap_and_no_further() {
        let (body, exceeded) = read_capped(chunks(&[100, 200]), 1024).await;
        assert_eq!((body.len(), exceeded), (300, false));
        let (body, exceeded) = read_capped(chunks(&[1024]), 1024).await;
        assert_eq!((body.len(), exceeded), (1024, false), "exactly the cap");
        let (body, exceeded) = read_capped(chunks(&[1000, 25, 5000]), 1024).await;
        assert_eq!(
            (body.len(), exceeded),
            (1000, true),
            "the chunk over the cap is dropped"
        );
        // An endless body is left unread once over: the stream is not drained.
        let endless = futures_util::stream::repeat_with(|| {
            Ok::<_, ()>(bytes::Bytes::from_static(&[b'x'; 4096]))
        });
        let (body, exceeded) = read_capped(Box::pin(endless), MAX_ERROR_BODY).await;
        assert!(exceeded && body.len() <= MAX_ERROR_BODY);
    }

    #[tokio::test]
    async fn a_stream_with_an_event_that_never_ends_fails_instead_of_growing() {
        let endless = futures_util::stream::repeat_with(|| {
            Ok::<_, reqwest::Error>(bytes::Bytes::from_static(&[b'x'; 65536]))
        });
        let mut stream = SseStream {
            body: endless.boxed(),
            decoder: SseDecoder::default(),
            ended: false,
            key: None,
        };
        let first = stream.next_frame().await.expect("an answer");
        let error = first.expect_err("the event is too long");
        assert_eq!(error.kind, ProviderErrorKind::Unavailable);
        assert!(error.message.contains("4 MiB"), "{}", error.message);
        assert!(
            stream.next_frame().await.is_none(),
            "nothing after the error"
        );
    }

    #[tokio::test]
    async fn a_request_sent_and_timed_out_is_not_sent_again() {
        // Accepts, reads nothing back: the request went out, no answer comes.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1/messages", listener.local_addr().unwrap());
        let holding = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            tokio::time::sleep(Duration::from_secs(30)).await;
            drop(socket);
        });
        let client = reqwest::Client::builder()
            .read_timeout(Duration::from_millis(200))
            .build()
            .unwrap();
        let timed_out = client.post(&url).body("{}").send().await.unwrap_err();
        assert!(timed_out.is_timeout(), "{timed_out}");
        assert!(!resend(&timed_out), "it may be running: not sent twice");
        holding.abort();

        // Nothing listens: the request never left.
        let closed = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1/messages", closed.local_addr().unwrap());
        drop(closed);
        // Windows retries a refused connection for about 2 s: no read timeout to cut it short.
        let refused = reqwest::Client::new().post(&url).send().await.unwrap_err();
        assert!(resend(&refused), "{refused:?}");
    }

    #[test]
    fn the_backoff_doubles_then_stays_at_its_cap() {
        let first = Duration::from_millis(500);
        assert_eq!(backoff(first, 1), first);
        assert_eq!(backoff(first, 2), Duration::from_secs(1));
        assert_eq!(backoff(first, 8), MAX_BACKOFF);
        // 2^31 × 500 ms overflows a Duration product; 2^32 overflows the u32 power.
        assert_eq!(backoff(first, 33), MAX_BACKOFF);
        assert_eq!(backoff(first, u32::MAX), MAX_BACKOFF);
    }
}
