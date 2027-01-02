//! Network: `POST /api/chat` with the context size it needs (`options.num_ctx`), the model's
//! maximum read once from `POST /api/show`, retries before an answer starts, and error
//! answers, Ollama's refusal of a prompt longer than the size included.

use crate::errors::{self, context_sizes, message_of, too_long};
use crate::stream::{CALL, Learn, NdjsonStream};
use crate::window::{self, Size};
use async_trait::async_trait;
use futures_util::StreamExt;
use papote_core::provider::{Network, ProviderError, ProviderErrorKind, RawFrame, RawStream};
use papote_provider_http::retry::{asked_wait, backoff, next_wait, resend, wait_seconds};
use papote_provider_http::text::{error_json, read_capped};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// How long `/api/show` may take: it reads the model's file header, not the model.
const SHOW_TIMEOUT: Duration = Duration::from_secs(10);

/// The most of `/api/show`'s answer read (its license and template included).
const SHOW_MAX_BODY: usize = 4 * 1024 * 1024;

/// What the provider knows of each model, by name, while it lives.
#[derive(Debug, Default)]
pub(crate) struct Models {
    /// Its maximum context, once `/api/show` answered (`None`: it does not say).
    pub(crate) max: HashMap<String, Option<u64>>,
    /// The smallest `num_ctx` its next call gets ([`crate::window`]).
    pub(crate) floor: HashMap<String, u64>,
}

/// The HTTP layer over `reqwest`, for one Ollama server. Cheap to clone: the client and what
/// it knows of the models are shared.
#[derive(Clone, Debug)]
pub struct OllamaNetwork {
    client: reqwest::Client,
    /// The server's root, `http://127.0.0.1:11434`: the API paths are below it.
    root: String,
    models: Arc<Mutex<Models>>,
    /// Retries on server errors, before the stream starts.
    pub max_retries: u32,
    /// First wait between retries; doubled each time.
    pub first_backoff: Duration,
}

/// Why a call was not answered.
enum Refusal {
    /// The prompt is `needed` tokens, over the `available` size Ollama ran the call with.
    Context { needed: u64, available: u64 },
    /// Anything else.
    Error(ProviderError),
}

impl OllamaNetwork {
    /// A client for the server at `root` (its address; the provider strips an OpenAI-style
    /// `/v1`), with connect and read timeouts and no total one: answers stream for long, and
    /// a model loading with a large context then reading a long prompt sends nothing for
    /// minutes. A loopback address goes through no proxy, as Detect asks it.
    pub fn new(root: &str) -> Result<Self, ProviderError> {
        let mut builder = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(300));
        if is_loopback(root) {
            builder = builder.no_proxy();
        }
        let client = builder
            .build()
            .map_err(|e| ProviderError::new(ProviderErrorKind::Other, e.to_string()))?;
        Ok(Self {
            client,
            root: root.trim_end_matches('/').to_owned(),
            models: Arc::default(),
            max_retries: 2,
            first_backoff: Duration::from_secs(1),
        })
    }

    /// The server's root.
    pub fn root(&self) -> &str {
        &self.root
    }

    fn models(&self) -> MutexGuard<'_, Models> {
        self.models.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `model`'s maximum context, asked once; `None` when Ollama does not say or could not be
    /// asked (then asked again at the next call).
    async fn maximum(&self, model: &str) -> Option<u64> {
        if let Some(known) = self.models().max.get(model) {
            return *known;
        }
        let asked = self
            .client
            .post(format!("{}/api/show", self.root))
            .timeout(SHOW_TIMEOUT)
            .json(&json!({ "model": model }))
            .send()
            .await
            .ok()
            .filter(|r| r.status().is_success())?;
        let (bytes, over) = read_capped(asked.bytes_stream(), SHOW_MAX_BODY).await;
        let shown: Value = serde_json::from_slice(&bytes).ok().filter(|_| !over)?;
        let max = context_length(&shown);
        self.models().max.insert(model.to_owned(), max);
        max
    }

    /// Sends `body` until it gets a success. A rate limit, an overload or a server error is
    /// retried up to `max_retries` times, as on the OpenAI-compatible path; a failed send only
    /// when the request never left, as the model may be answering it.
    async fn send(&self, body: &Value) -> Result<reqwest::Response, Refusal> {
        let url = format!("{}/api/chat", self.root);
        let mut attempt = 0;
        loop {
            let response = match self.client.post(&url).json(body).send().await {
                Ok(r) => r,
                Err(e) if attempt < self.max_retries && resend(&e, false) => {
                    attempt += 1;
                    tokio::time::sleep(backoff(self.first_backoff, attempt)).await;
                    continue;
                }
                Err(e) => {
                    let text = format!("Ollama did not answer at {}: {e}", self.root);
                    let error = ProviderError::new(ProviderErrorKind::Unavailable, text);
                    return Err(Refusal::Error(error));
                }
            };
            let status = response.status().as_u16();
            if response.status().is_success() {
                return Ok(response);
            }
            let headers = response.headers();
            let retry = next_wait(
                status,
                headers,
                attempt,
                self.max_retries,
                self.first_backoff,
            );
            if let Some(wait) = retry {
                attempt += 1;
                drop(response);
                tokio::time::sleep(wait).await;
                continue;
            }
            let asked = asked_wait(headers);
            let (parsed, dropped) = error_json(response.bytes_stream()).await;
            if status == 400
                && let Some((needed, available)) = context_sizes(&message_of(&parsed, None))
            {
                return Err(Refusal::Context { needed, available });
            }
            let mut error = errors::from_body(Some(status), &parsed);
            if let Some(note) = dropped {
                error.message = format!("{}: {note}", error.message);
            }
            error.retry_after_seconds = asked.map(wait_seconds);
            return Err(Refusal::Error(error));
        }
    }
}

/// The maximum context `/api/show` gives: `model_info["<architecture>.context_length"]`,
/// else `details.context_length` (which newer servers also put in `/api/tags`).
fn context_length(shown: &Value) -> Option<u64> {
    let info = shown.get("model_info");
    let arch = info
        .and_then(|i| i.get("general.architecture"))
        .and_then(Value::as_str);
    arch.and_then(|a| info?.get(format!("{a}.context_length"))?.as_u64())
        .or_else(|| shown.pointer("/details/context_length")?.as_u64())
        .filter(|n| *n > 0)
}

/// Whether `root` names this machine (`127.0.0.1`, `localhost`, `[::1]`).
fn is_loopback(root: &str) -> bool {
    let host = reqwest::Url::parse(root)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned));
    match host.as_deref() {
        Some("localhost") => true,
        Some(h) => h
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback()),
        None => false,
    }
}

/// Sets `options.num_ctx` of `body`.
fn set_num_ctx(body: &mut Value, num_ctx: u64) {
    if !body.get("options").is_some_and(Value::is_object) {
        body["options"] = json!({});
    }
    body["options"]["num_ctx"] = json!(num_ctx);
}

#[async_trait]
impl Network for OllamaNetwork {
    /// Sends `body` with the size its prompt and output cap need: refused before it is sent
    /// when even the fewest tokens it can be are over the model's maximum; sent again once
    /// with Ollama's own count when it says the size was too small for the prompt.
    async fn open(&self, mut body: Value) -> Result<Box<dyn RawStream>, ProviderError> {
        let model = body
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let answer = body
            .pointer("/options/num_predict")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let size = Size::of(&body);
        let max = self.maximum(&model).await;
        let least = size.least().saturating_add(answer);
        if let Some(max) = max
            && least > max
        {
            return Err(too_long(&model, least, max, false));
        }
        let floor = self.models().floor.get(&model).copied().unwrap_or(0);
        let mut num_ctx = window::num_ctx(size.sized().saturating_add(answer), floor, max);
        let mut resized = false;
        let response = loop {
            set_num_ctx(&mut body, num_ctx);
            match self.send(&body).await {
                Ok(response) => break response,
                Err(Refusal::Error(e)) => return Err(e),
                Err(Refusal::Context { needed, available }) => {
                    let needed = needed.saturating_add(answer);
                    // Ollama ran it smaller than asked (its own limit for the model), or
                    // refused the size chosen from its own count: it holds `available`.
                    let held = available < num_ctx || resized;
                    let limit = match max {
                        Some(m) if !held => m,
                        _ => available,
                    };
                    let next = window::num_ctx(needed, num_ctx, max);
                    if held || max.is_some_and(|m| needed > m) || next <= num_ctx {
                        return Err(too_long(&model, needed, limit, true));
                    }
                    resized = true;
                    num_ctx = next;
                }
            }
        };
        {
            let mut models = self.models();
            let floor = models.floor.entry(model.clone()).or_default();
            *floor = (*floor).max(num_ctx);
        }
        let first = RawFrame {
            event: Some(CALL.to_owned()),
            data: json!({
                "input": size.usual(),
                "numCtx": num_ctx,
                "capped": max == Some(num_ctx),
            })
            .to_string(),
        };
        let learn = Learn {
            models: self.models.clone(),
            model,
            answer,
            max,
        };
        let body = response
            .bytes_stream()
            .map(|chunk| chunk.map_err(|e| e.to_string()))
            .boxed();
        Ok(Box::new(NdjsonStream::new(body, first, Some(learn))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_maximum_is_the_architecture_s_context_length() {
        let shown = json!({ "model_info": {
            "general.architecture": "qwen3", "qwen3.context_length": 262_144,
            "qwen3.vision.context_length": 1,
        } });
        assert_eq!(context_length(&shown), Some(262_144));
        let details = json!({ "details": { "context_length": 32_768 } });
        assert_eq!(context_length(&details), Some(32_768));
        assert_eq!(context_length(&json!({ "model_info": {} })), None);
        let zero = json!({ "details": { "context_length": 0 } });
        assert_eq!(context_length(&zero), None);
    }

    #[test]
    fn num_ctx_is_added_to_the_options() {
        let mut body = json!({ "options": { "num_predict": 5 } });
        set_num_ctx(&mut body, 8192);
        assert_eq!(
            body["options"],
            json!({ "num_predict": 5, "num_ctx": 8192 })
        );
        let mut bare = json!({});
        set_num_ctx(&mut bare, 8192);
        assert_eq!(bare["options"], json!({ "num_ctx": 8192 }));
    }

    #[test]
    fn only_this_machine_s_addresses_skip_the_proxy() {
        assert!(is_loopback("http://127.0.0.1:11434"));
        assert!(is_loopback("http://localhost:11434"));
        assert!(is_loopback("http://[::1]:11434"));
        assert!(!is_loopback("http://192.168.1.9:11434"));
        assert!(!is_loopback("not a url"));
    }

    #[test]
    fn the_root_keeps_no_trailing_slash() -> Result<(), ProviderError> {
        assert_eq!(
            OllamaNetwork::new("http://127.0.0.1:11434/")?.root(),
            "http://127.0.0.1:11434"
        );
        Ok(())
    }
}
