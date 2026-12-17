//! Network: the HTTP calls to `<base>/chat/completions` and `<base>/models`, the bearer key,
//! retries before the stream starts, and the response body as SSE frames.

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

/// Where and how to call the API.
#[derive(Clone)]
pub struct NetworkConfig {
    /// The API's root, `/v1` included (`https://api.openai.com/v1`); a local server in tests.
    pub base_url: String,
    /// The key of the environment, sent as `Authorization: Bearer`; it wins over
    /// `stored_key`.
    pub api_key: Option<String>,
    /// Where a key the person saved is read, at each call, when `api_key` is `None`.
    pub stored_key: Option<Arc<dyn StoredKey>>,
    /// `Some(hint)`: the API needs a key, and without one every call fails with
    /// `authentication` saying `hint` (`set OPENAI_API_KEY before starting Papote`), with no
    /// request sent. `None`: a key is optional (a local server).
    pub key_hint: Option<String>,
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
            .field("key_hint", &self.key_hint)
            .field("max_retries", &self.max_retries)
            .finish()
    }
}

/// The HTTP layer over `reqwest`. Cheap to clone: clones share the connection pool.
#[derive(Clone)]
pub struct CompatNetwork {
    client: reqwest::Client,
    config: NetworkConfig,
}

/// The most of a model list read. OpenAI's is some tens of KiB.
const MAX_MODELS_BODY: usize = 4 * 1024 * 1024;

/// The most model ids kept from a list, and the longest id: a hostile server could send more.
const MAX_MODELS: usize = 2000;
const MAX_MODEL_ID: usize = 200;

/// How long the model list may take, whole.
const MODELS_TIMEOUT: Duration = Duration::from_secs(20);

impl CompatNetwork {
    /// A client with connect and read timeouts (no total timeout: answers stream for long).
    /// Redirects are not followed: the key goes to the configured address only, and a 3xx
    /// fails ([`CompatNetwork::failure`]).
    pub fn new(config: NetworkConfig) -> Result<Self, ProviderError> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| ProviderError::new(ProviderErrorKind::Other, e.to_string()))?;
        Ok(Self { client, config })
    }

    /// The key to send now: the environment's, else the one saved (read now), else none.
    /// `Ok(None)` when there is none and none is needed.
    async fn key(&self) -> Result<Option<String>, ProviderError> {
        if let Some(key) = &self.config.api_key {
            return Ok(Some(key.clone()));
        }
        if let Some(stored) = &self.config.stored_key
            && let Some(key) = stored.read().await?.filter(|k| !k.trim().is_empty())
        {
            return Ok(Some(key));
        }
        match &self.config.key_hint {
            None => Ok(None),
            Some(hint) => Err(ProviderError::new(
                ProviderErrorKind::Authentication,
                format!("no API key: {hint}"),
            )),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.config.base_url.trim_end_matches('/'))
    }

    fn unavailable(e: impl std::fmt::Display, key: Option<&str>) -> ProviderError {
        ProviderError::new(ProviderErrorKind::Unavailable, scrub(&e.to_string(), key))
    }

    /// The error of a response that is not a success: its body read up to a cap, its kind
    /// from the status and body, its wait from `retry-after`, `key` scrubbed.
    async fn failure(response: reqwest::Response, key: Option<&str>) -> ProviderError {
        let status = response.status().as_u16();
        if response.status().is_redirection() {
            return ProviderError::new(
                ProviderErrorKind::Other,
                format!(
                    "the API answered a redirect ({status}), which Papote does not follow so the key is sent nowhere else: check the API's address"
                ),
            );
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
        error.message = scrub(&error.message, key);
        error.retry_after_seconds = retry_after;
        error
    }

    /// The model ids `GET <base>/models` lists (`{"data": [{"id": …}, …]}`), in its order,
    /// without repeats; at most [`MAX_MODELS`], each id at most [`MAX_MODEL_ID`] bytes.
    pub async fn list_models(&self) -> Result<Vec<String>, ProviderError> {
        let key = self.key().await?;
        let mut request = self.client.get(self.url("models")).timeout(MODELS_TIMEOUT);
        if let Some(key) = &key {
            request = request.bearer_auth(key);
        }
        let response = request
            .send()
            .await
            .map_err(|e| Self::unavailable(e, key.as_deref()))?;
        if !response.status().is_success() {
            return Err(Self::failure(response, key.as_deref()).await);
        }
        let (body, exceeded) =
            read_capped(Box::pin(response.bytes_stream()), MAX_MODELS_BODY).await;
        if exceeded {
            return Err(ProviderError::new(
                ProviderErrorKind::Other,
                format!(
                    "the model list is longer than {} MiB",
                    MAX_MODELS_BODY / (1024 * 1024)
                ),
            ));
        }
        model_ids(&body).ok_or_else(|| {
            ProviderError::new(
                ProviderErrorKind::Other,
                "the model list is not {\"data\": [{\"id\": …}]}",
            )
        })
    }
}

/// The ids of a model list body; `None` when it is not one.
fn model_ids(body: &[u8]) -> Option<Vec<String>> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let mut ids: Vec<String> = Vec::new();
    for id in value
        .get("data")?
        .as_array()?
        .iter()
        .filter_map(|m| m.get("id")?.as_str())
        .filter(|id| !id.trim().is_empty() && id.len() <= MAX_MODEL_ID)
    {
        if ids.len() >= MAX_MODELS {
            break;
        }
        if !ids.iter().any(|seen| seen == id) {
            ids.push(id.to_owned());
        }
    }
    Some(ids)
}

#[async_trait]
impl Network for CompatNetwork {
    async fn open(&self, body: Value) -> Result<Box<dyn RawStream>, ProviderError> {
        let key = self.key().await?;
        let url = self.url("chat/completions");
        let mut attempt = 0;
        loop {
            let mut request = self
                .client
                .post(&url)
                .header("accept", "text/event-stream")
                .json(&body);
            if let Some(key) = &key {
                request = request.bearer_auth(key);
            }
            let response = match request.send().await {
                Ok(r) => r,
                Err(e) if attempt < self.config.max_retries && resend(&e) => {
                    attempt += 1;
                    tokio::time::sleep(backoff(self.config.first_backoff, attempt)).await;
                    continue;
                }
                Err(e) => return Err(Self::unavailable(e, key.as_deref())),
            };
            if response.status().is_success() {
                return Ok(Box::new(SseStream {
                    body: response.bytes_stream().boxed(),
                    decoder: SseDecoder::default(),
                    ended: false,
                    key,
                }));
            }
            if retryable(response.status().as_u16()) && attempt < self.config.max_retries {
                attempt += 1;
                tokio::time::sleep(backoff(self.config.first_backoff, attempt)).await;
                continue;
            }
            return Err(Self::failure(response, key.as_deref()).await);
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
    /// The frame without the key: an `error` frame may echo it, and the parser that turns
    /// it into an error message does not know the key.
    fn scrubbed(&self, mut frame: RawFrame) -> RawFrame {
        if let Some(key) = self
            .key
            .as_deref()
            .filter(|k| !k.is_empty() && frame.data.contains(*k))
        {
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
        assert_eq!((body.len(), exceeded), (1000, true));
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
        let error = stream
            .next_frame()
            .await
            .expect("an answer")
            .expect_err("the event is too long");
        assert_eq!(error.kind, ProviderErrorKind::Unavailable);
        assert!(error.message.contains("4 MiB"), "{}", error.message);
        assert!(
            stream.next_frame().await.is_none(),
            "nothing after the error"
        );
    }

    #[test]
    fn a_model_list_keeps_ids_once_in_order_and_refuses_other_shapes() {
        let body = br#"{"object":"list","data":[{"id":"gpt-5.2","object":"model"},{"id":"gpt-5-mini"},{"id":"gpt-5.2"},{"id":""},{"id":7},{"x":1}]}"#;
        assert_eq!(
            model_ids(body),
            Some(vec!["gpt-5.2".to_owned(), "gpt-5-mini".to_owned()])
        );
        assert_eq!(model_ids(br#"{"data":[]}"#), Some(Vec::new()));
        assert_eq!(model_ids(br#"{"models":[{"name":"x"}]}"#), None);
        assert_eq!(model_ids(b"<html>"), None);
        let long = format!(
            r#"{{"data":[{{"id":"{}"}}]}}"#,
            "x".repeat(MAX_MODEL_ID + 1)
        );
        assert_eq!(model_ids(long.as_bytes()), Some(Vec::new()));
        let many: Vec<String> = (0..MAX_MODELS + 10)
            .map(|i| format!(r#"{{"id":"m{i}"}}"#))
            .collect();
        let many = format!(r#"{{"data":[{}]}}"#, many.join(","));
        assert_eq!(
            model_ids(many.as_bytes()).map(|v| v.len()),
            Some(MAX_MODELS)
        );
    }

    /// A saved key that says what it holds now.
    struct Saved(Result<Option<String>, ProviderError>);

    #[async_trait]
    impl StoredKey for Saved {
        async fn read(&self) -> Result<Option<String>, ProviderError> {
            self.0.clone()
        }
    }

    #[tokio::test]
    async fn the_variable_wins_then_the_saved_key_and_a_missing_one_fails_where_needed() {
        let config = |key: Option<&str>, saved: Option<Saved>, hint: Option<&str>| NetworkConfig {
            base_url: "http://127.0.0.1:9/v1/".into(),
            api_key: key.map(str::to_owned),
            stored_key: saved.map(|s| Arc::new(s) as Arc<dyn StoredKey>),
            key_hint: hint.map(str::to_owned),
            max_retries: 0,
            first_backoff: Duration::from_millis(1),
        };
        let key = |c| async move { CompatNetwork::new(c).unwrap().key().await };
        let error = key(config(None, None, Some("set X_KEY")))
            .await
            .unwrap_err();
        assert_eq!(error.kind, ProviderErrorKind::Authentication);
        assert!(error.message.contains("set X_KEY"));
        assert_eq!(key(config(None, None, None)).await, Ok(None));
        let saved = || Some(Saved(Ok(Some("k-saved".into()))));
        assert_eq!(
            key(config(Some("k-1"), saved(), Some("h"))).await,
            Ok(Some("k-1".into()))
        );
        assert_eq!(
            key(config(None, saved(), Some("h"))).await,
            Ok(Some("k-saved".into()))
        );
        let blank = Some(Saved(Ok(Some(" ".into()))));
        assert!(
            key(config(None, blank, Some("h"))).await.is_err(),
            "a blank key is none"
        );
        let locked = Some(Saved(Err(ProviderError::new(
            ProviderErrorKind::Authentication,
            "locked",
        ))));
        assert_eq!(
            key(config(None, locked, None)).await.unwrap_err().message,
            "locked"
        );
        let net = CompatNetwork::new(config(Some("k-1"), None, None)).unwrap();
        assert_eq!(net.url("models"), "http://127.0.0.1:9/v1/models");
        assert!(!format!("{:?}", net.config).contains("k-1"));
    }

    #[test]
    fn the_backoff_doubles_then_stays_at_its_cap() {
        let first = Duration::from_millis(500);
        assert_eq!(backoff(first, 1), first);
        assert_eq!(backoff(first, 2), Duration::from_secs(1));
        assert_eq!(backoff(first, 8), MAX_BACKOFF);
        assert_eq!(backoff(first, 33), MAX_BACKOFF);
        assert_eq!(backoff(first, u32::MAX), MAX_BACKOFF);
    }
}
