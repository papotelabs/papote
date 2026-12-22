//! Network: the HTTP calls (`POST /chat/completions`, `GET /models`), their auth and extra
//! headers, retries before an answer starts, error responses, and the streamed body as SSE
//! frames.

use crate::config::CompatConfig;
use crate::errors::error_from_body;
use crate::estimate::input_tokens;
use async_trait::async_trait;
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use papote_core::provider::{Network, ProviderError, ProviderErrorKind, RawFrame, RawStream};
use papote_provider_http::retry::{asked_wait, backoff, next_wait, resend, wait_seconds};
use papote_provider_http::sse::SseDecoder;
use papote_provider_http::text::{error_json, scrub};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;
use std::time::Duration;

/// The data of the frame that ends a chat-completions stream.
pub(crate) const DONE: &str = "[DONE]";

/// The `event` of the frame the network gives before the service's own: its data is the
/// request's input tokens as the network estimated them, so a call stopped before the service
/// reports its usage is charged at least that.
pub(crate) const ESTIMATE: &str = "papote-estimate";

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
    /// success. A rate limit, an overload or a server error is retried up to `max_retries`
    /// times, after the wait the service asked for (`Retry-After`) within
    /// [`papote_provider_http::retry::MAX_BACKOFF`], else after a doubling backoff; a failed
    /// send is retried only when the request never left (no connection) unless `idempotent`,
    /// as a chat-completions call that timed out may be running and billed. Any other answer,
    /// or one whose wait is longer than the cap, becomes its [`ProviderError`], with the wait
    /// asked for.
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
            if let Some(wait) = next_wait(
                status,
                response.headers(),
                attempt,
                self.config.max_retries,
                self.config.first_backoff,
            ) {
                attempt += 1;
                drop(response);
                tokio::time::sleep(wait).await;
                continue;
            }
            return Err(self.http_error(status, response).await);
        }
    }

    /// The error a failed answer says: its kind from the status and body, the key scrubbed,
    /// and the wait the service asked for (`retry-after-ms`, `Retry-After`).
    async fn http_error(&self, status: u16, response: reqwest::Response) -> ProviderError {
        let asked = asked_wait(response.headers());
        let (parsed, dropped) = error_json(response.bytes_stream()).await;
        let mut error = error_from_body(Some(status), &parsed);
        if let Some(note) = dropped {
            error.message = format!("{}: {note}", error.message);
        }
        error.message = self.scrubbed(&error.message);
        error.retry_after_seconds = asked.map(wait_seconds);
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
            first: Some(RawFrame {
                event: Some(ESTIMATE.to_owned()),
                data: input_tokens(&body).to_string(),
            }),
        }))
    }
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
    /// The frame to give before any of the body's: the input estimate ([`ESTIMATE`]).
    first: Option<RawFrame>,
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
        if let Some(first) = self.first.take() {
            return Some(Ok(first));
        }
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
            first: None,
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
    async fn the_input_estimate_comes_before_the_body_s_frames() {
        let mut s = stream_of(vec![b"data: 1\n\n"], false);
        s.first = Some(RawFrame {
            event: Some(ESTIMATE.to_owned()),
            data: "42".to_owned(),
        });
        let first = s.next_frame().await.unwrap().unwrap();
        assert_eq!(
            (first.event.as_deref(), first.data.as_str()),
            (Some(ESTIMATE), "42")
        );
        assert_eq!(s.next_frame().await.unwrap().unwrap().data, "1");
        assert!(s.next_frame().await.is_none());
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
}
